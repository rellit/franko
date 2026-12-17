//! `cargo xtask icons`: Programmsymbole für die Pakete aus dem Logo `docs/design/logo.svg`.
//!
//! Schreibt nach `packaging/icons/`:
//!
//! - `hicolor/<n>x<n>/apps/franko.png` (16 bis 512 px) und `hicolor/scalable/apps/franko.svg`
//!   – Linux, im Aufbau des Icon-Themes `hicolor`, fertig zum Kopieren nach `share/icons/`.
//! - `franko.ico` – Windows (MSI, Startmenü): 16 bis 64 px als 32-Bit-Bitmap, die jeder Teil
//!   von Windows liest, 256 px als PNG.
//! - `franko.icns` – macOS (`Franko.app`): 16 bis 1024 px als PNG. Wie bei macOS-Symbolen üblich
//!   füllt die Fläche nur das innere Raster (824 von 1024 px), damit Franko im Dock so groß
//!   wirkt wie andere Programme.
//!
//! Jede Größe wird einzeln aus dem Vektor gerechnet (resvg, Apache-2.0 OR MIT), nichts
//! herunterskaliert. Gleiche Eingabe und gleiche resvg-Version ergeben dieselben Bytes.

use std::path::Path;

use anyhow::Context as _;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

/// Quelle aller Symbole.
pub const LOGO: &str = "docs/design/logo.svg";
/// Zielordner.
pub const OUT: &str = "packaging/icons";

/// Linux: Größen des Icon-Themes `hicolor`.
const HICOLOR: [u32; 8] = [16, 24, 32, 48, 64, 128, 256, 512];
/// Windows: Größen für 100 bis 200 % Skalierung; bis 64 px als Bitmap, darüber PNG.
const ICO: [u32; 8] = [16, 20, 24, 32, 40, 48, 64, 256];
/// macOS: Typ und Kantenlänge der Einträge (PNG), wie `iconutil` sie schreibt.
const ICNS: [(&[u8; 4], u32); 10] = [
    (b"icp4", 16),
    (b"ic11", 32),
    (b"icp5", 32),
    (b"ic12", 64),
    (b"ic07", 128),
    (b"ic13", 256),
    (b"ic08", 256),
    (b"ic14", 512),
    (b"ic09", 512),
    (b"ic10", 1024),
];
/// macOS: Anteil der Fläche am Symbol (Apple-Raster: 824 von 1024 px).
const MACOS_INSET: f32 = 824.0 / 1024.0;

pub fn icons(root: &Path) -> anyhow::Result<()> {
    let svg = std::fs::read(root.join(LOGO)).with_context(|| format!("{LOGO} lesen"))?;
    let tree = usvg::Tree::from_data(&svg, &usvg::Options::default())
        .with_context(|| format!("{LOGO} parsen"))?;
    let out = root.join(OUT);

    for size in HICOLOR {
        let dir = out.join(format!("hicolor/{size}x{size}/apps"));
        std::fs::create_dir_all(&dir).with_context(|| format!("{} anlegen", dir.display()))?;
        write(&dir.join("franko.png"), &png(&render(&tree, size, 1.0)?)?)?;
    }
    let scalable = out.join("hicolor/scalable/apps");
    std::fs::create_dir_all(&scalable)
        .with_context(|| format!("{} anlegen", scalable.display()))?;
    write(&scalable.join("franko.svg"), &svg)?;

    let images = ICO
        .iter()
        .map(|&size| render(&tree, size, 1.0))
        .collect::<anyhow::Result<Vec<_>>>()?;
    write(&out.join("franko.ico"), &ico(&images)?)?;

    let entries = ICNS
        .iter()
        .map(|&(kind, size)| Ok((*kind, png(&render(&tree, size, MACOS_INSET)?)?)))
        .collect::<anyhow::Result<Vec<_>>>()?;
    write(&out.join("franko.icns"), &icns(&entries)?)?;
    Ok(())
}

fn write(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    std::fs::write(path, bytes).with_context(|| format!("{} schreiben", path.display()))?;
    println!("{}", path.display());
    Ok(())
}

/// Das Logo mittig auf `size`×`size` Pixeln, auf den Anteil `inset` der Kante verkleinert.
fn render(tree: &usvg::Tree, size: u32, inset: f32) -> anyhow::Result<Pixmap> {
    let mut pixmap = Pixmap::new(size, size).context("Bildgröße")?;
    let svg = tree.size();
    let edge = size as f32 * inset;
    let scale = edge / svg.width().max(svg.height());
    let offset = (size as f32 - edge) / 2.0;
    let transform = Transform::from_scale(scale, scale).post_translate(offset, offset);
    resvg::render(tree, transform, &mut pixmap.as_mut());
    Ok(pixmap)
}

fn png(pixmap: &Pixmap) -> anyhow::Result<Vec<u8>> {
    pixmap.encode_png().context("PNG kodieren")
}

/// Windows-Symboldatei: Verzeichnis, dann die Bilder (bis 64 px als BMP, darüber PNG).
fn ico(images: &[Pixmap]) -> anyhow::Result<Vec<u8>> {
    let data = images
        .iter()
        .map(|p| if p.width() > 64 { png(p) } else { Ok(bmp(p)) })
        .collect::<anyhow::Result<Vec<_>>>()?;
    let count = u16::try_from(images.len())?;
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes()); // reserviert
    out.extend_from_slice(&1u16.to_le_bytes()); // Typ: Symbol
    out.extend_from_slice(&count.to_le_bytes());
    let mut offset = 6 + 16 * u32::from(count);
    for (pixmap, bytes) in images.iter().zip(&data) {
        let edge = |v: u32| if v >= 256 { 0 } else { v as u8 };
        out.push(edge(pixmap.width()));
        out.push(edge(pixmap.height()));
        out.push(0); // keine Palette
        out.push(0); // reserviert
        out.extend_from_slice(&1u16.to_le_bytes()); // Ebenen
        out.extend_from_slice(&32u16.to_le_bytes()); // Bit je Pixel
        let len = u32::try_from(bytes.len())?;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += len;
    }
    for bytes in &data {
        out.extend_from_slice(bytes);
    }
    Ok(out)
}

