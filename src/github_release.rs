//! Reads GitHub releases and downloads one of their files.
//! A download has to match the size and SHA-256 that GitHub lists for it.
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

pub(crate) type Res<T> = Result<T, String>;
pub(crate) const OFFLINE: &str = "GitHub did not answer. Check your connection and try again.";
pub(crate) const ODD: &str = "GitHub\u{2019}s answer was not what VIce expected. Update from the release page instead.";
const STOPPED: &str = "Stopped.";

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Asset {
    pub(crate) name: String,
    pub(crate) path: String,
    pub(crate) size: u64,
    pub(crate) sha256: String,
}

/// The file called `name` in one release, when everything GitHub says about it adds up.
pub(crate) fn asset(release: &serde_json::Value, repo: &str, name: &str, max: u64) -> Option<Asset> {
    let tag = release["tag_name"].as_str()?;
    let plain = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b));
    let found = release["assets"].as_array()?.iter().find(|a| a["name"] == name)?;
    let path = format!("/{repo}/releases/download/{tag}/{name}");
    let sha256 = found["digest"].as_str()?.strip_prefix("sha256:")?;
    let size = found["size"].as_u64().filter(|s| (1..=max).contains(s))?;
    (plain(tag) && plain(name)
        && found["browser_download_url"].as_str()? == format!("https://github.com{path}")
        && sha256.len() == 64
        && sha256.bytes().all(|b| b.is_ascii_hexdigit()))
    .then(|| Asset { name: name.into(), path, size, sha256: sha256.to_ascii_lowercase() })
}

/// GitHub hands release files over to its own download hosts.
pub(crate) fn next_host(location: &str) -> Option<(String, String)> {
    let (host, path) = location.strip_prefix("https://")?.split_once('/')?;
    let plain = host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.');
    (plain && host.ends_with(".githubusercontent.com")).then(|| (host.to_owned(), format!("/{path}")))
}

pub(crate) struct Page {
    pub(crate) code: u32,
    pub(crate) location: Option<String>,
}

