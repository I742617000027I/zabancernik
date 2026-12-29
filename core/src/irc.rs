//! Połączenie IRC z Poorchat: TLS, rejestracja, logowanie i ponowne łączenie.
//! Znaczenie wiadomości rozumie interfejs; tu tylko rozbijamy linie na części.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};

use serde::Serialize;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    sync::{mpsc, Notify},
    time::{sleep, timeout},
};

use crate::tls;

const DEMO: bool = cfg!(feature = "demo");
const HOST: &str = if DEMO { "127.0.0.1" } else { "irc.poorchat.net" };
const PORT: u16 = if DEMO { 8798 } else { 6697 };
/// Serwer wysyła PING co minutę, więc dłuższa cisza oznacza zerwane połączenie.
const IDLE: Duration = Duration::from_secs(150);

const CAPS: &[&str] = &[
    "batch", "cap-notify", "echo-message", "msgid", "multi-prefix", "labeled-response", "multiline",
    "message-tags", "server-time", "poorchat.net/status", "poorchat.net/clear", "poorchat.net/blocks",
    "poorchat.net/i18n", "poorchat.net/settings", "poorchat.net/color", "poorchat.net/embed",
    "poorchat.net/subscription", "poorchat.net/subscriptiongifter", "poorchat.net/user-id",
    "poorchat.net/channel-id", "poorchat.net/vote", "poorchat.net/attachment", "poorchat.net/pin",
    "poorchat.net/poll",
];

/// Zdarzenia dla interfejsu.
#[derive(Clone, Debug)]
pub enum Event {
    Line(Line),
    Connecting,
    Ready,
    Disconnected(String),
}

pub type Sink = Arc<dyn Fn(Event) + Send + Sync>;

#[derive(Clone)]
pub enum Auth {
    Guest,
    Token(String),
    /// Zapasowe logowanie opisane w FAQ Poorchat; hasło żyje tylko w pamięci.
    Password { name: String, password: String },
}

pub struct Irc {
    pub auth: Mutex<Auth>,
    tx: Mutex<Option<mpsc::UnboundedSender<String>>>,
    started: Mutex<bool>,
    restart: Notify,
    /// Kiedy ostatnio odezwał się serwer. Zegar ścienny, bo zwykły stoi, gdy telefon śpi.
    heard: Mutex<SystemTime>,
}

impl Irc {
    pub fn new(auth: Auth) -> Self {
        Self { auth: Mutex::new(auth), tx: Mutex::new(None), started: Mutex::new(false), restart: Notify::new(), heard: Mutex::new(SystemTime::now()) }
    }

    pub fn send(&self, line: String) -> Result<(), String> {
        if line.contains(['\r', '\n', '\0']) {
            return Err("Niedozwolony znak w wiadomości".into());
        }
        let guard = self.tx.lock().unwrap();
        let tx = guard.as_ref().ok_or("Brak połączenia z czatem")?;
        tx.send(line).map_err(|_| "Brak połączenia z czatem".into())
    }

    /// Zamiast do sieci kieruje wysyłane linie do odbiornika. Tylko dla testów.
    #[doc(hidden)]
    pub fn loopback(&self) -> mpsc::UnboundedReceiver<String> {
        let (tx, rx) = mpsc::unbounded_channel();
        *self.tx.lock().unwrap() = Some(tx);
        rx
    }

    pub fn reconnect(&self) {
        self.restart.notify_one();
    }

    /// Po powrocie do aplikacji: gdy serwer milczy dłużej niż zwykle, łączy od razu, zamiast czekać na limit czasu.
    pub fn wake(&self) {
        if self.heard.lock().unwrap().elapsed().map_or(true, |t| t > Duration::from_secs(75)) {
            self.reconnect();
        }
    }
}

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub struct Line {
    pub tags: BTreeMap<String, String>,
    pub nick: String,
    pub cmd: String,
    pub params: Vec<String>,
}

