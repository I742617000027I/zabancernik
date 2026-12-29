//! Obrazki w terminalu: pobieranie, dekodowanie w tle i animacje.

use std::{
    collections::HashMap,
    hash::{Hash, Hasher},
    io::Cursor,
    path::PathBuf,
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::Sender,
        Arc,
    },
    time::Instant,
};

use image::{codecs, imageops::FilterType, AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, Rgba, RgbaImage};
use ratatui::layout::Size;
use ratatui_image::{
    picker::{cap_parser::QueryStdioOptions, Capability, Picker, ProtocolType},
    protocol::kitty::Kitty,
    sliced::SlicedProtocol,
    FontSize, Resize,
};
use tokio::sync::Semaphore;

use crate::app::Ev;

const MAX_FRAMES: usize = 150;
const MAX_BYTES: usize = 15 * 1024 * 1024;
/// Orca trzyma najwyżej 32 MB pikseli i 256 obrazków; ponad to sama wyrzuca, więc zwalniamy wcześniej.
const TERMINAL_BYTES: usize = 25_000_000;
const TERMINAL_IMAGES: usize = 220;
/// Tyle pikseli (w bajtach) może zająć jedna animacja.
const ANIMATION_BYTES: usize = 7_000_000;

static NEXT_ID: AtomicU32 = AtomicU32::new(1);

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Key {
    pub url: String,
    pub w: u16,
    pub h: u16,
}

pub struct Frames {
    frames: Vec<SlicedProtocol>,
    delays: Vec<u32>,
    total: u32,
    /// Bajty jednej klatki.
    bytes: usize,
    ids: Vec<u32>,
    /// Numer rysowania, w którym obrazek był ostatnio na ekranie.
    seen: u64,
}

enum Slot {
    Loading,
    Ready(Frames),
    Failed,
}

pub struct Images {
    pub picker: Picker,
    /// Terminal umie pokazać prawdziwe obrazki.
    pub graphics: bool,
    /// Stare okno konsoli Windows: bez obrazków i z ubogą czcionką.
    pub old: bool,
    /// Jasność tła terminala, jeśli odpowiedział.
    pub dark: Option<bool>,
    pub animate: bool,
    slots: HashMap<Key, Slot>,
    tick: u64,
    /// Klatki i bajty gotowych obrazków.
    live: (usize, usize),
    start: Instant,
    gate: Arc<Semaphore>,
    http: zabancernik_core::Client,
    tx: Sender<Ev>,
}

/// Windows Terminal i inne terminale przedstawiają się zmienną; stare okno konsoli nie.
fn is_old_console() -> bool {
    cfg!(windows) && ["WT_SESSION", "TERM_PROGRAM", "TERM", "ConEmuANSI"].iter().all(|k| std::env::var_os(k).is_none())
}

fn is_orca() -> bool {
    std::env::var("TERM_PROGRAM").is_ok_and(|v| v == "Orca") && std::env::var_os("WT_SESSION").is_none()
}

fn cache_dir() -> Option<PathBuf> {
    // Obrazki z demo nie mogą trafić do prawdziwej pamięci podręcznej.
    if cfg!(feature = "demo") {
        return None;
    }
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Zabancernik").join("cache"))
}

/// Trzyma pamięć podręczną na dysku poniżej 60 MB, usuwając najstarsze pliki.
fn prune_cache() {
    let Some(Ok(dir)) = cache_dir().map(std::fs::read_dir) else { return };
    let mut files: Vec<_> = dir.flatten().filter_map(|e| e.metadata().ok().map(|m| (m.modified().ok(), m.len(), e.path()))).collect();
    files.sort();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    for (_, len, path) in files {
        if total < 60 << 20 {
            break;
        }
        if std::fs::remove_file(path).is_ok() {
            total -= len;
        }
    }
}

