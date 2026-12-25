//! Обновление с GitHub Releases. Сеть используется только по кнопке.

pub const PAGE: &str = "https://github.com/Jeredpoi/KeyboardFix/releases/latest";

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    /// SHA-256 файла в нижнем регистре.
    pub hash: String,
}

fn numbers(v: &str) -> Option<[u32; 3]> {
    let mut it = v.split('.').map(|x| x.parse().ok());
    let out = [it.next()??, it.next()??, it.next()??];
    it.next().is_none().then_some(out)
}

pub fn is_newer(new: &str, current: &str) -> bool {
    matches!((numbers(new), numbers(current)), (Some(n), Some(c)) if n > c)
}

/// Разбирает version.txt: `0.2.7 <sha256>`.
pub fn parse(text: &str) -> Option<Release> {
    let (version, hash) = text.trim().split_once(' ')?;
    numbers(version)?;
    let hash = hash.trim().to_lowercase();
    (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then(|| Release { version: version.into(), hash })
}

#[cfg(windows)]
pub use net::*;

#[cfg(windows)]
mod net {
    use super::*;
    use std::path::{Path, PathBuf};
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Networking::WinHttp::*;
    use windows_sys::Win32::Security::Cryptography::*;

    const HOST: &str = "github.com";
    const REPO: &str = "/Jeredpoi/KeyboardFix/releases";
    const LIMIT: usize = 32 << 20;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    struct Handle(*mut core::ffi::c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }

    fn get(path: &str) -> Result<Vec<u8>, String> {
        const OFFLINE: &str = "Нет связи с GitHub. Проверьте интернет и попробуйте ещё раз.";
        let open = |h: *mut core::ffi::c_void| if h.is_null() { Err(OFFLINE.to_string()) } else { Ok(Handle(h)) };
        unsafe {
            let session =
                open(WinHttpOpen(wide("KeyboardFix").as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0))?;
            WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000);
            let host = open(WinHttpConnect(session.0, wide(HOST).as_ptr(), 443, 0))?;
            let req = open(WinHttpOpenRequest(
                host.0,
                wide("GET").as_ptr(),
                wide(path).as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            ))?;
            if WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(req.0, null_mut()) == 0 {
                return Err(OFFLINE.into());
            }
            let (mut status, mut size) = (0u32, 4u32);
            WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&raw mut status).cast(),
                &mut size,
                null_mut(),
            );
            match status {
                200 => {}
                404 => return Err("На GitHub пока нет готовых версий.".into()),
                _ => return Err(format!("GitHub ответил ошибкой {status}. Попробуйте позже.")),
            }
            let mut out = Vec::new();
            let mut buf = vec![0u8; 64 << 10];
            loop {
                let mut n = 0;
                if WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0 || out.len() > LIMIT {
                    return Err("Загрузка прервалась. Попробуйте ещё раз.".into());
                }
                if n == 0 {
                    return Ok(out);
                }
                out.extend_from_slice(&buf[..n as usize]);
            }
        }
    }

    pub fn sha256(data: &[u8]) -> String {
        let mut out = [0u8; 32];
        let ok =
            unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, null(), 0, data.as_ptr(), data.len() as u32, out.as_mut_ptr(), 32) };
        if ok != 0 {
            return String::new();
        }
        out.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Последняя опубликованная версия.
    pub fn latest() -> Result<Release, String> {
        let body = get(&format!("{REPO}/latest/download/version.txt"))?;
        parse(&String::from_utf8_lossy(&body)).ok_or_else(|| "Не удалось прочитать номер версии на GitHub.".into())
    }

    fn old(exe: &Path) -> PathBuf {
        exe.with_extension("old")
    }

    /// Скачивает версию и ставит её на место `exe`. Работающий файл Windows
    /// не даёт перезаписать, но позволяет переименовать.
    pub fn install(release: &Release, exe: &Path) -> Result<(), String> {
        let data = get(&format!("{REPO}/download/v{}/KeyboardFix.exe", release.version))?;
        if sha256(&data) != release.hash {
            return Err("Файл скачался с ошибкой и не был установлен. Попробуйте ещё раз.".into());
        }
        let denied = |_| "Нет прав на запись в папку программы. Скачайте новую версию со страницы на GitHub.".to_string();
        let fresh = exe.with_extension("new");
        std::fs::write(&fresh, &data).map_err(denied)?;
        let _ = std::fs::remove_file(old(exe));
        std::fs::rename(exe, old(exe)).map_err(denied)?;
        std::fs::rename(&fresh, exe).map_err(|e| {
            let _ = std::fs::rename(old(exe), exe);
            denied(e)
        })
    }

    /// Убирает прошлую версию после обновления.
    pub fn cleanup(exe: &Path) {
        let _ = std::fs::remove_file(old(exe));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(is_newer("0.2.10", "0.2.9"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("0.2.9", "0.2.9"));
        assert!(!is_newer("0.2.8", "0.2.9"));
        assert!(!is_newer("0.3", "0.2.9"));
        assert!(!is_newer("0.3.0-beta", "0.2.9"));
    }

    #[test]
    fn version_file() {
        let h = "A".repeat(64);
        assert_eq!(parse(&format!("0.2.7 {h}\r\n")), Some(Release { version: "0.2.7".into(), hash: "a".repeat(64) }));
        assert_eq!(parse(&format!("../x {h}")), None);
        assert_eq!(parse("0.2.7 abc"), None);
        assert_eq!(parse("<html>"), None);
    }
}
