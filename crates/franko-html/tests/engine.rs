//! Blitz-Adapter gegen den Korpus `tests/fixtures/html` (20 Referenz-Mails).
//!
//! Gerendert wird nur mit den gebündelten Inter-Schriften, damit die Bilder auf allen Plattformen
//! gleich ausfallen. Der Snapshot-Vergleich arbeitet auf einer verkleinerten Graustufen-Fassung
//! (4 × 4 Pixel gemittelt) mit Toleranz – Kantenglättung darf sich unterscheiden, Layout nicht.
//! Neue Referenzen: `FRANKO_UPDATE_SNAPSHOTS=1 cargo test -p franko-html --test engine`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use franko_html::{
    BlitzEngine, HtmlRenderer, MAX_WIDTH, Measured, NoResources, Page, Renderer, Resources, Select,
    TILE_HEIGHT,
};

const REGULAR: &[u8] = include_bytes!("../../franko-app/assets/fonts/Inter-Regular.ttf");
const SEMIBOLD: &[u8] = include_bytes!("../../franko-app/assets/fonts/Inter-SemiBold.ttf");
const WIDTH: f32 = 700.0;

fn engine() -> BlitzEngine {
    BlitzEngine::with_fonts(&[REGULAR, SEMIBOLD])
}

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/html")
}

/// Einfarbiges PNG.
fn png(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let data: Vec<u8> = (0..w * h).flat_map(|_| rgb).collect();
        enc.write_header().unwrap().write_image_data(&data).unwrap();
    }
    out
}

const TEAL: [u8; 3] = [200, 30, 160];
const RED: [u8; 3] = [220, 20, 20];

/// cid-Teile in Petrol, ausgewählte externe Adressen in Rot.
#[derive(Default)]
struct Fixed {
    cids: bool,
    external: HashMap<String, Vec<u8>>,
}

impl Resources for Fixed {
    fn cid(&self, _id: &str) -> Option<Vec<u8>> {
        self.cids.then(|| png(16, 16, TEAL))
    }
    fn external(&self, url: &str) -> Option<Vec<u8>> {
        self.external.get(url).cloned()
    }
}

struct Picture {
    measured: Measured,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Picture {
    fn has_color(&self, rgb: [u8; 3]) -> bool {
        self.rgba.as_chunks::<4>().0.iter().any(|p| {
            p[..3]
                .iter()
                .zip(rgb)
                .all(|(a, b)| (i16::from(*a) - i16::from(b)).abs() <= 6)
        })
    }
}

fn render(engine: &mut BlitzEngine, html: &str, resources: Arc<dyn Resources>) -> Picture {
    let page = Page {
        html: html.to_owned(),
        width: WIDTH,
        scale: 1.0,
        resources,
    };
    let (mut doc, measured) = engine.load(&page);
    let mut rgba = Vec::new();
    let mut width = 0;
    let mut height = 0;
    let mut index = 0;
    while let Some(tile) = engine.tile(&mut doc, index) {
        assert_eq!(tile.index, index);
        assert_eq!(tile.rgba.len(), (tile.width * tile.height * 4) as usize);
        width = tile.width;
        height += tile.height;
        rgba.extend_from_slice(&tile.rgba);
        index += 1;
    }
    assert_eq!(index, (measured.height / TILE_HEIGHT).ceil() as u32);
    Picture {
        measured,
        width,
        height,
        rgba,
    }
}

/// Graustufen, 4 × 4 gemittelt.
fn thumb(p: &Picture) -> (u32, u32, Vec<u8>) {
    let (tw, th) = (p.width / 4, p.height / 4);
    let mut out = Vec::with_capacity((tw * th) as usize);
    for ty in 0..th {
        for tx in 0..tw {
            let mut sum = 0u32;
            for dy in 0..4 {
                for dx in 0..4 {
                    let i = (((ty * 4 + dy) * p.width + tx * 4 + dx) * 4) as usize;
                    let (r, g, b) = (
                        u32::from(p.rgba[i]),
                        u32::from(p.rgba[i + 1]),
                        u32::from(p.rgba[i + 2]),
                    );
                    sum += (r * 299 + g * 587 + b * 114) / 1000;
                }
            }
            out.push((sum / 16) as u8);
        }
    }
    (tw, th, out)
}

fn read_gray(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).ok()?));
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    Some((info.width, info.height, buf))
}

