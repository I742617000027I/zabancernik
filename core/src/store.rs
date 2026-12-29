//! Miejsce na token logowania. Windows: Menedżer poświadczeń. Inne systemy: plik czytelny tylko dla właściciela
//! (na Androidzie w prywatnym katalogu aplikacji, do którego inne aplikacje nie mają dostępu).

#[cfg(windows)]
mod imp {
    fn entry() -> Result<keyring::Entry, String> {
        keyring::Entry::new("Zabancernik", "token").map_err(|e| e.to_string())
    }
    pub fn load() -> Option<String> {
        entry().ok()?.get_password().ok()
    }
    pub fn save(token: &str) -> Result<(), String> {
        entry()?.set_password(token).map_err(|e| e.to_string())
    }
    pub fn clear() -> Result<(), String> {
        match entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::{fs, io::Write, os::unix::fs::OpenOptionsExt, path::PathBuf};

    fn file() -> Result<PathBuf, String> {
        super::DIR.get().map(|d| d.join("token")).ok_or("Nie ustawiono katalogu na dane".into())
    }
    pub fn load() -> Option<String> {
        fs::read_to_string(file().ok()?).ok()
    }
    pub fn save(token: &str) -> Result<(), String> {
        let path = file()?;
        // Najpierw usuwamy, żeby uprawnienia zawsze były nadane od nowa.
        clear()?;
        let write = || {
            fs::create_dir_all(path.parent().unwrap())?;
            fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?.write_all(token.as_bytes())
        };
        write().map_err(|e: std::io::Error| e.to_string())
    }
    pub fn clear() -> Result<(), String> {
        match fs::remove_file(file()?) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
}

pub use imp::*;

#[cfg_attr(windows, allow(dead_code))]
static DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Katalog na dane programu; w Windows niepotrzebny. Trzeba ustawić przed pierwszym odczytem.
pub fn set_dir(dir: std::path::PathBuf) {
    let _ = DIR.set(dir);
}
