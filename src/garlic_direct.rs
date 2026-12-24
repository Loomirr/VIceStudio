//! Opt-in GarlicSaves device approval and single-slot encryption.
//! https://garlicsaves.com/api/docs and the PS5 request format documented by
//! https://github.com/earthonion/GarlicTransfer/blob/main/electron/save_editor.cjs
//! No cookie reuse, arbitrary URLs, console requests or automatic submission retries.
use super::*;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    sync::atomic::{AtomicBool, Ordering},
};
use windows_sys::{
    Win32::{Networking::WinHttp::*, Security::Credentials::*},
    core::w,
};
type Res<T> = Result<T, String>;
const VAULT: *const u16 = w!("VIceStudio/GarlicSaves/device-v1");
const LIMIT: usize = 32 << 20;
const UNAVAILABLE: &str = "GarlicSaves did not respond. Check your jobs before sending again.";
const INVALID: &str = "Unexpected response from GarlicSaves. Check your jobs before retrying.";

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct Access {
    worker_key: String,
    installation_id: String,
}
pub(crate) fn safe(s: &str) -> bool {
    !s.is_empty() && s.len() <= 1024 && s.bytes().all(|c| c.is_ascii_graphic())
}
pub(crate) fn slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}
impl Access {
    fn parse(bytes: &[u8]) -> Res<Self> {
        serde_json::from_slice::<Self>(bytes)
            .ok()
            .filter(|a| safe(&a.worker_key) && safe(&a.installation_id))
            .ok_or_else(|| "Invalid device approval. Reconnect VIce.".into())
    }
    pub(crate) fn load() -> Option<Self> {
        let mut ptr = std::ptr::null_mut();
        // Only VIce's own dedicated current-user credential is ever read.
        unsafe {
            if CredReadW(VAULT, CRED_TYPE_GENERIC, 0, &mut ptr) == 0 || ptr.is_null() {
                return None;
            }
            let c = &*ptr;
            let result =
                if !c.CredentialBlob.is_null() && (1..=2560).contains(&c.CredentialBlobSize) {
                    Self::parse(std::slice::from_raw_parts(
                        c.CredentialBlob,
                        c.CredentialBlobSize as usize,
                    ))
                    .ok()
                } else {
                    None
                };
            CredFree(ptr.cast());
            result
        }
    }
    pub(crate) fn remember(&self) -> bool {
        let Ok(mut v) = serde_json::to_vec(self) else {
            return false;
        };
        if v.len() > 2560 {
            return false;
        }
        let c = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: VAULT.cast_mut(),
            CredentialBlobSize: v.len() as u32,
            CredentialBlob: v.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: w!("VIce Studio").cast_mut(),
            ..Default::default()
        };
        unsafe { CredWriteW(&c, 0) != 0 }
    }
    pub(crate) fn forget() -> bool {
        unsafe {
            CredDeleteW(VAULT, CRED_TYPE_GENERIC, 0) != 0
                || windows_sys::Win32::Foundation::GetLastError() == 1168
        }
    }
}