impl Images {
    /// Pyta terminal o możliwości, więc musi się wykonać przed czytaniem klawiatury.
    #[allow(deprecated)]
    pub fn detect(http: zabancernik_core::Client, tx: Sender<Ev>) -> Self {
        let options = QueryStdioOptions { timeout_ms: 1000, terminal_background_color_osc: true, ..Default::default() };
        let mut picker = Picker::from_query_stdio_with_options(options).unwrap_or_else(|_| Picker::halfblocks());
        let bg = picker.capabilities().iter().find_map(|c| if let Capability::Background(r, g, b) = c { Some((*r, *g, *b)) } else { None });
        let sized = picker.capabilities().iter().any(|c| matches!(c, Capability::CellSize(Some(_))));
        if is_orca() && sized {
            // Orca podaje piksele sprzed skalowania ekranu, więc dajemy jej bitmapy 2× gęstsze.
            let f = picker.font_size();
            picker = Picker::from_fontsize(FontSize::new(f.width * 2, f.height * 2));
            picker.set_protocol_type(ProtocolType::Kitty);
        }
        if picker.protocol_type() == ProtocolType::Sixel {
            // Sixel nie zna półprzezroczystości: krawędzie mieszamy z tłem terminala.
            picker.set_background_color(bg.map(|(r, g, b)| Rgba([r, g, b, 255])));
        }
        std::thread::spawn(prune_cache);
        Images {
            graphics: picker.protocol_type() != ProtocolType::Halfblocks,
            old: picker.protocol_type() == ProtocolType::Halfblocks && is_old_console(),
            dark: bg.map(|(r, g, b)| (r as u32 * 299 + g as u32 * 587 + b as u32 * 114) < 128_000),
            picker,
            animate: true,
            slots: HashMap::new(),
            tick: 0,
            live: (0, 0),
            start: Instant::now(),
            gate: Arc::new(Semaphore::new(4)),
            http,
            tx,
        }
    }

    #[cfg(test)]
    pub fn plain(http: zabancernik_core::Client, tx: Sender<Ev>) -> Self {
        Images { picker: Picker::halfblocks(), graphics: false, old: false, dark: None, animate: true, slots: HashMap::new(), tick: 0, live: (0, 0), start: Instant::now(), gate: Arc::new(Semaphore::new(1)), http, tx }
    }

    /// Rozmiar w komórkach dla obrazka `w`×`h` px, wpisany w `max`.
    /// `percent`: wielkość z ustawień, 100 = tyle, ile się mieści.
    pub fn fit(&self, w: u32, h: u32, max: Size, percent: u16) -> Size {
        let scale = percent as f64 / 100.0;
        if w == 0 || h == 0 {
            let part = |n: u16| ((n as f64 * scale).round() as u16).max(1);
            return Size::new(part(max.width.min(24)), part(max.height.min(8)));
        }
        let f = self.picker.font_size();
        let (cw, ch) = (f.width as f64, f.height as f64);
        // Małe obrazki powiększamy najwyżej 2×.
        let k = (max.width as f64 * cw / w as f64).min(max.height as f64 * ch / h as f64).min(2.0) * scale;
        let cells = |px: f64, c: f64, m: u16| ((px / c).round() as u16).clamp(1, m.max(1));
        Size::new(cells(w as f64 * k, cw, max.width), cells(h as f64 * k, ch, max.height))
    }

    /// Zwraca klatkę na teraz albo zleca pobranie. `Err(true)` = nie da się pokazać.
    pub fn frame(&mut self, key: &Key) -> Result<&SlicedProtocol, bool> {
        if !self.slots.contains_key(key) {
            self.slots.insert(key.clone(), Slot::Loading);
            self.load(key.clone());
        }
        match self.slots.get_mut(key).unwrap() {
            Slot::Loading => Err(false),
            Slot::Failed => Err(true),
            Slot::Ready(f) => {
                f.seen = self.tick;
                if f.frames.len() == 1 || !self.animate {
                    return Ok(&f.frames[0]);
                }
                let mut t = (self.start.elapsed().as_millis() % f.total as u128) as u32;
                let i = f.delays.iter().position(|d| t.checked_sub(*d).map(|r| t = r).is_none()).unwrap_or(0);
                Ok(&f.frames[i])
            }
        }
    }

    pub fn animated(&self, key: &Key) -> bool {
        self.animate && matches!(self.slots.get(key), Some(Slot::Ready(f)) if f.frames.len() > 1)
    }

    pub fn failed(&self, key: &Key) -> bool {
        matches!(self.slots.get(key), Some(Slot::Failed))
    }

    pub fn done(&mut self, key: Key, r: Option<Frames>) {
        let tick = self.tick;
        if let Some(f) = &r {
            self.live = (self.live.0 + f.frames.len(), self.live.1 + f.frames.len() * f.bytes);
        }
        self.slots.insert(key, r.map_or(Slot::Failed, |f| Slot::Ready(Frames { seen: tick, ..f })));
    }

