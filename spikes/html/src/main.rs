//! Spike M01 / ADR 0002: litehtml (C++ über `litehtml`-Crate, Pixelpuffer mit tiny-skia) gegen
//! Blitz (Stylo + Taffy + Parley, gerendert mit `anyrender_vello_cpu`).
//!
//! Wegwerf-Code. Rendert jede Datei aus `corpus/` (oder `CORPUS=…`) mit 700 px Breite in PNGs,
//! misst Parsen+Layout und Zeichnen. Für saubere Speicherwerte je Engine einen eigenen Lauf:
//!     ENGINE=litehtml OUT=/tmp/x cargo run --release -p spike-html
//!     ENGINE=blitz    OUT=/tmp/x cargo run --release -p spike-html

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const WIDTH: u32 = 700;
const MAX_HEIGHT: u32 = 4000;

fn rss_mib() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmRSS:"))
                .and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok())
        })
        .map(|k| k / 1024.0)
        .unwrap_or(0.0)
}

fn write_png(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgba).unwrap();
}

struct Measured {
    layout: Duration,
    paint: Duration,
    height: u32,
    rgba: Vec<u8>,
}

fn litehtml_render(html: &str) -> Measured {
    use litehtml::pixbuf::PixbufContainer;
    let prepared = litehtml::email::prepare_email_html(html.as_bytes(), None, None);
    // Durchgang 1: Parsen + Layout, Höhe bestimmen.
    let t0 = Instant::now();
    let mut probe = PixbufContainer::new(WIDTH, 1);
    let height = match litehtml::Document::from_html(&prepared.html, &mut probe, None, None) {
        Ok(mut doc) => doc.render(WIDTH as f32).ceil() as u32,
        Err(_) => 1,
    }
    .clamp(1, MAX_HEIGHT);
    let layout = t0.elapsed();
    // Durchgang 2: in passender Höhe parsen, layouten, zeichnen.
    let t1 = Instant::now();
    let mut container = PixbufContainer::new(WIDTH, height);
    if let Ok(mut doc) = litehtml::Document::from_html(&prepared.html, &mut container, None, None) {
        doc.render(WIDTH as f32);
        doc.draw(
            litehtml::DrawContext::default(),
            0.0,
            0.0,
            Some(litehtml::Position { x: 0.0, y: 0.0, width: WIDTH as f32, height: height as f32 }),
        );
    }
    let paint = t1.elapsed().saturating_sub(layout);
    Measured { layout, paint, height, rgba: container.pixels().to_vec() }
}

fn blitz_render(html: &str) -> Measured {
    use anyrender::ImageRenderer;
    use blitz_dom::DocumentConfig;
    use blitz_traits::shell::{ColorScheme, Viewport};
    let t0 = Instant::now();
    let mut doc = blitz_html::HtmlDocument::from_html(
        html,
        DocumentConfig {
            viewport: Some(Viewport::new(WIDTH, 800, 1.0, ColorScheme::Light)),
            ..Default::default()
        },
    );
    doc.resolve_at_time_origin();
    let height = (doc.root_element().final_layout().size.height.ceil() as u32).clamp(1, MAX_HEIGHT);
    let layout = t0.elapsed();
    let t1 = Instant::now();
    let mut renderer = anyrender_vello_cpu::VelloCpuImageRenderer::new(WIDTH, height);
    let mut buf = Vec::new();
    renderer.render_to_vec(
        |scene| blitz_paint::paint_scene(scene, &mut doc, 1.0, WIDTH, height, 0, 0),
        &mut buf,
    );
    Measured { layout, paint: t1.elapsed(), height, rgba: buf }
}

fn main() {
    let engine = std::env::var("ENGINE").unwrap_or_else(|_| "litehtml".into());
    let out: PathBuf = std::env::var("OUT").unwrap_or_else(|_| "/tmp/franko-html".into()).into();
    std::fs::create_dir_all(&out).unwrap();
    let corpus: PathBuf = std::env::var("CORPUS")
        .map(Into::into)
        .unwrap_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus"));
    let mut files: Vec<PathBuf> = std::fs::read_dir(&corpus)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "html" || x == "htm"))
        .collect();
    files.sort();

    let rss0 = rss_mib();
    println!("== {engine}, Breite {WIDTH} px");
    println!("{:32} {:>9} {:>9} {:>7}", "Datei", "Layout", "Zeichnen", "Höhe");
    let mut total = Duration::ZERO;
    for f in &files {
        let html = std::fs::read_to_string(f).unwrap();
        // Erster Lauf wärmt Schriften/Caches auf, gemessen wird der zweite.
        let _ = if engine == "blitz" { blitz_render(&html) } else { litehtml_render(&html) };
        let m = if engine == "blitz" { blitz_render(&html) } else { litehtml_render(&html) };
        total += m.layout + m.paint;
        let name = f.file_stem().unwrap().to_string_lossy();
        println!(
            "{name:32} {:>7.1}ms {:>7.1}ms {:>6}px",
            m.layout.as_secs_f64() * 1000.0,
            m.paint.as_secs_f64() * 1000.0,
            m.height
        );
        if m.rgba.len() == (WIDTH * m.height * 4) as usize {
            write_png(&out.join(format!("{name}-{engine}.png")), WIDTH, m.height, &m.rgba);
        } else {
            println!("   (Puffergröße {} passt nicht zu {WIDTH}×{})", m.rgba.len(), m.height);
        }
    }
    println!("Summe: {:.1} ms für {} Dateien", total.as_secs_f64() * 1000.0, files.len());
    println!("RSS: {:.0} MiB (+{:.0} MiB nach Start)", rss_mib(), rss_mib() - rss0);
}