/// Bild im ICO-Bitmap-Format: BITMAPINFOHEADER mit doppelter Höhe, BGRA-Zeilen von unten nach
/// oben (nicht vormultipliziert), danach die 1-Bit-Maske (gesetzt = durchsichtig).
fn bmp(pixmap: &Pixmap) -> Vec<u8> {
    let (w, h) = (pixmap.width(), pixmap.height());
    let mask_row = w.div_ceil(32) * 4;
    let image_size = w * h * 4 + mask_row * h;
    let mut out = Vec::with_capacity(40 + image_size as usize);
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(2 * h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // Ebenen
    out.extend_from_slice(&32u16.to_le_bytes()); // Bit je Pixel
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&image_size.to_le_bytes());
    out.extend_from_slice(&[0; 16]); // Auflösung, Palette
    let pixels = pixmap.pixels();
    let at = |x: u32, y: u32| pixels[(y * w + x) as usize].demultiply();
    for y in (0..h).rev() {
        for x in 0..w {
            let c = at(x, y);
            out.extend_from_slice(&[c.blue(), c.green(), c.red(), c.alpha()]);
        }
    }
    for y in (0..h).rev() {
        let mut row = vec![0u8; mask_row as usize];
        for x in 0..w {
            if at(x, y).alpha() == 0 {
                row[(x / 8) as usize] |= 0x80 >> (x % 8);
            }
        }
        out.extend_from_slice(&row);
    }
    out
}

/// macOS-Symboldatei: Kopf, Inhaltsverzeichnis (`TOC `) und die Einträge als PNG.
fn icns(entries: &[([u8; 4], Vec<u8>)]) -> anyhow::Result<Vec<u8>> {
    let entry_len = |data: &[u8]| u32::try_from(data.len() + 8);
    let mut toc = Vec::new();
    for (kind, data) in entries {
        toc.extend_from_slice(kind);
        toc.extend_from_slice(&entry_len(data)?.to_be_bytes());
    }
    let mut body = Vec::new();
    body.extend_from_slice(b"TOC ");
    body.extend_from_slice(&entry_len(&toc)?.to_be_bytes());
    body.extend_from_slice(&toc);
    for (kind, data) in entries {
        body.extend_from_slice(kind);
        body.extend_from_slice(&entry_len(data)?.to_be_bytes());
        body.extend_from_slice(data);
    }
    let total = u32::try_from(body.len() + 8)?;
    let mut out = Vec::with_capacity(total as usize);
    out.extend_from_slice(b"icns");
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> usvg::Tree {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let svg = std::fs::read(root.join(LOGO)).unwrap();
        usvg::Tree::from_data(&svg, &usvg::Options::default()).unwrap()
    }

    #[test]
    fn logo_fills_the_square_with_the_accent_color() {
        let pixmap = render(&tree(), 32, 1.0).unwrap();
        // Mitte der linken Kante: Akzentfarbe aus tokens.json (#0B6B74), deckend.
        let c = pixmap.pixel(1, 16).unwrap().demultiply();
        assert_eq!(
            (c.red(), c.green(), c.blue(), c.alpha()),
            (0x0B, 0x6B, 0x74, 255)
        );
        // Ecke: abgerundet, also durchsichtig.
        assert_eq!(pixmap.pixel(0, 0).unwrap().alpha(), 0);
    }

    #[test]
    fn macos_icon_leaves_a_margin() {
        let pixmap = render(&tree(), 1024, MACOS_INSET).unwrap();
        assert_eq!(pixmap.pixel(80, 512).unwrap().alpha(), 0);
        assert_eq!(pixmap.pixel(120, 512).unwrap().alpha(), 255);
    }

    #[test]
    fn ico_directory_points_at_each_image() {
        let tree = tree();
        let images = [16, 256].map(|s| render(&tree, s, 1.0).unwrap());
        let bytes = ico(&images).unwrap();
        assert_eq!(&bytes[..6], &[0, 0, 1, 0, 2, 0]);
        // Erster Eintrag: 16 px, Bitmap direkt hinter dem Verzeichnis.
        assert_eq!(bytes[6], 16);
        let offset = u32::from_le_bytes(bytes[18..22].try_into().unwrap()) as usize;
        assert_eq!(offset, 6 + 2 * 16);
        assert_eq!(&bytes[offset..offset + 4], &40u32.to_le_bytes());
        // Zweiter Eintrag: 256 px (als 0 notiert), PNG.
        assert_eq!(bytes[22], 0);
        let offset = u32::from_le_bytes(bytes[34..38].try_into().unwrap()) as usize;
        assert_eq!(&bytes[offset..offset + 4], b"\x89PNG");
    }

    #[test]
    fn icns_lengths_add_up() {
        let bytes = icns(&[(*b"icp4", vec![1, 2, 3])]).unwrap();
        assert_eq!(&bytes[..4], b"icns");
        assert_eq!(
            u32::from_be_bytes(bytes[4..8].try_into().unwrap()) as usize,
            bytes.len()
        );
        // TOC mit einem Eintrag (16 Byte), dann der Eintrag selbst (8 + 3 Byte).
        assert_eq!(&bytes[8..12], b"TOC ");
        assert_eq!(&bytes[24..28], b"icp4");
        assert_eq!(u32::from_be_bytes(bytes[28..32].try_into().unwrap()), 11);
    }
}
