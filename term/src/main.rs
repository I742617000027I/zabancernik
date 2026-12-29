//! Żabancernik: czat Poorchat w terminalu. `zabchat app` otwiera wersję okienkową.

mod app;
mod avif;
mod images;
mod msg;
mod view;

use std::{
    io::{stdout, Write},
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};

use zabancernik_core::{api, irc};
use ratatui::crossterm::{
    event::{self, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste, EnableFocusChange, EnableMouseCapture, Event, KeyCode, KeyEventKind},
    execute, queue,
    terminal::{disable_raw_mode, enable_raw_mode, BeginSynchronizedUpdate, EndSynchronizedUpdate, SetTitle},
};

use app::{App, Ev, Net, Prefs};

fn restore() {
    let _ = execute!(stdout(), DisableMouseCapture, DisableFocusChange, DisableBracketedPaste);
    ratatui::restore();
}

fn open_window() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name("zabancernik-app.exe");
    if !exe.exists() {
        return Err("Wersja okienkowa nie jest zainstalowana. Jak ją dodać: https://github.com/I742617000027I/zabancernik#instalacja".into());
    }
    std::process::Command::new(&exe).spawn().map(drop).map_err(|e| format!("Nie udało się otworzyć okna ({}): {e}", exe.display()))
}

fn main() {
    let result = match std::env::args().nth(1).as_deref() {
        Some("app") => open_window(),
        Some(avif::ARG) => avif::worker(),
        Some("--version" | "-V") => {
            println!("zabancernik {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("update") => {
            println!("Pobieram najnowszą wersję…");
            zabancernik_core::update::run().map(|()| println!("Gotowe. Uruchom program ponownie, jeżeli jest otwarty."))
        }
        Some(_) => {
            println!("zabchat            czat w terminalu\nzabchat app        czat w osobnym oknie\nzabchat update     aktualizacja z GitHuba\nzabchat --version  numer wersji\n\nPełna nazwa zabancernik działa tak samo.");
            Ok(())
        }
        None => run().map_err(|e| e.to_string()),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn run() -> std::io::Result<()> {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).max_blocking_threads(4).enable_all().build()?;
    let _guard = rt.enter();
    let (tx, rx) = mpsc::channel::<Ev>();
    let http = api::client();
    let conn = Arc::new(irc::Irc::new(api::stored_auth()));

    // Pytania do terminala o obrazki i tło muszą pójść przed czytaniem klawiatury.
    enable_raw_mode()?;
    let images = images::Images::detect(http.clone(), tx.clone());
    disable_raw_mode()?;

    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        restore();
        hook(i);
    }));
    let mut term = ratatui::init();
    execute!(stdout(), EnableMouseCapture, EnableFocusChange, EnableBracketedPaste, SetTitle("Żabancernik"))?;

    let mut app = App::new(Net { http, irc: conn.clone(), tx: tx.clone() }, images, Prefs::load());
    let sink = tx.clone();
    irc::start(conn, Arc::new(move |e| drop(sink.send(Ev::Irc(e)))));
    std::thread::spawn(move || {
        while let Ok(e) = event::read() {
            if tx.send(Ev::Term(e)).is_err() {
                break;
            }
        }
    });

    let result = event_loop(&mut term, &mut app, &rx);
    restore();
    result
}

fn event_loop(term: &mut ratatui::DefaultTerminal, app: &mut App, rx: &mpsc::Receiver<Ev>) -> std::io::Result<()> {
    let mut animated = false;
    let mut title = 0;
    let sixel = app.images.picker.protocol_type() == ratatui_image::picker::ProtocolType::Sixel;
    let mut covered = false;
    while !app.quit {
        queue!(stdout(), BeginSynchronizedUpdate)?;
        // Sixel nie wraca sam spod zamkniętego okienka, więc wtedy rysujemy wszystko od nowa.
        let over = app.overlay.is_some() || app.comp.is_some();
        if sixel && covered && !over {
            term.clear()?;
        }
        covered = over;
        term.draw(|f| animated = view::draw(f, app))?;
        // Dopiero po narysowaniu wiadomo, które obrazki są w użyciu.
        stdout().write_all(app.images.trim().as_bytes())?;
        execute!(stdout(), EndSynchronizedUpdate)?;
        let drawn = Instant::now();
        if std::mem::take(&mut app.bell) {
            stdout().write_all(b"\x07")?;
            stdout().flush()?;
        }
        let hits = app.bufs.iter().filter(|b| b.hit).count();
        if hits != title {
            title = hits;
            execute!(stdout(), SetTitle(if hits > 0 { format!("({hits}) Żabancernik") } else { "Żabancernik".into() }))?;
        }
        // Bez ruchu na ekranie program śpi; raz na 30 s odświeża np. koniec ankiety.
        let wait = if animated { Duration::from_millis(80) } else { Duration::from_secs(30) };
        let Ok(first) = rx.recv_timeout(wait) else { continue };
        let mut batch = vec![first];
        batch.extend(rx.try_iter().take(5000));
        // Wklejony tekst przychodzi w Windows jako seria klawiszy. Enter w jej środku to nowy wiersz, a nie wysłanie.
        let is_key = |e: &Ev, enter: bool| matches!(e, Ev::Term(Event::Key(k)) if k.kind != KeyEventKind::Release && if enter { k.code == KeyCode::Enter } else { matches!(k.code, KeyCode::Char(_)) });
        if batch.last().is_some_and(|e| is_key(e, true)) || batch.iter().filter(|e| is_key(e, false)).count() > 3 {
            std::thread::sleep(Duration::from_millis(15));
            batch.extend(rx.try_iter().take(5000));
        }
        let last_char = batch.iter().rposition(|e| is_key(e, false)).unwrap_or(0);
        for (i, e) in batch.into_iter().enumerate() {
            if i < last_char && app.overlay.is_none() && is_key(&e, true) {
                app.type_char('\n');
            } else {
                app.handle(e);
            }
        }
        // Ruch myszy i napływ wiadomości nie powinny rysować ekranu częściej niż 60 razy na sekundę.
        if let Some(rest) = Duration::from_millis(16).checked_sub(drawn.elapsed()) {
            std::thread::sleep(rest);
        }
    }
    Ok(())
}
