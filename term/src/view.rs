//! Wygląd: układ okna, wiadomości, karty, ankiety i okienka.

use ratatui::{
    buffer::CellDiffOption,
    layout::{Position, Rect, Size},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Clear, Paragraph, Widget},
    Frame,
};
use ratatui_image::{
    picker::ProtocolType,
    sliced::{SignedPosition, SlicedImage},
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::{
    app::{low, Act, App, Buf, Overlay, Step},
    images::Key,
    msg::{self, Media, Msg, Tok},
};

use zabancernik_core::api::STATIC;

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    bg: Color,
    fg: Color,
    dim: Color,
    link: Color,
    surface: Color,
    raised: Color,
    line: Color,
    accent: Color,
    good: Color,
    bad: Color,
    mention: Color,
    own: Color,
    hover: Color,
    bar: Color,
}

impl Theme {
    pub fn new(pref: &str, terminal_dark: Option<bool>) -> Self {
        let auto = pref == "auto";
        let dark = if auto { terminal_dark.unwrap_or(true) } else { pref == "dark" };
        let c = Color::Rgb;
        let mut t = if dark {
            Theme { dark, bg: c(18, 19, 23), fg: c(224, 226, 232), dim: c(128, 134, 150), link: c(96, 170, 255), surface: c(30, 32, 39), raised: c(43, 46, 56), line: c(58, 62, 74), accent: c(232, 144, 78), good: c(63, 184, 113), bad: c(240, 112, 106), mention: c(62, 46, 20), own: c(22, 34, 62), hover: c(34, 36, 43), bar: c(36, 74, 122) }
        } else {
            Theme { dark, bg: c(255, 255, 255), fg: c(28, 30, 36), dim: c(108, 114, 128), link: c(10, 90, 200), surface: c(243, 244, 247), raised: c(228, 231, 237), line: c(200, 204, 213), accent: c(184, 88, 24), good: c(30, 138, 76), bad: c(192, 48, 43), mention: c(255, 238, 204), own: c(224, 235, 255), hover: c(240, 242, 246), bar: c(190, 215, 248) }
        };
        if auto {
            t.bg = Color::Reset;
            t.fg = Color::Reset;
        }
        t
    }
    fn nick(&self, hex: &str) -> Color {
        msg::readable(hex, self.dark).map_or(self.fg, |(r, g, b)| Color::Rgb(r, g, b))
    }
}

/// Niebieski z pancerza na ikonie: nim są oznaczone własne wiadomości.
const BLUE: Color = Color::Rgb(37, 99, 235);

#[derive(Clone)]
enum Kind {
    Text(String, Style),
    /// Wiersz `row` obrazka; cały obrazek ma `key.h` wierszy.
    Img { key: Key, row: u16, alt: String },
}

#[derive(Clone)]
struct Piece {
    x: u16,
    w: u16,
    kind: Kind,
    act: Option<Act>,
}

#[derive(Clone, Default)]
pub struct Row {
    pieces: Vec<Piece>,
    fills: Vec<(u16, u16, Color)>,
    /// Dalszy ciąg zawiniętego wiersza i to, czym go skleić przy kopiowaniu.
    join: Option<&'static str>,
}

/// Wiersz czatu na ekranie, do kopiowania: kolumna, szerokość i tekst kawałków.
pub struct CopyLine {
    y: u16,
    join: Option<&'static str>,
    parts: Vec<(u16, u16, String, bool)>,
}

/// Od której do której kolumny sięga zaznaczenie w wierszu `y`.
fn span(y: u16, from: Position, to: Position) -> Option<(u16, u16)> {
    let (a, b) = if (to.y, to.x) < (from.y, from.x) { (to, from) } else { (from, to) };
    (a.y..=b.y).contains(&y).then(|| (if y == a.y { a.x } else { 0 }, if y == b.y { b.x } else { u16::MAX }))
}

/// Zaznaczony tekst. Emotki wracają do nazw, a zawinięte wiersze do jednego.
pub fn picked(lines: &[CopyLine], from: Position, to: Position) -> String {
    let mut out = String::new();
    for l in lines {
        let Some((lo, hi)) = span(l.y, from, to) else { continue };
        let (mut s, mut end) = (String::new(), None);
        for (x, w, text, whole) in &l.parts {
            if *x > hi || x + w <= lo {
                continue;
            }
            if end.is_some_and(|e| e < *x) {
                s.push(' ');
            }
            end = Some(x + w);
            let mut cx = *x;
            for c in text.chars() {
                if *whole || (cx >= lo && cx <= hi) {
                    s.push(c);
                }
                cx += c.width().unwrap_or(0) as u16;
            }
        }
        if s.trim().is_empty() {
            continue;
        }
        match l.join {
            Some(j) if !out.is_empty() => {
                if !j.is_empty() {
                    out.truncate(out.trim_end().len());
                }
                out += j;
            }
            _ => {
                out.truncate(out.trim_end().len());
                if !out.is_empty() {
                    out.push('\n');
                }
            }
        }
        out += &s;
    }
    out.trim().into()
}

/// Układa tekst i obrazki w wierszach o zadanej szerokości.
struct Flow {
    rows: Vec<Row>,
    x: u16,
    indent: u16,
    width: u16,
}

impl Flow {
    fn row(&mut self) -> &mut Row {
        if self.rows.is_empty() {
            self.rows.push(Row::default());
        }
        self.rows.last_mut().unwrap()
    }
    fn newline(&mut self) {
        self.row();
        self.rows.push(Row::default());
        self.x = self.indent;
    }
    fn wrap(&mut self, join: &'static str) {
        self.newline();
        self.row().join = Some(join);
    }
    fn put(&mut self, w: u16, kind: Kind, act: Option<Act>) {
        let x = self.x;
        self.row().pieces.push(Piece { x, w, kind, act });
        self.x += w;
    }
    fn text(&mut self, s: &str, st: Style, act: Option<Act>) {
        for (i, line) in s.split('\n').enumerate() {
            if i > 0 {
                self.newline();
            }
            for word in line.split_inclusive(' ') {
                let w = word.trim_end().width() as u16;
                if self.x > self.indent && self.x + w > self.width {
                    self.wrap(" ");
                }
                let mut part = String::new();
                let mut pw = 0;
                for c in word.chars() {
                    // Szerokość całości, bo złożone emoji są węższe niż suma znaków.
                    part.push(c);
                    let next = part.width() as u16;
                    if self.x + next > self.width {
                        part.pop();
                        if c == ' ' {
                            continue;
                        }
                        self.put(pw, Kind::Text(std::mem::take(&mut part), st), act.clone());
                        self.wrap("");
                        part.push(c);
                        pw = part.width() as u16;
                        continue;
                    }
                    pw = next;
                }
                if !part.is_empty() {
                    self.put(pw, Kind::Text(part, st), act.clone());
                }
            }
        }
    }
    fn img(&mut self, key: Key, alt: &str, act: Option<Act>) {
        if self.x > self.indent && self.x + key.w > self.width {
            self.wrap(" ");
        }
        self.put(key.w, Kind::Img { key, row: 0, alt: alt.into() }, act);
    }
    /// Blok obrazka od nowego wiersza `top` (indeks) w kolumnie `x`.
    fn block(&mut self, top: usize, x: u16, key: Key, alt: &str, act: Option<Act>) {
        for r in 0..key.h {
            while self.rows.len() <= top + r as usize {
                self.rows.push(Row::default());
            }
            self.rows[top + r as usize].pieces.push(Piece { x, w: key.w, kind: Kind::Img { key: key.clone(), row: r, alt: alt.into() }, act: act.clone() });
        }
    }
}

