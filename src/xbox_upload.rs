//! One plain HTTPS PUT (used for Azure blob block uploads), via WinHTTP.
//!
//! No credentials are involved: the upload URL itself carries the service's short-lived grant.

use std::ffi::c_void;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen,
    WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
};

type BoxError = Box<dyn std::error::Error + Send + Sync>;

struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: a WinHTTP handle we opened, closed once.
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn fail(stage: &str) -> BoxError {
    let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
    format!("The upload failed (stage: {stage}, code: {code}).").into()
}

fn open(raw: *mut c_void, stage: &str) -> Result<Handle, BoxError> {
    if raw.is_null() { Err(fail(stage)) } else { Ok(Handle(raw)) }
}

/// Sends `body` with PUT to an `https://host/path` URL and returns the HTTP status.
/// The caller validates the URL; this only splits it.
pub(crate) fn put(url: &str, headers: &[(String, String)], body: &[u8]) -> Result<u16, BoxError> {
    let rest = url.strip_prefix("https://").ok_or("Only HTTPS uploads are allowed.")?;
    let slash = rest.find('/').ok_or("Invalid upload address.")?;
    let (host, path) = rest.split_at(slash);
    if host.is_empty() || host.contains(':') || host.contains('@') {
        return Err("Invalid upload address.".into());
    }
    let body_len = u32::try_from(body.len()).map_err(|_| "Upload block too large.")?;
    let header_text: String = headers
        .iter()
        .map(|(n, v)| format!("{n}: {v}\r\n"))
        .collect();
    if header_text.contains('\0') || headers.iter().any(|(n, v)| (n.clone() + v).contains(['\r', '\n'])) {
        return Err("Invalid upload header.".into());
    }

    let agent = wide("VIceStudio/1");
    // SAFETY: all strings are NUL-terminated and outlive each call; handles are checked.
    unsafe {
        let session = open(
            WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0),
            "open",
        )?;
        WinHttpSetTimeouts(session.0, 30_000, 30_000, 60_000, 60_000);
        let host_w = wide(host);
        let connect = open(WinHttpConnect(session.0, host_w.as_ptr(), 443, 0), "connect")?;
        let verb = wide("PUT");
        let path_w = wide(path);
        let request = open(
            WinHttpOpenRequest(
                connect.0,
                verb.as_ptr(),
                path_w.as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            ),
            "request",
        )?;
        let header_w: Vec<u16> = header_text.encode_utf16().collect();
        let ok = WinHttpSendRequest(
            request.0,
            if header_w.is_empty() { null() } else { header_w.as_ptr() },
            header_w.len() as u32,
            if body.is_empty() { null() } else { body.as_ptr().cast() },
            body_len,
            body_len,
            0,
        );
        if ok == 0 {
            return Err(fail("send"));
        }
        if WinHttpReceiveResponse(request.0, null_mut()) == 0 {
            return Err(fail("receive"));
        }
        let mut status: u32 = 0;
        let mut size = size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut size,
            null_mut(),
        ) == 0
        {
            return Err(fail("status"));
        }
        // Drain (and discard) any response body, bounded.
        let mut drained = 0usize;
        let mut buf = [0u8; 4096];
        loop {
            let mut avail = 0u32;
            if WinHttpQueryDataAvailable(request.0, &mut avail) == 0 || avail == 0 {
                break;
            }
            let mut read = 0u32;
            let want = avail.min(buf.len() as u32);
            if WinHttpReadData(request.0, buf.as_mut_ptr().cast(), want, &mut read) == 0 || read == 0 {
                break;
            }
            drained += read as usize;
            if drained > 1 << 20 {
                break;
            }
        }
        u16::try_from(status).map_err(|_| "Invalid upload status.".into())
    }
}
