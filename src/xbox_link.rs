//! Link to the signed-in user's own Xbox cloud saves.
//!
//! A helper PowerShell process runs inside the Xbox app's package identity, where it can use the
//! app's sign-in. It signs and sends each request itself; no credential ever reaches this process.
//! The two talk over a private named pipe using frames of
//! `u32 length | u32 header length | JSON header | raw body` (little-endian).

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};
use windows_sys::Win32::Foundation::{
    ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE, LocalFree, WAIT_OBJECT_0,
    WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::Cryptography::{
    BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CreateEventW, GetCurrentProcess, OpenProcessToken, WaitForSingleObject,
};

pub(crate) type BoxError = Box<dyn std::error::Error + Send + Sync>;

const LAUNCHER: &str = include_str!("../assets/xbox-cloud/launch_xbox_app_broker.ps1");
const BROKER: &str = include_str!("../assets/xbox-cloud/native_storage_broker.ps1");

const MAX_FRAME: usize = 96 * 1024 * 1024;
const MAX_HEADER: usize = 1024 * 1024;
const STARTUP_TIMEOUT: Duration = Duration::from_secs(90);
/// Covers the helper's token wait (45 s) and HTTP timeout (30 s), plus pipe transfer.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
const STALE_AFTER: Duration = Duration::from_secs(60 * 60);

const MSG_NOT_SIGNED_IN: &str =
    "You are not signed in to the Xbox app. Open the Xbox app, sign in, then try again.";
const MSG_REJECTED: &str = "Xbox Live rejected the sign-in. Open the Xbox app, sign out and back in, \
     then try again.";
const MSG_TIMEOUT: &str =
    "Timed out waiting for Xbox. Check your internet connection and try again.";
const MSG_NO_XBOX_APP: &str = "The Xbox app could not be started. Install or repair the Xbox app and \
     Gaming Services from the Microsoft Store, then try again.";
const MSG_CONSTRAINED: &str = "PowerShell is running in Constrained Language Mode on this PC \
     (usually a security policy), so the Xbox link cannot run.";

pub(crate) struct XboxLink {
    pub xuid: String,
    /// `None` once the connection has failed; dropping it makes the helper exit.
    pipe: Option<Pipe>,
    launcher: Option<Child>,
    _files: TempDir,
}

pub(crate) struct Response {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

impl XboxLink {
    /// Starts the helper and waits until it has verified the signed-in account.
    pub(crate) fn start(data_dir: &Path, scid: &str) -> Result<XboxLink, BoxError> {
        if !valid_scid(scid) {
            return Err("Unsupported service configuration id.".into());
        }
        let files = TempDir::create(data_dir)?;
        let launcher_path = files.0.join("launch_xbox_app_broker.ps1");
        let broker_path = files.0.join("native_storage_broker.ps1");
        fs::write(&launcher_path, LAUNCHER).map_err(file_error)?;
        fs::write(&broker_path, BROKER).map_err(file_error)?;

        let pipe_name = format!("xbox-link-{}", random_hex()?);
        // Created before the launch so the name is already ours when the helper looks for it.
        let pipe = Pipe::create(&pipe_name)?;
        let deadline = Instant::now() + STARTUP_TIMEOUT;

        let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let powershell =
            PathBuf::from(system_root).join("System32\\WindowsPowerShell\\v1.0\\powershell.exe");
        let child = Command::new(powershell)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(&launcher_path)
            .arg("-BrokerPath")
            .arg(&broker_path)
            .args(["-PipeName", &pipe_name, "-Scid", scid])
            // A PowerShell 7 module path inherited from a parent shell breaks 5.1.
            .env_remove("PSModulePath")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| failure("start PowerShell", &os_code(&e)))?;

        // Built now so that every early return cleans up through Drop.
        let mut link = XboxLink {
            xuid: String::new(),
            pipe: Some(pipe),
            launcher: Some(child),
            _files: files,
        };
        link.xuid = link.handshake(deadline)?;
        Ok(link)
    }

    fn handshake(&mut self, deadline: Instant) -> Result<String, BoxError> {
        let pipe = self.pipe.as_ref().ok_or("The Xbox link is closed.")?;
        let launcher = &mut self.launcher;
        pipe.accept(deadline, || match launcher.as_mut().map(Child::try_wait) {
            Some(Ok(Some(status))) if !status.success() => {
                Err(PipeError::Launcher(status.code().unwrap_or(1)))
            }
            _ => Ok(()),
        })
        .map_err(startup_error)?;

        let (header, _) = pipe.read_frame(deadline).map_err(startup_error)?;
        match header["type"].as_str() {
            Some("ready") => match header["xuid"].as_str() {
                Some(x) if !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit()) => Ok(x.into()),
                _ => Err(failure("handshake", "invalid reply")),
            },
            Some("error") => Err(helper_error(&header)),
            _ => Err(failure("handshake", "invalid reply")),
        }
    }

    /// Sends one request through the helper, which enforces what is allowed.
    ///
    /// An HTTP error status is returned as a `Response`, not as an `Err`.
    pub(crate) fn send(
        &mut self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: &[u8],
        refresh_token: bool,
    ) -> Result<Response, BoxError> {
        let pairs: Vec<[&str; 2]> = headers
            .iter()
            .map(|(n, v)| [n.as_str(), v.as_str()])
            .collect();
        let ask = json!({
            "method": method,
            "url": url,
            "headers": pairs,
            "refresh": refresh_token,
        });
        let frame = encode_frame(&ask, body)?;

        let pipe = self
            .pipe
            .as_ref()
            .ok_or("The Xbox link is closed. Connect again.")?;
        let deadline = Instant::now() + REQUEST_TIMEOUT;
        let reply = pipe
            .write_all(&frame, deadline)
            .and_then(|()| pipe.read_frame(deadline));
        let (header, body) = match reply {
            Ok(reply) => reply,
            Err(error) => {
                // The stream position is unknown now, so the pipe cannot be reused.
                self.pipe = None;
                return Err(match error {
                    PipeError::Timeout => MSG_TIMEOUT.into(),
                    other => failure("pipe", &other.code()),
                });
            }
        };
        match header["type"].as_str() {
            Some("response") => parse_response(&header, body),
            Some("error") => Err(helper_error(&header)),
            _ => {
                self.pipe = None;
                Err(failure("reply", "invalid reply"))
            }
        }
    }
}