fn clip(s: &str, w: usize) -> String {
    if s.width() <= w {
        return s.into();
    }
    let (mut out, mut n) = (String::new(), 0);
    for c in s.chars() {
        n += c.width().unwrap_or(0);
        if n >= w {
            break;
        }
        out.push(c);
    }
    out + "…"
}

fn emote_key(file: &str) -> Key {
    Key { url: format!("{STATIC}/emoticons/{file}/2x"), w: 2, h: 1 }
}

fn size_label(n: u64) -> String {
    if n > 1 << 20 { format!("{:.1} MB", n as f64 / (1 << 20) as f64) } else { format!("{} kB", n.div_ceil(1024)) }
}

fn body(f: &mut Flow, a: &App, b: &Buf, m: &Msg, text: &str, base: Style, t: &Theme) {
    // Znak wariantu emoji terminale liczą różnie, a bez niego zostaje ten sam symbol.
    let toks = msg::tokenize(&text.replace('\u{fe0f}', ""), &b.emotes);
    // Same emotki pokazujemy większe, na dwóch wierszach.
    let only = toks.iter().all(|(k, f)| !f.spoiler() && match k { Tok::Emote { .. } => true, Tok::Text(s) => s.trim().is_empty(), _ => false });
    let count = toks.iter().filter(|x| matches!(x.0, Tok::Emote { .. })).count() as u16;
    if only && a.images.graphics && count > 0 && f.x + count * 5 < f.width && !m.notice {
        let top = f.rows.len() - 1;
        for (k, _) in toks {
            if let Tok::Emote { name, file } = k {
                f.block(top, f.x, Key { url: format!("{STATIC}/emoticons/{file}/2x"), w: 4, h: 2 }, &name, None);
                f.x += 5;
            }
        }
        return;
    }
    for (tok, fmt) in toks {
        let mut st = base;
        for (on, md) in [(fmt.bold, Modifier::BOLD), (fmt.italic, Modifier::ITALIC), (fmt.under, Modifier::UNDERLINED), (fmt.strike, Modifier::CROSSED_OUT)] {
            if on {
                st = st.add_modifier(md);
            }
        }
        if fmt.spoiler() && !m.spoiler_open {
            let w = match &tok {
                Tok::Text(s) | Tok::Link { url: s, .. } => s.width(),
                Tok::Emote { .. } => 2,
            };
            f.text(&"█".repeat(w.min(60)), Style::new().fg(t.line), Some(Act::Spoiler(m.id.clone())));
            continue;
        }
        match tok {
            Tok::Text(s) => f.text(&s, st, None),
            Tok::Link { url, .. } => {
                // Bardzo długie adresy skracamy; kliknięcie i tak otwiera pełny.
                let short = url.trim_start_matches("https://").trim_start_matches("http://");
                f.text(&clip(short, 70), st.fg(t.link).add_modifier(Modifier::UNDERLINED), Some(Act::Open(url.clone())));
            }
            Tok::Emote { name, file } if a.images.graphics && !a.images.failed(&emote_key(&file)) => f.img(emote_key(&file), &name, None),
            Tok::Emote { name, .. } => f.text(&name, st.fg(t.accent), None),
        }
    }
}

/// Tekst z emotkami w jednym wierszu, od kolumny `x`, najwyżej `room` kolumn. Zwraca też zajętą szerokość.
fn inline(a: &App, b: &Buf, text: &str, x: u16, room: u16, st: Style, act: &Option<Act>) -> (Vec<Piece>, u16) {
    let text = msg::plain(text).replace('\n', " ").replace('\u{fe0f}', "");
    let (mut out, mut used) = (Vec::new(), 0);
    for (tok, _) in msg::tokenize(&text, &b.emotes) {
        let left = room - used;
        if left < 2 {
            break;
        }
        let (w, kind) = match tok {
            Tok::Emote { name, file } if a.images.graphics => (2, Kind::Img { key: emote_key(&file), row: 0, alt: name }),
            Tok::Text(s) | Tok::Link { url: s, .. } | Tok::Emote { name: s, .. } => {
                let s = clip(&s, left as usize);
                (s.width() as u16, Kind::Text(s, st))
            }
        };
        out.push(Piece { x: x + used, w, kind, act: act.clone() });
        used += w;
    }
    (out, used)
}

fn clock(ms: i64, f: &str) -> String {
    chrono::DateTime::from_timestamp_millis(ms).map(|d| d.with_timezone(&chrono::Local).format(f).to_string()).unwrap_or_default()
}

fn layout(a: &App, b: &Buf, m: &Msg, prev: Option<&Msg>, width: u16, t: &Theme) -> Vec<Row> {
    let dim = Style::new().fg(t.dim);
    let gutter = if a.prefs.time { 6 } else { 0 };
    let mut f = Flow { rows: Vec::new(), x: gutter, indent: gutter, width: width.max(20) };
    if a.is_blocked(&m.nick) {
        return f.rows;
    }
    // Nowy dzień
    if !b.panel && m.time > 0 && prev.is_some_and(|p| p.time > 0 && clock(p.time, "%F") != clock(m.time, "%F")) {
        let label = format!(" {} ", clock(m.time, "%d.%m.%Y"));
        let side = (width as usize).saturating_sub(label.width() + 2) / 2;
        f.x = 1;
        f.text(&format!("{}{label}{}", "─".repeat(side), "─".repeat(side)), Style::new().fg(t.line), None);
        f.newline();
    }
    // Kreska oddziela to, co przyszło pod nieobecność.
    let fresh = !b.panel && !a.is_me(&m.nick) && b.seen.is_some() && prev.map(|p| &p.id) == b.seen.as_ref();
    if fresh {
        let side = (width as usize).saturating_sub(8) / 2;
        f.x = 1;
        f.text(&format!("{} nowe {}", "─".repeat(side), "─".repeat(side)), Style::new().fg(t.accent), None);
        f.newline();
    }
    let stamp = |f: &mut Flow| {
        if gutter > 0 {
            f.x = 0;
            f.put(6, Kind::Text(format!("{} ", clock(m.time, "%H:%M")), dim), None);
        }
    };
    if m.system {
        if m.time > 0 {
            stamp(&mut f);
        }
        f.text(&m.text, Style::new().fg(if m.error { t.bad } else { t.dim }).add_modifier(Modifier::ITALIC), None);
        return f.rows;
    }
    if m.notice {
        stamp(&mut f);
        f.text("◈ ", Style::new().fg(t.accent), None);
        body(&mut f, a, b, m, &m.text, Style::new().fg(t.accent), t);
        return f.rows;
    }
    if let Some(q) = &m.quote {
        let act = Some(Act::Jump(q.id.clone()));
        f.text("╭ ", Style::new().fg(t.line), act.clone());
        f.text(&q.nick, dim.add_modifier(Modifier::BOLD), act.clone());
        f.text(": ", dim, act.clone());
        let text = if q.text.is_empty() { q.hint.to_string() } else { q.text.clone() };
        let (x, room) = (f.x, f.width.saturating_sub(f.x + 1));
        let (pieces, _) = inline(a, b, &text, x, room, dim, &act);
        f.row().pieces.extend(pieces);
        f.newline();
    }
    let cont = !b.panel && !fresh && m.quote.is_none() && prev.is_some_and(|p| !p.system && !p.notice && p.nick == m.nick && m.time - p.time < 300_000);
    stamp(&mut f);
    if b.panel {
        f.text(&format!("{} ", clock(m.time, "%d.%m")), dim, None);
    }
    let s = m.score();
    if s != 0 {
        let st = Style::new().bg(if s > 0 { t.good } else { t.bad }).fg(Color::Rgb(255, 255, 255)).add_modifier(Modifier::BOLD);
        f.text(&format!(" {s} "), st, None);
        f.text(" ", dim, None);
    }
    let action = m.action();
    if cont {
        f.text("› ", Style::new().fg(t.line), None);
    } else {
        let live = b.users.get(&low(&m.nick)).map(|u| u.modes.as_str()).unwrap_or("");
        let modes = if m.modes.is_empty() { live } else { &m.modes };
        for x in msg::badges(m, modes, &a.badges, &b.badges) {
            if a.images.graphics {
                f.img(Key { url: format!("{STATIC}/badges/{}/2x", x.file), w: 2, h: 1 }, x.glyph, None);
                f.x += 1;
            } else {
                f.text(&format!("{} ", x.glyph), Style::new().fg(t.accent), None);
            }
        }
        let who = Some(Act::UserMenu(m.nick.clone(), m.uid));
        if a.is_me(&m.nick) {
            f.text(&format!(" {} ", m.nick), Style::new().bg(BLUE).fg(Color::Rgb(255, 255, 255)).add_modifier(Modifier::BOLD), who);
            f.text(" ", dim, None);
        } else {
            f.text(&m.nick, Style::new().fg(t.nick(&m.color)).add_modifier(Modifier::BOLD), who);
            f.text(if action.is_some() { " " } else { ": " }, dim, None);
        }
    }
    if let Some(by) = &m.removed_by {
        f.text(&format!("usunięta przez {by}"), dim.add_modifier(Modifier::ITALIC), None);
        return f.rows;
    }
    let base = if action.is_some() { Style::new().fg(t.fg).add_modifier(Modifier::ITALIC) } else { Style::new().fg(t.fg) };
    body(&mut f, a, b, m, action.unwrap_or(&m.text).trim_end(), base, t);
    if m.poll.is_object() {
        poll(&mut f, a, b, m, t);
    }
    if a.prefs.media {
        for x in msg::media(m, &a.titles) {
            media(&mut f, a, m, x, t);
        }
    }
    f.rows
}

