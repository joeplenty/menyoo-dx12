//! Non-blocking background GitHub Release update checker for the standalone Menyoo Online Launcher.
//!
//! Fetches `https://api.github.com/repos/joeplenty/menyoo-dx12/releases/latest` on a dedicated
//! worker thread through the system WinHTTP stack, so the `egui` UI thread never blocks and the
//! launcher never spawns a hidden helper process just to read a public web page.

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use crate::model::{LAUNCHER_VERSION, is_newer_semver, parse_github_latest_release_json};

pub const LATEST_RELEASE_API_URL: &str =
    "https://api.github.com/repos/joeplenty/menyoo-dx12/releases/latest";
pub const LATEST_RELEASE_PAGE_URL: &str =
    "https://github.com/joeplenty/menyoo-dx12/releases/latest";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdateCheckStatus {
    #[default]
    Idle,
    Checking,
    UpToDate {
        latest_tag: String,
    },
    UpdateAvailable {
        latest_tag: String,
        release_url: String,
    },
    Error(String),
}

/// Asynchronous background release checker.
pub struct UpdateCheckClient {
    tx: Sender<()>,
    rx: Receiver<UpdateCheckStatus>,
    in_flight: bool,
}

impl Default for UpdateCheckClient {
    fn default() -> Self {
        Self::new()
    }
}

impl UpdateCheckClient {
    pub fn new() -> Self {
        let (req_tx, req_rx) = mpsc::channel::<()>();
        let (res_tx, res_rx) = mpsc::channel::<UpdateCheckStatus>();

        thread::Builder::new()
            .name("menyoo-launcher-updater".to_owned())
            .spawn(move || {
                while req_rx.recv().is_ok() {
                    let status = fetch_latest_release_status();
                    let _ = res_tx.send(status);
                }
            })
            .ok();

        Self {
            tx: req_tx,
            rx: res_rx,
            in_flight: false,
        }
    }

    pub fn is_checking(&self) -> bool {
        self.in_flight
    }

    pub fn trigger_check(&mut self) {
        if self.in_flight {
            return;
        }
        if self.tx.send(()).is_ok() {
            self.in_flight = true;
        }
    }

    pub fn poll(&mut self) -> Option<UpdateCheckStatus> {
        let mut latest = None;
        while let Ok(st) = self.rx.try_recv() {
            self.in_flight = false;
            latest = Some(st);
        }
        latest
    }
}

fn fetch_latest_release_status() -> UpdateCheckStatus {
    let raw = match http_get_text(LATEST_RELEASE_API_URL) {
        Ok(body) => body,
        Err(err) => return UpdateCheckStatus::Error(err),
    };
    let Some((tag, url)) = parse_github_latest_release_json(&raw) else {
        return UpdateCheckStatus::Error(
            "Could not read latest release tag from GitHub response.".to_owned(),
        );
    };
    let release_url = if url.is_empty() {
        LATEST_RELEASE_PAGE_URL.to_owned()
    } else {
        url
    };
    if is_newer_semver(LAUNCHER_VERSION, &tag) {
        UpdateCheckStatus::UpdateAvailable {
            latest_tag: tag,
            release_url,
        }
    } else {
        UpdateCheckStatus::UpToDate { latest_tag: tag }
    }
}

#[cfg(windows)]
fn http_get_text(url: &str) -> Result<String, String> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Networking::WinHttp::*;

    /// Upper bound for the JSON body (the real response is a few dozen KiB).
    const MAX_BODY: usize = 4 * 1024 * 1024;
    const TIMEOUT_MS: i32 = 8_000;

    struct Handle(*mut std::ffi::c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: only ever holds a live handle returned by WinHTTP.
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
    fn check(what: &str, ok: bool) -> Result<(), String> {
        if ok {
            return Ok(());
        }
        let err = std::io::Error::last_os_error();
        Err(format!(
            "Update check unavailable ({what} failed, error {}).",
            err.raw_os_error().unwrap_or(0)
        ))
    }
    fn open(what: &str, h: *mut std::ffi::c_void) -> Result<Handle, String> {
        check(what, !h.is_null())?;
        Ok(Handle(h))
    }
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let (host, path) = split_https_url(url).ok_or("Update check URL must be https://")?;
    let (agent, host, path) = (wide("menyoo-online-launcher"), wide(host), wide(path));
    let (verb, accept) = (wide("GET"), wide("Accept: application/vnd.github+json"));

    // SAFETY: every pointer refers to a NUL-terminated buffer or local that outlives its call, and
    // the handles are dropped request -> connection -> session (reverse declaration order).
    unsafe {
        let session = open(
            "WinHttpOpen",
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            ),
        )?;
        check(
            "WinHttpSetTimeouts",
            WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS) != 0,
        )?;
        let conn = open(
            "WinHttpConnect",
            WinHttpConnect(session.0, host.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0),
        )?;
        let req = open(
            "WinHttpOpenRequest",
            WinHttpOpenRequest(
                conn.0,
                verb.as_ptr(),
                path.as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            ),
        )?;
        check(
            "WinHttpSendRequest",
            WinHttpSendRequest(req.0, accept.as_ptr(), u32::MAX, null(), 0, 0, 0) != 0,
        )?;
        check(
            "WinHttpReceiveResponse",
            WinHttpReceiveResponse(req.0, null_mut()) != 0,
        )?;

        let mut status = 0u32;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        check(
            "WinHttpQueryHeaders",
            WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&raw mut status).cast(),
                &mut status_len,
                null_mut(),
            ) != 0,
        )?;
        if status != 200 {
            return Err(format!("GitHub release check failed (HTTP {status})."));
        }

        let mut body = Vec::new();
        let mut chunk = [0u8; 16 * 1024];
        loop {
            let mut read = 0u32;
            check(
                "WinHttpReadData",
                WinHttpReadData(
                    req.0,
                    chunk.as_mut_ptr().cast(),
                    chunk.len() as u32,
                    &mut read,
                ) != 0,
            )?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..read as usize]);
            if body.len() > MAX_BODY {
                return Err("GitHub release response was unexpectedly large.".to_owned());
            }
        }
        String::from_utf8(body).map_err(|e| format!("Invalid UTF-8 response: {e}"))
    }
}

#[cfg(not(windows))]
fn http_get_text(_url: &str) -> Result<String, String> {
    Err("Update check is only available on Windows.".to_owned())
}

/// Splits `https://host/path` into `(host, "/path")`; any other scheme is rejected.
#[cfg_attr(not(windows), allow(dead_code))]
fn split_https_url(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("https://")?;
    let slash = rest.find('/')?;
    (slash > 0).then(|| rest.split_at(slash))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_api_url_splits_into_host_and_path() {
        assert_eq!(
            split_https_url(LATEST_RELEASE_API_URL),
            Some((
                "api.github.com",
                "/repos/joeplenty/menyoo-dx12/releases/latest"
            ))
        );
        assert_eq!(split_https_url("http://api.github.com/x"), None);
        assert_eq!(split_https_url("https:///x"), None);
    }
}