impl Drop for XboxLink {
    fn drop(&mut self) {
        // Closing the pipe is the helper's signal to exit.
        self.pipe = None;
        if let Some(mut child) = self.launcher.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        // `_files` is removed when the fields are dropped, after this.
    }
}

fn parse_response(header: &Value, body: Vec<u8>) -> Result<Response, BoxError> {
    let status = header["status"]
        .as_u64()
        .and_then(|s| u16::try_from(s).ok())
        .ok_or_else(|| failure("reply", "invalid status"))?;
    let headers = header["headers"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, value)| Some((name.to_ascii_lowercase(), value.as_str()?.to_owned())))
        .collect();
    Ok(Response {
        status,
        headers,
        body,
    })
}

fn valid_scid(scid: &str) -> bool {
    let shaped = scid.len() == 36
        && scid.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        });
    shaped
        && (scid == "00000000-0000-0000-0000-000000000000"
            || scid.to_ascii_lowercase().ends_with("7952987a"))
}

// ---- user-facing errors ----

fn failure(stage: &str, code: &str) -> BoxError {
    format!("The Xbox link failed (stage: {stage}, code: {code}).").into()
}

fn helper_error(header: &Value) -> BoxError {
    let stage = header["stage"].as_str().unwrap_or("unknown");
    let code = match header["hresult"].as_str() {
        Some(h) if !h.is_empty() => h,
        _ => "none",
    };
    match header["code"].as_str() {
        Some("not_signed_in") => MSG_NOT_SIGNED_IN.into(),
        Some("rejected") => MSG_REJECTED.into(),
        Some("timeout") => MSG_TIMEOUT.into(),
        Some("denied") => "The Xbox link refused a request that is not allowed.".into(),
        _ => failure(stage, code),
    }
}

