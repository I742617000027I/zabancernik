//! Aktualizacja w Windows: program pobiera nowe pliki z GitHuba, sprawdza je i podmienia. Ustawienia zostają.

#[cfg(windows)]
pub use windows::run;

#[cfg(not(windows))]
pub fn run() -> Result<(), String> {
    Err("Aktualizację pobierz z GitHuba".into())
}

#[cfg(windows)]
mod windows {
    use std::{fs, path::Path, time::Duration};

    use sha2::{Digest, Sha256};

    const BASE: &str = "https://github.com/I742617000027I/zabancernik/releases/latest/download";
    const TERMINAL: &str = "zabancernik.exe";
    const FILES: [&str; 2] = [TERMINAL, "zabancernik-app.exe"];
    /// Krótka komenda, czyli drugi wpis tego samego pliku.
    const SHORT: &str = "zabchat.exe";

    type Files = Vec<(&'static str, Vec<u8>)>;

    /// Tylko na wyraźne polecenie. Blokuje do końca pobierania.
    pub fn run() -> Result<(), String> {
        if crate::api::DEMO {
            return Err("Demo się nie aktualizuje".into());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let dir = exe.parent().ok_or("Nieznany folder programu")?;
        let names: Vec<_> = FILES.into_iter().filter(|n| dir.join(n).exists()).collect();
        if names.is_empty() {
            return Err("Plik programu ma zmienioną nazwę. Pobierz nową wersję z GitHuba".into());
        }
        // Osobny wątek, bo wołający może już mieć swoją pętlę zdarzeń.
        let files = std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
            rt.block_on(download(&names))
        });
        replace(dir, &files.join().map_err(|_| "Pobieranie przerwane")??)
    }

    async fn download(names: &[&'static str]) -> Result<Files, String> {
        let http = crate::api::client();
        let get = |name: &str| {
            let req = http.get(format!("{BASE}/{name}")).timeout(Duration::from_secs(300));
            async move {
                let r = req.send().await?.error_for_status()?;
                Ok::<_, reqwest::Error>(r.bytes().await?.to_vec())
            }
        };
        let net = |e: reqwest::Error| format!("Nie udało się pobrać plików: {}", e.without_url());
        let sums = String::from_utf8(get("SHA256.txt").await.map_err(net)?).map_err(|_| "Zepsuta lista sum kontrolnych")?;
        let mut out = Vec::new();
        for &name in names {
            let data = get(name).await.map_err(net)?;
            if !matches(&sums, name, &data) {
                return Err(format!("Suma kontrolna pliku {name} jest inna. Nic nie zmieniono"));
            }
            out.push((name, data));
        }
        Ok(out)
    }

    fn matches(sums: &str, name: &str, data: &[u8]) -> bool {
        let have: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
        sums.lines().filter_map(|l| l.split_once(' ')).any(|(sum, file)| file.trim_start_matches([' ', '*']) == name && sum.eq_ignore_ascii_case(&have))
    }

    fn clean(dir: &Path) {
        for f in fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            if FILES.iter().chain([&SHORT]).any(|n| name.strip_prefix(n).is_some_and(|rest| rest.starts_with(".old") || rest == ".new")) {
                let _ = fs::remove_file(f.path());
            }
        }
    }

    /// Uruchomionego programu nie da się nadpisać, ale można zmienić mu nazwę; stary plik znika przy kolejnej aktualizacji.
    fn replace(dir: &Path, files: &Files) -> Result<(), String> {
        let fail = |e: std::io::Error| format!("Nie udało się podmienić plików: {e}");
        clean(dir);
        for (name, data) in files {
            fs::write(dir.join(format!("{name}.new")), data).map_err(fail)?;
        }
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let old = |name: &str| dir.join(format!("{name}.old{stamp}"));
        let mut done: Vec<&str> = Vec::new();
        for (name, _) in files {
            let target = dir.join(name);
            let moved = fs::rename(&target, old(name));
            if let Err(e) = moved.and_then(|()| fs::rename(dir.join(format!("{name}.new")), &target)) {
                // Wracamy do starych plików, żeby program dał się uruchomić.
                for n in done.iter().chain([name]) {
                    if old(n).exists() {
                        let _ = fs::rename(old(n), dir.join(n));
                    }
                }
                clean(dir);
                return Err(fail(e));
            }
            done.push(name);
        }
        let short = dir.join(SHORT);
        if done.contains(&TERMINAL) && short.exists() {
            fs::rename(&short, old(SHORT)).map_err(fail)?;
            let main = dir.join(TERMINAL);
            fs::hard_link(&main, &short).or_else(|_| fs::copy(&main, &short).map(drop)).map_err(fail)?;
        }
        clean(dir);
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn checksums() {
            let sums = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  zabancernik.exe\n00 *zabancernik-app.exe\n";
            assert!(matches(sums, TERMINAL, b"abc"));
            assert!(!matches(sums, TERMINAL, b"abd"));
            assert!(!matches(sums, "zabancernik-app.exe", b"abc"), "suma innego pliku");
            assert!(!matches("", TERMINAL, b"abc"));
        }

        #[test]
        fn files_are_replaced_or_restored() {
            let dir = std::env::temp_dir().join(format!("zabancernik-test-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            let read = |n: &str| fs::read_to_string(dir.join(n)).unwrap();
            for n in [TERMINAL, SHORT, "moje.txt"] {
                fs::write(dir.join(n), "stary").unwrap();
            }
            replace(&dir, &vec![(TERMINAL, b"nowy".to_vec())]).unwrap();
            assert_eq!((read(TERMINAL), read(SHORT), read("moje.txt")), ("nowy".into(), "nowy".into(), "stary".into()));
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 3, "bez śmieci");
            // Drugiego pliku nie ma, więc podmiana ma się wycofać.
            replace(&dir, &vec![(TERMINAL, b"nowszy".to_vec()), ("zabancernik-app.exe", b"x".to_vec())]).unwrap_err();
            assert_eq!(read(TERMINAL), "nowy");
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 3, "bez śmieci po błędzie");
            fs::remove_dir_all(&dir).unwrap();
        }
    }
}