fn poll(f: &mut Flow, a: &App, b: &Buf, m: &Msg, t: &Theme) {
    let p = &m.poll;
    let opts: Vec<_> = p["options"].as_array().into_iter().flatten().collect();
    let closed = msg::closes_at(&p["closes_at"]).is_some_and(|c| c <= chrono::Utc::now().timestamp_millis());
    let mine = opts.iter().any(|o| o["is_selected"] == true);
    let total = opts.iter().filter_map(|o| o["votes"].as_u64()).sum::<u64>().max(1);
    let (x, w) = (f.indent, (f.width - f.indent).min(58));
    let line = |f: &mut Flow, mark: &str, text: &str, right: String, st: Style, fills: Vec<(u16, u16, Color)>, act: Option<Act>| {
        let rw = right.width() as u16;
        let (mut pieces, used) = inline(a, b, text, x + 3, w.saturating_sub(rw + 5), st, &act);
        pieces.push(Piece { x: x + 1, w: 1, kind: Kind::Text(mark.into(), st), act: act.clone() });
        // Pusty środek też ma reagować na kliknięcie.
        let gap = w.saturating_sub(used + rw + 4);
        pieces.push(Piece { x: x + 3 + used, w: gap, kind: Kind::Text(String::new(), st), act: act.clone() });
        pieces.push(Piece { x: x + w - 1 - rw, w: rw, kind: Kind::Text(right, Style::new().fg(t.dim)), act });
        f.rows.push(Row { join: None, fills, pieces });
    };
    let count = p["total_votes"].as_u64().unwrap_or(0);
    let bold = Style::new().fg(t.fg).add_modifier(Modifier::BOLD);
    line(f, "▣", p["question"].as_str().filter(|q| !q.is_empty()).unwrap_or("Ankieta"), format!("{}głosów: {count}", if closed { "koniec · " } else { "" }), bold, vec![(x, w, t.surface)], None);
    for o in opts {
        let label = msg::plain(o["label"].as_str().unwrap_or(""));
        let on = o["is_selected"] == true;
        let mut fills = vec![(x, w, t.surface)];
        let right = match o["votes"].as_u64() {
            Some(v) => {
                let pct = (v * 200 + total) / (total * 2);
                fills.push((x, (w as u64 * pct / 100) as u16, t.bar));
                format!("{pct}% ({v})")
            }
            None => "wynik po głosie".into(),
        };
        let act = (!closed && !mine)
            .then(|| o["id"].as_i64())
            .flatten()
            .map(|option| Act::Confirm(format!("Zagłosować na „{}”?", clip(&label, 40)), Box::new(Act::PollVote { id: m.id.clone(), option })));
        line(f, if on { "◉" } else { "○" }, &label, right, if on { bold } else { Style::new().fg(t.fg) }, fills, act);
    }
    f.rows.push(Row::default());
}