/// One HTTPS GET. No cookies, sign-in or automatic redirects.
pub(crate) fn get(host: &str, path: &str, limit: u64, mut take: impl FnMut(&[u8]) -> Res<()>) -> Res<Page> {
    use std::ptr::{null, null_mut};
    use windows_sys::{Win32::Networking::WinHttp::*, core::w};
    struct Handle(*mut std::ffi::c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
    let open = |raw: *mut std::ffi::c_void| if raw.is_null() { Err(OFFLINE.to_owned()) } else { Ok(Handle(raw)) };
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (host, path) = (wide(host), wide(path));
    unsafe {
        let session = open(WinHttpOpen(w!("VIceStudio"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0))?;
        if WinHttpSetTimeouts(session.0, 5000, 8000, 30000, 30000) == 0 {
            return Err(OFFLINE.into());
        }
        let server = open(WinHttpConnect(session.0, host.as_ptr(), 443, 0))?;
        let request = open(WinHttpOpenRequest(server.0, w!("GET"), path.as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE))?;
        let off = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION;
        if WinHttpSetOption(request.0, WINHTTP_OPTION_DISABLE_FEATURE, (&raw const off).cast(), 4) == 0
            || WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(request.0, null_mut()) == 0
        {
            return Err(OFFLINE.into());
        }
        let (mut code, mut n) = (0u32, 4u32);
        if WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), (&raw mut code).cast(), &mut n, null_mut()) == 0 {
            return Err(OFFLINE.into());
        }
        if (300..400).contains(&code) {
            let mut to = vec![0u16; 8192];
            let mut bytes = (to.len() * 2) as u32;
            let found = WinHttpQueryHeaders(request.0, WINHTTP_QUERY_LOCATION, null(), to.as_mut_ptr().cast(), &mut bytes, null_mut()) != 0;
            let location = found.then(|| String::from_utf16_lossy(&to[..bytes as usize / 2]));
            return Ok(Page { code, location });
        }
        if code == 200 {
            let (mut buf, mut total) = (vec![0u8; 64 << 10], 0u64);
            loop {
                if WinHttpReadData(request.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0 {
                    return Err(OFFLINE.into());
                }
                if n == 0 {
                    break;
                }
                total += u64::from(n);
                if total > limit {
                    return Err(ODD.into());
                }
                take(&buf[..n as usize])?;
            }
        }
        Ok(Page { code, location: None })
    }
}

pub(crate) fn api(path: &str) -> Res<serde_json::Value> {
    let mut body = Vec::new();
    let page = get("api.github.com", path, 4 << 20, |b| {
        body.extend_from_slice(b);
        Ok(())
    })?;
    match page.code {
        200 => serde_json::from_slice(&body).map_err(|_| ODD.into()),
        403 | 429 => Err("GitHub is limiting requests from this connection. Try again in an hour.".into()),
        code => Err(format!("GitHub returned HTTP {code}. Try again later.")),
    }
}

pub(crate) fn matches(path: &Path, asset: &Asset) -> bool {
    let hash = || -> std::io::Result<String> {
        let mut file = File::open(path)?;
        if file.metadata()?.len() != asset.size {
            return Ok(String::new());
        }
        let (mut digest, mut buf) = (Sha256::new(), vec![0u8; 1 << 20]);
        loop {
            match file.read(&mut buf)? {
                0 => return Ok(format!("{:x}", digest.finalize())),
                n => digest.update(&buf[..n]),
            }
        }
    };
    hash().is_ok_and(|h| h == asset.sha256)
}

/// Follows GitHub to its download host and hands over the bytes. Checks nothing.
fn fetch(asset: &Asset, mut take: impl FnMut(&[u8]) -> Res<()>) -> Res<()> {
    let (mut host, mut path) = ("github.com".to_owned(), asset.path.clone());
    for _ in 0..4 {
        let page = get(&host, &path, asset.size, &mut take)?;
        match (page.code, page.location) {
            (200, _) => return Ok(()),
            (300..400, Some(to)) => (host, path) = next_host(&to).ok_or(ODD)?,
            (code, _) => return Err(format!("GitHub returned HTTP {code}. Try again later.")),
        }
    }
    Err(ODD.into())
}

/// Saves the file in `dir` under its own name, once it matches.
pub(crate) fn download(asset: &Asset, dir: &Path, stop: &AtomicBool, mut progress: impl FnMut(u64)) -> Res<PathBuf> {
    let disk = |e: std::io::Error| format!("The download could not be saved. {e}");
    fs::create_dir_all(dir).map_err(disk)?;
    let mut file = tempfile::Builder::new().prefix("part-").tempfile_in(dir).map_err(disk)?;
    let mut got = 0u64;
    fetch(asset, |b| {
        if stop.load(Ordering::Relaxed) {
            return Err(STOPPED.into());
        }
        file.write_all(b).map_err(disk)?;
        got += b.len() as u64;
        progress(got);
        Ok(())
    })?;
    file.flush().map_err(disk)?;
    if !matches(file.path(), asset) {
        return Err("The download does not match GitHub\u{2019}s checksum, so VIce deleted it. Try again.".into());
    }
    let target = dir.join(&asset.name);
    file.persist(&target).map_err(|e| disk(e.error))?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_downloads_follow_its_own_hosts_only() {
        assert_eq!(next_host("https://release-assets.githubusercontent.com/a?b=c"),
            Some(("release-assets.githubusercontent.com".into(), "/a?b=c".into())));
        for bad in ["http://release-assets.githubusercontent.com/a", "https://evil.com/.githubusercontent.com/a",
            "https://me@x.githubusercontent.com/a", "https://githubusercontent.com.evil.com/a"] {
            assert_eq!(next_host(bad), None, "{bad}");
        }
    }

    #[test]
    fn github_downloads_refuse_a_changed_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("setup.exe");
        fs::write(&path, b"garlic!").unwrap();
        let mut a = Asset { name: "setup.exe".into(), path: String::new(), size: 7, sha256: "a".repeat(64) };
        assert!(!matches(&path, &a));
        a.sha256 = format!("{:x}", Sha256::digest(b"garlic!"));
        assert!(matches(&path, &a));
        fs::write(&path, b"garlic?").unwrap();
        assert!(!matches(&path, &a));
    }

    /// Reads the small checksum list of VIce's first release, in memory.
    #[test]
    #[ignore]
    fn github_live_file_matches_its_checksum() {
        let doc = api("/repos/Loomirr/VIceStudio/releases/tags/v0.16.37").unwrap();
        let a = asset(&doc, "Loomirr/VIceStudio", "SHA256SUMS.txt", 4096).unwrap();
        let mut body = Vec::new();
        fetch(&a, |b| { body.extend_from_slice(b); Ok(()) }).unwrap();
        assert_eq!((body.len() as u64, format!("{:x}", Sha256::digest(&body))), (a.size, a.sha256));
    }
}