fn write_gray(path: &Path, (w, h, data): &(u32, u32, Vec<u8>)) {
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), *w, *h);
    enc.set_color(png::ColorType::Grayscale);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(data).unwrap();
}

/// Abweichung zweier Vorschaubilder: Anteil deutlich verschiedener Pixel.
fn difference(a: &(u32, u32, Vec<u8>), b: &(u32, u32, Vec<u8>)) -> Result<f64, String> {
    if a.0 != b.0 {
        return Err(format!("Breite {} statt {}", a.0, b.0));
    }
    if a.1.abs_diff(b.1) > 3 {
        return Err(format!("Höhe {} statt {}", a.1, b.1));
    }
    let rows = a.1.min(b.1) as usize;
    let w = a.0 as usize;
    let differing = (0..rows * w)
        .filter(|&i| a.2[i].abs_diff(b.2[i]) > 48)
        .count();
    Ok(differing as f64 / (rows * w).max(1) as f64)
}

#[test]
fn corpus_renders_and_matches_snapshots() {
    let mut engine = engine();
    let update = std::env::var_os("FRANKO_UPDATE_SNAPSHOTS").is_some();
    let snapshots = corpus().join("snapshots");
    std::fs::create_dir_all(&snapshots).unwrap();
    let mut files: Vec<PathBuf> = std::fs::read_dir(corpus())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "html"))
        .collect();
    files.sort();
    assert_eq!(files.len(), 20, "Korpus soll 20 Referenz-Mails enthalten");
    let resources: Arc<dyn Resources> = Arc::new(Fixed {
        cids: true,
        ..Fixed::default()
    });
    let mut failures = Vec::new();
    for file in &files {
        let html = std::fs::read_to_string(file).unwrap();
        let picture = render(&mut engine, &html, resources.clone());
        assert!(picture.height > 0, "{file:?}");
        let name = file.file_stem().unwrap().to_string_lossy();
        let small = thumb(&picture);
        let reference = snapshots.join(format!("{name}.png"));
        if let Some(out) = std::env::var_os("FRANKO_SNAPSHOT_DIR") {
            let dir = PathBuf::from(out);
            std::fs::create_dir_all(&dir).unwrap();
            let file = std::fs::File::create(dir.join(format!("html-{name}.png"))).unwrap();
            let mut enc =
                png::Encoder::new(std::io::BufWriter::new(file), picture.width, picture.height);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()
                .unwrap()
                .write_image_data(&picture.rgba)
                .unwrap();
        }
        match read_gray(&reference) {
            Some(expected) if !update => match difference(&small, &expected) {
                Ok(share) if share <= 0.02 => {}
                Ok(share) => failures.push(format!("{name}: {:.1} % Pixel anders", share * 100.0)),
                Err(e) => failures.push(format!("{name}: {e}")),
            },
            _ => write_gray(&reference, &small),
        }
    }
    assert!(failures.is_empty(), "Snapshots weichen ab: {failures:#?}");
}

#[test]
fn cid_images_appear_without_network() {
    let mut engine = engine();
    let html = std::fs::read_to_string(corpus().join("16-signatur-cid.html")).unwrap();
    let with = render(
        &mut engine,
        &html,
        Arc::new(Fixed {
            cids: true,
            ..Fixed::default()
        }),
    );
    assert!(with.has_color(TEAL), "cid-Bild fehlt");
    assert!(
        with.measured.external.is_empty(),
        "{:?}",
        with.measured.external
    );
    let without = render(&mut engine, &html, Arc::new(NoResources));
    assert!(!without.has_color(TEAL));
}

