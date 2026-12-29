//! Obrazki AVIF: `image` umie je tylko z biblioteką w C, więc dekoduje je rav1d. Animacja pokazuje się jako jeden obrazek.
//! Dekoder pracuje w osobnym, krótkim procesie: zepsuty plik zamknie najwyżej jego, a nie czat.

use std::{
    io::{Read, Write},
    process::{Command, Stdio},
};

use image::RgbaImage;
use re_rav1d::dav1d::{
    pixel::{MatrixCoefficients, YUVRange},
    Decoder, Picture, PixelLayout, PlanarImageComponent as Part, Settings,
};

pub fn is_avif(data: &[u8]) -> bool {
    matches!(data.get(4..12), Some(b"ftypavif" | b"ftypavis"))
}

fn picture(obu: Vec<u8>) -> Option<Picture> {
    if obu.is_empty() {
        return None;
    }
    let mut s = Settings::new();
    // Jeden wątek wystarcza, a ewentualny błąd dekodera zostaje wtedy w zadaniu, które go wywołało.
    s.set_n_threads(1);
    s.set_max_frame_delay(1);
    s.set_frame_size_limit(40_000_000);
    let mut d = Decoder::with_settings(&s).ok()?;
    d.send_data(obu, None, None, None).ok()?;
    d.get_picture().ok()
}

/// Próbki jednej składowej jako liczby 0..=1023 (lub 255, 4095), zależnie od głębi.
struct Samples {
    data: re_rav1d::dav1d::Plane,
    stride: usize,
    wide: bool,
}

impl Samples {
    fn new(p: &Picture, part: Part) -> Self {
        Samples { data: p.plane(part), stride: p.stride(part) as usize, wide: p.bit_depth() > 8 }
    }
    fn at(&self, x: usize, y: usize) -> f32 {
        let i = y * self.stride + if self.wide { x * 2 } else { x };
        let byte = |i: usize| self.data.get(i).copied().unwrap_or(0);
        if self.wide { u16::from_ne_bytes([byte(i), byte(i + 1)]) as f32 } else { byte(i) as f32 }
    }
}

fn decode(mut data: &[u8]) -> Option<RgbaImage> {
    let file = avif_parse::read_avif(&mut data).ok()?;
    let p = picture(file.primary_item.to_vec())?;
    let alpha = file.alpha_item.and_then(|a| picture(a.to_vec())).filter(|a| (a.width(), a.height()) == (p.width(), p.height()));
    let bits = |p: &Picture| p.bits_per_component().map_or(8, |b| b.0) as i32;
    // Zakres „telewizyjny” ma zapas na obu końcach skali.
    let scale = |p: &Picture| {
        let (unit, max) = (2f32.powi(bits(p) - 8), 2f32.powi(bits(p)) - 1.0);
        if p.color_range() == YUVRange::Full { (0.0, max, max) } else { (16.0 * unit, 219.0 * unit, 224.0 * unit) }
    };
    let ((low, luma, chroma), mid) = (scale(&p), 2f32.powi(bits(&p) - 1));
    let (sx, sy) = match p.pixel_layout() {
        PixelLayout::I420 => (1, 1),
        PixelLayout::I422 => (1, 0),
        PixelLayout::I444 | PixelLayout::I400 => (0, 0),
    };
    let y = Samples::new(&p, Part::Y);
    let uv = (p.pixel_layout() != PixelLayout::I400).then(|| (Samples::new(&p, Part::U), Samples::new(&p, Part::V)));
    let a = alpha.as_ref().map(|a| (Samples::new(a, Part::Y), scale(a)));
    let matrix = p.matrix_coefficients();
    let (kr, kb) = match matrix {
        MatrixCoefficients::BT709 => (0.2126, 0.0722),
        MatrixCoefficients::BT2020NonConstantLuminance | MatrixCoefficients::BT2020ConstantLuminance => (0.2627, 0.0593),
        _ => (0.299, 0.114),
    };
    Some(RgbaImage::from_fn(p.width(), p.height(), |px, py| {
        let (px, py) = (px as usize, py as usize);
        let l = (y.at(px, py) - low) / luma;
        let rgb = match &uv {
            None => [l; 3],
            // Bez zamiany kolorów: składowe to od razu G, B, R.
            Some((u, v)) if matrix == MatrixCoefficients::Identity => [(v.at(px, py) - low) / luma, l, (u.at(px, py) - low) / luma],
            Some((u, v)) => {
                let (cb, cr) = ((u.at(px >> sx, py >> sy) - mid) / chroma, (v.at(px >> sx, py >> sy) - mid) / chroma);
                if matrix == MatrixCoefficients::YCgCo {
                    [l - cb + cr, l + cb, l - cb - cr]
                } else {
                    let (r, b) = (l + 2.0 * (1.0 - kr) * cr, l + 2.0 * (1.0 - kb) * cb);
                    [r, (l - kr * r - kb * b) / (1.0 - kr - kb), b]
                }
            }
        };
        let o = a.as_ref().map_or(1.0, |(s, (low, luma, _))| ((s.at(px, py) - low) / luma).clamp(0.0, 1.0));
        let back = if file.premultiplied_alpha && o > 0.0 { 1.0 / o } else { 1.0 };
        let byte = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
        image::Rgba([byte(rgb[0] * back), byte(rgb[1] * back), byte(rgb[2] * back), byte(o)])
    }))
}

