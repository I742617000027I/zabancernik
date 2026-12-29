//! Stan czatu i obsługa zdarzeń: IRC, klawiatura, mysz, odpowiedzi serwera.

use std::{
    collections::{BTreeMap, HashMap},
    future::Future,
    path::PathBuf,
    sync::{mpsc::Sender, Arc},
};

use zabancernik_core::{
    api,
    irc::{Event as IrcEv, Irc, Line},
};
use ratatui::{
    crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind},
    layout::{Position, Rect},
};
use serde_json::{json, Value};

use crate::{
    images::{Frames, Images, Key},
    msg::{self, Emotes, Msg},
    view::Row,
};

pub enum Ev {
    Term(Event),
    Irc(IrcEv),
    Image(Key, Option<Frames>),
    Do(Box<dyn FnOnce(&mut App) + Send>),
}

#[derive(Clone, Debug)]
pub enum Act {
    Open(String),
    View { src: String, open: String },
    Jump(String),
    Insert(String),
    UserMenu(String, Option<u64>),
    MsgMenu(String),
    Buffer(String),
    CloseBuffer(String),
    Query(String, Option<u64>),
    Reply(String),
    Vote(String, i64),
    PollVote { id: String, option: i64 },
    Spoiler(String),
    Copy(String),
    /// Komenda wysyłana na bieżący kanał, np. `.mute nick 600`.
    Command(String),
    Raw(String),
    Confirm(String, Box<Act>),
    Hot,
    HotRange(u64),
    HotPolls,
    HotPage(u64),
    Find,
    Words,
    Pins,
    HidePins,
    Settings,
    Set(&'static str),
    Login,
    Logout,
    EmotePicker,
    NewPoll,
    Attach,
    Update,
    HideUpdate,
    /// Ten sam program w Windows Terminalu zamiast w starym oknie konsoli.
    OpenTerminal,
    HideOld,
    Help,
    Users,
    Latest,
    Close,
    /// Kliknięcie w tło okna: nic, ale nie przechodzi niżej.
    Nothing,
}

pub struct Item {
    pub m: Msg,
    /// Ułożone wiersze; `None` = do przeliczenia.
    pub rows: Option<Vec<Row>>,
}

#[derive(Clone, Default)]
pub struct User {
    pub nick: String,
    pub modes: String,
    pub uid: Option<u64>,
}

#[derive(Default)]
pub struct Buf {
    pub name: String,
    pub channel: bool,
    /// Lista otwarta na chwilę (parzące, przypięte).
    pub panel: bool,
    pub page: u64,
    pub pages: u64,
    pub id: Option<u64>,
    pub uid: Option<u64>,
    pub items: Vec<Item>,
    pub users: BTreeMap<String, User>,
    pub badges: Value,
    own_emotes: Value,
    pub emotes: Emotes,
    pub pins: Vec<Msg>,
    pub unread: usize,
    pub hit: bool,
    /// O ile wierszy widok jest nad najnowszą wiadomością.
    pub offset: usize,
    /// Ile wiadomości doszło na dole; widok przesuwa się o nie, gdy ktoś czyta wyżej.
    pub grown: usize,
    /// Ostatnia wiadomość widziana przed odejściem; pod nią rysujemy kreskę „nowe”.
    pub seen: Option<String>,
    pub at_top: bool,
    older: bool,
    loading: bool,
}

impl Buf {
    pub fn find(&self, id: &str) -> Option<usize> {
        self.items.iter().rposition(|i| i.m.id == id)
    }
    fn edit(&mut self, id: &str, f: impl FnOnce(&mut Msg)) {
        if let Some(i) = self.find(id) {
            f(&mut self.items[i].m);
            self.items[i].rows = None;
        }
    }
    pub fn redo(&mut self) {
        self.items.iter_mut().for_each(|i| i.rows = None);
    }
}

#[derive(Clone)]
pub struct Prefs {
    pub theme: String,
    pub media: bool,
    pub animate: bool,
    /// Wielkość obrazków w rozmowie, w procentach.
    pub pics: u16,
    pub sound: bool,
    pub time: bool,
    pub users: bool,
    pub joins: bool,
    pub hot_range: u64,
    pub hot_polls: bool,
    pub notify: bool,
    pub updates: bool,
    /// Słowa po przecinku, wyróżniane jak zaczepki.
    pub words: String,
    /// Przypięte, które ukryto; zostają ukryte także po ponownym uruchomieniu.
    pub hidden_pins: Vec<String>,
    /// Kiedy ostatnio szukano nowej wersji.
    pub checked: i64,
    /// Ukryta podpowiedź o Windows Terminalu.
    pub old_ok: bool,
    pub channels: Vec<String>,
}

fn prefs_path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join(if cfg!(feature = "demo") { "Zabancernik-demo" } else { "Zabancernik" }).join("terminal.json"))
}

impl Prefs {
    pub fn load() -> Self {
        let v: Value = prefs_path().and_then(|p| std::fs::read_to_string(p).ok()).map_or(Value::Null, |s| msg::parse(&s));
        let on = |k: &str, d: bool| v[k].as_bool().unwrap_or(d);
        let mut channels: Vec<String> = v["channels"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(str::to_string)).collect();
        if channels.is_empty() {
            channels.push("#pancernik".into());
        }
        Prefs {
            theme: v["theme"].as_str().unwrap_or("auto").into(),
            media: on("media", true),
            animate: on("animate", true),
            pics: v["pics"].as_u64().map_or(100, |n| n.clamp(20, 100) as u16),
            sound: on("sound", true),
            time: on("time", true),
            users: on("users", true),
            joins: on("joins", false),
            hot_range: v["hot_range"].as_u64().unwrap_or(24),
            hot_polls: on("hot_polls", true),
            notify: on("notify", true),
            updates: on("updates", true),
            words: v["words"].as_str().unwrap_or("").into(),
            hidden_pins: v["hidden_pins"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect(),
            checked: v["checked"].as_i64().unwrap_or(0),
            old_ok: on("old_ok", false),
            channels,
        }
    }
    fn save(&self) {
        if cfg!(test) {
            return;
        }
        let v = json!({ "theme": self.theme, "media": self.media, "animate": self.animate, "pics": self.pics, "sound": self.sound, "time": self.time, "users": self.users,
            "joins": self.joins, "hot_range": self.hot_range, "hot_polls": self.hot_polls,
            "notify": self.notify, "updates": self.updates, "words": self.words, "hidden_pins": self.hidden_pins, "checked": self.checked, "old_ok": self.old_ok, "channels": self.channels });
        if let Some(p) = prefs_path() {
            let _ = std::fs::create_dir_all(p.parent().unwrap()).and_then(|_| std::fs::write(p, format!("{v:#}")));
        }
    }
}

#[derive(Default)]
pub struct Field {
    pub label: &'static str,
    pub value: String,
    pub secret: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum FormKind {
    Login,
    LoginIrc,
    Code,
    Poll,
    Join,
    Find,
    Words,
}

pub enum Overlay {
    Menu { title: String, items: Vec<(String, Act)>, sel: usize },
    Form { kind: FormKind, title: &'static str, fields: Vec<Field>, sel: usize, error: String, busy: bool },
    Viewer { src: String, open: String },
    Emotes { query: String, sel: usize },
}

pub struct Completion {
    pub items: Vec<(String, String, Option<String>)>,
    pub sel: usize,
    start: usize,
    end: usize,
}

#[derive(Clone)]
pub struct Net {
    pub http: zabancernik_core::Client,
    pub irc: Arc<Irc>,
    pub tx: Sender<Ev>,
}

impl Net {
    /// Praca w tle; wynik wraca do stanu czatu w głównym wątku.
    pub fn spawn<T: Send + 'static>(&self, work: impl Future<Output = T> + Send + 'static, done: impl FnOnce(&mut App, T) + Send + 'static) {
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let r = work.await;
            let _ = tx.send(Ev::Do(Box::new(move |a| done(a, r))));
        });
    }
    async fn get(&self, path: String) -> Result<Value, String> {
        let r = api::api_get(&self.http, &self.irc, path).await?;
        if r.status >= 400 { Err(format!("serwer odpowiedział {}", r.status)) } else { Ok(r.body) }
    }
}

/// Pasek o nowym wydaniu u góry ekranu.
pub struct Update {
    pub version: String,
    pub url: String,
    pub step: Step,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Step {
    Ready,
    Loading,
    Done,
}

/// Lewy przycisk wciśnięty na czacie: kliknięcie albo zaznaczanie tekstu.
pub struct Drag {
    pub from: Position,
    pub to: Position,
    pub moved: bool,
    act: Option<Act>,
}

pub struct App {
    pub net: Net,
    pub images: Images,
    pub prefs: Prefs,
    pub me: String,
    pub auth: &'static str,
    pub status: Result<(), String>,
    pub bufs: Vec<Buf>,
    pub cur: usize,
    pub panel: Option<Buf>,
    pub badges: Value,
    global_emotes: Value,
    /// Zablokowani: małe litery nicka → koniec blokady w ms (`None` = na stałe).
    blocked: HashMap<String, Option<i64>>,
    /// Kolory nicków zapamiętane z wiadomości, dla listy osób.
    pub colors: HashMap<String, String>,
    pub titles: HashMap<String, Value>,
    batches: HashMap<String, (Line, String, String, bool)>,
    pub input: String,
    pub caret: usize,
    /// Ostatnio wysłany tekst, do przywołania przez Ctrl+↑.
    pub sent: String,
    pub reply: Option<(String, String, String)>,
    pub files: Vec<(String, String, Vec<u8>)>,
    pub sending: bool,
    waiting: HashMap<String, String>,
    pub comp: Option<Completion>,
    pub overlay: Option<Overlay>,
    pub sel: Option<String>,
    pub hover: Option<String>,
    pub zones: Vec<(Rect, Act)>,
    /// Obszary wiadomości na ekranie: podświetlenie i wybór.
    pub spots: Vec<(Rect, String)>,
    /// Lista osób na ekranie i o ile jest przewinięta.
    pub side: Rect,
    pub side_offset: usize,
    /// Gdzie były obrazki przy ostatnim rysowaniu (potrzebne dla Sixel).
    pub drawn: Vec<Rect>,
    pub update: Option<Update>,
    pub drag: Option<Drag>,
    /// Czat na ekranie i jego tekst; potrzebne tylko przy zaznaczaniu.
    pub chat: Rect,
    /// Szerokość, do której ułożono wiersze wiadomości.
    pub wide: u16,
    pub lines: Vec<crate::view::CopyLine>,
    /// Zdarzenia odłożone na czas zaznaczania, żeby rozmowa nie uciekała spod myszy.
    held: Vec<Ev>,
    /// Świeżo skopiowano: numer potwierdzenia na dole ekranu albo 0.
    pub copied: u64,
    pub focused: bool,
    pub bell: bool,
    pub quit: bool,
    pub page: usize,
    seq: u64,
}

/// Przewinięcie na sam początek; rysowanie przytnie je do długości listy.
const TOP: usize = 1 << 30;

pub fn low(s: &str) -> String {
    s.to_lowercase()
}
fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

impl App {
    pub fn new(net: Net, mut images: Images, prefs: Prefs) -> Self {
        images.animate = prefs.animate;
        let mut a = App {
            auth: api::auth_kind(&net.irc),
            net,
            images,
            me: "Guest".into(),
            status: Err("łączę…".into()),
            bufs: Vec::new(),
            cur: 0,
            panel: None,
            badges: Value::Null,
            global_emotes: Value::Null,
            blocked: HashMap::new(),
            colors: HashMap::new(),
            titles: HashMap::new(),
            batches: HashMap::new(),
            input: String::new(),
            caret: 0,
            sent: String::new(),
            reply: None,
            files: Vec::new(),
            sending: false,
            waiting: HashMap::new(),
            comp: None,
            overlay: None,
            sel: None,
            hover: None,
            zones: Vec::new(),
            spots: Vec::new(),
            side: Rect::ZERO,
            side_offset: 0,
            drawn: Vec::new(),
            update: None,
            drag: None,
            chat: Rect::ZERO,
            wide: 0,
            lines: Vec::new(),
            held: Vec::new(),
            copied: 0,
            focused: true,
            bell: false,
            quit: false,
            page: 10,
            seq: now() as u64,
            prefs,
        };
        for c in a.prefs.channels.clone() {
            a.buffer(&c, None);
        }
        a.load_globals();
        a.check_version();
        a
    }