fn media(f: &mut Flow, a: &App, m: &Msg, x: Media, t: &Theme) {
    let left = f.indent;
    let room = f.width - left;
    match x {
        Media::Spoiler => {
            f.newline();
            f.text("▓▓ Spoiler: kliknij, aby pokazać ▓▓", Style::new().fg(t.dim).bg(t.surface), Some(Act::Spoiler(m.id.clone())));
        }
        Media::File { name, size, url } => {
            f.newline();
            f.text(&format!("▤ {name} ({}) ↗", size_label(size)), Style::new().fg(t.link), Some(Act::Open(url)));
        }
        Media::Image { src, open, w, h, name } => {
            let s = a.images.fit(w, h, Size::new(room.min(44), 12), a.prefs.pics);
            let key = Key { url: src.clone(), w: s.width, h: s.height };
            if a.images.failed(&key) {
                f.newline();
                f.text("▣ obrazek niedostępny, otwórz w przeglądarce ↗", Style::new().fg(t.dim), Some(Act::Open(open)));
                return;
            }
            let top = f.rows.len();
            f.block(top, left, key, if name.is_empty() { "obrazek" } else { &name }, Some(Act::View { src, open }));
            f.rows.push(Row::default());
        }
        Media::Card { site, title, desc, url, color, thumb, video } => {
            let w = room.min(72);
            let act = Act::Open(url.clone());
            let stripe = msg::readable(&color, t.dark).map_or(if video { t.bad } else { t.link }, |(r, g, b)| Color::Rgb(r, g, b));
            let max = if video { Size::new(30, 8) } else { Size::new(20, 5) };
            let key = thumb.filter(|_| w >= 40).map(|(u, tw, th)| {
                let s = a.images.fit(tw, th, max, if video { a.prefs.pics } else { 100 });
                Key { url: u, w: s.width, h: s.height }
            });
            let key = key.filter(|k| !a.images.failed(k));
            let tw = key.as_ref().map_or(0, |k| k.w + 2);
            // Tekst po lewej, miniatura po prawej, jak na stronie.
            let mut c = Flow { rows: vec![Row::default()], x: left + 2, indent: left + 2, width: left + w - 1 - tw };
            let site = if site.is_empty() { url::Url::parse(&url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default() } else { site };
            c.text(&clip(&site, (c.width - c.indent) as usize), Style::new().fg(t.dim), Some(act.clone()));
            c.newline();
            c.text(&clip(&title, (c.width - c.indent) as usize * 2 - 4), Style::new().fg(t.link).add_modifier(Modifier::BOLD), Some(act.clone()));
            if !desc.is_empty() {
                c.newline();
                c.text(&clip(&desc.replace('\n', " "), (c.width - c.indent) as usize * 3 - 6), Style::new().fg(t.fg), Some(act.clone()));
            }
            if video {
                c.newline();
                c.text("▶ Otwórz w przeglądarce", Style::new().fg(t.accent).add_modifier(Modifier::BOLD), Some(act.clone()));
            }
            if let Some(k) = key {
                let x = left + w - 1 - k.w;
                c.block(0, x, k, "miniatura", Some(act));
            }
            for r in &mut c.rows {
                r.fills.push((left, w, t.surface));
                r.pieces.push(Piece { x: left, w: 1, kind: Kind::Text("▌".into(), Style::new().fg(stripe)), act: None });
            }
            f.rows.append(&mut c.rows);
            f.rows.push(Row::default());
        }
    }
}

// ---------- Okno ----------

struct Ui<'a, 'b> {
    f: &'a mut Frame<'b>,
    t: Theme,
    zones: Vec<(Rect, Act)>,
    spots: Vec<(Rect, String)>,
    animated: bool,
    drawn: Vec<Rect>,
}

impl Ui<'_, '_> {
    fn text(&mut self, x: u16, y: u16, s: &str, st: Style, act: Option<Act>) -> u16 {
        let area = self.f.area();
        if y >= area.bottom() || x >= area.right() {
            return 0;
        }
        let w = (s.width() as u16).min(area.right() - x);
        self.f.buffer_mut().set_stringn(x, y, s, w as usize, st);
        if let Some(a) = act {
            self.zones.push((Rect::new(x, y, w, 1), a));
        }
        w
    }
    fn fill(&mut self, r: Rect, c: Color) {
        let r = r.intersection(self.f.area());
        self.f.buffer_mut().set_style(r, Style::new().bg(c));
    }
    fn image(&mut self, a: &mut App, area: Rect, x: i16, y: i16, key: &Key, alt: &str) {
        self.animated |= a.images.animated(key);
        let t = self.t;
        let seen = Rect::new(area.x + x.max(0) as u16, area.y + y.max(0) as u16, key.w, (key.h as i16 + y.min(0)).max(0) as u16).intersection(area);
        match a.images.frame(key) {
            Ok(p) => {
                SlicedImage::new(p, SignedPosition { x, y }).render(area, self.f.buffer_mut());
                self.drawn.push(seen);
            }
            Err(failed) if key.h > 1 => {
                self.fill(seen, t.raised);
                let s = clip(if failed { "niedostępny" } else { alt }, seen.width as usize);
                self.text(seen.x, seen.y + seen.height / 2, &s, Style::new().fg(t.dim).bg(t.raised), None);
            }
            Err(_) => {
                self.text(seen.x, seen.y, &alt.chars().take(1).collect::<String>(), Style::new().fg(t.dim), None);
            }
        }
    }
    /// Okienko na środku; kliknięcie w tło je zamyka.
    fn popup(&mut self, title: &str, w: u16, h: u16) -> Rect {
        let s = self.f.area();
        let (w, h) = (w.min(s.width), h.min(s.height));
        let r = Rect::new((s.width - w) / 2, (s.height - h) / 2, w, h);
        self.zones.push((s, Act::Close));
        self.zones.push((r, Act::Nothing));
        let t = self.t;
        self.f.render_widget(Clear, r);
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(t.accent))
            .style(Style::new().bg(t.surface).fg(t.fg))
            .title(Span::styled(format!(" {} ", clip(title, w.saturating_sub(6) as usize)), Style::new().add_modifier(Modifier::BOLD)));
        let inner = block.inner(r);
        self.f.render_widget(block, r);
        inner
    }
}

/// Rysuje całość. Zwraca, czy na ekranie coś się rusza.
pub fn draw(f: &mut Frame, a: &mut App) -> bool {
    let t = Theme::new(&a.prefs.theme, a.images.dark);
    let s = f.area();
    f.buffer_mut().set_style(s, Style::new().bg(t.bg).fg(t.fg));
    let mut ui = Ui { f, t, zones: Vec::new(), spots: Vec::new(), animated: false, drawn: Vec::new() };
    if s.width < 30 || s.height < 8 {
        ui.text(0, 0, "Powiększ okno", Style::new(), None);
        a.zones.clear();
        return false;
    }
    header(&mut ui, a, Rect::new(0, 0, s.width, 1));
    let mut top = 1;
    if a.update.is_some() {
        update_bar(&mut ui, a, top, s.width);
        top += 1;
    }
    if a.images.old && !a.prefs.old_ok {
        old_bar(&mut ui, top, s.width);
        top += 1;
    }
    if a.panel.is_some() {
        panel_bar(&mut ui, a, top, s.width);
        top += 1;
    } else if !a.pins_hidden() {
        pin_bar(&mut ui, a, top, s.width);
        top += 1;
    }
    let bottom = composer(&mut ui, a, s);
    let side = if a.prefs.users && a.bufs[a.cur].channel && s.width >= 90 { 24 } else { 0 };
    let mut main = Rect::new(0, top, s.width - side, bottom.saturating_sub(top));
    if a.panel.as_ref().is_some_and(|p| p.pages > 1) && main.height > 3 {
        main.height -= 1;
        pager(&mut ui, a, Rect::new(0, main.bottom(), main.width, 1));
    }
    chat(&mut ui, a, main);
    a.side = Rect::ZERO;
    if side > 0 {
        users(&mut ui, a, Rect::new(s.width - side, top, side, main.height));
    }
    completion(&mut ui, a, bottom);
    overlay(&mut ui, a);
    let (zones, spots, animated, drawn) = (ui.zones, ui.spots, ui.animated, ui.drawn);
    if a.images.old {
        for c in &mut f.buffer_mut().content {
            if let Some(s) = plain_symbol(c.symbol()) {
                c.set_symbol(s);
            }
        }
    }
    if a.images.picker.protocol_type() == ProtocolType::Sixel {
        // Sixel zostawia piksele na ekranie, więc miejsca po obrazkach trzeba przepisać.
        for p in a.drawn.iter().flat_map(|r| Rect { width: r.width + r.width / 10 + 1, height: r.height + 1, ..*r }.intersection(s).positions()) {
            if !drawn.iter().any(|d| d.contains(p)) {
                f.buffer_mut()[p].set_diff_option(CellDiffOption::AlwaysUpdate);
            }
        }
    }
    a.drawn = drawn;
    a.zones = zones;
    a.spots = spots;
    animated
}