/// Ukryty argument, z którym program uruchamia sam siebie jako dekoder.
pub const ARG: &str = "--dekoduj-avif";

/// Plik na wejściu; na wyjściu szerokość, wysokość i piksele RGBA.
pub fn worker() -> Result<(), String> {
    let mut data = Vec::new();
    std::io::stdin().read_to_end(&mut data).map_err(|e| e.to_string())?;
    let i = decode(&data).ok_or("Nieznany obrazek AVIF")?;
    let mut out = std::io::stdout().lock();
    [&i.width().to_le_bytes()[..], &i.height().to_le_bytes(), i.as_raw()].iter().try_for_each(|b| out.write_all(b)).map_err(|e| e.to_string())
}

pub fn decode_apart(data: &[u8]) -> Option<RgbaImage> {
    let mut c = Command::new(std::env::current_exe().ok()?);
    c.arg(ARG).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(NO_WINDOW);
    }
    let mut child = c.spawn().ok()?;
    // Dekoder najpierw czyta całe wejście, więc zapis i odczyt po kolei się nie zablokują.
    let sent = child.stdin.take()?.write_all(data);
    let out = child.wait_with_output().ok()?;
    if sent.is_err() || !out.status.success() {
        return None;
    }
    let size = |i: usize| Some(u32::from_le_bytes(out.stdout.get(i..i + 4)?.try_into().ok()?));
    RgbaImage::from_raw(size(0)?, size(4)?, out.stdout.get(8..)?.to_vec())
}

#[cfg(test)]
mod tests {
    /// Lewa połowa czerwona, prawa niebieska i półprzezroczysta.
    #[test]
    fn colors_and_alpha() {
        for (name, data) in [("8 bitów, 4:2:0", &include_bytes!("../../tests/obrazek-8.avif")[..]), ("10 bitów, 4:4:4", &include_bytes!("../../tests/obrazek-10.avif")[..])] {
            assert!(super::is_avif(data));
            let i = super::decode(data).expect(name);
            assert_eq!(i.dimensions(), (33, 17), "{name}");
            for (x, want) in [(6, [255, 0, 0, 255]), (26, [0, 0, 255, 128])] {
                let got = i.get_pixel(x, 8).0;
                assert!(got.iter().zip(want).all(|(a, b): (&u8, i32)| (*a as i32 - b).abs() <= 12), "{name}: {got:?} zamiast {want:?}");
            }
        }
    }

    /// Uszkodzony plik może wywrócić dekoder, ale nie wolno mu się zawiesić.
    #[test]
    fn broken_file_is_not_a_crash() {
        for data in [&include_bytes!("../../tests/obrazek-8.avif")[..], &include_bytes!("../../tests/obrazek-10.avif")[..]] {
            for n in 0..data.len() {
                let _ = std::panic::catch_unwind(|| super::decode(&data[..n]));
                for flip in [0xff, 0x01, 0x80] {
                    let mut bad = data.to_vec();
                    bad[n] ^= flip;
                    let _ = std::panic::catch_unwind(|| super::decode(&bad));
                }
            }
        }
        assert!(super::decode(include_bytes!("../../tests/obrazek-8.avif")).is_some());
    }

    #[test]
    #[ignore = "dłuższy: losowe uszkodzenia przez 20 s"]
    fn random_damage() {
        let (t, mut r, mut n) = (std::time::Instant::now(), 0x9e37_79b9_7f4a_7c15u64, 0u32);
        let files = [&include_bytes!("../../tests/obrazek-8.avif")[..], &include_bytes!("../../tests/obrazek-10.avif")[..]];
        while t.elapsed().as_secs() < 20 {
            let mut next = || {
                r ^= r << 13;
                r ^= r >> 7;
                r ^= r << 17;
                r as usize
            };
            let mut bad = files[next() % 2].to_vec();
            for _ in 0..1 + next() % 6 {
                // Częściej w samych danych obrazu, które są na końcu pliku.
                let i = if next() % 3 > 0 { bad.len() - 1 - next() % 150 } else { next() % bad.len() };
                bad[i] = next() as u8;
            }
            let _ = std::panic::catch_unwind(|| super::decode(&bad));
            n += 1;
        }
        println!("sprawdzonych: {n}");
    }

    #[test]
    #[ignore = "ręcznie: AVIF=plik cargo test --release -- --ignored"]
    fn file() {
        let t = std::time::Instant::now();
        let i = super::decode(&std::fs::read(std::env::var("AVIF").unwrap()).unwrap()).unwrap();
        println!("{}x{} w {:?}", i.width(), i.height(), t.elapsed());
        i.save(std::env::var("AVIF").unwrap() + ".png").unwrap();
    }
}