fn unescape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut it = v.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some(':') => out.push(';'),
            Some('s') => out.push(' '),
            Some('r') => out.push('\r'),
            Some('n') => out.push('\n'),
            Some(o) => out.push(o),
            None => {}
        }
    }
    out
}

pub fn parse(raw: &str) -> Option<Line> {
    let mut rest = raw.trim_end_matches(['\r', '\n']);
    let mut line = Line::default();
    if let Some(r) = rest.strip_prefix('@') {
        let (tags, tail) = r.split_once(' ')?;
        for t in tags.split(';').filter(|t| !t.is_empty()) {
            let (k, v) = t.split_once('=').unwrap_or((t, ""));
            line.tags.insert(k.to_string(), unescape(v));
        }
        rest = tail.trim_start_matches(' ');
    }
    if let Some(r) = rest.strip_prefix(':') {
        let (prefix, tail) = r.split_once(' ')?;
        line.nick = prefix.split('!').next().unwrap_or("").to_string();
        rest = tail.trim_start_matches(' ');
    }
    let (head, trailing) = match rest.split_once(" :") {
        Some((h, t)) => (h, Some(t)),
        None => (rest, None),
    };
    let mut words = head.split(' ').filter(|w| !w.is_empty()).map(str::to_string);
    line.cmd = words.next()?.to_ascii_uppercase();
    line.params = words.collect();
    line.params.extend(trailing.map(str::to_string));
    Some(line)
}

/// Serwer odsyła własne wiadomości, także `LOGIN` z hasłem. Takie echo nie trafia do interfejsu.
fn is_login_echo(l: &Line) -> bool {
    l.cmd == "PRIVMSG"
        && l.params.first().is_some_and(|t| t.eq_ignore_ascii_case("poorchat"))
        && l.params.get(1).is_some_and(|m| m.to_ascii_uppercase().starts_with("LOGIN"))
}

/// Uruchamia pętlę połączenia (w środowisku tokio). Kolejne wywołanie wymusza nowe połączenie.
pub fn start(irc: Arc<Irc>, sink: Sink) {
    if std::mem::replace(&mut *irc.started.lock().unwrap(), true) {
        irc.reconnect();
        return;
    }
    tokio::spawn(async move {
        let mut delay = 1u64;
        loop {
            sink(Event::Connecting);
            let mut registered = false;
            let result = tokio::select! {
                r = session(&irc, &sink, &mut registered) => r,
                _ = irc.restart.notified() => Ok(()),
            };
            *irc.tx.lock().unwrap() = None;
            let Err(err) = result else {
                delay = 1;
                continue;
            };
            if registered {
                delay = 1;
            }
            sink(Event::Disconnected(format!("{err}; ponawiam za {delay} s")));
            tokio::select! {
                _ = sleep(Duration::from_secs(delay)) => {}
                _ = irc.restart.notified() => {}
            }
            delay = (delay * 2).min(30);
        }
    });
}