fn header(ui: &mut Ui, a: &App, r: Rect) {
    let t = ui.t;
    ui.fill(r, t.surface);
    let on = Style::new().bg(t.surface);
    let mut x = 1 + ui.text(1, 0, "●", on.fg(if a.status.is_ok() { t.good } else { t.bad }), None) + 1;
    for (i, b) in a.bufs.iter().enumerate() {
        let act = Some(Act::Buffer(b.name.clone()));
        let st = if i == a.cur { Style::new().bg(t.accent).fg(Color::Rgb(255, 255, 255)).add_modifier(Modifier::BOLD) } else { on.fg(if b.unread > 0 { t.fg } else { t.dim }) };
        x += ui.text(x, 0, &format!(" {} ", b.name), st, act.clone());
        if b.unread > 0 {
            let st = if b.hit { Style::new().bg(t.bad).fg(Color::Rgb(255, 255, 255)) } else { on.fg(t.accent) };
            x += ui.text(x, 0, &format!(" {} ", b.unread), st, act);
        }
        x += 1;
    }
    x += ui.text(x, 0, " + ", on.fg(t.dim), Some(Act::Buffer(String::new())));
    let who = match &a.status {
        Err(e) => e.clone(),
        Ok(()) if a.guest() => "Zaloguj się".into(),
        Ok(()) if a.me == "Guest" => "loguję…".into(),
        Ok(()) => a.me.clone(),
    };
    let act = if a.guest() { Act::Login } else { Act::Settings };
    let mut right = r.width;
    let mut put = |ui: &mut Ui, s: String, st: Style, act: Act| {
        let w = s.width() as u16;
        if right > x + w {
            right -= w;
            ui.text(right, 0, &s, st, Some(act));
        }
    };
    put(ui, " ≡ ".into(), on.fg(t.fg), Act::Settings);
    put(ui, format!(" {} ", clip(&who, 40)), on.fg(if a.status.is_ok() { t.accent } else { t.bad }).add_modifier(Modifier::BOLD), act);
    put(ui, format!(" {} osób ", a.bufs[a.cur].users.keys().filter(|k| *k != "guest").count()), on.fg(t.dim), Act::Users);
    put(ui, if r.width >= 100 { " ▲ Parzące wiadomości " } else { " ▲ Parzące " }.into(), on.fg(t.accent), Act::Hot);
}

fn panel_bar(ui: &mut Ui, a: &App, y: u16, w: u16) {
    let t = ui.t;
    let p = a.panel.as_ref().unwrap();
    ui.fill(Rect::new(0, y, w, 1), t.raised);
    let st = Style::new().bg(t.raised);
    let mut x = 1 + ui.text(1, y, &p.name, st.fg(t.fg).add_modifier(Modifier::BOLD), None) + 2;
    if p.page > 0 {
        x += ui.text(x, y, &format!("[ {} h ▾ ]", a.prefs.hot_range), st.fg(t.link), Some(Act::HotRange(0))) + 1;
        x += ui.text(x, y, if a.prefs.hot_polls { "[ Ukryj ankiety ]" } else { "[ Pokaż ankiety ]" }, st.fg(t.link), Some(Act::HotPolls)) + 1;
    }
    let close = "✕ Esc: wróć ";
    let cw = close.width() as u16;
    if w > x + cw {
        ui.text(w - cw, y, close, st.fg(t.dim), Some(Act::Close));
    }
}

/// Strony jak na stronie: poprzednia, numery, następna.
fn pager(ui: &mut Ui, a: &App, r: Rect) {
    let t = ui.t;
    let p = a.panel.as_ref().unwrap();
    let st = Style::new().bg(t.surface);
    let wide = r.width >= 70;
    let mut parts: Vec<(String, Style, Option<Act>)> = Vec::new();
    let step = |on: bool| if on { st.fg(t.link) } else { st.fg(t.line) };
    parts.push((if wide { " ‹ Poprzednia " } else { " ‹ " }.into(), step(p.page > 1), (p.page > 1).then(|| Act::HotPage(p.page - 1))));
    for n in zabancernik_core::pager(p.page, p.pages) {
        parts.push(match n {
            None => (" … ".into(), st.fg(t.dim), None),
            Some(n) if n == p.page => (format!(" {n} "), Style::new().bg(t.accent).fg(Color::Rgb(255, 255, 255)).add_modifier(Modifier::BOLD), None),
            Some(n) => (format!(" {n} "), st.fg(t.link), Some(Act::HotPage(n))),
        });
    }
    let more = p.page < p.pages;
    parts.push((if wide { " Następna › " } else { " › " }.into(), step(more), more.then(|| Act::HotPage(p.page + 1))));
    ui.fill(r, t.surface);
    let w: usize = parts.iter().map(|x| x.0.width()).sum();
    let mut x = r.x + r.width.saturating_sub(w as u16) / 2;
    for (s, st, act) in parts {
        x += ui.text(x, r.y, &s, st, act);
    }
}

/// Pasek w pełnym kolorze, żeby nie zginął wśród wiadomości.
fn update_bar(ui: &mut Ui, a: &App, y: u16, w: u16) {
    let t = ui.t;
    let u = a.update.as_ref().unwrap();
    let white = Color::Rgb(255, 255, 255);
    let st = Style::new().bg(t.accent).fg(white).add_modifier(Modifier::BOLD);
    ui.fill(Rect::new(0, y, w, 1), t.accent);
    let mut x = 1 + ui.text(1, y, &clip(&format!("★ NOWA WERSJA {}", u.version), w.saturating_sub(6) as usize), st, None) + 2;
    let (label, style, act) = match u.step {
        Step::Ready => (" Zaktualizuj ", Style::new().bg(white).fg(Color::Rgb(0, 0, 0)).add_modifier(Modifier::BOLD), Some(Act::Update)),
        Step::Loading => ("Pobieram…", st, None),
        Step::Done => ("Gotowe! Zamknij czat (Ctrl+C) i uruchom ponownie", st, None),
    };
    let room = |x: u16| w.saturating_sub(x + 5) as usize;
    if room(x) > 12 {
        x += ui.text(x, y, &clip(label, room(x)), style, act) + 2;
    }
    if u.step == Step::Ready && room(x) > 12 {
        ui.text(x, y, "co nowego ↗", st, Some(Act::Open(u.url.clone())));
    }
    ui.text(w - 3, y, "✕ ", st, Some(Act::HideUpdate));
}

/// Stare okno konsoli nie pokaże obrazków, więc podpowiadamy lepsze.
fn old_bar(ui: &mut Ui, y: u16, w: u16) {
    let white = Color::Rgb(255, 255, 255);
    let st = Style::new().bg(BLUE).fg(white);
    ui.fill(Rect::new(0, y, w, 1), BLUE);
    let button = " Otwórz w Windows Terminalu ";
    let bw = button.width() as u16;
    let mut x = 1;
    if w > bw + 50 {
        x += ui.text(x, y, "To okno nie pokazuje obrazków i emotek.", st, None) + 2;
    }
    ui.text(x, y, &clip(button, w.saturating_sub(x + 5) as usize), Style::new().bg(white).fg(Color::Rgb(0, 0, 0)).add_modifier(Modifier::BOLD), Some(Act::OpenTerminal));
    ui.text(w - 3, y, "✕ ", st, Some(Act::HideOld));
}

/// Zamienniki znaków, których nie ma w czcionce starego okna konsoli (Consolas).
fn plain_symbol(s: &str) -> Option<&'static str> {
    Some(match s {
        "↗" => "→",
        "▣" => "■",
        "✕" => "×",
        "↩" => "«",
        "★" => "*",
        "◆" | "◈" => "♦",
        "▤" => "≡",
        "✚" => "+",
        "✓" => "√",
        "◐" => "○",
        "◉" => "●",
        "▾" => "▼",
        "▶" => "►",
        "⌕" => "»",
        "⋯" => "…",
        _ => return None,
    })
}