    /// Odznaki i emotki wspólne dla wszystkich kanałów.
    fn load_globals(&mut self) {
        let n = self.net.clone();
        self.net.spawn(async move { tokio::join!(n.get("/badges".into()), n.get("/emoticons".into())) }, |a, (b, e)| {
            a.badges = b.unwrap_or_default();
            a.global_emotes = e.unwrap_or_default();
            for b in &mut a.bufs {
                b.emotes = Emotes::new([&a.global_emotes, &b.own_emotes]);
                b.redo();
            }
        });
    }

    // ---------- Pomocnicze ----------

    pub fn guest(&self) -> bool {
        self.auth == "guest"
    }
    pub fn is_me(&self, nick: &str) -> bool {
        !self.guest() && low(nick) == low(&self.me)
    }
    pub fn is_blocked(&self, nick: &str) -> bool {
        self.blocked.get(&low(nick)).is_some_and(|t| t.is_none_or(|t| t > now()))
    }
    pub fn pins_hidden(&self) -> bool {
        self.bufs[self.cur].pins.iter().all(|m| self.prefs.hidden_pins.contains(&m.id))
    }
    pub fn is_mod(&self) -> bool {
        !self.guest() && self.bufs[self.cur].users.get(&low(&self.me)).is_some_and(|u| u.modes.contains(['q', 'o']))
    }
    /// Lista, którą widać: panel albo bieżąca rozmowa.
    pub fn shown(&self) -> &Buf {
        self.panel.as_ref().unwrap_or(&self.bufs[self.cur])
    }
    pub fn shown_mut(&mut self) -> &mut Buf {
        self.panel.as_mut().unwrap_or(&mut self.bufs[self.cur])
    }
    fn pos(&self, name: &str) -> Option<usize> {
        let n = low(name);
        self.bufs.iter().position(|b| low(&b.name) == n)
    }
    fn rid(&mut self) -> String {
        self.seq += 1;
        format!("p{:x}", self.seq)
    }
    pub fn note(&mut self, i: usize, t: impl Into<String>, error: bool) {
        if let Some(b) = self.bufs.get_mut(i) {
            b.items.push(Item { m: Msg::system(t, error), rows: None });
            b.grown += 1;
        }
    }
    fn err(&mut self, t: impl Into<String>) {
        self.panel = None;
        self.note(self.cur, t, true);
    }
    fn send(&mut self, line: String) -> bool {
        match self.net.irc.send(line) {
            Ok(()) => true,
            Err(e) => {
                self.err(e);
                false
            }
        }
    }
    fn need_login(&mut self) -> bool {
        if self.guest() {
            self.act(Act::Login);
        }
        self.guest()
    }

    fn buffer(&mut self, name: &str, uid: Option<u64>) -> usize {
        if let Some(i) = self.pos(name) {
            self.bufs[i].uid = self.bufs[i].uid.or(uid);
            return i;
        }
        let channel = name.starts_with(['#', '&']);
        self.bufs.push(Buf { name: name.into(), channel, uid, older: true, emotes: Emotes::new([&self.global_emotes]), ..Default::default() });
        let i = self.bufs.len() - 1;
        if !channel {
            self.history(i);
        }
        i
    }

    pub fn activate(&mut self, i: usize) {
        let i = i.min(self.bufs.len() - 1);
        if i != self.cur && self.cur < self.bufs.len() {
            self.mark_seen();
        }
        self.cur = i;
        self.side_offset = 0;
        self.panel = None;
        self.reply = None;
        self.sel = None;
        let b = &mut self.bufs[self.cur];
        b.unread = 0;
        b.hit = false;
    }

    fn join(&mut self, raw: &str) {
        let n = low(raw.trim());
        let n = if n.starts_with(['#', '&']) { n } else { format!("#{n}") };
        if n.len() < 2 || n.len() > 64 || n.contains(|c: char| c.is_whitespace() || ",:".contains(c)) {
            return;
        }
        let i = self.buffer(&n, None);
        if !self.prefs.channels.contains(&n) {
            self.prefs.channels.push(n);
            self.prefs.save();
        }
        self.activate(i);
        if self.status.is_ok() {
            self.enter(i);
        }
    }

    // ---------- Dane z serwera ----------

    fn enter(&mut self, i: usize) {
        let name = self.bufs[i].name.clone();
        self.send(format!("JOIN {name}"));
        if self.bufs[i].id.is_some() {
            self.history(i);
            self.load_pins(i);
            return;
        }
        let n = self.net.clone();
        let q = name.trim_start_matches(['#', '&']).to_string();
        self.net.spawn(
            async move {
                let found = n.get(format!("/channels?name={q}")).await?;
                let id = found[0]["id"].as_u64().ok_or("nie ma takiego kanału")?;
                let (b, e) = tokio::join!(n.get(format!("/channels/{id}/badges")), n.get(format!("/channels/{id}/emoticons")));
                Ok::<_, String>((id, b.unwrap_or_default(), e.unwrap_or_default()))
            },
            move |a, r| {
                let Some(i) = a.pos(&name) else { return };
                match r {
                    Ok((id, badges, emotes)) => {
                        let b = &mut a.bufs[i];
                        b.id = Some(id);
                        b.badges = badges;
                        b.emotes = Emotes::new([&a.global_emotes, &emotes]);
                        b.own_emotes = emotes;
                        b.redo();
                        a.history(i);
                        a.load_pins(i);
                    }
                    Err(e) => a.note(i, format!("Nie udało się wejść na {name}: {e}"), true),
                }
            },
        );
    }

    fn history_path(&self, b: &Buf) -> Option<String> {
        if b.channel {
            b.id.map(|i| format!("/channels/{i}/messages"))
        } else {
            b.uid.filter(|_| self.auth == "token").map(|u| format!("/users/{u}/messages"))
        }
    }

    fn history(&mut self, i: usize) {
        let Some(path) = self.history_path(&self.bufs[i]) else { return };
        let (n, name) = (self.net.clone(), self.bufs[i].name.clone());
        self.net.spawn(async move { n.get(path).await }, move |a, r| {
            let Some(i) = a.pos(&name) else { return };
            match r {
                Ok(v) => {
                    a.merge(i, &v);
                }
                Err(e) => a.note(i, format!("Nie udało się wczytać historii: {e}"), true),
            }
        });
    }

    /// Dokłada historię; to, co już widać, uzupełnia (głosy, podglądy, ankiety).
    fn merge(&mut self, i: usize, list: &Value) -> usize {
        let mut fresh = Vec::new();
        for h in list.as_array().into_iter().flatten() {
            let mut m = Msg::from_history(h);
            self.mark(&mut m);
            self.fetch_titles(&m);
            let b = &mut self.bufs[i];
            match b.find(&m.id) {
                Some(x) => {
                    let old = &mut b.items[x];
                    old.m.votes = m.votes;
                    old.m.poll = m.poll;
                    old.m.embeds = m.embeds;
                    old.rows = None;
                }
                None => fresh.push(Item { m, rows: None }),
            }
        }
        let n = fresh.len();
        let b = &mut self.bufs[i];
        b.items.extend(fresh);
        b.items.sort_by_key(|x| x.m.time);
        // Sąsiedztwo decyduje o łączeniu wiadomości tej samej osoby.
        b.redo();
        n
    }

    pub fn load_older(&mut self) {
        let i = self.cur;
        let b = &self.bufs[i];
        let Some(first) = b.items.iter().find(|x| !x.m.id.starts_with("sys-")).map(|x| x.m.id.clone()) else { return };
        let Some(path) = self.history_path(b).filter(|_| self.panel.is_none() && b.older && !b.loading) else { return };
        if self.auth != "token" {
            self.bufs[i].older = false;
            let mut m = Msg::system("Starsze wiadomości zobaczysz po zalogowaniu", false);
            m.time = 0;
            self.bufs[i].items.insert(0, Item { m, rows: None });
            return;
        }
        let (n, name) = (self.net.clone(), b.name.clone());
        self.bufs[i].loading = true;
        self.net.spawn(async move { n.get(format!("{path}?uuid={first}&direction=up")).await }, move |a, r| {
            let Some(i) = a.pos(&name) else { return };
            a.bufs[i].loading = false;
            match r {
                Ok(v) => a.bufs[i].older = a.merge(i, &v) > 0,
                Err(e) => {
                    a.bufs[i].older = false;
                    a.note(i, format!("Nie udało się wczytać starszych: {e}"), true);
                }
            }
        });
    }

    fn load_pins(&mut self, i: usize) {
        let (Some(id), n, name) = (self.bufs[i].id, self.net.clone(), self.bufs[i].name.clone()) else { return };
        self.net.spawn(async move { n.get(format!("/channels/{id}/messages/pinned")).await }, move |a, r| {
            if let (Some(i), Ok(v)) = (a.pos(&name), r) {
                a.bufs[i].pins = v.as_array().into_iter().flatten().map(Msg::from_history).collect();
            }
        });
    }

    fn open_panel(&mut self, name: String, items: Vec<Msg>) {
        let b = &self.bufs[self.cur];
        self.panel = Some(Buf {
            name,
            panel: true,
            channel: true,
            id: b.id,
            badges: b.badges.clone(),
            emotes: Emotes::new([&self.global_emotes, &b.own_emotes]),
            offset: TOP,
            items: items.into_iter().map(|m| Item { m, rows: None }).collect(),
            ..Default::default()
        });
        self.sel = None;
    }

    fn load_hot(&mut self, page: u64) {
        let Some(id) = self.bufs[self.cur].id else { return self.err("Parzące wiadomości są dostępne tylko na kanale") };
        let (n, range) = (self.net.clone(), self.prefs.hot_range);
        if self.panel.as_ref().is_none_or(|p| p.page == 0) {
            let name = format!("Parzące wiadomości na {}", self.bufs[self.cur].name);
            self.open_panel(name, Vec::new());
        }
        let p = self.panel.as_mut().unwrap();
        // Poprzednia strona zostaje na ekranie, aż przyjdzie następna.
        p.page = page;
        p.loading = true;
        self.sel = None;
        self.net.spawn(async move { n.get(format!("/channels/{id}/messages/hot?range={range}&page={page}")).await }, move |a, r| {
            if a.prefs.hot_range != range || a.panel.as_ref().is_none_or(|p| p.id != Some(id) || p.page != page) {
                return;
            }
            match r {
                Ok(v) => {
                    let polls = a.prefs.hot_polls;
                    let list = v["data"].as_array().into_iter().flatten().map(Msg::from_history);
                    let list: Vec<Msg> = list.filter(|m| !a.is_blocked(&m.nick) && (polls || m.poll.is_null())).collect();
                    list.iter().for_each(|m| a.fetch_titles(m));
                    let p = a.panel.as_mut().unwrap();
                    p.loading = false;
                    p.pages = v["last_page"].as_u64().unwrap_or(1).max(1);
                    p.items = list.into_iter().map(|m| Item { m, rows: None }).collect();
                    p.offset = TOP;
                }
                Err(e) => a.err(format!("Nie udało się wczytać parzących wiadomości: {e}")),
            }
        });
    }

    fn find(&mut self, text: &str) {
        let q = low(text.trim());
        if q.is_empty() {
            return;
        }
        let hits: Vec<Msg> = self.bufs[self.cur].items.iter().map(|x| &x.m).filter(|m| !m.system && !self.is_blocked(&m.nick) && (low(&msg::plain(&m.text)).contains(&q) || low(&m.nick).contains(&q))).cloned().collect();
        self.open_panel(format!("„{}”: {} w tej rozmowie", text.trim(), hits.len()), hits);
    }

    /// Zapamiętuje, dokąd przeczytano bieżącą rozmowę.
    fn mark_seen(&mut self) {
        let b = &mut self.bufs[self.cur];
        if let Some(i) = b.seen.take().and_then(|s| b.find(&s)) {
            // Stara kreska znika.
            b.items.iter_mut().skip(i + 1).take(2).for_each(|x| x.rows = None);
        }
        b.seen = b.items.last().map(|x| x.m.id.clone());
    }

    /// Tytuł i miniatura filmu, gdy serwer czatu nie opisał linku.
    fn fetch_titles(&mut self, m: &Msg) {
        for u in msg::fallback_links(m) {
            if !self.titles.contains_key(&u) && matches!(msg::known(&u), Some(msg::Known::Video { .. })) {
                self.titles.insert(u.clone(), Value::Null);
                let (n, id, link) = (self.net.clone(), m.id.clone(), u.clone());
                self.net.spawn(async move { api::oembed(&n.http, link).await }, move |a, r| {
                    a.titles.insert(u, r.unwrap_or_default());
                    a.bufs.iter_mut().chain(a.panel.as_mut()).for_each(|b| b.edit(&id, |_| {}));
                });
            }
        }
    }