#[test]
fn external_content_is_reported_and_used_only_when_supplied() {
    let mut engine = engine();
    let html = std::fs::read_to_string(corpus().join("15-hintergrundbilder-externe.html")).unwrap();
    let blocked = render(&mut engine, &html, Arc::new(NoResources));
    for url in [
        "https://tracker.example/pixel.gif?u=123",
        "https://cdn.example/produkt.png",
        "https://cdn.example/extra.css",
    ] {
        assert!(
            blocked.measured.external.iter().any(|u| u == url),
            "{url} fehlt in {:?}",
            blocked.measured.external
        );
    }
    assert!(!blocked.has_color(RED));
    let mut supplied = Fixed::default();
    supplied
        .external
        .insert("https://cdn.example/produkt.png".into(), png(8, 8, RED));
    let loaded = render(&mut engine, &html, Arc::new(supplied));
    assert!(loaded.has_color(RED), "geliefertes Bild fehlt");
    assert!(
        !loaded
            .measured
            .external
            .iter()
            .any(|u| u.ends_with("produkt.png"))
    );
}

#[test]
fn scripts_never_reach_the_engine_and_links_resolve() {
    let mut engine = engine();
    let page = Page {
        html: "<body style=\"margin:0\"><p style=\"margin:0;font-size:20px\">\
               <a href=\"https://example.org/ziel\">Ein Link</a> und Text</p>\
               <p style=\"margin:0;font-size:20px\"><a href=\"javascript:alert(1)\">Kein Link</a></p>"
            .into(),
        width: 400.0,
        scale: 1.0,
        resources: Arc::new(NoResources),
    };
    let (doc, measured) = engine.load(&page);
    assert!(measured.height > 40.0);
    assert_eq!(
        engine.link_at(&doc, 10.0, 10.0).as_deref(),
        Some("https://example.org/ziel")
    );
    assert_eq!(
        engine.link_at(&doc, 380.0, 10.0),
        None,
        "Text neben dem Link"
    );
    assert_eq!(
        engine.link_at(&doc, 10.0, 35.0),
        None,
        "javascript: entfernt"
    );
}

#[test]
fn hidpi_tiles_cover_the_document() {
    let mut engine = engine();
    let html = std::fs::read_to_string(corpus().join("01-newsletter-tabellen.html")).unwrap();
    let page = Page {
        html,
        width: 500.0,
        scale: 2.0,
        resources: Arc::new(NoResources),
    };
    let (mut doc, measured) = engine.load(&page);
    let mut total = 0;
    let mut index = 0;
    while let Some(tile) = engine.tile(&mut doc, index) {
        assert_eq!(tile.width, 1000);
        total += tile.height;
        index += 1;
    }
    assert!(index >= 1);
    assert_eq!(total, (measured.height * 2.0).ceil() as u32, "{measured:?}");
}

#[test]
fn renderer_thread_serves_layout_tiles_and_links() {
    let renderer = Renderer::spawn(engine);
    let layout = renderer
        .layout(Page {
            html: "<p style=\"margin:0\"><a href=\"https://example.org\">Link</a></p>".into(),
            width: 300.0,
            scale: 1.0,
            resources: Arc::new(NoResources),
        })
        .unwrap();
    assert_eq!(layout.tiles(), 1);
    assert_eq!(layout.content_width, 300.0);
    let tile = renderer.tile(layout.doc, 0).unwrap().unwrap();
    assert_eq!(tile.width, 300);
    assert!(renderer.tile(layout.doc, 1).unwrap().is_none());
    assert_eq!(
        renderer.link_at(layout.doc, 12.0, 12.0).as_deref(),
        Some("https://example.org")
    );
    renderer.release(layout.doc);
    assert_eq!(renderer.tile(layout.doc, 0), Err(franko_html::Error::Gone));
}

// ------------------------------------------------------------------------------------------------
// Breiter als die Anzeige

/// Newsletter-Muster: zwei Spalten als `<th>` einer 600 px breiten Tabelle, die auf schmalen
/// Bildschirmen per `display: block` untereinander rutschen sollen. Blitz ließe solche Zellen
/// samt Inhalt weg (`tables.rs`).
const STACKING: &str = "<style>@media (max-width: 600px) {\
    .outer { width: 100% !important }\
    .col { display: block !important; width: 100% !important } }</style>\
    <body style=\"margin:0\"><table class=\"outer\" width=\"600\" style=\"width:600px\" \
    cellpadding=\"0\" cellspacing=\"0\"><tr>\
    <th class=\"col\" width=\"300\" style=\"font-weight:normal\">\
    <p>Linke Spalte mit etwas Text für die Mail.</p></th>\
    <th class=\"col\" width=\"300\" style=\"font-weight:normal\">\
    <p>Rechte Spalte mit noch mehr Text darin.</p></th>\
    </tr></table></body>";

