//! Komendy wywoływane z interfejsu okna.

use std::sync::Arc;

use zabancernik_core::{
    api::{self, ApiReply, LoginResult, Res},
    irc::{self, Event, Irc},
};
use percent_encoding::percent_decode_str;
use serde_json::{json, Value};
use tauri::{ipc::InvokeBody, AppHandle, Emitter, State};

pub type Http<'a> = State<'a, zabancernik_core::Client>;
pub type Conn<'a> = State<'a, Arc<Irc>>;

#[tauri::command]
pub async fn login(http: Http<'_>, irc: Conn<'_>, name: String, password: String, via_irc: bool) -> Res<LoginResult> {
    api::login(&http, &irc, name, password, via_irc).await
}

#[tauri::command]
pub async fn verify_code(http: Http<'_>, irc: Conn<'_>, email: String, code: String) -> Res<LoginResult> {
    api::verify_code(&http, &irc, email, code).await
}

#[tauri::command]
pub fn logout(irc: Conn<'_>) -> Res<()> {
    api::logout(&irc)
}

#[tauri::command]
pub fn auth_kind(irc: Conn<'_>) -> &'static str {
    api::auth_kind(&irc)
}

#[tauri::command]
pub async fn api_get(http: Http<'_>, irc: Conn<'_>, path: String) -> Res<ApiReply> {
    api::api_get(&http, &irc, path).await
}

#[tauri::command]
pub async fn oembed(http: Http<'_>, url: String) -> Res<Value> {
    api::oembed(&http, url).await
}

/// Nowsze wydanie na GitHubie: \[numer, adres\] albo nic.
#[tauri::command]
pub async fn newer(http: Http<'_>) -> Res<Option<(String, String)>> {
    Ok(api::newer(&http).await)
}

/// Podmienia pliki programu na najnowsze; działają po ponownym uruchomieniu.
#[tauri::command(async)]
pub fn update() -> Res<()> {
    zabancernik_core::update::run()
}

#[tauri::command]
pub async fn upload(http: Http<'_>, irc: Conn<'_>, request: tauri::ipc::Request<'_>) -> Res<Value> {
    let InvokeBody::Raw(data) = request.body() else { return Err("Brak danych pliku".into()) };
    let head = |k: &str| -> Res<String> {
        let raw = request.headers().get(k).and_then(|v| v.to_str().ok()).ok_or(format!("Brak pola {k}"))?;
        Ok(percent_decode_str(raw).decode_utf8_lossy().into_owned())
    };
    let channel = head("x-channel")?.parse().map_err(|_| "Zły kanał")?;
    api::upload(&http, &irc, channel, &head("x-name")?, &head("x-mime")?, data.clone()).await
}

#[tauri::command]
pub fn open_url(app: AppHandle, url: String) -> Res<()> {
    crate::open_external(&app, &url)
}

#[tauri::command]
pub fn irc_send(irc: Conn<'_>, line: String) -> Res<()> {
    irc.send(line)
}

/// Po powrocie do aplikacji sprawdza, czy połączenie jeszcze żyje.
#[tauri::command]
pub fn irc_wake(irc: Conn<'_>) {
    irc.wake()
}

#[tauri::command]
pub async fn irc_start(app: AppHandle, irc: Conn<'_>) -> Res<()> {
    let sink = Arc::new(move |e: Event| {
        let _ = match e {
            Event::Line(l) => app.emit("irc", l),
            Event::Connecting => app.emit("irc-state", json!({ "state": "connecting" })),
            Event::Ready => app.emit("irc-state", json!({ "state": "ready" })),
            Event::Disconnected(d) => app.emit("irc-state", json!({ "state": "disconnected", "detail": d })),
        };
    });
    irc::start(irc.inner().clone(), sink);
    Ok(())
}
