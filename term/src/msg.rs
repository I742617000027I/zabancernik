//! Wiadomości: wspólny kształt dla historii i IRC, emotki, linki, odznaki. Bez terminala i bez sieci.

use std::{
    collections::{BTreeMap, HashMap},
    sync::OnceLock,
};

use zabancernik_core::irc::Line;
use serde_json::Value;

/// Pola JSON bywają zagnieżdżone jako tekst.
pub fn json(v: &Value) -> Value {
    match v {
        Value::String(s) => serde_json::from_str(s).unwrap_or(Value::Null),
        v => v.clone(),
    }
}
pub fn parse(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or(Value::Null)
}
pub fn text(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

/// Identyfikator wiadomości to UUID v1, więc zawiera czas serwera (ms od 1970).
pub fn uuid_time(id: &str) -> Option<i64> {
    let p: Vec<&str> = id.split('-').collect();
    if p.len() != 5 || !p[2].starts_with('1') || p[0].len() != 8 || p[1].len() != 4 || p[2].len() != 4 {
        return None;
    }
    let ticks = i64::from_str_radix(&format!("{}{}{}", &p[2][1..], p[1], p[0]), 16).ok()?;
    Some((ticks - 0x01b2_1dd2_1381_4000) / 10_000)
}

fn base64(s: &str) -> String {
    let (mut out, mut acc, mut bits) = (Vec::new(), 0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        acc = (acc << 6 | v as u32) & 0xff_ffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[derive(Clone, Debug, Default)]
pub struct Quote {
    pub id: String,
    pub nick: String,
    pub text: String,
    /// Co było w oryginale, gdy nie miał tekstu.
    pub hint: &'static str,
}

#[derive(Clone, Debug, Default)]
pub struct Msg {
    pub id: String,
    pub notice: bool,
    /// Komunikat programu; `error` zmienia kolor.
    pub system: bool,
    pub error: bool,
    pub nick: String,
    pub uid: Option<u64>,
    pub color: String,
    pub modes: String,
    pub text: String,
    pub time: i64,
    pub sub: Value,
    pub gifter: Value,
    /// Załączniki i podglądy od serwera (ten sam schemat).
    pub embeds: Vec<Value>,
    pub poll: Value,
    pub votes: BTreeMap<String, i64>,
    pub quote: Option<Quote>,
    pub mention: bool,
    pub spoiler_open: bool,
    /// Pokaż podglądy rozpoznane przez nas, gdy serwer ich nie przysłał.
    pub fallback: bool,
    pub removed_by: Option<String>,
}

fn hint(poll: &Value, attachments: &Value) -> &'static str {
    if !poll.is_null() {
        "[ankieta]"
    } else if attachments.as_array().is_some_and(|a| a.iter().any(|x| text(x, "type") == "image")) {
        "[obrazek]"
    } else if attachments.as_array().is_some_and(|a| !a.is_empty()) {
        "[plik]"
    } else {
        ""
    }
}

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

impl Msg {
    pub fn system(t: impl Into<String>, error: bool) -> Self {
        let now = chrono::Utc::now().timestamp_millis();
        Msg { id: format!("sys-{now}"), system: true, error, text: t.into(), time: now, ..Default::default() }
    }

    pub fn from_history(h: &Value) -> Self {
        let id = text(h, "id");
        let user = &h["user"];
        let parent = &h["parent"];
        let notice = h["type"] == "NOTICE";
        let mut embeds = list(&h["attachments"]);
        embeds.extend(list(&h["embeds"]));
        Msg {
            time: uuid_time(&id).unwrap_or_default(),
            notice,
            nick: user["name"].as_str().unwrap_or(if notice { "" } else { "(usunięte konto)" }).into(),
            uid: h["user_id"].as_u64(),
            color: text(h, "user_color"),
            modes: text(h, "user_status").replace(',', ""),
            text: text(h, "message"),
            sub: json(&h["tags"]["poorchat.net/subscription"]),
            gifter: json(&h["tags"]["poorchat.net/subscriptiongifter"]),
            embeds,
            poll: h["poll"].clone(),
            votes: list(&h["votes"]).iter().filter_map(|v| Some((v["user"]["name"].as_str()?.to_string(), v["vote"].as_i64()?))).collect(),
            quote: parent.is_object().then(|| Quote {
                id: text(parent, "id"),
                nick: parent["user"]["name"].as_str().unwrap_or("?").into(),
                text: text(parent, "message"),
                hint: hint(&parent["poll"], &parent["attachments"]),
            }),
            fallback: true,
            id,
            ..Default::default()
        }
    }

    pub fn from_irc(l: &Line, body: &str) -> Self {
        let tag = |k: &str| l.tags.get(k).map(String::as_str).unwrap_or("");
        let now = chrono::Utc::now().timestamp_millis();
        let r = parse(tag("replymessage"));
        let id = tag("msgid").to_string();
        Msg {
            time: uuid_time(&id).unwrap_or(now),
            id: if id.is_empty() { format!("sys-{now}-{}", body.len()) } else { id },
            notice: l.cmd == "NOTICE",
            nick: l.nick.clone(),
            uid: tag("poorchat.net/user-id").parse().ok(),
            color: tag("poorchat.net/color").into(),
            modes: tag("poorchat.net/status").replace(',', ""),
            text: body.into(),
            sub: parse(tag("poorchat.net/subscription")),
            gifter: parse(tag("poorchat.net/subscriptiongifter")),
            embeds: list(&parse(tag("poorchat.net/attachment"))),
            poll: parse(tag("poorchat.net/poll")),
            quote: r.is_object().then(|| Quote {
                id: text(&r, "id"),
                nick: r["user_name"].as_str().unwrap_or("?").into(),
                text: base64(r["message"].as_str().unwrap_or("")),
                hint: hint(&r["poll"], &r["attachments"]),
            }),
            ..Default::default()
        }
    }

    pub fn score(&self) -> i64 {
        self.votes.values().sum()
    }

    /// Treść `/me`, jeśli to akcja.
    pub fn action(&self) -> Option<&str> {
        self.text.strip_prefix("\x01ACTION ").map(|t| t.trim_end_matches('\x01'))
    }
}

// ---------- Emotki ----------

#[derive(Default)]
pub struct Emotes {
    pub files: HashMap<String, String>,
    by_first: HashMap<char, Vec<String>>,
}

impl Emotes {
    /// Późniejsze wpisy wygrywają, więc emotki kanału podajemy na końcu.
    pub fn new<'a>(sets: impl IntoIterator<Item = &'a Value>) -> Self {
        let mut e = Emotes::default();
        for x in sets.into_iter().flat_map(|s| s.as_array().into_iter().flatten()) {
            let (n, f) = (text(x, "name"), text(x, "file"));
            if !n.is_empty() && !f.is_empty() {
                e.files.insert(n, f);
            }
        }
        for n in e.files.keys() {
            e.by_first.entry(n.chars().next().unwrap()).or_default().push(n.clone());
        }
        e.by_first.values_mut().for_each(|v| v.sort_by_key(|n| std::cmp::Reverse(n.len())));
        e
    }

    /// Najdłuższa nazwa wygrywa, a sąsiadem nie może być litera ani cyfra.
    fn at(&self, s: &str, prev: Option<char>) -> Option<&str> {
        if prev.is_some_and(char::is_alphanumeric) {
            return None;
        }
        self.by_first.get(&s.chars().next()?)?.iter().map(String::as_str).find(|n| s.strip_prefix(n).is_some_and(|r| !r.starts_with(char::is_alphanumeric)))
    }
}

fn emoji(name: &str) -> Option<&'static str> {
    static MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    MAP.get_or_init(|| {
        let src = include_str!("../../app/ui/emoji.js");
        let body = &src[src.find('{').unwrap_or(0)..src.rfind('}').map_or(0, |i| i + 1)];
        serde_json::from_str(body).unwrap_or_default()
    })
    .get(name)
    .map(String::as_str)
}