/// Maps the launcher's exit code; see the comment at the top of the launcher script.
fn launcher_error(exit: i32) -> BoxError {
    match exit {
        21 => MSG_CONSTRAINED.into(),
        22 | 23 => MSG_NO_XBOX_APP.into(),
        hresult if hresult < 0 => format!(
            "{MSG_NO_XBOX_APP} (stage: launch, code: 0x{:08X})",
            hresult as u32
        )
        .into(),
        other => failure("launcher", &format!("exit {other}")),
    }
}

fn startup_error(error: PipeError) -> BoxError {
    match error {
        PipeError::Timeout => MSG_TIMEOUT.into(),
        PipeError::Launcher(exit) => launcher_error(exit),
        other => failure("helper startup", &other.code()),
    }
}

fn os_code(error: &io::Error) -> String {
    match error.raw_os_error() {
        // HRESULT_FROM_WIN32
        Some(e) if e > 0 => format!("0x{:08X}", 0x8007_0000u32 | (e as u32 & 0xFFFF)),
        _ => "none".into(),
    }
}

// ---- temporary files ----

fn file_error(error: io::Error) -> BoxError {
    failure("temporary files", &os_code(&error))
}

struct TempDir(PathBuf);

impl TempDir {
    fn create(data_dir: &Path) -> Result<TempDir, BoxError> {
        // The helper does not share our working directory.
        let root = std::path::absolute(data_dir)
            .map_err(file_error)?
            .join("broker");
        fs::create_dir_all(&root).map_err(file_error)?;
        remove_stale(&root);
        let dir = root.join(random_hex()?);
        fs::create_dir(&dir).map_err(file_error)?;
        Ok(TempDir(dir))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Best effort. Only touches real directories with names of the kind we create.
fn remove_stale(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let ours = name
            .to_str()
            .is_some_and(|n| n.len() == 32 && n.bytes().all(|b| b.is_ascii_hexdigit()));
        let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
        let stale = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age > STALE_AFTER);
        if ours && is_dir && stale {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

fn random_hex() -> Result<String, BoxError> {
    let mut bytes = [0u8; 16];
    // SAFETY: the pointer and length describe `bytes`.
    let status = unsafe {
        BCryptGenRandom(
            null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status != 0 {
        return Err(failure("random", &format!("0x{:08X}", status as u32)));
    }
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

// ---- named pipe ----

#[derive(Debug)]
enum PipeError {
    Timeout,
    Closed,
    Invalid,
    Launcher(i32),
    Os(io::Error),
}

impl PipeError {
    fn last() -> PipeError {
        PipeError::Os(io::Error::last_os_error())
    }

    fn code(&self) -> String {
        match self {
            PipeError::Os(e) => os_code(e),
            PipeError::Closed => "connection closed".into(),
            PipeError::Invalid => "invalid data".into(),
            PipeError::Timeout => "timeout".into(),
            PipeError::Launcher(exit) => format!("exit {exit}"),
        }
    }
}

/// Server end of the pipe, using overlapped I/O so that every wait has a deadline.
struct Pipe {
    handle: OwnedHandle,
    event: OwnedHandle,
}

impl Pipe {
    fn create(name: &str) -> Result<Pipe, BoxError> {
        let security = UserOnlySecurity::new()?;
        let path = wide(&format!("\\\\.\\pipe\\{name}"));
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: security.0,
            bInheritHandle: 0,
        };
        // SAFETY: the name is NUL-terminated; the attributes and descriptor outlive the call.
        let raw = unsafe {
            CreateNamedPipeW(
                path.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                64 * 1024,
                64 * 1024,
                0,
                &attributes,
            )
        };
        if raw == INVALID_HANDLE_VALUE {
            return Err(failure("create pipe", &PipeError::last().code()));
        }
        // SAFETY: `raw` is a new handle that nothing else owns.
        let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
        // Manual-reset, initially unset.
        // SAFETY: no pointers are passed.
        let raw = unsafe { CreateEventW(null(), 1, 0, null()) };
        if raw.is_null() {
            return Err(failure("create event", &PipeError::last().code()));
        }
        // SAFETY: as above.
        let event = unsafe { OwnedHandle::from_raw_handle(raw) };
        Ok(Pipe { handle, event })
    }

    fn raw(&self) -> HANDLE {
        self.handle.as_raw_handle()
    }

    /// Runs one overlapped operation to completion and returns the byte count.
    ///
    /// `begin` must start an operation on this pipe with the given `OVERLAPPED`, and any buffer
    /// it passes must stay valid until this function returns. `check` can abort the wait.
    fn overlapped(
        &self,
        deadline: Instant,
        mut check: impl FnMut() -> Result<(), PipeError>,
        begin: impl FnOnce(*mut OVERLAPPED) -> i32,
    ) -> Result<u32, PipeError> {
        // SAFETY: OVERLAPPED is plain data for which all zeroes is valid.
        let mut state: OVERLAPPED = unsafe { std::mem::zeroed() };
        state.hEvent = self.event.as_raw_handle();
        if begin(&mut state) == 0 {
            let error = io::Error::last_os_error();
            match error.raw_os_error().map(|e| e as u32) {
                Some(ERROR_IO_PENDING) => {}
                Some(ERROR_PIPE_CONNECTED) => return Ok(0),
                _ => return Err(PipeError::Os(error)),
            }
        }
        let abort = loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let slice = left.min(Duration::from_millis(100)).as_millis() as u32;
            // SAFETY: the event is open for the life of `self`.
            match unsafe { WaitForSingleObject(state.hEvent, slice) } {
                WAIT_OBJECT_0 => break None,
                WAIT_TIMEOUT if left.is_zero() => break Some(PipeError::Timeout),
                WAIT_TIMEOUT => {
                    if let Err(error) = check() {
                        break Some(error);
                    }
                }
                _ => break Some(PipeError::last()),
            }
        };
        let mut count = 0;
        // SAFETY: `state` belongs to the operation started above. After cancelling we still wait
        // for completion, so the kernel is done with `state` and the buffer before we return.
        let done = unsafe {
            if abort.is_some() {
                CancelIoEx(self.raw(), &state);
            }
            GetOverlappedResult(self.raw(), &state, &mut count, 1)
        };
        match abort {
            Some(error) => Err(error),
            None if done == 0 => Err(PipeError::last()),
            None => Ok(count),
        }
    }

    fn accept(
        &self,
        deadline: Instant,
        check: impl FnMut() -> Result<(), PipeError>,
    ) -> Result<(), PipeError> {
        // SAFETY: the handle is a pipe server and the OVERLAPPED is valid for the operation.
        self.overlapped(deadline, check, |state| unsafe {
            ConnectNamedPipe(self.raw(), state)
        })?;
        Ok(())
    }

    fn read_exact(&self, buffer: &mut [u8], deadline: Instant) -> Result<(), PipeError> {
        let mut done = 0;
        while done < buffer.len() {
            let rest = &mut buffer[done..];
            let count = self.overlapped(
                deadline,
                || Ok(()),
                // SAFETY: `rest` outlives the call to `overlapped`.
                |state| unsafe {
                    ReadFile(
                        self.raw(),
                        rest.as_mut_ptr(),
                        rest.len() as u32,
                        null_mut(),
                        state,
                    )
                },
            )?;
            if count == 0 {
                return Err(PipeError::Closed);
            }
            done += count as usize;
        }
        Ok(())
    }

    fn write_all(&self, buffer: &[u8], deadline: Instant) -> Result<(), PipeError> {
        let mut done = 0;
        while done < buffer.len() {
            let rest = &buffer[done..];
            let count = self.overlapped(
                deadline,
                || Ok(()),
                // SAFETY: `rest` outlives the call to `overlapped`.
                |state| unsafe {
                    WriteFile(
                        self.raw(),
                        rest.as_ptr(),
                        rest.len() as u32,
                        null_mut(),
                        state,
                    )
                },
            )?;
            if count == 0 {
                return Err(PipeError::Closed);
            }
            done += count as usize;
        }
        Ok(())
    }

    fn read_frame(&self, deadline: Instant) -> Result<(Value, Vec<u8>), PipeError> {
        let mut prefix = [0u8; 8];
        self.read_exact(&mut prefix, deadline)?;
        let (length, header_length) = decode_prefix(prefix).ok_or(PipeError::Invalid)?;
        let mut header = vec![0; header_length];
        self.read_exact(&mut header, deadline)?;
        let mut body = vec![0; length - 4 - header_length];
        self.read_exact(&mut body, deadline)?;
        let header = serde_json::from_slice(&header).map_err(|_| PipeError::Invalid)?;
        Ok((header, body))
    }
}

/// Returns (frame length, header length) if both are within limits.
fn decode_prefix(prefix: [u8; 8]) -> Option<(usize, usize)> {
    let [a, b, c, d, e, f, g, h] = prefix;
    let length = u32::from_le_bytes([a, b, c, d]) as usize;
    let header = u32::from_le_bytes([e, f, g, h]) as usize;
    let fits = (4..=MAX_FRAME).contains(&length) && header <= MAX_HEADER && header <= length - 4;
    fits.then_some((length, header))
}

fn encode_frame(header: &Value, body: &[u8]) -> Result<Vec<u8>, BoxError> {
    let header = serde_json::to_vec(header)?;
    let length = 4 + header.len() + body.len();
    if header.len() > MAX_HEADER || length > MAX_FRAME {
        return Err("The request is too large for the Xbox link.".into());
    }
    let mut frame = Vec::with_capacity(4 + length);
    frame.extend_from_slice(&(length as u32).to_le_bytes());
    frame.extend_from_slice(&(header.len() as u32).to_le_bytes());
    frame.extend_from_slice(&header);
    frame.extend_from_slice(body);
    Ok(frame)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// A security descriptor granting access to the current user and nobody else.
struct UserOnlySecurity(PSECURITY_DESCRIPTOR);

impl UserOnlySecurity {
    fn new() -> Result<UserOnlySecurity, BoxError> {
        let sid = current_user_sid()?;
        // Protected DACL with a single allow entry.
        let sddl = wide(&format!("D:P(A;;GA;;;{sid})"));
        let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
        // SAFETY: the string is NUL-terminated and `descriptor` receives a LocalAlloc'd block.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        };
        if ok == 0 {
            return Err(failure("pipe security", &PipeError::last().code()));
        }
        Ok(UserOnlySecurity(descriptor))
    }
}

impl Drop for UserOnlySecurity {
    fn drop(&mut self) {
        // SAFETY: allocated by the conversion function and freed once.
        unsafe { LocalFree(self.0.cast()) };
    }
}

fn current_user_sid() -> Result<String, BoxError> {
    let fail = || failure("user identity", &PipeError::last().code());
    let mut raw: HANDLE = null_mut();
    // SAFETY: `raw` receives a new token handle on success.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) } == 0 {
        return Err(fail());
    }
    // SAFETY: `raw` is a new handle that nothing else owns.
    let token = unsafe { OwnedHandle::from_raw_handle(raw) };

    // u64 elements give the alignment TOKEN_USER needs; 512 bytes exceeds the largest SID.
    let mut buffer = [0u64; 64];
    let mut needed = 0;
    // SAFETY: the length passed matches the buffer.
    let ok = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size_of_val(&buffer) as u32,
            &mut needed,
        )
    };
    if ok == 0 {
        return Err(fail());
    }
    let mut text: *mut u16 = null_mut();
    // SAFETY: on success the buffer starts with a TOKEN_USER whose SID points into the buffer.
    let ok = unsafe {
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        ConvertSidToStringSidW(user.User.Sid, &mut text)
    };
    if ok == 0 {
        return Err(fail());
    }
    // SAFETY: `text` is a NUL-terminated LocalAlloc'd string, freed after copying.
    let sid = unsafe {
        let length = (0..).take_while(|&i| *text.add(i) != 0).count();
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
        LocalFree(text.cast());
        sid
    };
    Ok(sid)
}