    fn mark(&mut self, m: &mut Msg) {
        if !m.nick.is_empty() && !m.color.is_empty() {
            self.colors.insert(low(&m.nick), m.color.clone());
        }
        let text = msg::plain(&m.text);
        let to_me = !self.guest() && self.me != "Guest" && (msg::mentions(&text, &self.me) || m.quote.as_ref().is_some_and(|q| self.is_me(&q.nick)));
        m.mention = !self.is_me(&m.nick) && (to_me || self.prefs.words.split(", ").any(|w| !w.is_empty() && msg::mentions(&text, w)));
    }

    /// Oznacza wszystko od nowa: po zmianie nicka albo listy słów.
    fn mark_all(&mut self) {
        for i in 0..self.bufs.len() {
            let mut items = std::mem::take(&mut self.bufs[i].items);
            for x in &mut items {
                self.mark(&mut x.m);
                x.rows = None;
            }
            self.bufs[i].items = items;
        }
    }

    /// Najwyżej raz na dobę pyta GitHuba o nowsze wydanie.
    fn check_version(&mut self) {
        let t = now();
        if cfg!(test) || !self.prefs.updates || t - self.prefs.checked < 86_400_000 {
            return;
        }
        self.prefs.checked = t;
        self.prefs.save();
        let n = self.net.clone();
        self.net.spawn(async move { api::newer(&n.http).await }, |a, r| {
            if let Some((v, url)) = r {
                a.update = Some(Update { version: v, url, step: Step::Ready });
            }
        });
    }

    // ---------- IRC ----------

    fn on_irc(&mut self, e: IrcEv) {
        match e {
            IrcEv::Connecting => self.status = Err("łączę…".into()),
            IrcEv::Disconnected(d) => self.status = Err(format!("rozłączono: {d}")),
            IrcEv::Ready => {
                self.status = Ok(());
                self.batches.clear();
                // Program mógł wystartować bez sieci.
                if self.global_emotes.is_null() {
                    self.load_globals();
                }
                for i in 0..self.bufs.len() {
                    self.bufs[i].users.clear();
                    if self.bufs[i].channel {
                        self.enter(i);
                    }
                }
                // Serwer nie odpowiada na złe dane, więc cisza oznacza nieudane logowanie.
                let kind = self.auth;
                self.net.spawn(tokio::time::sleep(std::time::Duration::from_secs(10)), move |a, ()| {
                    if a.me != "Guest" || a.guest() || a.auth != kind || a.status.is_err() {
                        return;
                    }
                    if kind == "password" {
                        a.act(Act::Logout);
                        a.act(Act::Login);
                        a.form_error("Czat nie przyjął tego loginu i hasła".into());
                    } else {
                        a.err("Czat nie przyjął zapisanego logowania. Wyloguj się (/logout) i zaloguj ponownie.");
                    }
                });
            }
            IrcEv::Line(l) => self.on_line(l),
        }
    }

    fn on_line(&mut self, l: Line) {
        let p = |i: usize| l.params.get(i).map(String::as_str).unwrap_or("");
        let last = l.params.last().cloned().unwrap_or_default();
        let tag = |k: &str| l.tags.get(k).cloned().unwrap_or_default();
        let at = self.pos(p(0));
        if matches!(l.cmd.as_str(), "PRIVMSG" | "NOTICE") {
            if let Some(b) = self.batches.get_mut(&tag("batch")) {
                if b.3 && !l.tags.contains_key("multiline-concat") {
                    b.2.push('\n');
                }
                b.2.push_str(p(1));
                b.3 = true;
                return;
            }
        }
        match l.cmd.as_str() {
            "001" => self.me = p(0).into(),
            "NICK" => {
                let nick = p(0).to_string();
                if low(&l.nick) == low(&self.me) && !self.guest() {
                    self.me = nick.clone();
                    // Teraz wiadomo, które wiadomości są do mnie.
                    self.mark_all();
                }
                for b in &mut self.bufs {
                    if let Some(u) = b.users.remove(&low(&l.nick)) {
                        b.users.insert(low(&nick), User { nick: nick.clone(), ..u });
                    }
                }
            }
            "BATCH" => {
                if let Some(id) = p(0).strip_prefix('+').filter(|_| p(1) == "multiline") {
                    let (id, target) = (id.to_string(), p(2).to_string());
                    self.batches.insert(id, (Line { cmd: "PRIVMSG".into(), ..l.clone() }, target, String::new(), false));
                } else if let Some((line, target, text, _)) = p(0).strip_prefix('-').and_then(|i| self.batches.remove(i)) {
                    self.on_message(&line, &target, &text);
                }
            }
            "PRIVMSG" => self.on_message(&l, p(0), p(1)),
            "NOTICE" => {
                let i18n = msg::parse(&tag("poorchat.net/i18n"));
                let text = if last.is_empty() { i18n["name"].as_str().unwrap_or("").to_string() } else { last };
                if text.is_empty() || text.contains("correctly logged in") {
                } else if let Some(i) = at {
                    self.push(i, Msg::from_irc(&l, &text));
                } else {
                    self.note(self.cur, msg::plain(&text), false);
                }
            }
            "353" => {
                if let Some(i) = self.pos(p(2)) {
                    for w in p(3).split(' ').filter(|w| !w.is_empty()) {
                        let nick = w.trim_start_matches(['~', '@', '%', '+']);
                        let modes = w[..w.len() - nick.len()].chars().map(|c| match c { '~' => 'q', '@' => 'o', '%' => 'h', _ => 'v' }).collect();
                        let u = self.bufs[i].users.entry(low(nick)).or_default();
                        u.nick = nick.into();
                        u.modes = modes;
                    }
                }
            }
            "JOIN" => {
                if let Some(i) = at {
                    self.bufs[i].users.insert(low(&l.nick), User { nick: l.nick.clone(), modes: String::new(), uid: tag("poorchat.net/user-id").parse().ok() });
                    if self.prefs.joins && l.nick != "Guest" {
                        self.note(i, format!("→ {} wchodzi", l.nick), false);
                    }
                }
            }
            "PART" | "QUIT" => {
                for i in 0..self.bufs.len() {
                    if (l.cmd == "QUIT" || at == Some(i)) && self.bufs[i].users.remove(&low(&l.nick)).is_some() && self.prefs.joins && l.nick != "Guest" {
                        self.note(i, format!("← {} wychodzi", l.nick), false);
                    }
                }
            }
            "KICK" => {
                if let Some(i) = at {
                    self.bufs[i].users.remove(&low(p(1)));
                    self.note(i, format!("{} wyrzucony przez {}", p(1), l.nick), false);
                }
            }
            "MODE" => {
                if let Some(i) = at {
                    let (mut on, mut arg) = (true, 2);
                    for c in p(1).chars() {
                        match c {
                            '+' | '-' => on = c == '+',
                            'q' | 'o' | 'h' | 'v' => {
                                if let Some(u) = self.bufs[i].users.get_mut(&low(p(arg))) {
                                    u.modes.retain(|x| x != c);
                                    if on {
                                        u.modes.push(c);
                                    }
                                }
                                arg += 1;
                            }
                            _ => {}
                        }
                    }
                }
            }
            "EMBED" | "ATTACHMENT" => {
                let e = msg::parse(&last);
                if let Some(i) = at.filter(|_| e.is_object()) {
                    self.bufs[i].edit(&tag("msgid"), |m| m.embeds.push(e));
                }
            }
            "VOTEMESSAGE" => {
                let v = msg::parse(&tag("poorchat.net/vote"));
                if let (Some(i), Some(who), Some(n)) = (at, v["user_name"].as_str(), v["vote"].as_i64()) {
                    for b in [Some(&mut self.bufs[i]), self.panel.as_mut()].into_iter().flatten() {
                        b.edit(p(1), |m| {
                            m.votes.remove(who);
                            if n != 0 {
                                m.votes.insert(who.into(), n);
                            }
                        });
                    }
                }
            }
            "POLLSTATE" => {
                let s = msg::parse(&last);
                if let (Some(i), Some(s)) = (at, s.as_object()) {
                    self.waiting.remove(p(1));
                    for b in [Some(&mut self.bufs[i]), self.panel.as_mut()].into_iter().flatten() {
                        b.edit(p(1), |m| {
                            if let Some(o) = m.poll.as_object_mut() {
                                o.extend(s.clone());
                            }
                        });
                    }
                }
            }
            "CLEARMESSAGE" => {
                if let Some(i) = at {
                    let by = msg::parse(&tag("poorchat.net/clear"))["creator_name"].as_str().map(str::to_string);
                    self.remove(i, p(1), by);
                }
            }
            "CLEAR" => {
                if let Some(i) = at {
                    let who = low(p(1));
                    for x in self.bufs[i].items.iter_mut().filter(|x| !x.m.system && low(&x.m.nick) == who) {
                        x.m.removed_by = Some("moderatora".into());
                        x.rows = None;
                    }
                }
            }
            "PINMESSAGE" => {
                if let Some(i) = at {
                    let b = &mut self.bufs[i];
                    b.pins.retain(|m| m.id != p(2));
                    let m = msg::parse(p(3));
                    if p(1) == "pin" && m.is_object() {
                        b.pins.insert(0, Msg::from_history(&m));
                    }
                }
            }
            "EMOTICON" => {
                let e = msg::parse(&last);
                if let (Some(i), Some(file)) = (at, e["file"].as_str()) {
                    let b = &mut self.bufs[i];
                    let mut list = b.own_emotes.as_array().cloned().unwrap_or_default();
                    list.retain(|x| x["file"] != file);
                    if p(1) != "remove" {
                        list.push(e.clone());
                    }
                    b.own_emotes = Value::Array(list);
                    b.emotes = Emotes::new([&self.global_emotes, &b.own_emotes]);
                }
            }
            "BLOCKS" => {
                self.blocked = msg::parse(&last).as_array().into_iter().flatten().map(|b| (low(&msg::text(b, "name")), msg::closes_at(&b["expires_at"]))).collect();
                self.bufs.iter_mut().for_each(Buf::redo);
            }
            "BLOCK" | "UNBLOCK" => {
                let v = msg::parse(&last);
                let name = low(v["name"].as_str().unwrap_or(p(0)));
                if l.cmd == "BLOCK" {
                    self.blocked.insert(name, msg::closes_at(&v["expires_at"]));
                } else {
                    self.blocked.remove(&name);
                }
                self.bufs.iter_mut().for_each(Buf::redo);
            }
            "BAN" => {
                if let Some(i) = at {
                    let v = msg::parse(&last);
                    let t = match v["ttl"].as_i64() {
                        _ if v.is_null() => "Możesz znowu pisać".into(),
                        Some(s) if s > 0 => format!("Nie możesz pisać przez {s} s"),
                        _ => "Masz bana na tym kanale".into(),
                    };
                    self.note(i, t, !v.is_null());
                }
            }
            "403" | "404" | "471" | "473" | "474" | "FAIL" => {
                let i = self.pos(p(1)).unwrap_or(self.cur);
                self.note(i, msg::plain(&last), true);
            }
            _ => {}
        }
    }

    fn on_message(&mut self, l: &Line, target: &str, text: &str) {
        self.waiting.remove(l.tags.get("label").map(String::as_str).unwrap_or(""));
        let mine = self.is_me(&l.nick);
        let service = [".pollvote ", ".votemessage ", ".removemessage ", ".pinmessage ", ".mute ", ".ban ", ".unban "];
        if low(target) == "poorchat" || (mine && service.iter().any(|s| text.starts_with(s))) {
            return;
        }
        let i = if target.starts_with(['#', '&']) {
            self.pos(target)
        } else if self.is_blocked(&l.nick) || self.guest() {
            None
        } else if mine {
            Some(self.buffer(target, None))
        } else {
            Some(self.buffer(&l.nick, l.tags.get("poorchat.net/user-id").and_then(|u| u.parse().ok())))
        };
        if let Some(i) = i {
            self.push(i, Msg::from_irc(l, text));
        }
    }