fn pin_bar(ui: &mut Ui, a: &App, y: u16, w: u16) {
    let t = ui.t;
    let b = &a.bufs[a.cur];
    let m = &b.pins[0];
    ui.fill(Rect::new(0, y, w, 1), t.raised);
    let st = Style::new().bg(t.raised);
    let more = if b.pins.len() > 1 { format!(" (+{})", b.pins.len() - 1) } else { String::new() };
    let text = if m.text.is_empty() { "[obrazek lub ankieta]".into() } else { msg::plain(&m.text).replace('\n', " ") };
    ui.text(1, y, &clip(&format!("◆ {}: {text}{more}", m.nick), w.saturating_sub(6) as usize), st.fg(t.accent), Some(Act::Pins));
    ui.text(w - 3, y, "✕ ", st.fg(t.dim), Some(Act::HidePins));
}

/// Pole pisania; zwraca wiersz, na którym kończy się czat.
fn composer(ui: &mut Ui, a: &App, s: Rect) -> u16 {
    let t = ui.t;
    let inner = s.width - 4;
    // Zawijanie znak po znaku, żeby kursor zawsze trafiał we właściwe miejsce.
    let (mut lines, mut x, mut caret) = (vec![String::new()], 0u16, (0u16, 0usize));
    for (i, c) in a.input.char_indices() {
        let w = c.width().unwrap_or(0) as u16;
        if c != '\n' && x + w > inner {
            lines.push(String::new());
            x = 0;
        }
        if i == a.caret {
            caret = (x, lines.len() - 1);
        }
        if c == '\n' {
            lines.push(String::new());
            x = 0;
        } else {
            lines.last_mut().unwrap().push(c);
            x += w;
        }
    }
    if a.caret == a.input.len() {
        if x >= inner {
            lines.push(String::new());
            x = 0;
        }
        caret = (x, lines.len() - 1);
    }
    let rows = lines.len().min(5);
    let skip = (caret.1 + 1).saturating_sub(rows);
    let h = rows as u16 + 2;
    let y = s.height - h - 1;
    let mut top = y;
    if !a.files.is_empty() {
        top -= 1;
        let names: Vec<_> = a.files.iter().map(|f| format!("▣ {} ({})", f.0, size_label(f.2.len() as u64))).collect();
        ui.text(1, top, &format!("{}  ·  Enter wysyła, Esc usuwa", names.join("  ")), Style::new().fg(t.accent), None);
    }
    if let Some((_, nick, text)) = &a.reply {
        top -= 1;
        ui.text(1, top, &clip(&format!("↩ {nick}: {}  (Esc anuluje)", clip(&text.replace('\n', " "), 60)), s.width as usize - 2), Style::new().fg(t.accent), None);
    }
    let focus = a.overlay.is_none();
    let block = Block::bordered().border_type(BorderType::Rounded).border_style(Style::new().fg(if focus { t.accent } else { t.line }));
    ui.f.render_widget(block, Rect::new(0, y, s.width, h));
    if a.input.is_empty() {
        let hint = if a.sending { "Wysyłam plik…".into() } else if a.guest() { "Czytasz jako gość. Zaloguj się, żeby pisać".to_string() } else { format!("Napisz na {}…", a.bufs[a.cur].name) };
        ui.text(2, y + 1, &clip(&hint, inner as usize), Style::new().fg(t.dim), None);
    }
    for (i, l) in lines.iter().skip(skip).take(rows).enumerate() {
        ui.text(2, y + 1 + i as u16, l, Style::new().fg(t.fg), None);
    }
    if focus {
        ui.f.set_cursor_position(Position::new(2 + caret.0, y + 1 + (caret.1 - skip) as u16));
    }
    let mut x = 1;
    for (l, act) in [("☺ Emotki", Act::EmotePicker), ("⌕ Szukaj", Act::Find), ("▣ Obrazek", Act::Attach), ("▤ Ankieta", Act::NewPoll), ("F1 Pomoc", Act::Help)] {
        x += ui.text(x, s.height - 1, l, Style::new().fg(t.dim), Some(act)) + 3;
    }
    if a.copied > 0 {
        let (w, y) = (s.width, s.height - 1);
        let s = " ✓ Skopiowano ";
        ui.text((w).saturating_sub(s.width() as u16 + 1), y, s, Style::new().bg(t.accent).fg(Color::Rgb(255, 255, 255)).add_modifier(Modifier::BOLD), None);
    }
    top
}

