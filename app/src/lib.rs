//! Okno czatu: to samo na komputerze i w Androidzie, różni się tylko powłoka.

mod commands;

use std::sync::Arc;

use zabancernik_core::{api, irc::Irc};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

/// `auto` idzie za motywem systemu; na komputerze dotyczy też paska tytułu.
#[tauri::command]
fn set_theme(app: AppHandle, theme: String) {
    #[cfg(desktop)]
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_theme(match theme.as_str() {
            "light" => Some(tauri::Theme::Light),
            "dark" | "black" => Some(tauri::Theme::Dark),
            _ => None,
        });
    }
    #[cfg(mobile)]
    let _ = (app, theme);
}

/// Ktoś zaczepił, a okno jest z tyłu: miga na pasku zadań i pokazuje dymek, który po kliknięciu otwiera okno.
#[tauri::command]
fn attention(app: AppHandle, title: String, text: String, toast: bool) {
    #[cfg(desktop)]
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.request_user_attention(Some(tauri::UserAttentionType::Informational));
        if toast {
            zabancernik_core::notify::show(&title, &text, move || {
                let _ = w.unminimize();
                let _ = w.set_focus();
            });
        }
    }
    #[cfg(mobile)]
    let _ = (app, title, text, toast);
}

/// Otwiera adres w przeglądarce systemowej. Przepuszcza tylko http i https.
pub(crate) fn open_external(app: &AppHandle, url: &str) -> Result<(), String> {
    if !api::safe_external(url) {
        return Err("Otwieram tylko adresy http i https".into());
    }
    #[cfg(desktop)]
    {
        let _ = app;
        open::that_detached(url).map_err(|e| e.to_string())
    }
    #[cfg(mobile)]
    {
        use tauri_plugin_opener::OpenerExt;
        app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[allow(unused_mut)]
    let mut context = tauri::generate_context!();
    // Demo ma własny folder, żeby nie ruszać ustawień prawdziwego programu.
    #[cfg(feature = "demo")]
    {
        context.config_mut().identifier = "demo.zabancernik".into();
    }
    let app = tauri::Builder::default();
    // Drugie uruchomienie pokazuje już otwarte okno.
    #[cfg(desktop)]
    let app = app.plugin(tauri_plugin_single_instance::init(|app, _, _| {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.unminimize();
            let _ = w.set_focus();
        }
    }));
    // Okno pamięta rozmiar i miejsce. W testach stoi poza ekranem i nie może tego zapisać.
    #[cfg(desktop)]
    let app = if std::env::var_os("ZABANCERNIK_BACKGROUND").is_some() {
        app
    } else {
        use tauri_plugin_window_state::{Builder, StateFlags};
        app.plugin(Builder::new().with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED).build())
    };
    #[cfg(mobile)]
    let app = app.plugin(tauri_plugin_opener::init());
    app.invoke_handler(tauri::generate_handler![
        commands::login, commands::verify_code, commands::logout, commands::auth_kind, commands::api_get, commands::oembed, commands::upload,
        commands::open_url, commands::irc_send, commands::irc_start, commands::irc_wake, commands::newer, commands::update, set_theme, attention
    ])
    .setup(|app| {
        // Android: token leży w prywatnym katalogu aplikacji.
        #[cfg(mobile)]
        zabancernik_core::store::set_dir(app.path().app_data_dir()?);
        app.manage(api::client());
        app.manage(Arc::new(Irc::new(api::stored_auth())));

        let handle = app.handle().clone();
        let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into())).on_navigation(move |url| {
            let own = url.host_str() == Some("tauri.localhost") || url.scheme() == "tauri";
            // Android nie zna osobnych okien, więc „Obejrzyj w YouTube” przychodzi tędy.
            if cfg!(mobile) && !own {
                let _ = open_external(&handle, url.as_str());
            }
            own
        });
        #[cfg(desktop)]
        let window = {
            let handle = app.handle().clone();
            let window = window
                .title("Żabancernik")
                .inner_size(1100.0, 760.0)
                .min_inner_size(360.0, 360.0)
                // Potrzebne, żeby wklejanie i upuszczanie plików obsługiwał interfejs.
                .disable_drag_drop_handler()
                // Np. „Obejrzyj w YouTube” z odtwarzacza: do przeglądarki zamiast nowego okna.
                .on_new_window(move |url, _| {
                    let _ = open_external(&handle, url.as_str());
                    tauri::webview::NewWindowResponse::Deny
                });
            // Testy automatyczne: okno poza ekranem, które nie zabiera fokusu.
            if std::env::var_os("ZABANCERNIK_BACKGROUND").is_some() {
                window.position(-8000.0, -8000.0).focused(false).skip_taskbar(true)
            } else {
                window
            }
        };
        window.build()?;
        Ok(())
    })
    .run(context)
    .expect("uruchomienie okna");
}