    fn push(&mut self, i: usize, mut m: Msg) {
        self.mark(&mut m);
        let (mine, hidden, id) = (self.is_me(&m.nick), self.is_blocked(&m.nick), m.id.clone());
        let (who, said) = (m.nick.clone(), msg::plain(&m.text));
        let name = self.bufs[i].name.clone();
        if self.bufs[i].find(&id).is_some() {
            return;
        }
        // Serwer dokłada podgląd do 2,5 s po wiadomości; potem pokazujemy własny.
        if !msg::fallback_links(&m).is_empty() {
            self.net.spawn(tokio::time::sleep(std::time::Duration::from_millis(2800)), move |a, ()| {
                let Some(i) = a.pos(&name) else { return };
                let Some(x) = a.bufs[i].find(&id) else { return };
                let m = a.bufs[i].items[x].m.clone();
                a.fetch_titles(&m);
                a.bufs[i].edit(&id, |m| m.fallback = true);
            });
        }
        let seen = i == self.cur && self.focused && self.panel.is_none();
        let b = &mut self.bufs[i];
        let hit = (m.mention || !b.channel) && !mine;
        b.items.push(Item { m, rows: None });
        b.grown += 1;
        if b.offset == 0 && b.items.len() > 400 {
            b.items.drain(..100);
            b.older = true;
        }
        if hidden || mine {
            return;
        }
        if !seen || b.offset > 0 {
            b.unread += 1;
            b.hit |= hit;
        }
        self.bell |= hit && self.prefs.sound;
        if hit && !self.focused && self.prefs.notify && !cfg!(test) {
            zabancernik_core::notify::show(&who, if said.trim().is_empty() { "Nowa wiadomość" } else { &said }, || {});
        }
    }

    fn remove(&mut self, i: usize, id: &str, by: Option<String>) {
        let b = &mut self.bufs[i];
        b.pins.retain(|m| m.id != id);
        if by.is_some() {
            b.edit(id, |m| m.removed_by = by);
        } else if let Some(x) = b.find(id) {
            b.items.remove(x);
            // Następna mogła być „ciągiem dalszym” usuniętej.
            if let Some(n) = b.items.get_mut(x) {
                n.rows = None;
            }
        }
        for x in &mut b.items {
            if let Some(q) = x.m.quote.as_mut().filter(|q| q.id == id) {
                q.text.clear();
                q.hint = "[usunięta wiadomość]";
                x.rows = None;
            }
        }
    }

    // ---------- Akcje ----------

