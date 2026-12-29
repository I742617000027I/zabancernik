//! Dymek Windows o zaczepce. Na innych systemach nic nie robi.

#[cfg(windows)]
pub fn show(title: &str, text: &str, on_click: impl Fn() + Send + 'static) {
    use tauri_winrt_notification::Toast;
    const ID: &str = "Zabancernik";
    static READY: std::sync::Once = std::sync::Once::new();
    // Windows pokazuje dymki tylko znanym programom; ten wpis daje im nazwę i ikonę.
    READY.call_once(|| {
        let icon = std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("Zabancernik").join("icon.png"));
        if let Ok(key) = windows_registry::CURRENT_USER.create(format!("Software\\Classes\\AppUserModelId\\{ID}")) {
            let _ = key.set_string("DisplayName", "Żabancernik");
            if let Some(p) = icon {
                let _ = std::fs::create_dir_all(p.parent().unwrap());
                if std::fs::write(&p, include_bytes!("../../app/ui/icon.png")).is_ok() {
                    let _ = key.set_string("IconUri", p.to_string_lossy());
                }
            }
        }
    });
    let short: String = text.chars().take(200).collect();
    // Dźwięk gra program, więc dymek jest cichy.
    let _ = Toast::new(ID).title(title).text1(&short).sound(None).on_activated(move |_| { on_click(); Ok(()) }).show();
}

#[cfg(not(windows))]
pub fn show(_: &str, _: &str, _: impl Fn() + Send + 'static) {}