fn chat(ui: &mut Ui, a: &mut App, r: Rect) {
    let t = ui.t;
    a.page = r.height.saturating_sub(2).max(1) as usize;
    // Zostaje odstęp po bokach, żeby tekst nie kleił się do krawędzi.
    let inner = Rect::new(r.x + 1, r.y, r.width.saturating_sub(2), r.height);
    let width = inner.width;
    a.chat = r;
    a.lines.clear();
    let mut keep = None;
    if a.wide != width {
        // Inna szerokość: wiersze układamy od nowa, ale na dole zostaje ta sama wiadomość.
        a.wide = width;
        let b = a.shown();
        let mut left = b.offset;
        for (i, x) in b.items.iter().enumerate().rev().filter(|_| b.offset > 0) {
            let n = x.rows.as_ref().map_or(0, Vec::len);
            if left < n {
                keep = Some((i, left));
                break;
            }
            left -= n;
        }
        a.bufs.iter_mut().chain(a.panel.as_mut()).for_each(|b| b.redo());
    }
    // Wyjmujemy listę na czas rysowania, bo układ potrzebuje też reszty stanu.
    let in_panel = a.panel.is_some();
    let mut items = std::mem::take(&mut a.shown_mut().items);
    let rows_of = |a: &App, items: &mut Vec<crate::app::Item>, i: usize| -> usize {
        if items[i].rows.is_none() {
            let prev = items[..i].iter().rev().find(|x| !a.is_blocked(&x.m.nick)).map(|x| &x.m);
            let rows = layout(a, a.shown(), &items[i].m, prev, width, &t);
            items[i].rows = Some(rows);
        }
        items[i].rows.as_ref().unwrap().len()
    };
    let h = r.height as isize;
    let grown = std::mem::take(&mut a.shown_mut().grown);
    if let Some((i, left)) = keep {
        let below: usize = (i + 1..items.len()).map(|k| rows_of(a, &mut items, k)).sum();
        a.shown_mut().offset = below + left.min(rows_of(a, &mut items, i).saturating_sub(1));
    } else if grown > 0 && a.shown().offset > 0 {
        let more: usize = (items.len().saturating_sub(grown)..items.len()).map(|k| rows_of(a, &mut items, k)).sum();
        a.shown_mut().offset += more;
    }
    // Wybrana wiadomość ma być na ekranie.
    if let Some(i) = a.sel.as_ref().and_then(|s| items.iter().rposition(|x| x.m.id == *s)) {
        let below: usize = (i + 1..items.len()).map(|k| rows_of(a, &mut items, k)).sum();
        let own = rows_of(a, &mut items, i);
        let b = a.shown_mut();
        if below < b.offset {
            b.offset = below;
        } else if below + own > b.offset + h as usize {
            b.offset = (below + own).saturating_sub(h as usize).min(below);
        }
    }
    let mut placed: Vec<(usize, isize)> = Vec::new();
    for pass in 0..2 {
        placed.clear();
        // Panel czytamy od góry, czat od dołu.
        let offset = a.shown().offset;
        let mut y = h + offset as isize;
        let mut i = items.len();
        while i > 0 && y > 0 {
            i -= 1;
            y -= rows_of(a, &mut items, i) as isize;
            placed.push((i, y));
        }
        let b = a.shown_mut();
        b.at_top = i == 0 && y >= 0;
        if i == 0 && y > 0 && offset > 0 && pass == 0 {
            b.offset = offset.saturating_sub(y as usize);
            continue;
        }
        if i == 0 && y > 0 && in_panel {
            // Krótka lista: przy górnej krawędzi zamiast na dole.
            placed.iter_mut().for_each(|p| p.1 -= y);
        }
        break;
    }
    if items.is_empty() {
        let s = if in_panel { if a.shown().page > 0 && a.shown().pages == 0 { "Wczytuję…" } else { "Nic tu nie ma" } } else if a.status.is_ok() { "Wczytuję rozmowę…" } else { "Łączę z czatem…" };
        ui.text(inner.x + (width.saturating_sub(s.width() as u16)) / 2, r.y + r.height / 2, s, Style::new().fg(t.dim), None);
    }
    for (i, y) in placed {
        let x = &items[i];
        let rows = x.rows.as_ref().unwrap();
        let (from, to) = (y.max(0), (y + rows.len() as isize).min(h));
        if from >= to {
            continue;
        }
        let area = Rect::new(r.x, r.y + from as u16, r.width, (to - from) as u16);
        let picked = a.sel.as_ref() == Some(&x.m.id);
        let active = picked || a.hover.as_ref() == Some(&x.m.id);
        let mine = !x.m.system && a.is_me(&x.m.nick);
        if x.m.mention {
            ui.fill(area, t.mention);
        } else if mine {
            ui.fill(area, t.own);
        } else if active && !x.m.system {
            ui.fill(area, t.hover);
        }
        if picked || mine {
            for yy in area.y..area.bottom() {
                ui.text(r.x, yy, "▎", Style::new().fg(if picked { t.accent } else { BLUE }), None);
            }
        }
        if !x.m.system {
            ui.spots.push((area, x.m.id.clone()));
        }
        for n in from..to {
            let row = &rows[(n - y) as usize];
            let sy = r.y + n as u16;
            if a.drag.is_some() {
                let parts = row.pieces.iter().filter_map(|p| match &p.kind {
                    Kind::Text(s, _) => Some((inner.x + p.x, p.w, s.clone(), false)),
                    Kind::Img { key, alt, .. } => (key.h == 1 && !key.url.contains("/badges/")).then(|| (inner.x + p.x, p.w, alt.clone(), true)),
                });
                a.lines.push(CopyLine { y: sy, join: row.join, parts: parts.collect() });
            }
            for (fx, fw, c) in &row.fills {
                ui.fill(Rect::new(inner.x + fx, sy, (*fw).min(width.saturating_sub(*fx)), 1), *c);
            }
            for p in &row.pieces {
                if let Some(act) = &p.act {
                    ui.zones.push((Rect::new(inner.x + p.x, sy, p.w, 1), act.clone()));
                }
                match &p.kind {
                    Kind::Text(s, st) => {
                        ui.text(inner.x + p.x, sy, s, *st, None);
                    }
                    // Obrazek rysujemy raz, od pierwszego widocznego wiersza.
                    Kind::Img { key, row, alt } if *row == 0 || n == from => {
                        ui.image(a, inner, p.x as i16, (n - *row as isize) as i16, key, alt);
                    }
                    Kind::Img { .. } => {}
                }
            }
        }
        if active && !x.m.system && !x.m.notice {
            let id = &x.m.id;
            let mut tools = vec![(" ↩ ", Act::Reply(id.clone())), (" ⋯ ", Act::MsgMenu(id.clone()))];
            if !a.is_me(&x.m.nick) {
                tools.splice(0..0, [(" + ", Act::Vote(id.clone(), 1)), (" − ", Act::Vote(id.clone(), -1))]);
            }
            let w: u16 = tools.iter().map(|x| x.0.width() as u16).sum();
            let mut tx = r.right().saturating_sub(w + 1);
            for (l, act) in tools {
                tx += ui.text(tx, area.y, l, Style::new().bg(t.raised).fg(t.fg).add_modifier(Modifier::BOLD), Some(act));
            }
        }
    }
    a.shown_mut().items = items;
    a.lines.sort_by_key(|l| l.y);
    if let Some(d) = a.drag.as_ref().filter(|d| d.moved) {
        for y in inner.y..inner.bottom() {
            let Some((lo, hi)) = span(y, d.from, d.to) else { continue };
            for x in lo.max(inner.x)..=hi.min(inner.right().saturating_sub(1)) {
                if !ui.drawn.iter().any(|i| i.contains(Position::new(x, y))) {
                    ui.f.buffer_mut()[(x, y)].set_bg(t.accent).set_fg(Color::Rgb(255, 255, 255));
                }
            }
        }
    }
    let b = a.shown();
    if b.offset > 0 {
        let s = if b.unread > 0 { format!(" ↓ Nowe wiadomości: {} ", b.unread) } else if in_panel { " ↓ Dalej ".into() } else { " ↓ Najnowsze ".into() };
        let w = s.width() as u16;
        ui.text(r.right().saturating_sub(w + 2), r.bottom() - 1, &s, Style::new().bg(t.accent).fg(Color::Rgb(255, 255, 255)).add_modifier(Modifier::BOLD), Some(Act::Latest));
    }
}

fn users(ui: &mut Ui, a: &mut App, r: Rect) {
    let t = ui.t;
    for y in r.y..r.bottom() {
        ui.text(r.x, y, "│", Style::new().fg(t.line), None);
    }
    let rank = |m: &str| "qohv".chars().position(|c| m.contains(c)).unwrap_or(4);
    let names = ["Właściciele", "Moderatorzy", "Wyróżnieni", "Subskrybenci", "Pozostali"];
    // Najpierw wiersze (nagłówki i osoby), potem okno na nie. Mapa jest już ułożona według nicka.
    let list = &a.bufs[a.cur].users;
    let mut rows: Vec<Result<&crate::app::User, String>> = Vec::with_capacity(list.len() + 10);
    for (k, name) in names.iter().enumerate() {
        let from = rows.len();
        rows.extend(list.iter().filter(|(n, u)| *n != "guest" && rank(&u.modes) == k).map(|(_, u)| Ok(u)));
        let count = rows.len() - from;
        if count > 0 {
            rows.insert(from, Err(format!("{name} · {count}")));
            if from > 0 {
                rows.insert(from, Err(String::new()));
            }
        }
    }
    let h = r.height as usize;
    let from = a.side_offset.min(rows.len().saturating_sub(h));
    let more = rows.len() > from + h;
    let rows: Vec<Result<crate::app::User, String>> = rows.into_iter().skip(from).take(h).map(|r| r.cloned()).collect();
    a.side = r;
    a.side_offset = from;
    for (n, row) in rows.into_iter().enumerate() {
        let (mut x, y) = (r.x + 2, r.y + n as u16);
        if more && n + 1 == h {
            ui.text(x, y, "↓ kółko myszy przewija", Style::new().fg(t.dim), None);
            break;
        }
        let u = match row {
            Err(title) => {
                ui.text(x, y, &title, Style::new().fg(t.dim).add_modifier(Modifier::BOLD), None);
                continue;
            }
            Ok(u) => u,
        };
        let k = rank(&u.modes);
        let file = "qoh".chars().nth(k).and_then(|c| a.badges.as_array()?.iter().find(|b| b["mode"] == c.to_string())?["file"].as_str().map(str::to_string));
        if let Some(f) = file.filter(|_| a.images.graphics) {
            let key = Key { url: format!("{STATIC}/badges/{f}/2x"), w: 2, h: 1 };
            ui.image(a, ui.f.area(), x as i16, y as i16, &key, "•");
            x += 3;
        }
        let color = a.colors.get(&low(&u.nick)).map_or(t.fg, |c| t.nick(c));
        let st = if a.is_blocked(&u.nick) { Style::new().fg(t.dim).add_modifier(Modifier::CROSSED_OUT) } else { Style::new().fg(color) };
        ui.text(x, y, &clip(&u.nick, (r.right() - x) as usize), st, Some(Act::UserMenu(u.nick.clone(), u.uid)));
    }
}