/// Text und Höhe einer Mail in dieser Breite.
fn laid_out(engine: &mut BlitzEngine, html: &str, width: f32) -> (Measured, String) {
    let (mut doc, measured) = engine.load(&Page {
        html: html.into(),
        width,
        scale: 1.0,
        resources: Arc::new(NoResources),
    });
    let text = engine
        .select(&mut doc, Select::All)
        .text
        .unwrap_or_default();
    (measured, text)
}

#[test]
fn block_cells_stack_when_narrow() {
    let mut engine = engine();
    let (wide, _) = laid_out(&mut engine, STACKING, 700.0);
    let (narrow, text) = laid_out(&mut engine, STACKING, 380.0);
    assert_eq!(narrow.width, 380.0, "passt schmal, ohne Bildlaufleiste");
    assert!(
        narrow.height > wide.height + 30.0,
        "Spalten untereinander: {narrow:?}, breit {wide:?}"
    );
    assert!(
        text.contains("Linke Spalte") && text.contains("Rechte Spalte"),
        "{text}"
    );
}

/// Kinder von Tabellenteilen, die keine sind, gehen in keiner Breite verloren.
#[test]
fn table_children_with_other_display_keep_their_content() {
    let mut engine = engine();
    for (what, html) in [
        (
            "GitHub-Muster",
            "<table><tr><td class=\"d-block\" style=\"display: block !important\">\
             <p>Verborgen</p></td></tr></table>",
        ),
        (
            "Regel mit Kind-Selektor",
            "<style>tr > td { display: block }</style>\
             <table><tr><td>Verborgen</td></tr></table>",
        ),
        (
            "inline-block",
            "<table><tr><td style=\"display:inline-block\">Verborgen</td><td>B</td></tr></table>",
        ),
        (
            "Zeile als Block",
            "<table><tbody><tr style=\"display:block\"><td>Verborgen</td></tr></tbody></table>",
        ),
        (
            "Zelle als Tabelle",
            "<table><tr><td style=\"display:table\">Verborgen</td></tr></table>",
        ),
        (
            "verschachtelt",
            "<table><tr><td style=\"display:block\"><table><tr><td style=\"display:block\">\
             Verborgen</td></tr></table></td></tr></table>",
        ),
    ] {
        for width in [380.0, 900.0] {
            let html = format!("<body><p>Davor</p>{html}<p>Danach</p></body>");
            let (_, text) = laid_out(&mut engine, &html, width);
            let at = |t: &str| {
                text.find(t)
                    .unwrap_or_else(|| panic!("{what}: {t} fehlt: {text}"))
            };
            assert!(
                at("Davor") < at("Verborgen") && at("Verborgen") < at("Danach"),
                "{what}"
            );
        }
    }
}

/// „Really Simple Responsive HTML Email“: zentrierter Block in einer Zeile, höchstens 580 px.
#[test]
fn centered_container_cell_keeps_its_width() {
    let mut engine = engine();
    let html = "<style>.container { display: block; margin: 0 auto !important; \
        max-width: 580px; width: 580px }</style><body style=\"margin:0\">\
        <table width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" style=\"width:100%\"><tr><td></td>\
        <td class=\"container\" style=\"background:#dc1414;height:40px\">Text</td><td></td></tr></table>";
    let picture = render(&mut engine, html, Arc::new(NoResources));
    assert!(picture.has_color(RED));
    assert_eq!(picture.measured.width, WIDTH);
    let red = (0..picture.width)
        .filter(|x| {
            let at = ((20 * picture.width + x) * 4) as usize;
            picture.rgba[at..at + 3]
                .iter()
                .zip(RED)
                .all(|(a, b)| a.abs_diff(b) <= 6)
        })
        .count();
    assert!((540..=584).contains(&red), "{red}");
}

