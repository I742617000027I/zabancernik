//! REST Poorchat: logowanie, historia, wysyłanie plików. Token nigdy nie trafia do interfejsu.

use reqwest::{header, Client, RequestBuilder, StatusCode};
use serde::Serialize;
use serde_json::{json, Value};

use crate::{
    irc::{Auth, Irc},
    store,
};

pub const DEMO: bool = cfg!(feature = "demo");
const API: &str = if DEMO { "http://127.0.0.1:8797/api" } else { "https://poorchat.net/api" };
/// Pliki serwisu: emotki i odznaki.
pub const STATIC: &str = "https://static.poorchat.net";

/// Adres, z którego naprawdę pobieramy plik; w trybie demo wszystko idzie z tego komputera.
pub fn source(url: &str) -> String {
    if DEMO { url.replacen(STATIC, "http://127.0.0.1:8797", 1) } else { url.into() }
}
const RELEASES: &str = "https://api.github.com/repos/I742617000027I/zabancernik/releases/latest";
const MAX_UPLOAD: usize = 50 * 1024 * 1024;

pub fn client() -> Client {
    Client::builder()
        .user_agent(concat!("zabancernik/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .expect("klient HTTP")
}

pub type Res<T> = Result<T, String>;

fn net(e: reqwest::Error) -> String {
    if e.is_timeout() { "Serwer nie odpowiada".into() } else { format!("Błąd sieci: {}", e.without_url()) }
}

pub fn stored_auth() -> Auth {
    if DEMO {
        return Auth::Token("demo".into());
    }
    match store::load() {
        Some(t) if !t.is_empty() => Auth::Token(t),
        _ => Auth::Guest,
    }
}

fn token(irc: &Irc) -> Option<String> {
    match &*irc.auth.lock().unwrap() {
        Auth::Token(t) => Some(t.clone()),
        _ => None,
    }
}

fn with_token(req: RequestBuilder, irc: &Irc) -> RequestBuilder {
    match token(irc) {
        Some(t) => req.header(header::AUTHORIZATION, t),
        None => req,
    }
}

#[derive(Serialize)]
pub struct LoginResult {
    /// `ok` | `code` (kod z e-maila) | `irc` (logowanie przez IRC, wynik przyjdzie z czatu)
    pub status: &'static str,
    pub email: String,
    pub note: String,
}

fn set_auth(irc: &Irc, auth: Auth) {
    *irc.auth.lock().unwrap() = auth;
    irc.reconnect();
}

fn accept_token(irc: &Irc, t: &str) -> LoginResult {
    let note = match store::save(t) {
        Ok(()) => String::new(),
        Err(e) => format!("Nie udało się zapamiętać logowania: {e}"),
    };
    set_auth(irc, Auth::Token(t.to_string()));
    LoginResult { status: "ok", email: String::new(), note }
}

fn server_message(v: &Value) -> Option<String> {
    v.get("message").or_else(|| v.get("error")).and_then(Value::as_str).map(str::to_string)
}

pub async fn login(http: &Client, irc: &Irc, name: String, password: String, via_irc: bool) -> Res<LoginResult> {
    let name = name.trim().to_string();
    if name.is_empty() || password.is_empty() || name.contains(char::is_whitespace) {
        return Err("Podaj login i hasło".into());
    }
    if via_irc {
        // Sposób z FAQ Poorchat. Nie daje tokenu, więc bez starszej historii i wysyłania plików.
        if [&name, &password].iter().any(|v| v.contains(['\r', '\n', '\0'])) {
            return Err("Niedozwolony znak w loginie lub haśle".into());
        }
        set_auth(irc, Auth::Password { name, password });
        return Ok(LoginResult { status: "irc", email: String::new(), note: String::new() });
    }
    let resp = http.post(format!("{API}/auth/login")).json(&json!({ "name": name, "password": password })).send().await.map_err(net)?;
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    if status.is_success() {
        if let Some(t) = body.get("token").and_then(Value::as_str) {
            return Ok(accept_token(irc, t));
        }
    }
    match status {
        StatusCode::PAYMENT_REQUIRED => Ok(LoginResult {
            status: "code",
            email: body.get("email").and_then(Value::as_str).unwrap_or("").into(),
            note: String::new(),
        }),
        StatusCode::TOO_MANY_REQUESTS => Err("Za dużo prób logowania. Odczekaj chwilę.".into()),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::UNPROCESSABLE_ENTITY | StatusCode::BAD_REQUEST => {
            Err(server_message(&body).unwrap_or_else(|| "Zły login lub hasło".into()))
        }
        _ => Err(format!("Strona nie przyjęła logowania ({})", status.as_u16())),
    }
}

pub async fn verify_code(http: &Client, irc: &Irc, email: String, code: String) -> Res<LoginResult> {
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    let resp = http.post(format!("{API}/v2/auth/email/verify")).json(&json!({ "email": email, "code": code })).send().await.map_err(net)?;
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    match body.get("token").and_then(Value::as_str) {
        Some(t) => Ok(accept_token(irc, t)),
        None => Err(server_message(&body).unwrap_or_else(|| "Zły kod".into())),
    }
}

pub fn logout(irc: &Irc) -> Res<()> {
    let removed = store::clear();
    set_auth(irc, Auth::Guest);
    removed.map_err(|e| format!("Nie udało się usunąć zapisanego logowania: {e}"))
}

/// `guest` | `token` | `password`
pub fn auth_kind(irc: &Irc) -> &'static str {
    match &*irc.auth.lock().unwrap() {
        Auth::Guest => "guest",
        Auth::Token(_) => "token",
        Auth::Password { .. } => "password",
    }
}

fn valid_path(p: &str) -> bool {
    p.starts_with('/') && !p.contains("..") && !p.contains(['\\', '#']) && !p.contains(char::is_whitespace)
}

#[derive(Serialize)]
pub struct ApiReply {
    pub status: u16,
    pub body: Value,
}

pub async fn api_get(http: &Client, irc: &Irc, path: String) -> Res<ApiReply> {
    if !valid_path(&path) {
        return Err("Niedozwolony adres".into());
    }
    let resp = with_token(http.get(format!("{API}{path}")), irc).send().await.map_err(net)?;
    let status = resp.status().as_u16();
    Ok(ApiReply { status, body: resp.json().await.unwrap_or(Value::Null) })
}

/// Tytuł i miniatura filmu, gdy serwer czatu nie dołączył podglądu. Tylko znane serwisy.
pub async fn oembed(http: &Client, url: String) -> Res<Value> {
    let target = url::Url::parse(&url).map_err(|_| "Zły adres")?;
    let base = match target.host_str().unwrap_or("").trim_start_matches("www.").trim_start_matches("m.") {
        "youtube.com" | "youtu.be" => "https://www.youtube.com/oembed?format=json",
        "streamable.com" => "https://api.streamable.com/oembed.json?",
        _ => return Err("Nieobsługiwany serwis".into()),
    };
    let full = url::Url::parse_with_params(base, [("url", url.as_str())]).map_err(|e| e.to_string())?;
    let resp = http.get(full).send().await.map_err(net)?;
    if !resp.status().is_success() {
        return Err(format!("Brak podglądu ({})", resp.status().as_u16()));
    }
    resp.json().await.map_err(net)
}

/// Wysyła plik i zwraca element znacznika `+attachments`.
pub async fn upload(http: &Client, irc: &Irc, channel: u64, name: &str, mime: &str, data: Vec<u8>) -> Res<Value> {
    if data.is_empty() || data.len() > MAX_UPLOAD {
        return Err("Plik jest pusty albo większy niż 50 MB".into());
    }
    if token(irc).is_none() {
        return Err("Wysyłanie plików wymaga zalogowania".into());
    }
    let req = http.post(format!("{API}/v2/channels/{channel}/attachments")).json(&json!({ "name": name, "type": mime, "size": data.len() }));
    let resp = with_token(req, irc).send().await.map_err(net)?;
    let status = resp.status();
    let slot: Value = resp.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        return Err(server_message(&slot).unwrap_or_else(|| format!("Serwer odrzucił plik ({})", status.as_u16())));
    }
    let field = |k: &str| slot.get(k).cloned().unwrap_or(Value::Null);
    let target = slot.get("url").and_then(Value::as_str).filter(|u| u.starts_with("https://")).ok_or("Nieznana odpowiedź serwera plików")?;
    let mut put = http.put(target).header(header::CONTENT_TYPE, mime).timeout(std::time::Duration::from_secs(300)).body(data);
    if let Some(t) = slot.get("token").and_then(Value::as_str) {
        put = put.header("X-Upload-Token", t);
    }
    let resp = put.send().await.map_err(net)?;
    let status = resp.status();
    let text = resp.text().await.map_err(net)?;
    if !status.is_success() {
        return Err(format!("Nie udało się wysłać pliku ({})", status.as_u16()));
    }
    let part = serde_json::from_str::<Value>(&text).unwrap_or(Value::String(text));
    Ok(json!({ "id": field("id"), "name": field("name"), "type": field("type"), "upload_id": field("upload_id"), "token": field("token"), "parts": [part] }))
}