    /// Zwalnia najdawniej widziane obrazki, zanim zrobi to terminal. Zwraca polecenia usunięcia.
    pub fn trim(&mut self) -> String {
        let mut gone = Vec::new();
        let full = |live: (usize, usize)| live.0 > TERMINAL_IMAGES || live.1 > TERMINAL_BYTES;
        if full(self.live) {
            let mut ready: Vec<_> = self.slots.iter().filter_map(|(k, s)| if let Slot::Ready(f) = s { Some((f.seen, f.frames.len() * f.bytes, k.clone())) } else { None }).collect();
            // Najpierw to, czego nie widać, od najstarszych; potem największe widoczne animacje.
            ready.sort_by_key(|x| (x.0, std::cmp::Reverse(x.1)));
            for (seen, _, key) in ready {
                if !full(self.live) {
                    break;
                }
                let Some(Slot::Ready(f)) = self.slots.get_mut(&key) else { continue };
                let keep = usize::from(seen >= self.tick);
                let n = f.frames.len() - keep;
                self.live = (self.live.0 - n, self.live.1 - n * f.bytes);
                gone.extend(f.ids.drain(keep.min(f.ids.len())..));
                f.frames.truncate(keep);
                if keep == 0 {
                    self.slots.remove(&key);
                }
            }
        }
        self.tick += 1;
        gone.iter().map(|i| format!("\x1b_Ga=d,d=I,i={i},q=2\x1b\\")).collect()
    }

    fn load(&self, key: Key) {
        let (picker, gate, http, tx) = (self.picker.clone(), self.gate.clone(), self.http.clone(), self.tx.clone());
        tokio::spawn(async move {
            let _permit = gate.acquire().await;
            let data = fetch(&http, &key.url).await;
            let k = key.clone();
            let out = match data {
                Some(d) => tokio::task::spawn_blocking(move || encode(&picker, &d, &k)).await.ok().flatten(),
                None => None,
            };
            let _ = tx.send(Ev::Image(key, out));
        });
    }
}

async fn fetch(http: &zabancernik_core::Client, url: &str) -> Option<Vec<u8>> {
    if !url.starts_with("https://") {
        return None;
    }
    // Ten sam adres to zawsze ten sam obrazek, a podpis w zapytaniu się zmienia, więc go pomijamy.
    let file = cache_dir().map(|d| {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        url.split("X-Amz-").next().hash(&mut h);
        d.join(format!("{:016x}", h.finish()))
    });
    if let Some(d) = file.as_ref().and_then(|f| std::fs::read(f).ok()).filter(|d| !d.is_empty()) {
        return Some(d);
    }
    let mut r = http.get(zabancernik_core::api::source(url)).send().await.ok()?.error_for_status().ok()?;
    let mut out = Vec::new();
    while let Some(c) = r.chunk().await.ok()? {
        out.extend_from_slice(&c);
        if out.len() > MAX_BYTES {
            return None;
        }
    }
    if let Some(f) = file {
        let _ = std::fs::create_dir_all(f.parent()?).and_then(|_| std::fs::write(f, &out));
    }
    Some(out)
}

fn limits() -> image::Limits {
    let mut l = image::Limits::default();
    l.max_image_width = Some(10_000);
    l.max_image_height = Some(10_000);
    l.max_alloc = Some(200 << 20);
    l
}