// ---------- Podział tekstu ----------

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fmt {
    pub bold: bool,
    pub italic: bool,
    pub under: bool,
    pub strike: bool,
    fg: Option<u8>,
    bg: Option<u8>,
}

impl Fmt {
    /// Spoiler na Poorchacie to tekst w kolorze własnego tła.
    pub fn spoiler(&self) -> bool {
        self.fg.is_some() && self.fg == self.bg
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Text(String),
    Link { url: String, quiet: bool },
    Emote { name: String, file: String },
}

/// Rozbija tekst na odcinki o jednym formatowaniu IRC.
fn runs(s: &str) -> Vec<(String, Fmt)> {
    let (mut out, mut f, mut buf) = (Vec::new(), Fmt::default(), String::new());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        let mut n = f;
        match c {
            '\x02' => n.bold = !f.bold,
            '\x1d' => n.italic = !f.italic,
            '\x1f' => n.under = !f.under,
            '\x1e' => n.strike = !f.strike,
            '\x0f' => n = Fmt::default(),
            '\x03' => {
                let num = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut v = None;
                    for _ in 0..2 {
                        let Some(d) = it.peek().and_then(|c| c.to_digit(10)) else { break };
                        v = Some(v.unwrap_or(0) * 10 + d as u8);
                        it.next();
                    }
                    v
                };
                n.fg = num(&mut it);
                if n.fg.is_none() {
                    n.bg = None;
                } else if it.peek() == Some(&',') {
                    let mut ahead = it.clone();
                    ahead.next();
                    if ahead.peek().is_some_and(char::is_ascii_digit) {
                        it.next();
                        n.bg = num(&mut it);
                    }
                }
            }
            // Pozostałe znaki sterujące mogłyby zaburzyć terminal.
            c if c.is_control() && c != '\n' => continue,
            '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => continue,
            c => {
                buf.push(c);
                continue;
            }
        }
        if !buf.is_empty() {
            out.push((std::mem::take(&mut buf), f));
        }
        f = n;
    }
    if !buf.is_empty() {
        out.push((buf, f));
    }
    out
}

