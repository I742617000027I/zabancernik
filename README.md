<p align="center"><img src="docs/baner.png" alt="Żabancernik: czat Poorchat w terminalu, w oknie i na telefonie"></p>

# Żabancernik

Nieoficjalny klient czatu [Poorchat](https://poorchat.net) (`#pancernik`) w stylu starego mIRC-a, napisany w języku Rust. Trzy wersje na jednym silniku:

| Plik | Co to jest |
|---|---|
| `zabancernik-app.exe` | okno na Windows 10 i 11 |
| `zabancernik.exe` | czat w terminalu, z obrazkami i emotkami |
| `Zabancernik.apk` | aplikacja na Androida 8 i nowsze |

**[Pobierz najnowszą wersję](https://github.com/I742617000027I/zabancernik/releases/latest)**

To wariacja zrobiona na własny użytek, po swojemu. Jeżeli komuś się przyda, to świetnie: bierz, zmieniaj, rób forki.

## Co potrafi

**Wszystkie wersje:** odpowiedzi, oceny, ankiety, przypięte wiadomości, parzące wiadomości (najwyżej oceniane) z numerami stron, szukanie w rozmowie, wysyłanie plików, prywatne wiadomości, ignorowanie osób. Własne wiadomości są na niebiesko, zaczepki i wybrane słowa na złoto, a kreska „nowe” pokazuje, gdzie skończyło się czytanie.

**Czym się różnią:**

| | Okno | Terminal | Android |
|---|---|---|---|
| Obrazki, GIF-y, emotki | tak | tak, zależnie od terminala¹ | tak |
| YouTube i Streamable | gra w rozmowie | miniatura, film w przeglądarce | gra w rozmowie |
| Powiadomienie o zaczepce | dźwięk i dymek Windows | dźwięk i dymek Windows | dźwięk, gdy aplikacja jest otwarta |
| Motyw | jasny, ciemny, czarny i 5 kolorów | jasny, ciemny lub jak terminal | jasny, ciemny, czarny i 5 kolorów |
| Rozmiar tekstu | suwak, Ctrl i `+` / `-` | ustawia go terminal | suwak, dwa palce |
| Wielkość obrazków | 20–100% | 25–100% | 20–100% |
| Czcionka jak w mIRC-u | do włączenia | zawsze | do włączenia |
| Wklejanie obrazka | Ctrl+V lub przeciągnięcie | Alt+V lub Ctrl+V² | wybór pliku |
| Kopiowanie tekstu | zaznacz i Ctrl+C | samo zaznaczenie myszą | przytrzymanie palcem |
| Szerokość pasków bocznych | przeciągnij krawędź | stała | wysuwane paski |
| Pamięta rozmiar i miejsce okna | tak | nie dotyczy | nie dotyczy |
| Aktualizacja | przycisk | `zabchat update` | nowy plik APK |

¹ Tak w Windows Terminalu od wersji 1.22 (Sixel) i w terminalach z protokołem Kitty. **W starym oknie PowerShella i `cmd` nie:** zdjęcia są tam z kolorowych kratek, a zamiast emotek widać ich nazwy złotym kolorem.<br>
² Windows Terminal zatrzymuje Ctrl+V dla siebie i wkleja tylko tekst, dlatego obrazek wkleja tam Alt+V.

Czytać można bez konta. Do pisania potrzebne jest konto Poorchat.

## Jak to wygląda

Osoby, rozmowy i obrazki na zrzutach są zmyślone.

**Okno**

![Okno](docs/okno.png)

**Terminal**

![Terminal](docs/terminal.png)

**Telefon** (układ na wąski ekran)

<img src="docs/telefon.png" width="640" alt="Telefon: rozmowa i parzące wiadomości">

## Instalacja

### Windows

Otwórz PowerShell i wklej jedną z komend. Sama instalacja działa w każdym oknie, ale do czatu w terminalu najlepszy jest Windows Terminal.

**Tylko okno:**

```powershell
irm https://raw.githubusercontent.com/I742617000027I/zabancernik/main/scripts/okno.ps1 | iex
```

**Tylko terminal:**

```powershell
irm https://raw.githubusercontent.com/I742617000027I/zabancernik/main/scripts/terminal.ps1 | iex
```

**Obie wersje:**

```powershell
irm https://raw.githubusercontent.com/I742617000027I/zabancernik/main/scripts/obie.ps1 | iex
```

Skrypt pobiera pliki z najnowszego wydania i sprawdza ich sumy kontrolne. Okno dostaje skrót w menu Start, a terminal komendę `zabchat`. Nie wymaga administratora. Drugą wersję można dołożyć później.

Można też bez skryptu: pobierz [`zabancernik-app.exe` (okno) albo `zabancernik.exe` (terminal)](https://github.com/I742617000027I/zabancernik/releases/latest), połóż gdziekolwiek i uruchom. Pliki nie mają płatnego podpisu, więc Windows może ostrzec przed nieznanym wydawcą: „Więcej informacji” → „Uruchom mimo to”.

### Android

Pobierz [`Zabancernik.apk`](https://github.com/I742617000027I/zabancernik/releases/latest) na telefon, otwórz i zgódź się na instalację z tego źródła.

## Aktualizacja

> [!IMPORTANT]
> **Nic nie trzeba odinstalowywać.** Nowa wersja zastępuje starą, a ustawienia i logowanie zostają.

Program raz na dobę sprawdza, czy jest nowsza wersja, i pokazuje wtedy kolorowy pasek u góry.

| Wersja | Jak zaktualizować |
|---|---|
| terminal | kliknij „Zaktualizuj” na pasku albo wpisz `zabchat update` (aktualizuje też okno, jeżeli jest zainstalowane) |
| okno | kliknij „Zaktualizuj” na pasku, potem zamknij i otwórz program |
| Android | pobierz nowy `Zabancernik.apk` i otwórz; zainstaluje się na starą wersję |

Numer swojej wersji pokaże `zabchat --version`. Gdy coś pójdzie nie tak, wklej jeszcze raz komendę z instalacji.

**Odinstalowanie w Windows:** usuń folder `%LOCALAPPDATA%\Programs\Zabancernik` i skrót z menu Start. Wcześniej wyloguj się w programie, żeby zniknął zapisany token.

## Używanie

Program od razu wchodzi na `#pancernik` i można czytać. Do pisania zaloguj się kontem Poorchat: w oknie i na telefonie przycisk „Zaloguj”, w terminalu `/login`.

### Terminal

```
zabchat             czat w terminalu
zabchat app         czat w osobnym oknie, jeżeli jest zainstalowane
zabchat update      aktualizacja
zabchat --version   numer wersji
```

Pełna nazwa `zabancernik` działa tak samo. Ona też uruchamia plik pobrany bez skryptu.

> [!IMPORTANT]
> **Obrazki i emotki wymagają Windows Terminala** w wersji 1.22 lub nowszej. Stare okno PowerShella albo `cmd` nie umie ich narysować: zamiast emotki widać jej nazwę złotym kolorem, a zdjęcia są z kratek. Program podpowie wtedy przycisk „Otwórz w Windows Terminalu”. Windows Terminal jest darmowy w [Sklepie Microsoft](https://aka.ms/terminal), a czat uruchamia się w nim też tak: `wt zabchat`.

Wszystko da się kliknąć myszą, a z klawiatury:

| Klawisz | Co robi |
|---|---|
| F1 / F2 / F3 | pomoc / ustawienia / lista osób |
| ↑ / ↓, Enter | wybiera wiadomość i otwiera jej menu (odpowiedz, oceń, kopiuj…) |
| PageUp / PageDown | przewija |
| Tab | dopełnia nick lub emotkę |
| Ctrl+E | emotki |
| Ctrl+T | parzące wiadomości, ← i → zmienia stronę |
| Ctrl+F | szuka w rozmowie |
| Ctrl+V | wkleja tekst (lub obrazek, jeżeli terminal na to pozwala) |
| Alt+V | wkleja obrazek, działa też w Windows Terminalu |
| Ctrl+↑ | przywołuje ostatnio wysłany tekst |
| Alt+Enter | nowy wiersz |
| Alt+1…9 | zmienia kanał |
| Ctrl+C | kończy |

**Kopiowanie:** przeciągnij myszą po tekście. Po puszczeniu przycisku jest już w schowku, bez Ctrl+C, a na dole pojawia się „Skopiowano”. Lista osób się nie zaznacza, zawinięta wiadomość kopiuje się w jednym wierszu, a emotki jako nazwy. Shift i mysz włącza zwykłe zaznaczanie samego terminala.

Komendy: `/join #kanał`, `/part`, `/me`, `/msg nick tekst`, `/ignore nick`, `/unignore nick`, `/hot`, `/szukaj`, `/przypiete`, `/slowa`, `/ankieta`, `/plik ścieżka`, `/clear`, `/login`, `/logout`, `/quit`.

### Okno

Ctrl+T parzące wiadomości, Ctrl+F szukanie, ← i → strony, Tab dopełnia nick lub emotkę, ↑ w pustym polu przywołuje ostatnio wysłany tekst, Esc zamyka to, co na wierzchu. Pliki można przeciągnąć lub wkleić. Krawędzie listy kanałów i listy osób można przeciągać, a dwa kliknięcia przywracają zwykłą szerokość. `/help` pokazuje komendy.

**Prawy przycisk myszy na nicku** (na czacie albo na liście osób) otwiera menu:

| Pozycja | Co robi |
|---|---|
| Wspomnij | wstawia nick do pola pisania |
| Napisz prywatnie | otwiera prywatną rozmowę |
| Ignoruj na dobę / na stałe | ukrywa wiadomości tej osoby |
| Przestań ignorować | widać tylko przy ignorowanej osobie |
| Wycisz na 10 minut / godzinę / dobę, Zbanuj, Odbanuj | tylko dla moderatorów, zawsze z pytaniem o potwierdzenie |

Zwykłe kliknięcie nicka od razu wstawia go do wiadomości. W terminalu to samo menu otwiera kliknięcie nicka.

### Telefon

Dotknięcie wiadomości pokazuje przyciski (odpowiedz, oceń), a dotknięcie nicka to samo menu co prawy przycisk w oknie. Aplikacja nie ma powiadomień w tle: gdy system ją uśpi, po powrocie sama połączy się ponownie.

### Rozmiar tekstu i obrazków

| | Tekst | Obrazki w rozmowie |
|---|---|---|
| okno | suwak w ustawieniach, Ctrl i `+` lub `-`, Ctrl i kółko myszy (Ctrl+0 przywraca) | suwak w ustawieniach, od 20% do 100% |
| telefon | suwak w ustawieniach albo dwa palce | suwak w ustawieniach, od 20% do 100% |
| terminal | ustawia go sam terminal, w Windows Terminalu Ctrl i `+` lub `-` | F2, co 25% |

Kliknięty obrazek zawsze otwiera się duży.

## Prywatność

- Program łączy się z Poorchatem. Obrazki, miniatury i filmy z rozmowy pobiera ze stron, na których leżą.
- Raz na dobę pyta GitHuba o numer najnowszej wersji. Aktualizację pobiera dopiero na polecenie, a samo sprawdzanie można wyłączyć w ustawieniach.
- Nie zbiera statystyk i nic nie wysyła autorowi.
- Hasło nie jest zapisywane. Token logowania trafia do Menedżera poświadczeń Windows, a na Androidzie do prywatnego katalogu aplikacji.

## Podziękowania i zastrzeżenia

Serwis Poorchat i stronę [pancernik.info](https://pancernik.info) stworzył **tr0lit**. Dzięki za miejsce, bez którego ten program nie miałby po co istnieć.

To prywatny, hobbystyczny projekt. Nie jest powiązany z Poorchatem ani pancernik.info i nie jest przez nie wspierany. Kod jest napisany od nowa, a emotki, odznaki i inne pliki serwisu nie są częścią tego repozytorium: program wyświetla je prosto z serwera, tak jak przeglądarka.

Ikona to własny rysunek: pancernik z miną inspirowaną memem ze smutną żabą. Pepe the Frog jest postacią Matta Furie, z którym projekt też nie jest powiązany.

Skróty emoji pochodzą z [emojibase](https://github.com/milesj/emojibase) (MIT). Licencje wszystkich użytych bibliotek są w pliku `LICENCJE-BIBLIOTEK.txt` przy każdym wydaniu.

<details>
<summary><b>Dla programistów</b></summary>

| Katalog | Rola |
|---|---|
| `core/` | połączenie IRC, logowanie, REST, wysyłanie plików, dymki Windows |
| `term/` | terminal: `app.rs` stan i zdarzenia, `view.rs` wygląd, `images.rs` obrazki, `msg.rs` wiadomości |
| `app/` | okno i Android (Tauri): interfejs w `app/ui/`, powłoka Androida w `app/gen/android/` |

**Windows.** Potrzebny Rust i Visual Studio Build Tools (C++ i Windows SDK). Skrypt buduje i instaluje obie wersje dla bieżącego użytkownika:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\install.ps1
```

**Android.** Potrzebne JDK 17, Android SDK z NDK, Node.js i `rustup target add aarch64-linux-android`. Wynik trafia do `dist\Zabancernik.apk`:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\android.ps1
```

Podpis bierze się z `~/.zabancernik/keystore.properties` (`storeFile`, `keyAlias`, `password`), a bez niego APK dostaje klucz testowy. Aktualizacja musi mieć ten sam klucz co zainstalowana wersja.

**Testy:**

```powershell
node --test tests/lib.test.mjs
cargo test
```

**Demo bez łączenia z prawdziwym czatem:**

```powershell
node tests/demo.mjs
cargo run -p zabancernik --features demo
```

**Wydanie.** Zwiększ numer w `Cargo.toml` i `app/tauri.conf.json`, a potem wypchnij tag `v1.2.3`. Klucz Androida i nazwy plików muszą zostać te same, bo od nich zależy aktualizacja bez odinstalowywania. GitHub zbuduje wszystkie trzy pliki. Android wymaga sekretów `ANDROID_KEYSTORE` (plik `.jks` w base64) i `ANDROID_PASSWORD`.

Wszystkie rozmiary ikony robi z `app/ui/logo.svg` polecenie `node scripts/icon.mjs`.

</details>

## Licencja

[MIT](LICENSE)