struct Handle(*mut std::ffi::c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn handle(raw: *mut std::ffi::c_void) -> Res<Handle> {
    if raw.is_null() {
        Err(UNAVAILABLE.into())
    } else {
        Ok(Handle(raw))
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub(crate) fn request(
    path: &str,
    auth: Option<(&Access, &str)>,
    data: Option<(&str, &[u8])>,
    max: usize,
) -> Res<(u32, Vec<u8>)> {
    use std::ptr::{null, null_mut};
    let mut headers = String::new();
    if let Some((a, token)) = auth {
        if !safe(&a.worker_key) || !safe(&a.installation_id) {
            return Err(INVALID.into());
        }
        headers.push_str(&format!(
            "X-Worker-Key: {}\r\nX-Installation-Id: {}\r\n",
            a.worker_key, a.installation_id
        ));
        if !token.is_empty() {
            if !safe(token) {
                return Err(INVALID.into());
            }
            headers.push_str(&format!("X-Job-Token: {token}\r\n"));
        }
    }
    let mut payload = &[][..];
    if let Some((kind, b)) = data {
        headers.push_str(&format!("Content-Type: {kind}\r\n"));
        payload = b;
    }
    let method = if data.is_some() {
        w!("POST")
    } else {
        w!("GET")
    };
    let path = wide(path);
    let headers = wide(&headers);
    let len = u32::try_from(payload.len()).map_err(|_| INVALID)?;
    let ptr = if len == 0 {
        null()
    } else {
        payload.as_ptr().cast()
    };
    // Synchronous handles, owned until the response is exhausted. All credentials
    // stay on the one fixed HTTPS host. No ambient Windows sign-in or redirects.
    unsafe {
        let s = handle(WinHttpOpen(
            w!("VIceStudio"),
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            null(),
            null(),
            0,
        ))?;
        if WinHttpSetTimeouts(s.0, 5000, 6000, 30000, 45000) == 0 {
            return Err(UNAVAILABLE.into());
        }
        let c = handle(WinHttpConnect(s.0, w!("garlicsaves.com"), 443, 0))?;
        let r = handle(WinHttpOpenRequest(
            c.0,
            method,
            path.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let disabled =
            WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION;
        if WinHttpSetOption(
            r.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&raw const disabled).cast(),
            4,
        ) == 0
            || WinHttpSendRequest(
                r.0,
                headers.as_ptr(),
                (headers.len() - 1) as u32,
                ptr,
                len,
                len,
                0,
            ) == 0
            || WinHttpReceiveResponse(r.0, null_mut()) == 0
        {
            return Err(UNAVAILABLE.into());
        }
        let (mut code, mut n) = (0u32, 4u32);
        if WinHttpQueryHeaders(
            r.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut code).cast(),
            &mut n,
            null_mut(),
        ) == 0
        {
            return Err(UNAVAILABLE.into());
        }
        // Keep a short error answer too: it says why (for example the daily limit).
        let max = if (200..=299).contains(&code) { max } else { 4096 };
        let mut result = Vec::new();
        let mut buf = [0u8; 16384];
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(120) {
            if WinHttpReadData(r.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0 {
                return Err(UNAVAILABLE.into());
            }
            if n == 0 {
                return Ok((code, result));
            }
            if n as usize > max - result.len() {
                if !(200..=299).contains(&code) {
                    return Ok((code, vec![]));
                }
                return Err(INVALID.into());
            }
            result.extend_from_slice(&buf[..n as usize]);
        }
        Err(UNAVAILABLE.into())
    }
}
pub(crate) fn http(code: u32) -> String {
    match code {
        401 | 403 => {
            "Access denied. Check device approval and save-job permissions on GarlicSaves.".into()
        }
        429 => "GarlicSaves is rate limited. Check your queue before trying later.".into(),
        404 | 410 => "The approval or job has expired. Check your GarlicSaves account.".into(),
        _ => format!("GarlicSaves returned HTTP {code}. Check your jobs before retrying."),
    }
}
pub(crate) fn parse(b: &[u8]) -> Res<Value> {
    serde_json::from_slice(b).map_err(|_| INVALID.into())
}
fn post_json(path: &str, v: Value) -> Res<(u32, Vec<u8>)> {
    request(
        path,
        None,
        Some(("application/json", v.to_string().as_bytes())),
        65536,
    )
}
enum Event {
    Approve(String),
    Connected(Access),
    Progress(String),
    Complete(Box<Ready>),
    Error(String),
}
struct Worker {
    tx: mpsc::Sender<Event>,
    stop: Arc<AtomicBool>,
}
impl Worker {
    fn report(&self, e: Event) -> Res<()> {
        self.tx.send(e).map_err(|_| "Closed.".into())
    }
    fn check(&self) -> Res<()> {
        if self.stop.load(Ordering::Relaxed) {
            return Err("Stopped. A submitted job may still finish on GarlicSaves.".into());
        }
        Ok(())
    }
    fn wait(&self, n: u64) -> Res<()> {
        for _ in 0..n * 4 {
            self.check()?;
            std::thread::sleep(Duration::from_millis(250));
        }
        self.check()
    }
    fn authorize(&self) -> Res<()> {
        let (code, b) = post_json(
            "/api/v1/device/code",
            json!({"name":"VIce Studio for Windows"}),
        )?;
        if !matches!(code, 200 | 201) {
            return Err(http(code));
        }
        let v = parse(&b)?;
        let device = v["device_code"]
            .as_str()
            .filter(|s| safe(s))
            .ok_or(INVALID)?;
        let user = v["user_code"].as_str().filter(|s| slug(s)).ok_or(INVALID)?;
        let interval = v["interval"].as_u64().unwrap_or(3).clamp(3, 60);
        let ttl = v["expires_in"].as_u64().unwrap_or(600).min(600);
        let start = Instant::now();
        self.report(Event::Approve(format!(
            "https://garlicsaves.com/device?code={user}"
        )))?;
        while start.elapsed().as_secs() + interval < ttl {
            self.wait(interval)?;
            let (code, data) = post_json("/api/v1/device/token", json!({"device_code":device}))?;
            match code {
                202 => continue,
                429 => {
                    self.wait(5)?;
                    continue;
                }
                200 if parse(&data)?["status"] == "authorized" => {
                    self.check()?;
                    return self.report(Event::Connected(Access::parse(&data)?));
                }
                _ => return Err(http(code)),
            }
        }
        Err("Approval expired. Connect again.".into())
    }
}

/// Browser approval on this thread. `on_url` receives the approval page once.
pub(crate) fn connect(stop: Arc<AtomicBool>, on_url: &dyn Fn(String)) -> Res<Access> {
    let (tx, rx) = mpsc::channel();
    let worker = Worker { tx, stop };
    std::thread::scope(|scope| {
        let job = scope.spawn(|| worker.authorize());
        let mut access = None;
        let mut error = None;
        loop {
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(Event::Approve(url)) => on_url(url),
                Ok(Event::Connected(a)) => access = Some(a),
                Ok(Event::Error(e)) => error = Some(e),
                Ok(_) => {}
                Err(mpsc::RecvTimeoutError::Timeout) if !job.is_finished() => {}
                Err(_) => break,
            }
            if job.is_finished() && access.is_some() {
                break;
            }
        }
        match job.join() {
            Ok(Ok(())) => access.ok_or_else(|| INVALID.to_owned()),
            Ok(Err(e)) => Err(error.unwrap_or(e)),
            Err(_) => Err(INVALID.to_owned()),
        }
    })
}

pub(crate) fn workspace(bytes: &[u8], slot: &str) -> Res<Vec<u8>> {
    use std::io::Cursor;
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| INVALID)?;
    let only =
        "Direct encryption needs a standard one-slot export. Use GarlicTransfer for other layouts.";
    let target = slot_image(slot)?;
    let prefix = if z.by_name(slot).is_ok() {
        String::new()
    } else {
        format!("{target}/")
    };
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let names = [
        slot,
        "chives.dat",
        "chives.json",
        "sce_sys/icon0.png",
        "sce_sys/keystone",
        "sce_sys/param.sfo",
    ];
    if z.len() != names.len() {
        return Err(only.into());
    }
    let mut total = 0;
    for part in names {
        let mut member = z.by_name(&format!("{prefix}{part}")).map_err(|_| only)?;
        if !member.is_file() || member.size() == 0 || member.size() > LIMIT as u64 {
            return Err(only.into());
        }
        let mut buf = Vec::new();
        let cap = member.size() + 1;
        member
            .by_ref()
            .take(cap)
            .read_to_end(&mut buf)
            .map_err(|_| only)?;
        total += buf.len();
        if total > LIMIT || buf.len() as u64 != member.size() {
            return Err(only.into());
        }
        if part == "chives.json" {
            let meta = parse(&buf)?;
            if meta["encrypted_name"] != target
                || meta["title_id"] != "PPSA01547"
                || !meta["platform"]
                    .as_str()
                    .is_some_and(|p| p.eq_ignore_ascii_case("ps5"))
            {
                return Err("PS5 metadata does not match this GTA VI slot.".into());
            }
        }
        out.start_file(
            part,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated),
        )
        .map_err(|_| only)?;
        out.write_all(&buf).map_err(|_| only)?;
    }
    Ok(out.finish().map_err(|_| only)?.into_inner())
}
pub(crate) fn multipart(account: &str, zip: &[u8]) -> Res<(String, Vec<u8>)> {
    if account.len() != 16 || !account.bytes().all(|x| x.is_ascii_hexdigit()) {
        return Err("Missing PS5 account.".into());
    }
    let account = format!(
        "{:016x}",
        u64::from_str_radix(account, 16)
            .map_err(|_| INVALID)?
            .swap_bytes()
    );
    let boundary = format!("----VIce{:x}", Sha256::digest(zip));
    let mut body = vec![];
    for (key, value) in [
        ("operation", "encrypt"),
        ("platform", "ps5"),
        ("account_id", &account),
    ] {
        write!(
            body,
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{key}\"\r\n\r\n{value}\r\n"
        )
        .unwrap();
    }
    write!(body,"--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"workspace.zip\"\r\nContent-Type: application/octet-stream\r\n\r\n").unwrap();
    body.extend_from_slice(zip);
    write!(body, "\r\n--{boundary}--\r\n").unwrap();
    Ok((format!("multipart/form-data; boundary={boundary}"), body))
}
struct Input {
    source: PathBuf,
    hash: [u8; 32],
    root: PathBuf,
    library: PathBuf,
}
impl Input {
    fn prepare(&self) -> Res<(String, Vec<u8>, String, PathBuf, PathBuf)> {
        let (slot, account) = Package::open(&self.source)?.return_identity()?;
        let encrypted = self.root.join(ENCRYPTED);
        let lib = self
            .library
            .canonicalize()
            .map_err(|_| "Check your PS5 library.")?;
        if !library::plain_dir(&encrypted)
            || encrypted
                .canonicalize()
                .map_err(|_| "Check Encrypted.")?
                .starts_with(lib)
        {
            return Err("Choose an Encrypted folder separate from your PS5 library.".into());
        }
        let mut bytes = Vec::new();
        File::open(&self.source)
            .and_then(|f| f.take(LIMIT as u64 + 1).read_to_end(&mut bytes))
            .map_err(|_| "Unable to read the export.")?;
        if bytes.len() > LIMIT || <[u8; 32]>::from(Sha256::digest(&bytes)) != self.hash {
            return Err("The export changed or is too large. Select your edited ZIP again.".into());
        }
        let (kind, body) = multipart(&account, &workspace(&bytes, &slot)?)?;
        let target = slot_image(&slot)?;
        let current = library::current_image(&self.source, &self.library)?;
        let backup =
            library::backup_for_return(&self.source, &self.library, &self.root.join(BACKUPS))?;
        if digest(&self.source)? != self.hash {
            return Err("The export changed before encryption.".into());
        }
        Ok((kind, body, target, current, backup))
    }
    fn store(&self, bytes: &[u8], target: &str, current: &Path, backup: &Path) -> Res<PathBuf> {
        let dir = self.root.join(ENCRYPTED);
        if !library::plain_dir(&dir)
            || dir
                .canonicalize()
                .map_err(|_| INVALID)?
                .starts_with(self.library.canonicalize().map_err(|_| INVALID)?)
        {
            return Err("Check the Encrypted folder. The result remains on GarlicSaves.".into());
        }
        let mut temp = tempfile::NamedTempFile::new_in(&dir)
            .map_err(|_| "Cannot save the result. Check disk space.")?;
        temp.write_all(bytes)
            .and_then(|_| temp.as_file().sync_all())
            .map_err(|_| "Cannot save the encryption result.")?;
        let name = dir.join(format!(
            "{target}-{}.zip",
            chrono::Local::now().format("%Y%m%d-%H%M%S-%f")
        ));
        if !candidate(temp.path(), target) {
            return Err("Unexpected result format. Review this job on GarlicSaves.".into());
        }
        let set = crate::return_check::fingerprints(current.parent().ok_or(INVALID)?)?;
        crate::upload_inventory::verify(backup, &set)?;
        if crate::upload_zip::matches_library(temp.path(), current, target)? {
            return Err("The service returned the existing slot. No transfer was prepared.".into());
        }
        if digest(&self.source)? != self.hash {
            return Err(
                "The selected export changed. Check the completed job on GarlicSaves.".into(),
            );
        }
        temp.persist_noclobber(&name)
            .map_err(|_| "Could not save the result. Check your completed jobs.")?;
        Ok(name)
    }
}
impl Worker {
    fn encrypt(&self, a: Arc<Access>, input: Input) -> Res<()> {
        let (kind, body, target, current, backup) = input.prepare()?;
        self.check()?;
        self.report(Event::Progress("Sending this slot to GarlicSaves…".into()))?;
        let (code, bytes) = request("/api/v1/jobs", Some((&a, "")), Some((&kind, &body)), 65536)?;
        if code != 201 {
            return Err(http(code));
        }
        let v = parse(&bytes)?;
        let id = v["job_id"].as_str().filter(|s| slug(s)).ok_or(INVALID)?;
        let token = v["job_token"].as_str().unwrap_or("");
        let path = format!("/api/v1/jobs/{id}");
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(30 * 60) {
            self.wait(4)?;
            let (code, bytes) = request(&path, Some((&a, token)), None, 1 << 20)?;
            if code == 429 {
                self.wait(10)?;
                continue;
            }
            if code != 200 {
                return Err(http(code));
            }
            let state = parse(&bytes)?;
            match state["status"].as_str() {
                Some("queued") => {
                    let label = match (
                        state["queue_position"].as_u64(),
                        state["queue_total"].as_u64(),
                    ) {
                        (Some(n), Some(total)) if n > 0 && total >= n => {
                            format!("In queue · {n} of {total}")
                        }
                        _ => "Waiting for a worker…".into(),
                    };
                    self.report(Event::Progress(label))?;
                }
                Some("running") => {
                    self.report(Event::Progress("Encrypting with GarlicSaves…".into()))?
                }
                Some("done") => {
                    self.report(Event::Progress("Checking encrypted result…".into()))?;
                    let (code, result) =
                        request(&format!("{path}/result"), Some((&a, token)), None, LIMIT)?;
                    if code != 200 {
                        return Err(http(code));
                    }
                    self.check()?;
                    let encrypted = input.store(&result, &target, &current, &backup)?;
                    self.report(Event::Progress(
                        "Verifying every file in the return ZIP…".into(),
                    ))?;
                    let req = Request {
                        export: input.source,
                        exported: input.hash,
                        protected: Sha256::digest(&result).into(),
                        encrypted,
                        library: input.library,
                        root: input.root,
                    };
                    let ready = req.prepare_against(Some(backup)).map_err(|e| {
                        format!("Result saved in Encrypted. Check before retrying. {e}")
                    })?;
                    return self.report(Event::Complete(Box::new(ready)));
                }
                Some("failed") => {
                    return Err("Encryption failed. Review your job on GarlicSaves.".into());
                }
                _ => return Err(INVALID.into()),
            }
        }
        Err("Stopped waiting after 30 minutes. Check your jobs before retrying.".into())
    }
}

#[derive(Default)]
pub(super) struct Panel {
    credential: Option<Arc<Access>>,
    loaded: bool,
    remember: bool,
    approved: bool,
    rx: Option<Receiver<Event>>,
    url: Option<String>,
    message: String,
    stop: Arc<AtomicBool>,
}
impl Drop for Panel {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
impl Panel {
    pub(super) fn busy(&self) -> bool {
        self.rx.is_some()
    }
    fn run(&mut self, job: impl FnOnce(&Worker) -> Res<()> + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.stop = Arc::new(AtomicBool::new(false));
        let worker = Worker {
            tx,
            stop: self.stop.clone(),
        };
        self.rx = Some(rx);
        self.approved = false;
        self.url = None;
        std::thread::spawn(move || {
            if let Err(e) = job(&worker) {
                let _ = worker.report(Event::Error(e));
            }
        });
    }
    fn poll(&mut self, ui: &mut Ui) -> Option<Ready> {
        let result = self.rx.as_ref()?.try_recv();
        ui.ctx().request_repaint_after(Duration::from_millis(250));
        let event = match result {
            Ok(e) => e,
            Err(TryRecvError::Empty) => return None,
            Err(_) => Event::Error("Connection stopped. Check your jobs before retrying.".into()),
        };
        match event {
            Event::Approve(url) => {
                self.url = Some(url);
                self.message = "Approve VIce in your browser, then come back here.".into();
                return None;
            }
            Event::Progress(text) => {
                self.message = text;
                return None;
            }
            Event::Connected(a) => {
                self.message = if self.remember && !a.remember() {
                    "Windows could not save this approval. Connected for this export only.".into()
                } else {
                    "Connected.".into()
                };
                self.credential = Some(Arc::new(a));
            }
            Event::Complete(ready) => {
                self.rx = None;
                self.message = "Encryption finished. Result saved in Encrypted.".into();
                return Some(*ready);
            }
            Event::Error(e) => self.message = e,
        }
        self.url = None;
        self.rx = None;
        None
    }
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        export: &Path,
        hash: [u8; 32],
        slot: &str,
        root: Option<&Path>,
        lib: Option<&Path>,
    ) -> Option<Ready> {
        if let Some(path) = self.poll(ui) {
            return Some(path);
        }
        card(
            ui,
            "01    Encrypt in VIce   ·   GarlicSaves beta",
            CYAN,
            |ui| {
                if !self.loaded {
                    self.credential = Access::load().map(Arc::new);
                    self.loaded = true;
                }
                if self.busy() {
                    if let Some(url) = &self.url
                        && ui.button("Open GarlicSaves approval").clicked()
                    {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url.clone()));
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.spinner();
                        if ui.button("Stop waiting").clicked() {
                            self.stop.store(true, Ordering::Relaxed);
                        }
                        ui.weak("Stopping here cannot cancel a submitted job.");
                    });
                } else if let Some(a) = self.credential.clone() {
                    ui.label(format!("{}    /    Exported {}", slot, when(export)));
                    ui.weak("VIce backs up the local library first. A remote worker processes the selected decrypted slot and its PS5 metadata. Nothing is sent to the console.");
                    ui.checkbox(&mut self.approved,format!("Send only {slot} and its metadata, including the account ID, to GarlicSaves."));
                    ui.horizontal_wrapped(|ui|{
                    if ui.add_enabled(self.approved,studio_ui::primary("Back up, encrypt & prepare ZIP")).clicked(){
                        if let (Some(root),Some(lib))=(root,lib){
                            let input=Input{source:export.into(),hash,root:root.into(),library:lib.into()};
                            self.message="Checking the export and backing up your library…".into();
                            self.run(move|w|w.encrypt(a,input));
                        }else{self.message="Choose your saves folder and GarlicTransfer library first.".into();}
                    }
                    if ui.button("Forget approval").clicked(){
                        self.approved=false;
                        self.credential=None;
                        self.message=if Access::forget(){"Forgot the local approval. Revoke it on GarlicSaves to disconnect the installation.".into()}else{"Could not remove the Windows credential. Check Credential Manager.".into()};
                    }
                });
                } else {
                    ui.weak("Optional browser sign-in. No saves are sent when you connect. At three trusted installations, a new approval replaces the oldest. GarlicTransfer still handles the console.");
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Connect GarlicSaves").clicked() {
                            self.message = "Requesting browser approval…".into();
                            self.run(Worker::authorize);
                        }
                        ui.checkbox(&mut self.remember, "Remember in Windows Credential Manager");
                    });
                }
                if !self.message.is_empty() {
                    ui.label(crate::privacy::message(&self.message));
                }
            },
        );
        ui.add_space(8.);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Optional private fixtures. Never connect to a worker or write to the input library.
    #[test]
    #[ignore = "requires a local PS5 export, VIce backup and corresponding protected result"]
    fn local_roundtrip_without_network() {
        let env = |key: &str| PathBuf::from(std::env::var_os(key).unwrap());
        let source = env("VICE_FIXTURE_EXPORT");
        let prior = env("VICE_FIXTURE_BACKUP");
        let result = env("VICE_FIXTURE_IMAGE");
        let (slot, account) = Package::open(&source).unwrap().return_identity().unwrap();
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("local");
        let library = temp.path().join("library");
        for dir in [ENCRYPTED, BACKUPS, UPLOADS] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        let title = library.join("Saves").join(account).join("PPSA01547");
        fs::create_dir_all(&title).unwrap();
        let mut saved = zip::ZipArchive::new(File::open(&prior).unwrap()).unwrap();
        assert!(saved.len() <= 65);
        for i in 0..saved.len() {
            let mut member = saved.by_index(i).unwrap();
            let Some(name) = member.name().strip_prefix("original-images/") else {
                continue;
            };
            assert!(
                name.starts_with("sdimg_")
                    && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            );
            assert!(member.size() <= 64 << 20);
            let mut file = File::create_new(title.join(name)).unwrap();
            std::io::copy(&mut member.by_ref().take((64 << 20) + 1), &mut file).unwrap();
        }
        let before = crate::return_check::fingerprints(&title).unwrap();
        crate::upload_inventory::verify(&prior, &before).unwrap();
        let hash = digest(&source).unwrap();
        let input = Input {
            source: source.clone(),
            hash,
            root: root.clone(),
            library: library.clone(),
        };
        let (_, body, target, current, backup) = input.prepare().unwrap();
        assert!(body.len() > 100);
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        zip.start_file(&target, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&fs::read(&result).unwrap()).unwrap();
        let reply = zip.finish().unwrap().into_inner();
        let encrypted = input.store(&reply, &target, &current, &backup).unwrap();
        let req = Request {
            export: source,
            exported: hash,
            encrypted,
            protected: Sha256::digest(&reply).into(),
            root,
            library,
        };
        let ready = req.prepare_against(Some(backup)).unwrap();
        assert!(!ready.staged);
        assert_eq!(ready.built.count, before.len());
        assert_eq!(crate::return_check::fingerprints(&title).unwrap(), before);
        let mut archive = zip::ZipArchive::new(File::open(ready.built.path).unwrap()).unwrap();
        for (name, (_, old)) in before {
            let mut member = archive.by_name(&format!("payload/{name}")).unwrap();
            let mut h = Sha256::new();
            std::io::copy(&mut member, &mut h).unwrap();
            assert_eq!(
                <[u8; 32]>::from(h.finalize()),
                if name == target {
                    digest(&result).unwrap()
                } else {
                    old
                }
            );
        }
    }
    #[test]
    fn session_values_cannot_inject_headers_or_paths() {
        assert!(!safe("key\r\nOther: x"));
        assert!(!slug("../jobs"));
        assert!(!slug("abc?a=b"));
        assert!(slug("ABCD-1234"));
        assert!(Access::parse(br#"{"worker_key":"key","installation_id":"abc"}"#).is_ok());
        assert!(Access::parse(br#"{"worker_key":"key\nx","installation_id":"abc"}"#).is_err());
    }
    #[test]
    fn encryption_form_is_ps5_and_uses_the_account_in_wire_order() {
        let (_, body) = multipart("0123456789abcdef", b"sample").unwrap();
        let s = String::from_utf8(body).unwrap();
        assert!(s.contains("efcdab8967452301"));
        assert!(s.contains("\r\nps5\r\n"));
        assert_eq!(s.matches("name=\"files\"").count(), 1);
        assert!(multipart("000", b"").is_err());
    }
    #[test]
    fn reject_extra_files_wrong_slot_and_cross_title() {
        fn fixture(more: bool, title: &str) -> Vec<u8> {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            for n in [
                "SARC0012",
                "chives.dat",
                "chives.json",
                "sce_sys/icon0.png",
                "sce_sys/keystone",
                "sce_sys/param.sfo",
                "SARC0014",
            ] {
                if !more && n == "SARC0014" {
                    break;
                }
                z.start_file(n, zip::write::SimpleFileOptions::default())
                    .unwrap();
                z.write_all(json!({"title_id":title,"platform":"PS5","encrypted_name":"sdimg_SAVEDATASARC0012"}).to_string().as_bytes()).unwrap();
            }
            z.finish().unwrap().into_inner()
        }
        assert!(workspace(&fixture(true, "PPSA01547"), "SARC0012").is_err());
        assert!(workspace(&fixture(false, "OTHER"), "SARC0012").is_err());
        let data = fixture(false, "PPSA01547");
        assert!(workspace(&data, "SARC0014").is_err());
        assert!(workspace(&data, "SARC0012").is_ok());
    }
}