fn completion(ui: &mut Ui, a: &mut App, bottom: u16) {
    let t = ui.t;
    let Some(c) = a.comp.as_ref().filter(|c| c.items.len() > 1) else { return };
    let (sel, items) = (c.sel, c.items.iter().map(|x| (x.1.clone(), x.2.clone())).collect::<Vec<_>>());
    let w = items.iter().map(|x| x.0.width()).max().unwrap_or(0) as u16 + 6;
    let y = bottom.saturating_sub(items.len() as u16);
    let r = Rect::new(2, y, w, items.len() as u16).intersection(ui.f.area());
    ui.f.render_widget(Clear, r);
    ui.fill(r, t.raised);
    for (i, (name, file)) in items.into_iter().enumerate() {
        let (yy, bg) = (y + i as u16, if i == sel { t.bar } else { t.raised });
        ui.fill(Rect::new(r.x, yy, r.width, 1), bg);
        if let Some(f) = file.filter(|_| a.images.graphics) {
            ui.image(a, ui.f.area(), 3, yy as i16, &emote_key(&f), "•");
        }
        ui.text(6, yy, &name, Style::new().fg(t.fg).bg(bg), None);
    }
}

fn overlay(ui: &mut Ui, a: &mut App) {
    let t = ui.t;
    let s = ui.f.area();
    let Some(o) = a.overlay.take() else { return };
    match &o {
        Overlay::Menu { title, items, sel } => {
            let w = items.iter().map(|i| i.0.width()).chain([title.width() + 4]).max().unwrap_or(10) as u16 + 6;
            let r = ui.popup(title, w, items.len() as u16 + 2);
            let skip = (sel + 1).saturating_sub(r.height as usize);
            for (n, (label, act)) in items.iter().enumerate().skip(skip).take(r.height as usize) {
                let y = r.y + (n - skip) as u16;
                let bg = if n == *sel { t.bar } else { t.surface };
                ui.fill(Rect::new(r.x, y, r.width, 1), bg);
                ui.text(r.x + 2, y, &clip(label, r.width.saturating_sub(3) as usize), Style::new().fg(t.fg).bg(bg), None);
                ui.zones.push((Rect::new(r.x, y, r.width, 1), act.clone()));
            }
        }
        Overlay::Form { title, fields, sel, error, busy, .. } => {
            let r = ui.popup(title, 58, fields.len() as u16 * 2 + 6);
            let lw = fields.iter().map(|f| f.label.width()).max().unwrap_or(0) as u16 + 2;
            for (i, fd) in fields.iter().enumerate() {
                let y = r.y + 1 + i as u16 * 2;
                ui.text(r.x + 2, y, fd.label, Style::new().fg(if i == *sel { t.accent } else { t.dim }).bg(t.surface), None);
                let (x, w) = (r.x + 2 + lw, r.width.saturating_sub(lw + 4));
                ui.fill(Rect::new(x, y, w, 1), t.raised);
                let v = if fd.secret { "•".repeat(fd.value.chars().count()) } else { fd.value.clone() };
                let n = v.chars().count();
                let v: String = v.chars().skip(n.saturating_sub(w as usize - 2)).collect();
                ui.text(x + 1, y, &v, Style::new().fg(t.fg).bg(t.raised), None);
                if i == *sel {
                    ui.f.set_cursor_position(Position::new(x + 1 + v.width() as u16, y));
                }
            }
            let y = r.bottom() - 3;
            let (msg, c) = if *busy { ("Chwileczkę…", t.dim) } else { (error.as_str(), t.bad) };
            let p = Paragraph::new(msg).wrap(ratatui::widgets::Wrap { trim: true }).style(Style::new().fg(c).bg(t.surface));
            ui.f.render_widget(p, Rect::new(r.x + 2, y, r.width - 4, 2));
            ui.text(r.x + 2, r.bottom() - 1, "Enter: dalej   Tab: następne pole   Esc: anuluj", Style::new().fg(t.dim).bg(t.surface), None);
        }
        Overlay::Viewer { src, open } => {
            ui.zones.push((s, Act::Close));
            ui.f.render_widget(Clear, s);
            ui.fill(s, t.bg);
            // Wymiary znamy z wiadomości; bez nich bierzemy proporcje 16:9.
            let dims = a.shown().items.iter().rev().flat_map(|i| msg::media(&i.m, &a.titles)).find_map(|m| match m {
                Media::Image { src: x, w, h, .. } if x == *src && w > 0 => Some((w, h)),
                _ => None,
            });
            let (w, h) = dims.unwrap_or((1600, 900));
            // Animacje w pełnym rozmiarze byłyby za ciężkie, dlatego trzymamy umiarkowany limit.
            let sz = a.images.fit(w, h, Size::new(s.width.min(140), (s.height - 2).min(46)), 100);
            let key = Key { url: src.clone(), w: sz.width, h: sz.height };
            ui.image(a, s, ((s.width - sz.width) / 2) as i16, ((s.height - 1 - sz.height) / 2) as i16, &key, "Wczytuję…");
            let hint = " Enter: otwórz w przeglądarce   ·   Esc: wróć ";
            ui.text((s.width.saturating_sub(hint.width() as u16)) / 2, s.height - 1, hint, Style::new().fg(t.accent), Some(Act::Open(open.clone())));
        }
        Overlay::Emotes { query, sel } => {
            let list = a.picker_list(query);
            let r = ui.popup("Emotki", 64, 20);
            ui.text(r.x + 1, r.y, &format!("Szukaj: {query}"), Style::new().fg(t.fg).bg(t.surface), None);
            ui.f.set_cursor_position(Position::new(r.x + 9 + query.width() as u16, r.y));
            let (cols, cw) = (3usize, r.width / 3);
            let rows = r.height.saturating_sub(2) as usize;
            let skip = (sel / cols + 1).saturating_sub(rows) * cols;
            for (i, (name, file)) in list.iter().enumerate().skip(skip).take(rows * cols) {
                let (x, y) = (r.x + ((i - skip) % cols) as u16 * cw, r.y + 2 + ((i - skip) / cols) as u16);
                let bg = if i == *sel { t.bar } else { t.surface };
                ui.fill(Rect::new(x, y, cw, 1), bg);
                if a.images.graphics {
                    ui.image(a, s, x as i16 + 1, y as i16, &emote_key(file), "•");
                }
                ui.text(x + 4, y, &clip(name, cw as usize - 5), Style::new().fg(t.fg).bg(bg), None);
                ui.zones.push((Rect::new(x, y, cw, 1), Act::Insert(format!("{name} "))));
            }
            if list.is_empty() {
                ui.f.render_widget(Paragraph::new(Line::from("Nie ma takiej emotki")).style(Style::new().fg(t.dim).bg(t.surface)), Rect::new(r.x + 1, r.y + 2, r.width - 2, 1));
            }
        }
    }
    // Akcja mogła wymienić okienko tylko poza rysowaniem, więc bezpiecznie je oddajemy.
    a.overlay = Some(o);
}