/// Klatki z opóźnieniami w ms. Każdą od razu zmniejszamy, żeby nie trzymać całego filmu w pamięci.
fn decode(data: &[u8], shrink: impl Fn(RgbaImage, bool) -> RgbaImage) -> Option<Vec<(RgbaImage, u32)>> {
    if crate::avif::is_avif(data) {
        return Some(vec![(shrink(crate::avif::decode_apart(data)?, false), 0)]);
    }
    let format = image::guess_format(data).ok()?;
    let c = || Cursor::new(data);
    let frames = match format {
        ImageFormat::Gif => {
            let mut d = codecs::gif::GifDecoder::new(c()).ok()?;
            d.set_limits(limits()).ok()?;
            Some(d.into_frames())
        }
        ImageFormat::WebP => {
            let mut d = codecs::webp::WebPDecoder::new(c()).ok()?;
            d.set_limits(limits()).ok()?;
            d.has_animation().then(|| d.into_frames())
        }
        ImageFormat::Png => {
            let d = codecs::png::PngDecoder::with_limits(c(), limits()).ok()?;
            if d.is_apng().ok()? { Some(d.apng().ok()?.into_frames()) } else { None }
        }
        _ => None,
    };
    if let Some(frames) = frames {
        let mut out = Vec::new();
        for f in frames.take(MAX_FRAMES) {
            let Ok(f) = f else { break };
            let (n, d) = f.delay().numer_denom_ms();
            let ms = n / d.max(1);
            out.push((shrink(f.into_buffer(), true), if ms < 20 { 100 } else { ms }));
        }
        if !out.is_empty() {
            return Some(out);
        }
    }
    let mut r = image::ImageReader::with_format(c(), format);
    r.limits(limits());
    Some(vec![(shrink(r.decode().ok()?.into_rgba8(), false), 0)])
}

/// Za długą animację przerzedza równomiernie, żeby pętla nadal była cała.
fn thin(raw: Vec<(RgbaImage, u32)>, max: usize) -> Vec<(RgbaImage, u32)> {
    let step = raw.len().div_ceil(max.max(1));
    let mut out: Vec<(RgbaImage, u32)> = Vec::new();
    for (i, (img, d)) in raw.into_iter().enumerate() {
        match out.last_mut() {
            Some(last) if i % step != 0 => last.1 += d,
            _ => out.push((img, d)),
        }
    }
    out
}

fn encode(picker: &Picker, data: &[u8], key: &Key) -> Option<Frames> {
    let f = picker.font_size();
    let kitty = picker.protocol_type() == ProtocolType::Kitty;
    let shrink = |img: RgbaImage, moving: bool| {
        let (w, h) = (key.w as f64 * f.width as f64, key.h as f64 * f.height as f64);
        // Kitty sam rozciąga obrazek na komórki, więc duże i ruchome możemy wysłać mniejsze.
        let limit: f64 = if moving && key.h > 2 { 60_000.0 } else { 1_600_000.0 };
        let s = if kitty { (limit / (w * h)).sqrt().min(1.0) } else { 1.0 };
        let (pw, ph) = (((w * s) as u32).max(1), ((h * s) as u32).max(1));
        // Duże od lewej, emotki na środku swojego pola; reszta przezroczysta.
        let k = (pw as f64 / img.width() as f64).min(ph as f64 / img.height() as f64);
        let (w, h) = (((img.width() as f64 * k).round() as u32).clamp(1, pw), ((img.height() as f64 * k).round() as u32).clamp(1, ph));
        let small = image::imageops::resize(&img, w, h, FilterType::CatmullRom);
        let mut canvas = RgbaImage::from_pixel(pw, ph, background(picker).unwrap_or(Rgba([0; 4])));
        image::imageops::overlay(&mut canvas, &small, if key.h > 2 { 0 } else { ((pw - w) / 2) as i64 }, ((ph - h) / 2) as i64);
        canvas
    };
    let raw = decode(data, shrink)?;
    let bytes = raw[0].0.len();
    let raw = thin(raw, (ANIMATION_BYTES / bytes.max(1)).clamp(1, if key.h > 2 { 40 } else { 14 }));
    let mut out = Frames { frames: Vec::new(), delays: Vec::new(), total: 0, bytes, ids: Vec::new(), seen: 0 };
    let size = Size::new(key.w, key.h);
    for (img, d) in raw {
        let img = DynamicImage::ImageRgba8(img);
        out.frames.push(if kitty {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            out.ids.push(id);
            SlicedProtocol::Kitty(Kitty::new(img, size, id, false, true, false).ok()?)
        } else {
            SlicedProtocol::new_with_resize(picker, img, size, Resize::Fit(None)).ok()?
        });
        out.delays.push(d);
        out.total += d;
    }
    out.total = out.total.max(1);
    Some(out)
}

fn background(p: &Picker) -> Option<Rgba<u8>> {
    if p.protocol_type() != ProtocolType::Sixel {
        return None;
    }
    p.capabilities().iter().find_map(|c| if let Capability::Background(r, g, b) = c { Some(Rgba([*r, *g, *b, 255])) } else { None })
}