/// Blendet eine Mail schmal selbst etwas aus, bleibt sie schmal.
#[test]
fn text_the_mail_hides_when_narrow_keeps_the_narrow_layout() {
    let mut engine = engine();
    let html = std::fs::read_to_string(corpus().join("06-dunkel-media.html")).unwrap();
    let (_, measured) = engine.load(&Page {
        html,
        width: 320.0,
        scale: 1.0,
        resources: Arc::new(NoResources),
    });
    assert_eq!(measured.width, 320.0);
}

#[test]
fn content_wider_than_the_view_widens_the_tiles() {
    let mut engine = engine();
    let page = |width: &str| Page {
        html: format!(
            "<body style=\"margin:0\"><div style=\"width:{width};height:40px;\
             background:#dc1414\"></div></body>"
        ),
        width: 380.0,
        scale: 1.0,
        resources: Arc::new(NoResources),
    };
    let (mut doc, measured) = engine.load(&page("600px"));
    assert_eq!(measured.width, 600.0);
    let tile = engine.tile(&mut doc, 0).unwrap();
    assert_eq!(tile.width, 600);
    // Rechts vom Rand der Anzeige ist der Inhalt mitgezeichnet.
    let at = (((20 * tile.width + 550) * 4) as usize)..;
    let px = &tile.rgba[at][..3];
    assert!(
        px.iter().zip(RED).all(|(a, b)| a.abs_diff(b) <= 6),
        "{px:?}"
    );

    let (_, huge) = engine.load(&page("20000px"));
    assert_eq!(huge.width, MAX_WIDTH, "begrenzt");
}

// ------------------------------------------------------------------------------------------------
// Textauswahl (B11)

const PARAGRAPHS: &str = "<body style=\"margin:0\">\
    <p style=\"margin:0 0 20px;font-size:20px\">Erster Absatz mit Wörtern</p>\
    <p style=\"margin:0;font-size:20px\">Zweiter Absatz</p>\
    <div style=\"height:1200px\"></div>\
    <p style=\"margin:0;font-size:20px\">Ganz unten</p></body>";

fn paragraphs(engine: &mut BlitzEngine) -> (<BlitzEngine as HtmlRenderer>::Document, Measured) {
    engine.load(&Page {
        html: PARAGRAPHS.into(),
        width: 400.0,
        scale: 1.0,
        resources: Arc::new(NoResources),
    })
}

/// Pixel in Blitz' Auswahlfarbe (hellblau) in einer Kachel.
fn highlighted(tile: &franko_html::Tile) -> usize {
    tile.rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0].abs_diff(180) < 12 && p[1].abs_diff(213) < 12 && p[2].abs_diff(255) < 12)
        .count()
}

#[test]
fn dragging_selects_across_paragraphs_and_repaints_only_there() {
    let mut engine = engine();
    let (mut doc, measured) = paragraphs(&mut engine);
    assert!(measured.height > TILE_HEIGHT * 2.0, "{measured:?}");
    let start = engine.select(&mut doc, Select::Start(2.0, 10.0));
    assert_eq!(start.text, None, "ein Klick allein wählt nichts");
    // Über die Lücke zwischen den Absätzen in den zweiten ziehen, rechts hinter das Textende.
    let gap = engine.select(&mut doc, Select::Extend(150.0, 30.0));
    assert_eq!(
        gap.text.as_deref(),
        Some("Erster Absatz m"),
        "in der Lücke zählt die Zeile darüber an derselben Stelle"
    );
    let drag = engine.select(&mut doc, Select::Extend(395.0, 52.0));
    assert_eq!(
        drag.text.as_deref(),
        Some("Erster Absatz mit Wörtern\nZweiter Absatz"),
        "Absätze mit Zeilenumbruch verbunden"
    );
    let (top, bottom) = drag.changed.expect("Bereich zum Neuzeichnen");
    assert!(
        top <= 0.5 && (60.0..TILE_HEIGHT).contains(&bottom),
        "{top}..{bottom}"
    );
    let tile = engine.tile(&mut doc, 0).unwrap();
    assert!(
        highlighted(&tile) > 500,
        "Auswahl ist in der Kachel zu sehen"
    );
}