    fn menu(&mut self, title: impl Into<String>, items: Vec<(String, Act)>) {
        self.overlay = Some(Overlay::Menu { title: title.into(), items, sel: 0 });
    }
    fn form(&mut self, kind: FormKind, title: &'static str, fields: &[(&'static str, bool)]) {
        let fields = fields.iter().map(|(label, secret)| Field { label, secret: *secret, ..Default::default() }).collect();
        self.overlay = Some(Overlay::Form { kind, title, fields, sel: 0, error: String::new(), busy: false });
    }
    fn form_error(&mut self, e: String) {
        if let Some(Overlay::Form { error, busy, .. }) = &mut self.overlay {
            *error = e;
            *busy = false;
        }
    }

    pub fn act(&mut self, a: Act) {
        let channel = self.bufs[self.cur].name.clone();
        match a {
            Act::Nothing => {}
            Act::Close => {
                if self.overlay.take().is_none() {
                    self.panel = None;
                }
            }
            Act::Open(u) => {
                self.overlay = None;
                if !api::safe_external(&u) {
                    self.err("Otwieram tylko adresy http i https");
                } else if let Err(e) = open::that_detached(&u) {
                    self.err(format!("Nie udało się otworzyć przeglądarki: {e}"));
                }
            }
            Act::View { src, open } => self.overlay = Some(Overlay::Viewer { src, open }),
            Act::Jump(id) => {
                self.overlay = None;
                self.panel = None;
                match self.bufs[self.cur].find(&id) {
                    Some(_) => self.sel = Some(id),
                    None => self.note(self.cur, "Tej wiadomości nie ma już w oknie", false),
                }
            }
            Act::Insert(t) => {
                self.overlay = None;
                let pad = if self.input[..self.caret].chars().next_back().is_some_and(|c| !c.is_whitespace()) { " " } else { "" };
                let t = format!("{pad}{t}");
                self.input.insert_str(self.caret, &t);
                self.caret += t.len();
            }
            Act::Buffer(n) => {
                if let Some(i) = self.pos(&n) {
                    self.activate(i);
                } else {
                    self.form(FormKind::Join, "Dodaj kanał", &[("Kanał", false)]);
                }
            }
            Act::CloseBuffer(n) => {
                self.overlay = None;
                if let Some(i) = self.pos(&n).filter(|_| self.bufs.len() > 1) {
                    if self.bufs[i].channel {
                        self.send(format!("PART {n}"));
                    }
                    self.bufs.remove(i);
                    self.prefs.channels.retain(|c| low(c) != low(&n));
                    self.prefs.save();
                    self.activate(self.cur - usize::from(self.cur >= i && self.cur > 0));
                }
            }
            Act::Query(n, uid) => {
                self.overlay = None;
                if !self.need_login() && !self.is_me(&n) {
                    let i = self.buffer(&n, uid);
                    self.activate(i);
                }
            }
            Act::Reply(id) => {
                self.overlay = None;
                if self.need_login() {
                    return;
                }
                let found = self.shown().find(&id).map(|i| self.shown().items[i].m.clone());
                if let Some(m) = found {
                    self.panel = None;
                    self.sel = None;
                    self.reply = Some((id, m.nick.clone(), msg::plain(&m.text)));
                }
            }
            Act::Vote(id, v) => {
                self.overlay = None;
                if self.need_login() {
                    return;
                }
                let b = self.shown();
                let had = b.find(&id).and_then(|i| b.items[i].m.votes.iter().find(|x| self.is_me(x.0)).map(|x| *x.1));
                // Ten sam głos drugi raz cofa ocenę.
                self.send(format!("PRIVMSG {channel} :.votemessage {} {id}", if had == Some(v) { 0 } else { v }));
            }
            Act::PollVote { id, option } => {
                self.overlay = None;
                if self.need_login() || !self.send(format!("PRIVMSG {channel} :.pollvote {option} {id}")) {
                    return;
                }
                self.waiting.insert(id.clone(), String::new());
                // Serwer przemilcza odmowę.
                self.net.spawn(tokio::time::sleep(std::time::Duration::from_secs(5)), move |a, ()| {
                    if a.waiting.remove(&id).is_some() {
                        a.err("Serwer nie przyjął głosu w ankiecie");
                    }
                });
            }
            Act::Spoiler(id) => self.shown_mut().edit(&id, |m| m.spoiler_open = !m.spoiler_open),
            Act::Copy(t) => {
                self.overlay = None;
                // Testy nie ruszają prawdziwego schowka.
                if !cfg!(test) {
                    if let Err(e) = arboard::Clipboard::new().and_then(|mut c| c.set_text(t)) {
                        return self.err(format!("Nie udało się skopiować: {e}"));
                    }
                }
                self.seq += 1;
                let n = self.seq;
                self.copied = n;
                self.net.spawn(tokio::time::sleep(std::time::Duration::from_secs(3)), move |a, ()| {
                    if a.copied == n {
                        a.copied = 0;
                    }
                });
            }
            Act::Command(c) => {
                self.overlay = None;
                self.send(format!("PRIVMSG {channel} :{c}"));
            }
            Act::Raw(l) => {
                self.overlay = None;
                if !self.need_login() {
                    self.send(l);
                }
            }
            Act::Confirm(q, yes) => self.menu(q, vec![("Tak".into(), *yes), ("Nie".into(), Act::Close)]),
            Act::Hot => {
                self.overlay = None;
                if self.panel.take().is_none() {
                    self.load_hot(1);
                }
            }
            Act::HotRange(0) => {
                let items = [3, 6, 12, 24, 48].map(|h| (format!("{h} {}", if h == 3 || h == 24 { "godziny" } else { "godzin" }), Act::HotRange(h)));
                self.menu("Parzące wiadomości z ostatnich", items.into());
            }
            Act::HotRange(h) => {
                self.overlay = None;
                self.prefs.hot_range = h;
                self.prefs.save();
                self.load_hot(1);
            }
            Act::HotPolls => {
                self.prefs.hot_polls = !self.prefs.hot_polls;
                self.prefs.save();
                self.load_hot(1);
            }
            Act::HotPage(n) => {
                if self.panel.as_ref().is_some_and(|p| p.page > 0 && n >= 1 && n <= p.pages && n != p.page) {
                    self.load_hot(n);
                }
            }
            Act::Find => self.form(FormKind::Find, "Szukaj w rozmowie", &[("Tekst lub nick", false)]),
            Act::Words => {
                self.form(FormKind::Words, "Słowa do wyróżniania", &[("Po przecinku", false)]);
                if let Some(Overlay::Form { fields, .. }) = &mut self.overlay {
                    fields[0].value = self.prefs.words.clone();
                }
            }
            Act::Pins => {
                let pins = self.bufs[self.cur].pins.clone();
                self.open_panel(format!("Przypięte na {channel}"), pins);
            }
            Act::HidePins => {
                let ids: Vec<String> = self.bufs[self.cur].pins.iter().map(|m| m.id.clone()).filter(|i| !self.prefs.hidden_pins.contains(i)).collect();
                let list = &mut self.prefs.hidden_pins;
                list.extend(ids);
                list.drain(..list.len().saturating_sub(50));
                self.prefs.save();
            }
            Act::Users => {
                self.prefs.users = !self.prefs.users;
                self.prefs.save();
            }
            Act::Latest => {
                self.sel = None;
                let b = self.shown_mut();
                b.offset = 0;
                b.unread = 0;
                b.hit = false;
            }
            Act::Settings => {
                let p = &self.prefs;
                let on = |b: bool| if b { "●" } else { "○" };
                let theme = match p.theme.as_str() { "dark" => "ciemny", "light" => "jasny", _ => "jak terminal" };
                let mut items = vec![
                    (format!("◐ Motyw: {theme}"), Act::Set("theme")),
                    (format!("{} Obrazki i podglądy linków", on(p.media)), Act::Set("media")),
                    (format!("▣ Wielkość obrazków: {}%", p.pics), Act::Set("pics")),
                    (format!("{} Ruchome GIF-y i emotki", on(p.animate)), Act::Set("animate")),
                    (format!("{} Dźwięk, gdy ktoś mnie zaczepi", on(p.sound)), Act::Set("sound")),
                    (format!("{} Dymek Windows przy zaczepce", on(p.notify)), Act::Set("notify")),
                    (format!("★ Słowa do wyróżniania: {}", if p.words.is_empty() { "brak" } else { &p.words }), Act::Words),
                    (format!("{} Godziny przy wiadomościach", on(p.time)), Act::Set("time")),
                    (format!("{} Lista osób", on(p.users)), Act::Set("users")),
                    (format!("{} Wejścia i wyjścia", on(p.joins)), Act::Set("joins")),
                    (format!("{} Szukaj nowej wersji na GitHubie", on(p.updates)), Act::Set("updates")),
                    ("? Pomoc i skróty".into(), Act::Help),
                ];
                items.push(if self.guest() { ("→ Zaloguj się".into(), Act::Login) } else { (format!("← Wyloguj ({})", self.me), Act::Logout) });
                let keep = if let Some(Overlay::Menu { sel, title, .. }) = &self.overlay { if title == "Ustawienia" { *sel } else { 0 } } else { 0 };
                self.overlay = Some(Overlay::Menu { title: "Ustawienia".into(), items, sel: keep });
            }
            Act::Set(k) => {
                let p = &mut self.prefs;
                match k {
                    "theme" => p.theme = match p.theme.as_str() { "auto" => "dark", "dark" => "light", _ => "auto" }.into(),
                    "media" => p.media = !p.media,
                    "animate" => p.animate = !p.animate,
                    "pics" => p.pics = match p.pics { 76.. => 75, 51..=75 => 50, 26..=50 => 25, _ => 100 },
                    "sound" => p.sound = !p.sound,
                    "notify" => p.notify = !p.notify,
                    "updates" => p.updates = !p.updates,
                    "time" => p.time = !p.time,
                    "users" => p.users = !p.users,
                    _ => p.joins = !p.joins,
                }
                p.save();
                self.images.animate = self.prefs.animate;
                self.bufs.iter_mut().chain(self.panel.as_mut()).for_each(Buf::redo);
                self.act(Act::Settings);
            }
            Act::Login => self.form(FormKind::Login, "Logowanie do Poorchat", &[("Login", false), ("Hasło", true)]),
            Act::Logout => {
                self.overlay = None;
                if let Err(e) = api::logout(&self.net.irc) {
                    self.err(e);
                }
                self.after_auth();
            }
            Act::EmotePicker => self.overlay = Some(Overlay::Emotes { query: String::new(), sel: 0 }),
            Act::NewPoll => {
                if !self.need_login() {
                    self.form(FormKind::Poll, "Nowa ankieta", &[("Pytanie", false), ("Opcja 1", false), ("Opcja 2", false), ("Opcja 3", false), ("Opcja 4", false), ("Opcja 5", false), ("Opcja 6", false), ("Czas (min)", false)]);
                }
            }
            Act::Attach => self.attach_clipboard(),
            Act::Update => {
                let Some(u) = self.update.as_mut().filter(|u| u.step == Step::Ready) else { return };
                u.step = Step::Loading;
                let work = tokio::task::spawn_blocking(zabancernik_core::update::run);
                self.net.spawn(async move { work.await.unwrap_or_else(|e| Err(e.to_string())) }, |a, r| {
                    if let Some(u) = &mut a.update {
                        u.step = if r.is_ok() { Step::Done } else { Step::Ready };
                    }
                    if let Err(e) = r {
                        a.err(e);
                    }
                });
            }
            Act::HideUpdate => self.update = None,
            Act::OpenTerminal => match std::env::current_exe().and_then(|exe| std::process::Command::new("wt.exe").arg(exe).spawn()) {
                Ok(_) => self.quit = true,
                Err(_) => {
                    self.err("Nie ma tu Windows Terminala. Otwieram stronę, z której można go pobrać");
                    self.act(Act::Open("https://aka.ms/terminal".into()));
                }
            },
            Act::HideOld => {
                self.prefs.old_ok = true;
                self.prefs.save();
            }
            Act::Help => {
                let rows = [
                    ("Kliknięcie", "link, obrazek, cytat, nick, ankieta"),
                    ("↑ / ↓", "wybór wiadomości, Enter pokazuje menu"),
                    ("PageUp / PageDown", "przewijanie (albo kółko myszy)"),
                    ("Tab", "dopełnia nick lub emotkę"),
                    ("Ctrl+↑", "ostatnio wysłany tekst"),
                    ("Ctrl+E", "wybór emotek"),
                    ("Zaznaczenie myszą", "od razu kopiuje tekst"),
                    ("Ctrl+V", "wkleja tekst albo obrazek"),
                    ("Alt+V", "wkleja obrazek, gdy Ctrl+V nie działa"),
                    ("Ctrl+T", "parzące wiadomości; ← i → zmienia stronę"),
                    ("Ctrl+F", "szukanie w rozmowie"),
                    ("Alt+Enter", "nowy wiersz"),
                    ("Alt+1…9, Alt+←/→", "zmiana kanału"),
                    ("Shift + mysz", "zaznaczanie przez sam terminal"),
                    ("Ctrl i + lub −", "rozmiar czcionki (skrót terminala)"),
                    ("F1 / F2 / F3", "pomoc / ustawienia / lista osób"),
                    ("Ctrl+C", "wyjście"),
                    ("Komendy", "/join /part /me /msg /ignore /unignore"),
                    ("", "/ankieta /hot /przypiete /plik ścieżka /login /logout"),
                ];
                self.menu("Pomoc", rows.map(|(k, d)| (format!("{k:<18} {d}"), Act::Close)).into());
            }
            Act::UserMenu(n, uid) => self.user_menu(n, uid),
            Act::MsgMenu(id) => self.msg_menu(id),
        }
    }

    fn user_menu(&mut self, n: String, uid: Option<u64>) {
        let mut v = vec![("Wspomnij".to_string(), Act::Insert(format!("{n}, ")))];
        if !self.is_me(&n) {
            v.push(("Napisz prywatnie".into(), Act::Query(n.clone(), uid)));
            if self.is_blocked(&n) {
                v.push(("Przestań ignorować".into(), Act::Raw(format!("UNBLOCK {n}"))));
            } else {
                v.push(("Ignoruj na dobę".into(), Act::Raw(format!("BLOCK {n} 86400"))));
                v.push(("Ignoruj na stałe".into(), Act::Raw(format!("BLOCK {n}"))));
            }
            if self.is_mod() {
                let ask = |q: String, c: String| Act::Confirm(q, Box::new(Act::Command(c)));
                for (l, s) in [("10 minut", 600), ("godzinę", 3600), ("dobę", 86400)] {
                    v.push((format!("Wycisz na {l}"), ask(format!("Wyciszyć {n} na {l}?"), format!(".mute {n} {s}"))));
                }
                v.push(("Zbanuj".into(), ask(format!("Zbanować {n} na stałe?"), format!(".ban {n}"))));
                v.push(("Odbanuj".into(), ask(format!("Odbanować {n}?"), format!(".unban {n}"))));
            }
        }
        self.menu(n, v);
    }

    fn msg_menu(&mut self, id: String) {
        let Some(m) = self.shown().find(&id).map(|i| self.shown().items[i].m.clone()).filter(|m| !m.system) else { return };
        let mut v = vec![("↩ Odpowiedz".to_string(), Act::Reply(id.clone()))];
        if self.panel.is_some() && self.bufs[self.cur].find(&id).is_some() {
            v.push(("→ Pokaż w czacie".into(), Act::Jump(id.clone())));
        }
        if !self.is_me(&m.nick) {
            v.push(("+ Plus".into(), Act::Vote(id.clone(), 1)));
            v.push(("− Minus".into(), Act::Vote(id.clone(), -1)));
        }
        for x in msg::media(&m, &self.titles) {
            match x {
                msg::Media::Image { src, open, .. } => v.push(("▣ Powiększ obrazek".into(), Act::View { src, open })),
                msg::Media::Card { title, url, .. } => v.push((format!("↗ {}", title.chars().take(40).collect::<String>()), Act::Open(url))),
                msg::Media::File { name, url, .. } => v.push((format!("↗ {name}"), Act::Open(url))),
                msg::Media::Spoiler => {}
            }
        }
        for (t, _) in msg::tokenize(&m.text, &Emotes::default()) {
            if let msg::Tok::Link { url, .. } = t {
                if !v.iter().any(|x| matches!(&x.1, Act::Open(u) | Act::View { open: u, .. } if *u == url)) {
                    v.push((format!("↗ {}", url.chars().take(40).collect::<String>()), Act::Open(url)));
                }
            }
        }
        v.push(("≡ Kopiuj tekst".into(), Act::Copy(msg::plain(&m.text))));
        if !m.nick.is_empty() {
            v.push((format!("@ {}…", m.nick), Act::UserMenu(m.nick.clone(), m.uid)));
        }
        if self.is_me(&m.nick) || self.is_mod() {
            v.push(("✕ Usuń wiadomość".into(), Act::Confirm("Usunąć tę wiadomość?".into(), Box::new(Act::Command(format!(".removemessage {id}"))))));
        }
        if self.is_mod() {
            v.push(("Przypnij / odepnij".into(), Act::Confirm("Przypiąć lub odpiąć tę wiadomość?".into(), Box::new(Act::Command(format!(".pinmessage {id}"))))));
        }
        self.menu(if m.nick.is_empty() { "Wiadomość".into() } else { format!("Wiadomość: {}", m.nick) }, v);
    }

    fn after_auth(&mut self) {
        self.auth = api::auth_kind(&self.net.irc);
        self.me = "Guest".into();
        if self.guest() {
            self.blocked.clear();
        }
        for b in &mut self.bufs {
            b.older = true;
            b.items.retain(|x| x.m.time != 0);
            b.redo();
        }
    }

    fn submit_form(&mut self) {
        let Some(Overlay::Form { kind, fields, busy, error, .. }) = &mut self.overlay else { return };
        if *busy {
            return;
        }
        let kind = *kind;
        let v: Vec<String> = fields.iter().map(|f| f.value.clone()).collect();
        error.clear();
        let n = self.net.clone();
        match kind {
            FormKind::Login | FormKind::LoginIrc => {
                *busy = true;
                let (name, pass) = (v[0].clone(), v[1].clone());
                self.net.spawn(async move { api::login(&n.http, &n.irc, name, pass, kind == FormKind::LoginIrc).await }, |a, r| a.logged(r));
            }
            FormKind::Code => {
                *busy = true;
                let (email, code) = (v[1].clone(), v[0].clone());
                self.net.spawn(async move { api::verify_code(&n.http, &n.irc, email, code).await }, |a, r| a.logged(r));
            }
            FormKind::Words => {
                self.overlay = None;
                self.prefs.words = v[0].split(',').map(str::trim).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(", ");
                self.prefs.save();
                self.mark_all();
            }
            FormKind::Find => {
                self.overlay = None;
                self.find(&v[0]);
            }
            FormKind::Join => {
                self.overlay = None;
                self.join(&v[0]);
            }
            FormKind::Poll => {
                let mut opts: Vec<&str> = v[1..7].iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
                let count = opts.len();
                let labels: Vec<Value> = opts.iter().map(|o| json!({ "label": o })).collect();
                opts.sort();
                opts.dedup();
                let mins = v[7].trim();
                if v[0].trim().is_empty() {
                    *error = "Wpisz pytanie".into();
                } else if count < 2 || opts.len() < count {
                    *error = "Podaj od 2 do 6 różnych opcji".into();
                } else if !mins.is_empty() && mins.parse::<u32>().is_err() {
                    *error = "Czas podaj w minutach albo zostaw pusty".into();
                } else {
                    let mut p = json!({ "question": v[0].trim(), "options": labels, "results_visibility": "public" });
                    if let Ok(m) = mins.parse::<i64>() {
                        p["closes_at"] = json!(now() / 1000 + m * 60);
                    }
                    self.overlay = None;
                    let (target, label) = (self.bufs[self.cur].name.clone(), self.rid());
                    for l in msg::build(&target, "", &[("label", label), ("+poll", p.to_string())], "") {
                        self.send(l);
                    }
                }
            }
        }
    }

    fn logged(&mut self, r: Result<api::LoginResult, String>) {
        match r {
            Ok(r) if r.status == "code" => {
                self.form(FormKind::Code, "Kod z e-maila", &[("Kod", false), ("E-mail", false)]);
                if let Some(Overlay::Form { fields, .. }) = &mut self.overlay {
                    fields[1].value = r.email;
                }
            }
            Ok(r) => {
                self.overlay = None;
                self.after_auth();
                if !r.note.is_empty() {
                    self.note(self.cur, r.note, true);
                }
            }
            Err(e) => {
                if let Some(Overlay::Form { kind, .. }) = &mut self.overlay {
                    if *kind == FormKind::Login {
                        return self.form_error(format!("{e}  (F5: spróbuj przez IRC)"));
                    }
                }
                self.form_error(e);
            }
        }
    }

    // ---------- Pisanie ----------

    fn paste(&mut self, t: &str) {
        t.chars().filter(|c| *c == '\n' || !c.is_control()).for_each(|c| self.type_char(c));
    }

    /// Tekst ma pierwszeństwo; obrazek trafia do załączników.
    fn paste_clipboard(&mut self) {
        match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
            Ok(t) if !t.is_empty() => self.paste(&t),
            _ if self.overlay.is_none() => self.attach_clipboard(),
            _ => {}
        }
    }

    fn attach_clipboard(&mut self) {
        if self.need_login() {
            return;
        }
        let png = arboard::Clipboard::new().and_then(|mut c| c.get_image()).ok().and_then(|i| {
            let img = image::RgbaImage::from_raw(i.width as u32, i.height as u32, i.bytes.into_owned())?;
            let mut out = std::io::Cursor::new(Vec::new());
            img.write_to(&mut out, image::ImageFormat::Png).ok()?;
            Some(out.into_inner())
        });
        match png {
            Some(d) => self.attach("image.png".into(), "image/png", d),
            None => self.err("W schowku nie ma obrazka"),
        }
    }

    fn attach(&mut self, name: String, mime: &str, data: Vec<u8>) {
        if self.files.len() >= 3 {
            self.err("Naraz można wysłać najwyżej 3 pliki");
        } else {
            self.files.push((name, mime.into(), data));
        }
    }

    /// Dokłada plik, jeśli tekst jest pełną ścieżką (np. po przeciągnięciu pliku na terminal).
    fn attach_path(&mut self, raw: &str) -> bool {
        let p = PathBuf::from(raw.trim().trim_matches('"'));
        if !p.is_absolute() || !p.is_file() {
            return false;
        }
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let mime = match ext.as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "webp" => "image/webp",
            "mp4" => "video/mp4",
            "webm" => "video/webm",
            _ => "application/octet-stream",
        };
        match std::fs::read(&p) {
            Ok(d) => self.attach(p.file_name().unwrap_or_default().to_string_lossy().into(), mime, d),
            Err(e) => self.err(format!("Nie udało się odczytać pliku: {e}")),
        }
        true
    }

    fn clear_input(&mut self) {
        self.input.clear();
        self.caret = 0;
    }

    fn submit(&mut self) {
        let text = self.input.trim().to_string();
        if self.sending || (text.is_empty() && self.files.is_empty()) {
            return;
        }
        if self.attach_path(&text) {
            return self.clear_input();
        }
        if text.starts_with('/') && !text.starts_with("//") {
            if self.command(&text) {
                self.clear_input();
            }
            return;
        }
        if self.need_login() {
            return;
        }
        if self.status.is_err() {
            return self.err("Brak połączenia, wiadomość została w polu");
        }
        self.panel = None;
        let (target, id) = (self.bufs[self.cur].name.clone(), self.bufs[self.cur].id);
        let text = text.strip_prefix('/').filter(|t| t.starts_with('/')).unwrap_or(&text).to_string();
        let reply = self.reply.as_ref().map(|r| r.0.clone()).unwrap_or_default();
        if self.files.is_empty() {
            return self.deliver(target, text, reply, String::new());
        }
        let Some(id) = id else { return self.err("Pliki można wysyłać tylko na kanał") };
        self.sending = true;
        let (n, files) = (self.net.clone(), self.files.clone());
        self.net.spawn(
            async move {
                let mut done = Vec::new();
                for (name, mime, data) in files {
                    done.push(api::upload(&n.http, &n.irc, id, &name, &mime, data).await?);
                }
                Ok::<_, String>(Value::Array(done).to_string())
            },
            move |a, r| {
                a.sending = false;
                match r {
                    Ok(att) => a.deliver(target, text, reply, att),
                    Err(e) => a.err(format!("Plik nie został wysłany: {e}")),
                }
            },
        );
    }

    fn deliver(&mut self, target: String, text: String, reply: String, attachments: String) {
        let (label, batch) = (self.rid(), self.rid());
        for l in msg::build(&target, &text, &[("label", label.clone()), ("+reply", reply), ("+attachments", attachments)], &batch) {
            if !self.send(l) {
                return;
            }
        }
        self.waiting.insert(label.clone(), target.clone());
        self.net.spawn(tokio::time::sleep(std::time::Duration::from_secs(8)), move |a, ()| {
            if let Some(i) = a.waiting.remove(&label).and_then(|t| a.pos(&t)) {
                a.note(i, "Serwer nie potwierdził ostatniej wiadomości", true);
            }
        });
        // W trakcie wysyłania pliku można już pisać coś nowego.
        if self.input.trim().trim_start_matches('/') == text.trim_start_matches('/') {
            self.clear_input();
            self.reply = None;
        }
        self.sent = text;
        self.files.clear();
        self.act(Act::Latest);
    }

    fn command(&mut self, text: &str) -> bool {
        let (name, arg) = text[1..].split_once(char::is_whitespace).unwrap_or((&text[1..], ""));
        let (arg, target) = (arg.trim(), self.bufs[self.cur].name.clone());
        let first = arg.split_whitespace().next().unwrap_or("").to_string();
        match low(name).as_str() {
            "join" | "j" if arg.is_empty() => self.act(Act::Buffer(String::new())),
            "join" | "j" => self.join(arg),
            "part" | "leave" => self.act(Act::CloseBuffer(target)),
            "me" if !arg.is_empty() => {
                if self.need_login() {
                    return false;
                }
                self.send(format!("PRIVMSG {target} :\x01ACTION {}\x01", arg.replace('\n', " ")));
            }
            "msg" | "query" if low(&first) == "poorchat" => self.act(Act::Login),
            "msg" | "query" if !first.is_empty() => {
                if self.need_login() {
                    return false;
                }
                self.act(Act::Query(first.clone(), None));
                let body = arg[first.len()..].trim().replace('\n', " ");
                if !body.is_empty() {
                    self.send(format!("PRIVMSG {first} :{body}"));
                }
            }
            "ignore" if !first.is_empty() => self.act(Act::Raw(format!("BLOCK {first}"))),
            "unignore" if !first.is_empty() => self.act(Act::Raw(format!("UNBLOCK {first}"))),
            // Hasło wpisane w komendzie zostałoby na ekranie, więc zawsze pokazujemy formularz.
            "login" => self.act(Act::Login),
            "logout" => self.act(Act::Logout),
            "hot" => self.act(Act::Hot),
            "ankieta" | "poll" => self.act(Act::NewPoll),
            "obrazek" | "img" => self.act(Act::Attach),
            "plik" | "file" => {
                if self.need_login() {
                    return false;
                }
                if !self.attach_path(arg) {
                    self.err("Podaj pełną ścieżkę do pliku, np. /plik C:\\obrazki\\kot.png");
                }
            }
            "przypiete" | "przypięte" => self.act(Act::Pins),
            "slowa" | "słowa" => self.act(Act::Words),
            "szukaj" | "find" if arg.is_empty() => self.act(Act::Find),
            "szukaj" | "find" => self.find(arg),
            "clear" => self.bufs[self.cur].items.clear(),
            "help" | "pomoc" => self.act(Act::Help),
            "quit" | "exit" => self.quit = true,
            _ => {
                self.err(format!("Nie znam komendy /{name}. F1 pokazuje pomoc. Tekst od „/” wyślesz jako „//tekst”."));
                return false;
            }
        }
        true
    }

    fn complete(&mut self, back: bool) {
        if self.comp.is_none() {
            let start = self.input[..self.caret].rfind(char::is_whitespace).map_or(0, |i| i + self.input[i..].chars().next().unwrap().len_utf8());
            let q = low(self.input[start..self.caret].trim_start_matches('@'));
            if q.is_empty() {
                return;
            }
            let b = &self.bufs[self.cur];
            let tail = if start == 0 { ", " } else { " " };
            let mut items: Vec<_> = b.users.iter().filter(|(k, _)| k.starts_with(&q) && *k != "guest").map(|(_, u)| (format!("{}{tail}", u.nick), u.nick.clone(), None)).collect();
            let mut em: Vec<_> = b.emotes.files.iter().filter(|(n, _)| low(n).starts_with(&q)).map(|(n, f)| (format!("{n} "), n.clone(), Some(f.clone()))).collect();
            em.sort();
            items.extend(em);
            items.truncate(8);
            if items.is_empty() {
                return;
            }
            let sel = items.len() - 1;
            self.comp = Some(Completion { items, sel: if back { 0 } else { sel }, start, end: self.caret });
        }
        let c = self.comp.as_mut().unwrap();
        let n = c.items.len();
        c.sel = (c.sel + if back { n - 1 } else { 1 }) % n;
        let t = c.items[c.sel].0.clone();
        self.input.replace_range(c.start..c.end, &t);
        c.end = c.start + t.len();
        self.caret = c.end;
    }

    // ---------- Klawiatura i mysz ----------

    pub fn handle(&mut self, e: Ev) {
        if self.drag.is_some() && !matches!(e, Ev::Term(_)) {
            return self.held.push(e);
        }
        match e {
            Ev::Do(f) => f(self),
            Ev::Irc(e) => self.on_irc(e),
            Ev::Image(k, f) => self.images.done(k, f),
            Ev::Term(Event::Key(k)) if k.kind != KeyEventKind::Release => self.key(k),
            // Terminal bez tekstu w schowku potrafi przysłać puste wklejenie: wtedy jest tam obrazek.
            Ev::Term(Event::Paste(t)) if t.is_empty() => self.paste_clipboard(),
            Ev::Term(Event::Paste(t)) => self.paste(&t),
            Ev::Term(Event::FocusGained) => {
                self.focused = true;
                let b = &mut self.bufs[self.cur];
                if b.offset == 0 {
                    b.unread = 0;
                    b.hit = false;
                }
            }
            Ev::Term(Event::FocusLost) => {
                self.focused = false;
                self.drag = None;
                self.mark_seen();
            }
            Ev::Term(Event::Mouse(m)) => self.mouse(m.kind, Position::new(m.column, m.row)),
            Ev::Term(Event::Resize(..)) => self.drag = None,
            Ev::Term(_) => {}
        }
        if self.drag.is_none() {
            for e in std::mem::take(&mut self.held) {
                self.handle(e);
            }
        }
    }

    /// Trafia tam, gdzie jest fokus: do okna albo do pola wiadomości.
    pub fn type_char(&mut self, c: char) {
        match &mut self.overlay {
            Some(Overlay::Form { fields, sel, .. }) if c != '\n' => fields[*sel].value.push(c),
            Some(Overlay::Emotes { query, sel }) if c != '\n' => {
                query.push(c);
                *sel = 0;
            }
            Some(_) => {}
            None => {
                self.comp = None;
                self.sel = None;
                if self.input.len() < 4000 {
                    self.input.insert(self.caret, c);
                    self.caret += c.len_utf8();
                }
            }
        }
    }

    pub fn picker_list(&self, query: &str) -> Vec<(String, String)> {
        let q = low(query);
        let mut v: Vec<_> = self.bufs[self.cur].emotes.files.iter().filter(|(n, _)| low(n).contains(&q)).map(|(n, f)| (n.clone(), f.clone())).collect();
        v.sort_by_key(|x| low(&x.0));
        v
    }

    pub fn scroll(&mut self, rows: isize) {
        self.sel = None;
        let b = self.shown_mut();
        if rows > 0 && b.at_top {
            return self.load_older();
        }
        b.offset = b.offset.saturating_add_signed(rows);
        if b.offset == 0 {
            b.unread = 0;
            b.hit = false;
        }
    }

    fn select(&mut self, up: bool) {
        let b = self.shown();
        let ok = |x: &Item| !x.m.system && !self.is_blocked(&x.m.nick);
        let at = self.sel.as_ref().and_then(|s| b.find(s));
        let next = if up {
            b.items[..at.unwrap_or(b.items.len())].iter().rfind(|x| ok(x))
        } else {
            at.and_then(|i| b.items[i + 1..].iter().find(|x| ok(x)))
        };
        match next.map(|x| x.m.id.clone()) {
            Some(id) => self.sel = Some(id),
            None if up => self.load_older(),
            None => self.act(Act::Latest),
        }
    }

    fn key(&mut self, k: KeyEvent) {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL) && !k.modifiers.contains(KeyModifiers::ALT);
        let alt = k.modifiers.contains(KeyModifiers::ALT) && !k.modifiers.contains(KeyModifiers::CONTROL);
        self.drag = None;
        // Zaznaczenie już jest w schowku, więc odruchowe Ctrl+C nie ma zamykać programu.
        if std::mem::take(&mut self.copied) > 0 && ctrl && k.code == KeyCode::Char('c') {
            return;
        }
        if ctrl && k.code == KeyCode::Char('v') {
            return self.paste_clipboard();
        }
        if ctrl && matches!(k.code, KeyCode::Char('c' | 'q')) {
            self.quit = true;
            return;
        }
        if self.overlay.is_some() {
            return self.overlay_key(k.code);
        }
        let prev = |s: &str, i: usize| s[..i].char_indices().next_back().map_or(0, |x| x.0);
        match k.code {
            KeyCode::Tab => return self.complete(false),
            KeyCode::BackTab => return self.complete(true),
            _ => self.comp = None,
        }
        match k.code {
            KeyCode::Char('e') if ctrl => self.act(Act::EmotePicker),
            KeyCode::Char('t') if ctrl => self.act(Act::Hot),
            KeyCode::Char('f') if ctrl => self.act(Act::Find),
            KeyCode::Char('v') if alt => self.act(Act::Attach),
            KeyCode::Char('u') if ctrl => self.clear_input(),
            KeyCode::Char('w') if ctrl => {
                let cut = self.input[..self.caret].trim_end().rfind(char::is_whitespace).map_or(0, |i| i + self.input[i..].chars().next().unwrap().len_utf8());
                self.input.replace_range(cut..self.caret, "");
                self.caret = cut;
            }
            KeyCode::Char(c @ '1'..='9') if alt => self.activate(c as usize - '1' as usize),
            KeyCode::Left if alt => self.activate((self.cur + self.bufs.len() - 1) % self.bufs.len()),
            KeyCode::Right if alt => self.activate((self.cur + 1) % self.bufs.len()),
            KeyCode::F(1) => self.act(Act::Help),
            KeyCode::F(2) => self.act(Act::Settings),
            KeyCode::F(3) => self.act(Act::Users),
            KeyCode::PageUp => self.scroll(self.page as isize),
            KeyCode::PageDown => self.scroll(-(self.page as isize)),
            KeyCode::Up if ctrl && self.input.is_empty() => self.act(Act::Insert(self.sent.clone())),
            KeyCode::Up => self.select(true),
            KeyCode::Down if self.sel.is_some() => self.select(false),
            KeyCode::Down => self.scroll(-3),
            KeyCode::Enter if alt || k.modifiers.contains(KeyModifiers::SHIFT) => self.type_char('\n'),
            KeyCode::Enter => match self.sel.clone().filter(|_| self.input.is_empty()) {
                Some(id) => self.act(Act::MsgMenu(id)),
                None => self.submit(),
            },
            KeyCode::Esc => {
                if self.sel.take().is_none() && self.reply.take().is_none() && self.panel.take().is_none() && !self.files.is_empty() {
                    self.files.pop();
                }
            }
            KeyCode::Backspace if self.caret > 0 => {
                let i = prev(&self.input, self.caret);
                self.input.remove(i);
                self.caret = i;
            }
            KeyCode::Delete if self.caret < self.input.len() => {
                self.input.remove(self.caret);
            }
            KeyCode::Left | KeyCode::Right if self.input.is_empty() && self.panel.as_ref().is_some_and(|p| p.page > 0) => {
                let page = self.panel.as_ref().unwrap().page;
                self.act(Act::HotPage(if k.code == KeyCode::Left { page.saturating_sub(1) } else { page + 1 }));
            }
            KeyCode::Left => self.caret = prev(&self.input, self.caret),
            KeyCode::Right => self.caret += self.input[self.caret..].chars().next().map_or(0, char::len_utf8),
            KeyCode::Home => self.caret = 0,
            KeyCode::End if self.input.is_empty() => self.act(Act::Latest),
            KeyCode::End => self.caret = self.input.len(),
            // AltGr (polskie litery) przychodzi jako Ctrl+Alt, dlatego nie odrzucamy go wyżej.
            KeyCode::Char(c) if !ctrl && !alt => self.type_char(c),
            _ => {}
        }
    }

    fn overlay_key(&mut self, k: KeyCode) {
        let count = if let Some(Overlay::Emotes { query, .. }) = &self.overlay { self.picker_list(query).len() } else { 0 };
        let mut run = None;
        match self.overlay.as_mut().unwrap() {
            Overlay::Menu { items, sel, .. } => match k {
                KeyCode::Up => *sel = (*sel + items.len() - 1) % items.len(),
                KeyCode::Down | KeyCode::Tab => *sel = (*sel + 1) % items.len(),
                KeyCode::Enter => run = Some(items[*sel].1.clone()),
                KeyCode::Esc => run = Some(Act::Close),
                _ => {}
            },
            Overlay::Form { fields, sel, kind, .. } => match k {
                KeyCode::Up | KeyCode::BackTab => *sel = (*sel + fields.len() - 1) % fields.len(),
                KeyCode::Down | KeyCode::Tab => *sel = (*sel + 1) % fields.len(),
                KeyCode::F(5) if *kind == FormKind::Login => {
                    *kind = FormKind::LoginIrc;
                    self.submit_form();
                }
                KeyCode::Enter if *sel + 1 < fields.len() && fields[*sel + 1].value.is_empty() && *kind != FormKind::Poll => *sel += 1,
                KeyCode::Enter => self.submit_form(),
                KeyCode::Backspace => {
                    fields[*sel].value.pop();
                }
                KeyCode::Char(c) => fields[*sel].value.push(c),
                KeyCode::Esc => run = Some(Act::Close),
                _ => {}
            },
            Overlay::Viewer { open, .. } => match k {
                KeyCode::Enter | KeyCode::Char('o') => run = Some(Act::Open(open.clone())),
                _ => run = Some(Act::Close),
            },
            Overlay::Emotes { query, sel } => match k {
                KeyCode::Up => *sel = sel.saturating_sub(1),
                KeyCode::Down | KeyCode::Tab => *sel = (*sel + 1).min(count.saturating_sub(1)),
                KeyCode::PageUp => *sel = sel.saturating_sub(10),
                KeyCode::PageDown => *sel = (*sel + 10).min(count.saturating_sub(1)),
                KeyCode::Backspace => {
                    query.pop();
                    *sel = 0;
                }
                KeyCode::Char(c) => {
                    query.push(c);
                    *sel = 0;
                }
                KeyCode::Esc => run = Some(Act::Close),
                KeyCode::Enter => {
                    let (q, s) = (query.clone(), *sel);
                    run = self.picker_list(&q).get(s).map(|x| Act::Insert(format!("{} ", x.0)));
                }
                _ => {}
            },
        }
        if let Some(a) = run {
            self.act(a);
        }
    }

    fn mouse(&mut self, k: MouseEventKind, p: Position) {
        let hit = || self.zones.iter().rev().find(|z| z.0.contains(p)).map(|z| z.1.clone());
        let spot = || self.spots.iter().find(|s| s.0.contains(p)).map(|s| s.1.clone());
        match k {
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown if self.drag.is_some() => {}
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let up = matches!(k, MouseEventKind::ScrollUp);
                match &mut self.overlay {
                    Some(Overlay::Emotes { .. } | Overlay::Menu { .. }) => self.overlay_key(if up { KeyCode::Up } else { KeyCode::Down }),
                    Some(_) => {}
                    None if self.side.contains(p) => self.side_offset = if up { self.side_offset.saturating_sub(3) } else { self.side_offset + 3 },
                    None => self.scroll(if up { 3 } else { -3 }),
                }
            }
            // Kliknięcie działa przy puszczeniu, bo dopiero wtedy wiadomo, że to nie zaznaczanie.
            MouseEventKind::Down(MouseButton::Left) if self.overlay.is_none() && self.chat.contains(p) => {
                self.drag = Some(Drag { from: p, to: p, moved: false, act: hit() });
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                if let Some(d) = &mut self.drag {
                    let c = self.chat;
                    d.to = Position::new(p.x.clamp(c.x, c.right() - 1), p.y.clamp(c.y, c.bottom() - 1));
                    d.moved |= d.to != d.from;
                    self.hover = None;
                }
            }
            MouseEventKind::Up(MouseButton::Left) | MouseEventKind::Moved if self.drag.is_some() => {
                let d = self.drag.take().unwrap();
                if d.moved {
                    let t = crate::view::picked(&self.lines, d.from, d.to);
                    if !t.is_empty() {
                        self.act(Act::Copy(t));
                    }
                } else if let Some(a) = d.act {
                    self.act(a);
                }
            }
            MouseEventKind::Moved => {
                let h = if self.overlay.is_some() { None } else { spot() };
                self.hover = h;
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(a) = hit() {
                    self.act(a);
                } else if self.overlay.is_some() {
                    self.act(Act::Close);
                }
            }
            MouseEventKind::Down(MouseButton::Right) if self.overlay.is_none() => match (hit(), spot()) {
                (Some(a @ Act::UserMenu(..)), _) => self.act(a),
                (Some(Act::Buffer(n)), _) if !n.is_empty() => {
                    let t = if n.starts_with('#') { "Opuść kanał" } else { "Zamknij rozmowę" };
                    self.menu(n.clone(), vec![(t.into(), Act::CloseBuffer(n)), ("Anuluj".into(), Act::Close)]);
                }
                (_, Some(id)) => self.act(Act::MsgMenu(id)),
                _ => {}
            },
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zabancernik_core::irc::Auth;
    use ratatui::{backend::TestBackend, crossterm::event::MouseEvent, Terminal};
    use tokio::sync::mpsc::UnboundedReceiver;

    struct T {
        a: App,
        out: UnboundedReceiver<String>,
        term: Terminal<TestBackend>,
        _rx: std::sync::mpsc::Receiver<Ev>,
        _rt: tokio::runtime::Runtime,
    }

    impl T {
        /// Program bez sieci: HTTP idzie w pustkę, a linie IRC do kolejki.
        fn new(auth: Auth) -> T {
            let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
            let guard = rt.enter();
            let http = zabancernik_core::Client::builder().proxy(reqwest::Proxy::all("http://127.0.0.1:9").unwrap()).build().unwrap();
            let irc = Arc::new(Irc::new(auth));
            let out = irc.loopback();
            let (tx, rx) = std::sync::mpsc::channel();
            let prefs = Prefs { theme: "dark".into(), media: true, animate: true, pics: 100, sound: true, time: true, users: true, joins: false, hot_range: 24, hot_polls: true, notify: false, updates: false, words: String::new(), hidden_pins: Vec::new(), checked: 0, old_ok: false, channels: vec!["#pancernik".into()] };
            let mut a = App::new(Net { http: http.clone(), irc, tx: tx.clone() }, Images::plain(http, tx), prefs);
            a.status = Ok(());
            drop(guard);
            let mut t = T { a, out, term: Terminal::new(TestBackend::new(120, 40)).unwrap(), _rx: rx, _rt: rt };
            t.irc(":s 001 Guest :hej");
            t
        }
        fn logged() -> T {
            let mut t = T::new(Auth::Token("x".into()));
            t.irc(":Guest NICK :Ja");
            t
        }
        fn with(&mut self, f: impl FnOnce(&mut App)) {
            let _g = self._rt.handle().clone();
            let _g = _g.enter();
            f(&mut self.a)
        }
        fn irc(&mut self, l: &str) {
            let l = zabancernik_core::irc::parse(l).unwrap();
            self.with(|a| a.handle(Ev::Irc(IrcEv::Line(l))));
        }
        fn key(&mut self, k: KeyCode, m: KeyModifiers) {
            self.with(|a| a.handle(Ev::Term(Event::Key(KeyEvent::new(k, m)))));
        }
        fn write(&mut self, s: &str) {
            s.chars().for_each(|c| self.key(KeyCode::Char(c), KeyModifiers::NONE));
        }
        fn enter(&mut self) {
            self.key(KeyCode::Enter, KeyModifiers::NONE);
        }
        fn screen(&mut self) -> Vec<String> {
            let g = self._rt.handle().clone();
            let _g = g.enter();
            let a = &mut self.a;
            self.term.draw(|f| { crate::view::draw(f, a); }).unwrap();
            let b = self.term.backend().buffer();
            (0..40).map(|y| (0..120).map(|x| b[(x, y)].symbol()).collect()).collect()
        }
        fn shows(&mut self, s: &str) -> bool {
            self.screen().iter().any(|l| l.contains(s))
        }
        fn click(&mut self, s: &str) {
            let rows = self.screen();
            let (y, l) = rows.iter().enumerate().rfind(|(_, l)| l.contains(s)).unwrap_or_else(|| panic!("nie ma „{s}” na ekranie:\n{}", rows.join("\n")));
            let x = unicode_width::UnicodeWidthStr::width(&l[..l.find(s).unwrap()]) as u16;
            self.mouse(MouseEventKind::Down(MouseButton::Left), x, y as u16);
            self.mouse(MouseEventKind::Up(MouseButton::Left), x, y as u16);
        }
        fn mouse(&mut self, kind: MouseEventKind, column: u16, row: u16) {
            let e = MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE };
            self.with(|a| a.handle(Ev::Term(Event::Mouse(e))));
        }
        fn sent(&mut self) -> Vec<String> {
            std::iter::from_fn(|| self.out.try_recv().ok()).collect()
        }
    }

    #[test]
    fn resize_wraps_again() {
        let mut t = T::logged();
        t.irc("@msgid=u1 :s 353 Ja = #pancernik :Ola Ela Jan");
        for i in 0..40 {
            t.irc(&format!("@msgid=w{i} :Ola PRIVMSG #pancernik :nr{i} {}koniec{i}", "długie słowa ".repeat(14)));
        }
        let shown = |t: &mut T, w: u16| {
            t.term.backend_mut().resize(w, 40);
            let a = &mut t.a;
            t.term.draw(|f| { crate::view::draw(f, a); }).unwrap();
            let b = t.term.backend().buffer();
            // Bez paska osób, który zaczyna się 24 kolumny od prawej.
            let end = if w >= 90 { w - 24 } else { w };
            (0..40).map(|y| (0..end).map(|x| b[(x, y)].symbol()).collect::<String>() + "\n").collect::<String>()
        };
        for w in [200, 100, 60, 150, 91, 89] {
            let s = shown(&mut t, w);
            let last = s.split("nr39").nth(1).unwrap_or_else(|| panic!("szerokość {w}:\n{s}"));
            assert!(last.contains("koniec39"), "urwane przy szerokości {w}:\n{s}");
            assert_eq!(last.matches("długie").count(), 14, "szerokość {w}:\n{s}");
        }
        // Czytane miejsce zostaje na ekranie, gdy ktoś przewinął w górę.
        shown(&mut t, 200);
        t.a.scroll(41);
        let bottom = |s: &str| s.rfind("nr").map(|i| s[i..].split_whitespace().next().unwrap().to_string());
        let before = bottom(&shown(&mut t, 200));
        assert!(before.is_some() && before.as_deref() != Some("nr39"), "{before:?}");
        for w in [70, 200, 120, 200] {
            assert_eq!(bottom(&shown(&mut t, w)), before, "szerokość {w}");
        }
    }

    #[test]
    fn mouse_selection_copies() {
        let mut t = T::logged();
        let long = "słowo ".repeat(30);
        t.irc(&format!("@msgid=a1 :Ola PRIVMSG #pancernik :{long}"));
        t.irc("@msgid=a2 :Ela PRIVMSG #pancernik :drugi wpis");
        let rows = t.screen();
        let at = |s: &str| {
            let y = rows.iter().position(|l| l.contains(s)).unwrap();
            (unicode_width::UnicodeWidthStr::width(&rows[y][..rows[y].find(s).unwrap()]) as u16, y as u16)
        };
        let (from, to) = (at("Ola: "), at("wpis"));
        t.mouse(MouseEventKind::Down(MouseButton::Left), from.0, from.1);
        t.screen();
        t.mouse(MouseEventKind::Drag(MouseButton::Left), to.0 + 3, to.1);
        // Nowa wiadomość czeka na koniec zaznaczania.
        t.irc("@msgid=a3 :Ela PRIVMSG #pancernik :trzeci");
        assert!(!t.shows("trzeci"));
        let d = t.a.drag.as_ref().unwrap();
        let text = crate::view::picked(&t.a.lines, d.from, d.to);
        let (first, second) = text.split_once('\n').unwrap();
        assert_eq!(first, format!("Ola: {}", long.trim_end()), "zawinięta wiadomość to jeden wiersz");
        assert!(second.ends_with("Ela: drugi wpis"), "{second}");
        assert_eq!(crate::view::picked(&t.a.lines, d.to, d.from), text, "zaznaczanie od dołu");
        t.mouse(MouseEventKind::Up(MouseButton::Left), to.0 + 3, to.1);
        assert!(t.shows("trzeci") && t.shows("Skopiowano"));
        t.key(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(!t.a.quit, "Ctrl+C zaraz po zaznaczeniu nie zamyka");
        t.key(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(t.a.quit);
    }

    #[test]
    fn update_bar() {
        let mut t = T::logged();
        t.with(|a| a.update = Some(Update { version: "9.9.9".into(), url: "https://github.com/".into(), step: Step::Ready }));
        assert!(t.shows("NOWA WERSJA 9.9.9") && t.shows("Zaktualizuj"));
        t.with(|a| a.update.as_mut().unwrap().step = Step::Done);
        assert!(t.shows("uruchom ponownie") && !t.shows("Zaktualizuj"));
        t.with(|a| a.act(Act::HideUpdate));
        assert!(!t.shows("NOWA WERSJA"));
    }

    #[test]
    fn old_console() {
        let mut t = T::logged();
        assert!(!t.shows("Windows Terminalu") && t.shows("⌕ Szukaj"));
        t.a.images.old = true;
        assert!(t.shows("Otwórz w Windows Terminalu"));
        let odd: String = t.screen().concat().chars().filter(|c| "↗▣✕↩★◆▤✚✓╭◐◉◈▾▶⌕⋯".contains(*c) && *c != '╭').collect();
        assert!(odd.is_empty(), "znaki spoza Consolas: {odd}");
        t.with(|a| a.act(Act::HideOld));
        assert!(!t.shows("Windows Terminalu"));
    }

    #[test]
    fn poll_vote_needs_confirmation() {
        let mut t = T::logged();
        t.irc("@msgid=a1;poorchat.net/poll={\"question\":\"Kot\\sczy\\spies?\",\"options\":[{\"id\":7,\"label\":\"Kot\",\"votes\":3},{\"id\":8,\"label\":\"Pies\",\"votes\":1}],\"total_votes\":4} :Ola PRIVMSG #pancernik :");
        assert!(t.shows("Kot czy pies?") && t.shows("75% (3)") && t.shows("głosów: 4"));
        t.click("Pies");
        assert!(t.sent().is_empty(), "głos bez potwierdzenia");
        t.click("Tak");
        assert_eq!(t.sent(), ["PRIVMSG #pancernik :.pollvote 8 a1"]);
    }

    #[test]
    fn reply_multiline_and_mention() {
        let mut t = T::logged();
        t.irc("@msgid=a1 :Ola PRIVMSG #pancernik :hej Ja, co tam");
        assert!(t.a.bufs[0].items[0].m.mention && t.a.bell);
        t.key(KeyCode::Up, KeyModifiers::NONE);
        t.enter();
        t.click("Odpowiedz");
        assert!(t.shows("↩ Ola: hej Ja"));
        t.write("raz");
        t.key(KeyCode::Enter, KeyModifiers::ALT);
        t.write("dwa");
        t.enter();
        let s = t.sent();
        assert!(s[0].starts_with("@") && s[0].contains("+reply=a1") && s[0].contains("BATCH +"), "{s:?}");
        assert!(s.iter().any(|l| l.ends_with(":raz")) && s.iter().any(|l| l.ends_with(":dwa")), "{s:?}");
        assert!(t.a.input.is_empty() && t.a.reply.is_none());
    }

    #[test]
    fn moderation_only_for_moderators() {
        let mut t = T::logged();
        t.irc(":s 353 Ja = #pancernik :+Ja Ola");
        t.irc("@msgid=a1 :Ola PRIVMSG #pancernik :spam");
        t.with(|a| a.act(Act::MsgMenu("a1".into())));
        assert!(!t.shows("Usuń wiadomość"));
        t.irc(":s MODE #pancernik +o Ja");
        t.with(|a| a.act(Act::MsgMenu("a1".into())));
        t.click("Usuń wiadomość");
        t.click("Nie");
        assert!(t.sent().is_empty());
        t.with(|a| a.act(Act::MsgMenu("a1".into())));
        t.click("Usuń wiadomość");
        t.click("Tak");
        assert_eq!(t.sent(), ["PRIVMSG #pancernik :.removemessage a1"]);
        t.irc("@poorchat.net/clear={\"creator_name\":\"Ja\"} :s CLEARMESSAGE #pancernik a1");
        assert!(t.shows("usunięta przez Ja") && !t.shows("spam"));
    }

    #[test]
    fn new_poll_checks_options() {
        let mut t = T::logged();
        t.with(|a| a.act(Act::NewPoll));
        t.write("Pytanie?");
        t.enter();
        assert!(t.shows("Podaj od 2 do 6"));
        for o in ["A", "B"] {
            t.key(KeyCode::Tab, KeyModifiers::NONE);
            t.write(o);
        }
        t.enter();
        let s = t.sent();
        assert!(s.len() == 1 && s[0].contains("+poll={") && s[0].contains("Pytanie?"), "{s:?}");
    }

    #[test]
    fn pins_completion_and_blocking() {
        let mut t = T::logged();
        t.irc(":s 353 Ja = #pancernik :@lasiu Olaf Guest");
        t.irc(r#":s PINMESSAGE #pancernik pin p1 :{"uuid":"p1","id":"p1","message":"ważne","user":{"name":"lasiu"}}"#);
        assert_eq!(t.a.bufs[0].pins.len(), 1);
        t.irc(":s PINMESSAGE #pancernik unpin p1");
        assert!(t.a.bufs[0].pins.is_empty());
        t.write("ola");
        t.key(KeyCode::Tab, KeyModifiers::NONE);
        assert_eq!(t.a.input, "Olaf, ");
        t.irc("@msgid=b1 :Olaf PRIVMSG #pancernik :widoczne");
        assert!(t.shows("widoczne"));
        t.irc(r#":s BLOCK Olaf :{"name":"Olaf"}"#);
        assert!(!t.shows("widoczne"));
    }

    #[test]
    fn own_messages_stand_out() {
        let mut t = T::logged();
        let me = t.a.me.clone();
        t.irc(&format!("@msgid=w1 :{me} PRIVMSG #pancernik :moje"));
        t.irc("@msgid=w2 :Ola PRIVMSG #pancernik :cudze");
        let s = t.screen();
        assert!(s.iter().any(|l| l.contains('▎') && l.contains(&format!(" {me}  moje"))));
        assert!(s.iter().any(|l| !l.contains('▎') && l.contains("Ola: cudze")));
    }

    #[test]
    fn own_words_are_marked() {
        let mut t = T::logged();
        t.irc("@msgid=s1 :Ola PRIVMSG #pancernik :gramy w Szachy?");
        t.irc("@msgid=s2 :Ola PRIVMSG #pancernik :szachyści");
        t.a.prefs.words = "kot, szachy".into();
        t.a.mark_all();
        assert!(t.a.bufs[0].items[0].m.mention && !t.a.bufs[0].items[1].m.mention);
    }

    #[test]
    fn hidden_pins_stay_hidden() {
        let mut t = T::logged();
        let pin = |id: &str| Msg { id: id.into(), ..Default::default() };
        t.a.bufs[0].pins = vec![pin("a"), pin("b")];
        assert!(!t.a.pins_hidden());
        t.a.act(Act::HidePins);
        assert!(t.a.pins_hidden() && t.a.prefs.hidden_pins.len() == 2);
        t.a.bufs[0].pins.insert(0, pin("c"));
        assert!(!t.a.pins_hidden());
    }

    #[test]
    fn delivery_keeps_new_text() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let _guard = rt.enter();
        let mut t = T::logged();
        t.a.input = "nowy tekst".into();
        t.a.deliver("#pancernik".into(), "wysłany".into(), String::new(), "[]".into());
        assert_eq!((t.a.input.as_str(), t.a.sent.as_str()), ("nowy tekst", "wysłany"));
        t.a.input = "drugi".into();
        t.a.deliver("#pancernik".into(), "drugi".into(), String::new(), String::new());
        assert!(t.a.input.is_empty());
    }

    #[test]
    fn hot_pages() {
        let mut t = T::logged();
        t.a.bufs[0].id = Some(24);
        t.with(|a| a.act(Act::Hot));
        let p = t.a.panel.as_mut().unwrap();
        p.pages = 57;
        assert!(t.shows("1  2  3  4  …  57"));
        t.click("57");
        assert_eq!(t.a.panel.as_ref().unwrap().page, 57);
        t.key(KeyCode::Right, KeyModifiers::NONE);
        assert_eq!(t.a.panel.as_ref().unwrap().page, 57);
        t.key(KeyCode::Left, KeyModifiers::NONE);
        assert_eq!(t.a.panel.as_ref().unwrap().page, 56);
        t.click("Następna");
        assert_eq!(t.a.panel.as_ref().unwrap().page, 57);
    }

    #[test]
    fn unread_line_and_search() {
        let mut t = T::logged();
        t.irc("@msgid=a1 :Ola PRIVMSG #pancernik :stara");
        t.with(|a| a.handle(Ev::Term(Event::FocusLost)));
        t.irc("@msgid=a2 :Ola PRIVMSG #pancernik :nowsza");
        t.irc("@msgid=a3 :Ela PRIVMSG #pancernik :trzecia");
        let s = t.screen();
        let at = |x: &str| s.iter().position(|l| l.contains(x)).unwrap();
        assert!(at("stara") + 1 == at(" nowe ") && at(" nowe ") + 1 == at("nowsza"));
        t.with(|a| a.handle(Ev::Term(Event::FocusGained)));
        t.with(|a| a.handle(Ev::Term(Event::FocusLost)));
        assert!(!t.shows(" nowe "));
        t.write("/szukaj ELA");
        t.enter();
        assert!(t.shows("trzecia") && !t.shows("nowsza"));
    }

    #[test]
    fn guest_cannot_send() {
        let mut t = T::new(Auth::Guest);
        t.write("hej");
        t.enter();
        assert!(t.sent().is_empty() && t.shows("Logowanie do Poorchat"));
        assert_eq!(t.a.input, "hej");
    }

    #[test]
    fn view_stays_put_while_reading() {
        let mut t = T::logged();
        for i in 0..80 {
            t.irc(&format!("@msgid=m{i} :Ola PRIVMSG #pancernik :numer {i}."));
        }
        t.screen();
        t.with(|a| a.scroll(20));
        let before = t.screen()[5].clone();
        t.irc("@msgid=nowa :Ola PRIVMSG #pancernik :świeża");
        assert_eq!(t.screen()[5], before);
        assert!(t.shows("Nowe wiadomości: 1"));
        t.with(|a| a.act(Act::Latest));
        assert!(t.shows("świeża"));
    }
}