pub fn safe_external(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_links_open() {
        assert!(safe_external("https://imgur.com/a/b"));
        for bad in ["file:///C:/Windows/notepad.exe", "javascript:alert(1)", "ms-settings:", "C:\\x.exe", ""] {
            assert!(!safe_external(bad), "{bad}");
        }
    }

    #[test]
    fn api_paths_stay_on_api() {
        assert!(valid_path("/channels/24/messages?uuid=a&direction=up"));
        for bad in ["channels", "/../x", "/a b", ".evil.com/", "/a#b"] {
            assert!(!valid_path(bad), "{bad}");
        }
    }
}

/// Numer i strona nowszego wydania, jeżeli takie jest.
pub async fn newer(http: &Client) -> Option<(String, String)> {
    if DEMO {
        return std::env::var("ZABANCERNIK_DEMO_WERSJA").ok().map(|v| (v, "https://github.com/".into()));
    }
    let v: Value = http.get(RELEASES).send().await.ok()?.error_for_status().ok()?.json().await.ok()?;
    let tag = v["tag_name"].as_str()?.trim_start_matches('v').to_string();
    let url = v["html_url"].as_str().filter(|u| u.starts_with("https://github.com/"))?.to_string();
    is_newer(&tag, env!("CARGO_PKG_VERSION")).then_some((tag, url))
}

fn is_newer(tag: &str, mine: &str) -> bool {
    let parts = |v: &str| v.split('.').map(|n| n.parse::<u32>().ok()).collect::<Option<Vec<_>>>();
    matches!((parts(tag), parts(mine)), (Some(a), Some(b)) if a > b)
}

#[cfg(test)]
mod version_tests {
    #[test]
    fn newer_version() {
        assert!(super::is_newer("0.10.0", "0.2.0") && super::is_newer("1.0.0", "0.2.0"));
        assert!(!super::is_newer("0.2.0", "0.2.0") && !super::is_newer("0.1.9", "0.2.0") && !super::is_newer("zle", "0.2.0"));
    }
}
