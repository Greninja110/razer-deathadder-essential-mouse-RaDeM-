//! Update *notice*: at most once a day, ask GitHub for the latest release and tell the
//! user if it's newer. Nothing is ever downloaded or installed.
use serde::Serialize;

const DAY_MS: u64 = 24 * 3600 * 1000;

/// GitHub's "latest release" API URL for a `https://github.com/<owner>/<repo>` URL.
pub fn api_url(repository: &str) -> Option<String> {
    let rest = repository.trim().strip_prefix("https://github.com/")?;
    let rest = rest.trim_end_matches('/').trim_end_matches(".git");
    let mut parts = rest.split('/');
    let (owner, repo) = (parts.next()?, parts.next()?);
    let ok = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    (ok(owner) && ok(repo) && parts.next().is_none())
        .then(|| format!("https://api.github.com/repos/{owner}/{repo}/releases/latest"))
}

fn parse_version(v: &str) -> Option<Vec<u64>> {
    let v = v.trim().trim_start_matches('v');
    v.split('.').map(|p| p.parse().ok()).collect()
}

/// True if `latest` is a newer plain release than `current` (pre-releases never are).
pub fn is_newer(current: &str, latest: &str) -> bool {
    match (parse_version(current), parse_version(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Release {
    pub version: String,
    pub url: String,
}

/// Reads GitHub's release JSON.
pub fn parse_release(body: &str) -> Option<Release> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let tag = v.get("tag_name")?.as_str()?;
    let url = v.get("html_url")?.as_str()?;
    Some(Release {
        version: tag.trim_start_matches('v').to_string(),
        url: url.to_string(),
    })
}

/// What `GET /v1/update` reports.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    pub current: String,
    pub latest: Option<String>,
    pub available: bool,
    pub url: Option<String>,
    /// Unix ms of the last successful check.
    pub checked_at: Option<u64>,
}

impl UpdateStatus {
    pub fn unchecked(current: &str) -> Self {
        Self {
            current: current.into(),
            ..Default::default()
        }
    }
    pub fn checked(current: &str, r: Release, now_ms: u64) -> Self {
        Self {
            current: current.into(),
            available: is_newer(current, &r.version),
            latest: Some(r.version),
            url: Some(r.url),
            checked_at: Some(now_ms),
        }
    }
}

/// Whether a new check is due (at most once a day).
pub fn due(last_check_ms: Option<u64>, now_ms: u64) -> bool {
    last_check_ms.is_none_or(|l| now_ms.saturating_sub(l) >= DAY_MS)
}

/// HTTPS GET through WinHTTP (system proxy and certificates; no extra TLS stack).
#[cfg(windows)]
pub fn fetch(url: &str, user_agent: &str) -> std::io::Result<String> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Networking::WinHttp::*;

    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| std::io::Error::other("only https URLs"))?;
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let path = if path.is_empty() { "/" } else { path };

    struct H(*mut core::ffi::c_void);
    impl Drop for H {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }
    let err =
        |what: &str| std::io::Error::other(format!("{what}: {}", std::io::Error::last_os_error()));
    unsafe {
        let session = H(WinHttpOpen(
            &HSTRING::from(user_agent),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ));
        if session.0.is_null() {
            return Err(err("WinHttpOpen"));
        }
        let _ = WinHttpSetTimeouts(session.0, 10_000, 10_000, 10_000, 15_000);
        let conn = H(WinHttpConnect(
            session.0,
            &HSTRING::from(host),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        ));
        if conn.0.is_null() {
            return Err(err("WinHttpConnect"));
        }
        let req = H(WinHttpOpenRequest(
            conn.0,
            &HSTRING::from("GET"),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if req.0.is_null() {
            return Err(err("WinHttpOpenRequest"));
        }
        let headers: Vec<u16> = "Accept: application/vnd.github+json\r\n"
            .encode_utf16()
            .collect();
        WinHttpSendRequest(req.0, Some(&headers), None, 0, 0, 0).map_err(std::io::Error::other)?;
        WinHttpReceiveResponse(req.0, std::ptr::null_mut()).map_err(std::io::Error::other)?;
        let mut status: u32 = 0;
        let mut len = 4u32;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut _),
            &mut len,
            std::ptr::null_mut(),
        )
        .map_err(std::io::Error::other)?;
        let mut body = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            let mut read = 0u32;
            WinHttpReadData(
                req.0,
                buf.as_mut_ptr() as *mut _,
                buf.len() as u32,
                &mut read,
            )
            .map_err(std::io::Error::other)?;
            if read == 0 || body.len() > 1 << 20 {
                break;
            }
            body.extend_from_slice(&buf[..read as usize]);
        }
        if status != 200 {
            return Err(std::io::Error::other(format!("HTTP {status}")));
        }
        String::from_utf8(body).map_err(std::io::Error::other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_url_comes_from_the_repository_url() {
        assert_eq!(
            api_url("https://github.com/someone/radem").as_deref(),
            Some("https://api.github.com/repos/someone/radem/releases/latest")
        );
        assert_eq!(
            api_url("https://github.com/someone/radem.git/").as_deref(),
            Some("https://api.github.com/repos/someone/radem/releases/latest")
        );
        assert_eq!(api_url(""), None, "no repository configured: no checks");
        assert_eq!(api_url("https://gitlab.com/a/b"), None);
        assert_eq!(api_url("https://github.com/only-owner"), None);
    }

    #[test]
    fn versions_compare_numerically() {
        assert!(is_newer("0.1.0", "v0.2.0"));
        assert!(is_newer("0.9.0", "0.10.0"));
        assert!(is_newer("1.2.3", "1.2.4"));
        assert!(!is_newer("1.2.3", "1.2.3"));
        assert!(!is_newer("1.2.3", "v1.2.0"));
        assert!(!is_newer("1.2.3", "garbage"));
        assert!(
            !is_newer("1.0.0", "1.1.0-beta.1"),
            "pre-releases are not offered"
        );
    }

    #[test]
    fn release_json_is_parsed() {
        let body = r#"{"tag_name":"v0.3.1","html_url":"https://github.com/someone/radem/releases/tag/v0.3.1","draft":false,"prerelease":false,"name":"0.3.1"}"#;
        let r = parse_release(body).unwrap();
        assert_eq!(r.version, "0.3.1");
        assert_eq!(
            r.url,
            "https://github.com/someone/radem/releases/tag/v0.3.1"
        );
        assert!(parse_release("{}").is_none());
        assert!(parse_release("not json").is_none());
    }

    #[test]
    fn status_reports_availability() {
        let s = UpdateStatus::checked(
            "0.1.0",
            Release {
                version: "0.2.0".into(),
                url: "u".into(),
            },
            1000,
        );
        assert!(s.available);
        assert_eq!(s.latest.as_deref(), Some("0.2.0"));
        let same = UpdateStatus::checked(
            "0.2.0",
            Release {
                version: "0.2.0".into(),
                url: "u".into(),
            },
            1000,
        );
        assert!(!same.available);
    }

    #[test]
    fn checks_are_at_most_daily() {
        let day = 24 * 3600 * 1000;
        assert!(due(None, 5 * day));
        assert!(!due(Some(5 * day), 5 * day + day - 1));
        assert!(due(Some(5 * day), 6 * day));
    }
}