async fn session(irc: &Irc, sink: &Sink, registered: &mut bool) -> Result<(), String> {
    let e = |e: &dyn std::fmt::Display| e.to_string();
    let limit = Duration::from_secs(15);
    let tcp = timeout(limit, TcpStream::connect((HOST, PORT)))
        .await
        .map_err(|_| "Serwer nie odpowiada".to_string())?
        .map_err(|x| e(&x))?;
    let stream = if DEMO { Box::new(tcp) } else { timeout(limit, tls::connect(HOST, tcp)).await.map_err(|_| "Serwer nie odpowiada".to_string())?? };
    let (read, mut write) = tokio::io::split(stream);

    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    // Zapis w osobnym zadaniu; kończy się, gdy zniknie ostatni nadawca.
    let writer = tokio::spawn(async move {
        while let Some(l) = rx.recv().await {
            if write.write_all(format!("{l}\r\n").as_bytes()).await.is_err() || write.flush().await.is_err() {
                break;
            }
        }
        let _ = write.shutdown().await;
    });
    let _stop = AbortOnDrop(writer);
    let say = |l: String| tx.send(l).map_err(|_| "Połączenie zerwane".to_string());

    say("CAP LS 302".into())?;
    let mut reader = BufReader::new(read);
    let mut buf = Vec::with_capacity(4096);
    let mut offered: Vec<String> = Vec::new();
    loop {
        buf.clear();
        let n = timeout(IDLE, reader.read_until(b'\n', &mut buf))
            .await
            .map_err(|_| "Brak odpowiedzi serwera".to_string())?
            .map_err(|x| e(&x))?;
        *irc.heard.lock().unwrap() = SystemTime::now();
        if n == 0 {
            return Err("Serwer zamknął połączenie".into());
        }
        let Some(line) = parse(&String::from_utf8_lossy(&buf)) else { continue };
        match line.cmd.as_str() {
            "PING" => {
                say(format!("PONG :{}", line.params.last().cloned().unwrap_or_default()))?;
                continue;
            }
            "CAP" => {
                match line.params.get(1).map(String::as_str) {
                    Some("LS") => {
                        let list = line.params.last().cloned().unwrap_or_default();
                        offered.extend(list.split(' ').map(|c| c.split('=').next().unwrap_or("").to_string()));
                        if line.params.get(2).map(String::as_str) != Some("*") {
                            let want: Vec<_> = CAPS.iter().copied().filter(|c| offered.iter().any(|o| o == c)).collect();
                            say(format!("CAP REQ :{}", want.join(" ")))?;
                        }
                    }
                    Some("ACK" | "NAK") => {
                        say("CAP END".into())?;
                        say("USER Poorchat 0 * :Poorchat".into())?;
                    }
                    _ => {}
                }
                continue;
            }
            "001" => {
                *registered = true;
                let auth = irc.auth.lock().unwrap().clone();
                match auth {
                    Auth::Token(t) => say(format!("AUTHORIZATION {t}"))?,
                    Auth::Password { name, password } => say(format!("PRIVMSG Poorchat :LOGIN {name} {password}"))?,
                    Auth::Guest => {}
                }
                *irc.tx.lock().unwrap() = Some(tx.clone());
                sink(Event::Line(line));
                sink(Event::Ready);
                continue;
            }
            _ => {}
        }
        if !is_login_echo(&line) {
            sink(Event::Line(line));
        }
    }
}

struct AbortOnDrop(tokio::task::JoinHandle<()>);
impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tags_prefix_and_trailing() {
        let l = parse("@msgid=1-2;poorchat.net/subscription={\"months\":\\s43};x=a\\:b\\\\c :nick!u@h PRIVMSG #k :siema : co tam\r\n").unwrap();
        assert_eq!(l.tags["poorchat.net/subscription"], "{\"months\": 43}");
        assert_eq!(l.tags["x"], "a;b\\c");
        assert_eq!((l.nick.as_str(), l.cmd.as_str()), ("nick", "PRIVMSG"));
        assert_eq!(l.params, ["#k", "siema : co tam"]);
    }

    #[test]
    fn parses_without_prefix_and_with_empty_trailing() {
        assert_eq!(parse("PING :abc").unwrap().params, ["abc"]);
        assert_eq!(parse(":a PRIVMSG #k :").unwrap().params, ["#k", ""]);
        assert!(parse("").is_none());
        assert!(parse("@tylko-tagi").is_none());
    }

    #[test]
    fn hides_password_echo() {
        assert!(is_login_echo(&parse(":Guest!G@h PRIVMSG Poorchat :LOGIN ktos tajne").unwrap()));
        assert!(!is_login_echo(&parse(":a!G@h PRIVMSG #pancernik :LOGIN ktos").unwrap()));
    }

    #[test]
    fn rejects_line_injection() {
        assert!(Irc::new(Auth::Guest).send("PRIVMSG #a :x\r\nQUIT".into()).unwrap_err().contains("Niedozwolony"));
    }
}
