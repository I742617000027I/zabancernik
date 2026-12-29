//! Aktualizacja w Windows: skrypt z GitHuba podmienia pliki programu na nowsze, ustawienia zostają.

pub const COMMAND: &str = "irm https://raw.githubusercontent.com/I742617000027I/zabancernik/main/scripts/install.ps1 | iex";

/// Tylko na wyraźne polecenie. Blokuje do końca pobierania.
#[cfg(windows)]
pub fn run() -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    if crate::api::DEMO {
        return Err("Demo się nie aktualizuje".into());
    }
    const NO_WINDOW: u32 = 0x0800_0000;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let shell = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into()) + "\\System32\\WindowsPowerShell\\v1.0\\powershell.exe";
    let out = std::process::Command::new(shell)
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", COMMAND])
        .env("ZABANCERNIK_DIR", exe.parent().ok_or("Nieznany folder programu")?)
        .creation_flags(NO_WINDOW)
        .output()
        .map_err(|e| format!("Nie udało się uruchomić PowerShella: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&out.stderr);
    Err(format!("Aktualizacja nie powiodła się: {}", text.lines().next().unwrap_or("nieznany błąd").trim()))
}

#[cfg(not(windows))]
pub fn run() -> Result<(), String> {
    Err("Aktualizację pobierz z GitHuba".into())
}