/// Weit weg von jedem Text (große Lücke, unter dem Dokument, über dem Anfang): Ende des
/// Absatzes darüber bzw. Anfang des ersten.
#[test]
fn dragging_away_from_text_snaps_to_the_nearest_paragraph() {
    let mut engine = engine();
    let (mut doc, _) = paragraphs(&mut engine);
    engine.select(&mut doc, Select::Start(1.0, 12.0));
    let gap = engine.select(&mut doc, Select::Extend(200.0, 700.0));
    assert_eq!(
        gap.text.as_deref(),
        Some("Erster Absatz mit Wörtern\nZweiter Absatz")
    );
    let below = engine.select(&mut doc, Select::Extend(200.0, 5000.0));
    assert_eq!(
        below.text.as_deref(),
        Some("Erster Absatz mit Wörtern\nZweiter Absatz\nGanz unten")
    );
    engine.select(&mut doc, Select::Start(200.0, 5000.0));
    let above = engine.select(&mut doc, Select::Extend(200.0, -50.0));
    assert_eq!(
        above.text.as_deref(),
        Some("Erster Absatz mit Wörtern\nZweiter Absatz\nGanz unten")
    );
}

#[test]
fn word_paragraph_all_and_clear() {
    let mut engine = engine();
    let (mut doc, _) = paragraphs(&mut engine);
    // „Absatz“ im ersten Absatz (nach „Erster “).
    let word = engine.select(&mut doc, Select::Word(90.0, 12.0));
    assert_eq!(word.text.as_deref(), Some("Absatz"));
    let para = engine.select(&mut doc, Select::Paragraph(20.0, 52.0));
    assert_eq!(para.text.as_deref(), Some("Zweiter Absatz"));
    let all = engine.select(&mut doc, Select::All);
    assert_eq!(
        all.text.as_deref(),
        Some("Erster Absatz mit Wörtern\nZweiter Absatz\nGanz unten")
    );
    let (_, bottom) = all.changed.unwrap();
    assert!(
        bottom > TILE_HEIGHT * 2.0,
        "reicht bis „Ganz unten“: {bottom}"
    );
    let cleared = engine.select(&mut doc, Select::Clear);
    assert_eq!(cleared.text, None);
    assert!(cleared.changed.is_some(), "die alte Auswahl verschwindet");
    assert_eq!(highlighted(&engine.tile(&mut doc, 0).unwrap()), 0);
}

#[test]
fn renderer_thread_selects() {
    let renderer = Renderer::spawn(engine);
    let layout = renderer
        .layout(Page {
            html: PARAGRAPHS.into(),
            width: 400.0,
            scale: 1.0,
            resources: Arc::new(NoResources),
        })
        .unwrap();
    let word = renderer
        .select(layout.doc, Select::Word(10.0, 12.0))
        .unwrap();
    assert_eq!(word.text.as_deref(), Some("Erster"));
    renderer.release(layout.doc);
    assert_eq!(
        renderer.select(layout.doc, Select::All),
        Err(franko_html::Error::Gone)
    );
}

/// Unter dem letzten Absatz steht nur ein Bild (anonymer Block ohne Text): Ziehen dorthin
/// markiert bis zum Ende des Textes.
#[test]
fn image_below_the_text_does_not_break_the_selection() {
    let mut engine = engine();
    let (mut doc, _) = engine.load(&Page {
        html: "<body style=\"margin:0\"><a href=\"https://example.org/ziel\" \
         style=\"display:block;height:100px\">Zum Angebot</a>\
         <p>Ausgabe 1</p><img src=\"x.gif\" width=\"1\" height=\"1\"></body>"
            .into(),
        width: 600.0,
        scale: 1.0,
        resources: Arc::new(NoResources),
    });
    engine.select(&mut doc, Select::Start(1.0, 8.0));
    for y in [160.0, 400.0] {
        let r = engine.select(&mut doc, Select::Extend(300.0, y));
        assert_eq!(r.text.as_deref(), Some("Zum Angebot\nAusgabe 1"), "y = {y}");
    }
    let all = engine.select(&mut doc, Select::All);
    assert_eq!(all.text.as_deref(), Some("Zum Angebot\nAusgabe 1"));
}