pub fn plain(s: &str) -> String {
    runs(s).into_iter().map(|r| r.0).collect()
}

/// Kończąca interpunkcja i niesparowany nawias nie należą do adresu.
fn url_at(s: &str) -> Option<&str> {
    let low = s.get(..8.min(s.len())).unwrap_or("").to_ascii_lowercase();
    if !low.starts_with("https://") && !low.starts_with("http://") {
        return None;
    }
    let mut u = &s[..s.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>')).unwrap_or(s.len())];
    loop {
        let last = u.chars().next_back()?;
        if ".,;:!?'\"*]".contains(last) || (last == ')' && u.matches(')').count() > u.matches('(').count()) {
            u = &u[..u.len() - last.len_utf8()];
        } else {
            break;
        }
    }
    url::Url::parse(u).is_ok_and(|x| x.host_str().is_some()).then_some(u)
}

pub fn tokenize(s: &str, emotes: &Emotes) -> Vec<(Tok, Fmt)> {
    let mut out: Vec<(Tok, Fmt)> = Vec::new();
    for (run, f) in runs(s) {
        let (mut i, mut from, mut prev) = (0, 0, None);
        while i < run.len() {
            let rest = &run[i..];
            let hit = if let Some(u) = url_at(rest) {
                Some((u.len(), Tok::Link { url: u.into(), quiet: prev == Some('<') }))
            } else if let Some(n) = emotes.at(rest, prev) {
                Some((n.len(), Tok::Emote { name: n.into(), file: emotes.files[n].clone() }))
            } else if rest.starts_with(':') {
                rest[1..].find(':').and_then(|e| Some((e + 2, Tok::Text(emoji(&rest[1..=e])?.into()))))
            } else {
                None
            };
            let c = rest.chars().next().unwrap();
            if let Some((n, t)) = hit {
                if from < i {
                    out.push((Tok::Text(run[from..i].into()), f));
                }
                out.push((t, f));
                i += n;
                from = i;
                prev = run[..i].chars().next_back();
            } else {
                i += c.len_utf8();
                prev = Some(c);
            }
        }
        if from < run.len() {
            out.push((Tok::Text(run[from..].into()), f));
        }
    }
    out
}

pub fn mentions(s: &str, nick: &str) -> bool {
    let (s, nick) = (s.to_lowercase(), nick.to_lowercase());
    let word = |c: char| c.is_alphanumeric() || c == '_';
    !nick.is_empty() && s.match_indices(&nick).any(|(i, m)| !s[..i].ends_with(word) && !s[i + m.len()..].starts_with(word))
}

// ---------- Podglądy ----------

#[derive(Clone, Debug, PartialEq)]
pub enum Media {
    /// `src` pobieramy, `open` otwiera się w przeglądarce.
    Image { src: String, open: String, w: u32, h: u32, name: String },
    Card { site: String, title: String, desc: String, url: String, color: String, thumb: Option<(String, u32, u32)>, video: bool },
    File { name: String, size: u64, url: String },
    Spoiler,
}

#[derive(Debug, PartialEq)]
pub enum Known {
    Video { site: &'static str, id: String, thumb: Option<String> },
    Image(String),
    Clip,
}

/// Linki, które umiemy pokazać bez pomocy serwera.
pub fn known(link: &str) -> Option<Known> {
    let u = url::Url::parse(link).ok()?;
    let host = u.host_str()?.trim_start_matches("www.").trim_start_matches("m.").trim_start_matches("music.");
    let seg: Vec<&str> = u.path_segments()?.collect();
    let last = seg.last().copied().unwrap_or("").to_ascii_lowercase();
    let ext = last.rsplit_once('.').map_or("", |x| x.1);
    let yt = match host {
        "youtu.be" => seg.first().map(|s| s.to_string()),
        "youtube.com" | "youtube-nocookie.com" if u.path() == "/watch" => u.query_pairs().find(|q| q.0 == "v").map(|q| q.1.into_owned()),
        "youtube.com" | "youtube-nocookie.com" if seg.len() > 1 && ["shorts", "live", "embed", "v"].contains(&seg[0]) => Some(seg[1].into()),
        "pancernik.info" if seg.len() > 1 && seg[0] == "youtube" => Some(seg[1].into()),
        _ => None,
    };
    if let Some(id) = yt.filter(|i| i.len() == 11 && i.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))) {
        return Some(Known::Video { site: "YouTube", thumb: Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")), id });
    }
    let alnum = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric());
    match host {
        "streamable.com" if seg.last().is_some_and(|s| alnum(s)) => Some(Known::Video { site: "Streamable", id: seg.last()?.to_string(), thumb: None }),
        "7tv.app" if seg.len() > 1 && seg[0] == "emotes" && alnum(seg[1]) => Some(Known::Image(format!("https://cdn.7tv.app/emote/{}/2x.webp", seg[1]))),
        "cdn.7tv.app" if seg.len() > 1 && seg[0] == "emote" && alnum(seg[1]) && ext.is_empty() => Some(Known::Image(format!("https://cdn.7tv.app/emote/{}/2x.webp", seg[1]))),
        // Imgur podaje klatkę filmu pod tą samą nazwą z końcówką .jpg.
        "i.imgur.com" if ["gifv", "mp4"].contains(&ext) => Some(Known::Image(format!("https://i.imgur.com/{}.gif", last_name(&seg)))),
        _ if ["png", "jpg", "jpeg", "gif", "webp"].contains(&ext) => Some(Known::Image(link.replacen("http://", "https://", 1))),
        _ if ["mp4", "webm", "mov", "m4v", "mp3", "ogg", "wav"].contains(&ext) => Some(Known::Clip),
        _ => None,
    }
}
fn last_name(seg: &[&str]) -> String {
    seg.last().and_then(|s| s.split('.').next()).unwrap_or("").into()
}

fn https(v: &Value, k: &str) -> Option<String> {
    v[k].as_str().filter(|u| u.starts_with("https://")).map(str::to_string)
}

fn from_embed(e: &Value, open: bool) -> Option<Media> {
    let pic = &e["image"][0];
    let src = https(pic, "signed_url").or_else(|| https(pic, "url"));
    let url = e["url"].as_str().or(pic["url"].as_str()).or(e["video"][0]["url"].as_str()).filter(|u| zabancernik_core::api::safe_external(u))?.to_string();
    let (kind, name) = (text(e, "type"), text(e, "name"));
    if name.starts_with("SPOILER_") && !open {
        return Some(Media::Spoiler);
    }
    let dim = |k: &str| pic[k].as_u64().unwrap_or(0).min(20_000) as u32;
    let thumb = src.clone().map(|s| (s, dim("width"), dim("height")));
    Some(match kind.as_str() {
        "image" => Media::Image { src: src.or_else(|| https(e, "url"))?, open: url, w: dim("width"), h: dim("height"), name },
        "file" => Media::File { name: if name.is_empty() { url.clone() } else { name }, size: e["size"].as_u64().unwrap_or(0), url },
        "message" => Media::Card {
            site: "Wiadomość na Poorchacie".into(),
            title: text(&e["message"]["user"], "name"),
            desc: plain(&text(&e["message"], "message")),
            url,
            color: text(&e["message"], "user_color"),
            thumb: None,
            video: false,
        },
        _ => {
            let k = known(&url);
            let video = matches!(kind.as_str(), "video" | "gifv" | "audio") || matches!(k, Some(Known::Video { .. }));
            let site = match &k {
                Some(Known::Video { site, .. }) => site.to_string(),
                _ => plain(&text(e, "provider")),
            };
            let title = [text(e, "title"), name, url.clone()].into_iter().find(|t| !t.is_empty()).unwrap_or_default();
            Media::Card { site, title: plain(&title), desc: plain(&text(e, "description")), color: text(e, "color"), thumb, video, url }
        }
    })
}

/// Wszystkie podglądy wiadomości. `titles` to dane filmów, których serwer nie opisał.
pub fn media(m: &Msg, titles: &HashMap<String, Value>) -> Vec<Media> {
    let mut out: Vec<Media> = m.embeds.iter().filter_map(|e| from_embed(e, m.spoiler_open)).collect();
    if m.fallback {
        for u in fallback_links(m) {
            let info = titles.get(&u).unwrap_or(&Value::Null);
            let card = |site: &str, thumb: Option<String>| Media::Card {
                site: site.into(),
                title: info["title"].as_str().map_or(u.clone(), plain),
                desc: String::new(),
                url: u.clone(),
                color: String::new(),
                thumb: thumb.map(|t| (t, info["thumbnail_width"].as_u64().unwrap_or(480) as u32, info["thumbnail_height"].as_u64().unwrap_or(360) as u32)),
                video: true,
            };
            out.push(match known(&u) {
                Some(Known::Image(src)) => Media::Image { src, open: u, w: 0, h: 0, name: String::new() },
                Some(Known::Video { site, thumb, .. }) => card(site, thumb.or_else(|| https(info, "thumbnail_url"))),
                _ => card("Film", None),
            });
        }
    }
    out
}

/// Znane linki z treści, dla których serwer nie dał podglądu.
pub fn fallback_links(m: &Msg) -> Vec<String> {
    let id = |u: &str| match known(u) {
        Some(Known::Video { id, .. }) => id,
        _ => u.trim_end_matches('/').to_string(),
    };
    let have: Vec<String> = m.embeds.iter().filter_map(|e| e["url"].as_str()).map(id).collect();
    let mut out: Vec<String> = Vec::new();
    for (t, f) in tokenize(&m.text, &Emotes::default()) {
        if let Tok::Link { url, quiet: false } = t {
            if !f.spoiler() && known(&url).is_some() && !have.contains(&id(&url)) && !out.contains(&url) && out.len() < 4 {
                out.push(url);
            }
        }
    }
    out
}

// ---------- Odznaki ----------

pub struct Badge {
    pub file: String,
    /// Zamiennik w terminalach bez grafiki.
    pub glyph: &'static str,
}

fn tier(list: &Value, key: &str, v: u64) -> Option<String> {
    list.as_array()?.iter().filter(|b| b[key].as_u64().is_some_and(|n| n <= v)).max_by_key(|b| b[key].as_u64()).map(|b| text(b, "file"))
}

/// Kolejność jak na stronie: ranga, subskrypcja, prezenty.
pub fn badges(m: &Msg, modes: &str, global: &Value, channel: &Value) -> Vec<Badge> {
    let mut out = Vec::new();
    let find = |c: char| global.as_array()?.iter().find(|b| b["mode"].as_str() == Some(&c.to_string()));
    if let Some((f, c)) = "amqoh".chars().find(|c| modes.contains(*c)).and_then(|c| Some((find(c)?, c))) {
        out.push(Badge { file: text(f, "file"), glyph: if c == 'h' { "★" } else { "♦" } });
    }
    let level = |v: &Value| v["badge"].as_u64().filter(|b| *b > 0).or(v["months"].as_u64());
    if let Some(file) = level(&m.sub).and_then(|v| tier(&channel["subscriber"], "months", v)) {
        out.push(Badge { file, glyph: "◆" });
    }
    if let Some(v) = level(&m.gifter) {
        let top = m.gifter["week_position"].as_u64().and_then(|p| channel[format!("top_gift_{p}")]["file"].as_str().map(str::to_string));
        if let Some(file) = top.or_else(|| tier(&find('g')?["badges"], "gifts", v)) {
            out.push(Badge { file, glyph: "✚" });
        }
    }
    out
}

/// Kolor nicka dopasowany do tła, żeby dało się go przeczytać.
pub fn readable(hex: &str, dark: bool) -> Option<(u8, u8, u8)> {
    let h = hex.strip_prefix('#').unwrap_or(hex);
    let h = if h.len() == 3 && h.is_ascii() { h.chars().flat_map(|c| [c, c]).collect() } else { h.to_string() };
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let mut rgb = [0u8; 3];
    for (i, c) in rgb.iter_mut().enumerate() {
        *c = u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).ok()?;
    }
    let lum = |c: [u8; 3]| {
        let f = |v: u8| {
            let v = v as f64 / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
    };
    let (bg, goal) = if dark { (lum([18, 19, 23]), 255.0) } else { (lum([255; 3]), 0.0) };
    for _ in 0..20 {
        let l = lum(rgb);
        if (l.max(bg) + 0.05) / (l.min(bg) + 0.05) >= 3.2 {
            break;
        }
        rgb = rgb.map(|c| (c as f64 + (goal - c as f64) * 0.12).round() as u8);
    }
    Some((rgb[0], rgb[1], rgb[2]))
}

/// Koniec ankiety w ms; serwer podaje sekundy, milisekundy albo datę.
pub fn closes_at(v: &Value) -> Option<i64> {
    let n = v.as_i64().or_else(|| v.as_str()?.parse().ok());
    match n {
        Some(n) => Some(if n > 1_000_000_000_000 { n } else { n * 1000 }),
        None => chrono::DateTime::parse_from_rfc3339(v.as_str()?).ok().map(|d| d.timestamp_millis()),
    }
}

// ---------- Wysyłanie ----------

fn escape(v: &str) -> String {
    v.replace('\\', "\\\\").replace(';', "\\:").replace(' ', "\\s").replace('\r', "\\r").replace('\n', "\\n")
}

/// Linie IRC dla wiadomości; długie i wielowierszowe idą jako BATCH multiline.
pub fn build(target: &str, body: &str, tags: &[(&str, String)], id: &str) -> Vec<String> {
    let t: Vec<String> = tags.iter().filter(|t| !t.1.is_empty()).map(|(k, v)| format!("{k}={}", escape(v))).collect();
    let head = if t.is_empty() { String::new() } else { format!("@{} ", t.join(";")) };
    if !body.contains('\n') && body.len() <= 400 {
        return vec![format!("{head}PRIVMSG {target} :{body}")];
    }
    let mut out = vec![format!("{head}BATCH +{id} multiline {target}")];
    for row in body.split('\n') {
        let (mut rest, mut first) = (row, true);
        loop {
            let mut n = rest.len().min(400);
            while !rest.is_char_boundary(n) {
                n -= 1;
            }
            out.push(format!("@batch={id}{} PRIVMSG {target} :{}", if first { "" } else { ";multiline-concat" }, &rest[..n]));
            rest = &rest[n..];
            first = false;
            if rest.is_empty() {
                break;
            }
        }
    }
    out.push(format!("BATCH -{id}"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json as j;

    fn em() -> Emotes {
        Emotes::new([&j!([{"name":"EZ","file":"a"},{"name":"haHAA","file":"b"},{"name":":)","file":"c"},{"name":"HA","file":"d"}])])
    }
    fn kinds(s: &str) -> Vec<String> {
        tokenize(s, &em())
            .into_iter()
            .map(|(t, _)| match t {
                Tok::Text(t) => t,
                Tok::Link { url, .. } => format!("L:{url}"),
                Tok::Emote { name, .. } => format!("E:{name}"),
            })
            .collect()
    }

    #[test]
    fn time_from_uuid() {
        assert_eq!(uuid_time("5375571e-030b-11f2-a704-5130cfc7d989").unwrap() / 1000, 1798495758);
        assert_eq!(uuid_time("lokalna"), None);
    }

    #[test]
    fn emotes_and_links() {
        assert_eq!(kinds("EZ clap"), ["E:EZ", " clap"]);
        assert_eq!(kinds("EZbeka haHAA hahaa"), ["EZbeka ", "E:haHAA", " hahaa"]);
        assert_eq!(kinds(":) :joy: :nieznane:"), ["E::)", " ", "😂", " :nieznane:"]);
        assert_eq!(kinds("(https://a.pl/x_(y)) ok"), ["(", "L:https://a.pl/x_(y)", ") ok"]);
        assert_eq!(kinds("\x02https://t.pl/@w\x02"), ["L:https://t.pl/@w"]);
        assert_eq!(kinds("żółć EZ, zażółć"), ["żółć ", "E:EZ", ", zażółć"]);
    }

    #[test]
    fn terminal_escapes_are_removed() {
        assert_eq!(plain("a\x1b[2Jb\x07c\u{202e}d"), "a[2Jbcd");
    }

    #[test]
    fn spoilers() {
        let t = tokenize("\x0314,14tajne\x03 jawne", &em());
        assert!(t[0].1.spoiler() && !t[1].1.spoiler());
    }

    #[test]
    fn known_media() {
        let vid = |u| matches!(known(u), Some(Known::Video { .. }));
        assert!(vid("https://youtu.be/dQw4w9WgXcQ?t=5") && vid("https://m.youtube.com/watch?v=dQw4w9WgXcQ") && vid("https://streamable.com/moo"));
        assert_eq!(known("https://i.imgur.com/AbC.gifv"), Some(Known::Image("https://i.imgur.com/AbC.gif".into())));
        assert_eq!(known("https://7tv.app/emotes/01ABC"), Some(Known::Image("https://cdn.7tv.app/emote/01ABC/2x.webp".into())));
        assert_eq!(known("https://imgur.com/a/abc"), None);
        assert_eq!(known("https://youtube.com.zly.pl/watch?v=dQw4w9WgXcQ"), None);
    }

    #[test]
    fn server_preview_replaces_ours() {
        let mut m = Msg { text: "https://youtu.be/dQw4w9WgXcQ".into(), fallback: true, ..Default::default() };
        assert_eq!(media(&m, &HashMap::new()).len(), 1);
        m.embeds.push(j!({"type":"link","url":"https://www.youtube.com/watch?v=dQw4w9WgXcQ","title":"T","provider":"YouTube"}));
        let got = media(&m, &HashMap::new());
        assert!(matches!(&got[..], [Media::Card { title, video: true, .. }] if title == "T"));
    }

    #[test]
    fn history_and_irc_agree() {
        let h = Msg::from_history(&j!({"id":"x","type":"PRIVMSG","user":{"name":"a"},"user_status":"h,v","message":"hej","tags":[],"votes":[{"vote":1,"user":{"name":"b"}}],"parent":{"id":"p","user":{"name":"c"},"message":""  ,"poll":{"question":"q"}}}));
        assert_eq!((h.modes.as_str(), h.score(), h.quote.unwrap().hint), ("hv", 1, "[ankieta]"));
        let mut l = Line { cmd: "PRIVMSG".into(), nick: "a".into(), ..Default::default() };
        l.tags.insert("replymessage".into(), r#"{"id":"y","user_name":"b","message":"xbzDs8WCxIc="}"#.into());
        assert_eq!(Msg::from_irc(&l, "x").quote.unwrap().text, "żółć");
    }

    #[test]
    fn badge_tiers() {
        let g = j!([{"mode":"h","file":"h"},{"mode":"g","badges":[{"file":"g1","gifts":1},{"file":"g5","gifts":100}]}]);
        let c = j!({"subscriber":[{"months":1,"file":"s1"},{"months":24,"file":"s24"},{"months":60,"file":"s60"}]});
        let m = Msg { sub: j!({"months":59,"badge":null}), gifter: j!({"months":221}), ..Default::default() };
        assert_eq!(badges(&m, "hv", &g, &c).iter().map(|b| b.file.as_str()).collect::<Vec<_>>(), ["h", "s24", "g5"]);
    }

    #[test]
    fn building_messages() {
        assert_eq!(build("#k", "hej", &[("label", "x".into()), ("+reply", "a;b c".into())], "i"), ["@label=x;+reply=a\\:b\\sc PRIVMSG #k :hej"]);
        let long = build("#k", &format!("{}\nb", "ą".repeat(300)), &[], "i");
        assert_eq!(long.first().unwrap(), "BATCH +i multiline #k");
        assert_eq!(long[long.len() - 2], "@batch=i PRIVMSG #k :b");
        assert!(long.iter().all(|l| l.len() < 510));
    }

    #[test]
    fn mention_borders() {
        assert!(mentions("siema Jarzyna, co tam", "jarzyna"));
        assert!(!mentions("jarzynas", "jarzyna"));
    }
}
