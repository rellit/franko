//! Bilder für ausgehende Mails (M16, ADR 0021): auf die gewählte Breite × 2 verkleinern
//! (höchstens [`MAX_WIDTH`]), nach EXIF drehen und neu kodieren – dabei fallen alle Metadaten
//! weg, auch Ortsangaben. GIFs bleiben unverändert, damit Animationen erhalten bleiben.

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};

/// Größte Breite eines versendeten Bildes in Pixeln.
pub const MAX_WIDTH: u32 = 1600;
const JPEG_QUALITY: u8 = 85;

/// Ein Bild, wie es in die Mail geht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub data: Vec<u8>,
    pub mime: String,
    /// Breite und Höhe in Pixeln.
    pub size: (u32, u32),
}

fn mime_of(format: ImageFormat) -> Option<&'static str> {
    Some(match format {
        ImageFormat::Png => "image/png",
        ImageFormat::Jpeg => "image/jpeg",
        ImageFormat::Gif => "image/gif",
        ImageFormat::WebP => "image/webp",
        ImageFormat::Bmp => "image/bmp",
        _ => return None,
    })
}

fn turns(o: Orientation) -> bool {
    matches!(
        o,
        Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH
    )
}

/// Format und Größe (nach EXIF-Drehung), ohne die Pixel zu dekodieren. `None`: kein Bild, das
/// Franko einbetten kann (PNG, JPEG, GIF, WebP, BMP).
pub fn probe(data: &[u8]) -> Option<(String, (u32, u32))> {
    let reader = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    let mime = mime_of(reader.format()?)?;
    let mut decoder = reader.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    let o = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    Some((mime.to_owned(), if turns(o) { (h, w) } else { (w, h) }))
}

/// Vorschau für den Editor: RGBA, nach EXIF gedreht, höchstens `max_width` breit.
#[derive(Clone, PartialEq, Eq)]
pub struct Preview {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for Preview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Preview({}×{})", self.width, self.height)
    }
}

/// Dekodiert ein Bild für die Anzeige im Editor (erstes Bild eines GIFs).
pub fn preview(data: &[u8], max_width: u32) -> Option<Preview> {
    let reader = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    mime_of(reader.format()?)?;
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).ok()?;
    img.apply_orientation(orientation);
    if img.width() > max_width.max(1) {
        img = img.resize(max_width.max(1), u32::MAX, FilterType::Triangle);
    }
    let rgba = img.to_rgba8();
    Some(Preview {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    })
}

/// Größte Fläche eines Bildes, das Franko für eine kleine Vorschau dekodiert. Anhänge kommen von
/// Fremden: Ein paar Kilobyte können Milliarden Pixel ankündigen.
const THUMBNAIL_PIXELS: u64 = 50_000_000;

/// Kleine Vorschau eines empfangenen Bildes: passt in `width` × `height`, wird nie vergrößert.
/// `None`: kein lesbares Bild oder zu groß.
pub fn thumbnail(data: &[u8], width: u32, height: u32) -> Option<Preview> {
    let (_, (w, h)) = probe(data)?;
    if u64::from(w) * u64::from(h) > THUMBNAIL_PIXELS {
        return None;
    }
    let img = preview(data, w)?;
    let mut img = image::RgbaImage::from_raw(img.width, img.height, img.rgba)
        .map(DynamicImage::ImageRgba8)?;
    if w > width || h > height {
        img = img.thumbnail(width.max(1), height.max(1));
    }
    let rgba = img.into_rgba8();
    Some(Preview {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    })
}

/// RGBA-Pixel (etwa aus der Zwischenablage) als PNG.
pub fn png(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let img = image::RgbaImage::from_raw(width, height, rgba.to_vec())?;
    if width == 0 || height == 0 {
        return None;
    }
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(img)
        .write_to(&mut out, ImageFormat::Png)
        .ok()?;
    Some(out.into_inner())
}

/// Bereitet ein Bild für den Versand vor; `width` ist die im Editor gewählte Breite.
pub fn prepare(data: &[u8], width: u32) -> Result<Picture, String> {
    let reader = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let format = reader
        .format()
        .filter(|f| mime_of(*f).is_some())
        .ok_or_else(|| franko_core::i18n::tr("Unbekanntes Bildformat").to_owned())?;
    if format == ImageFormat::Gif {
        let (mime, size) = probe(data)
            .ok_or_else(|| franko_core::i18n::tr("Unbekanntes Bildformat").to_owned())?;
        return Ok(Picture {
            data: data.to_vec(),
            mime,
            size,
        });
    }
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    img.apply_orientation(orientation);
    let target = width.saturating_mul(2).clamp(1, MAX_WIDTH);
    if img.width() > target {
        img = img.resize(target, u32::MAX, FilterType::Lanczos3);
    }
    let size = (img.width(), img.height());
    let png = match format {
        ImageFormat::Jpeg => false,
        ImageFormat::Png => true,
        _ => img.color().has_alpha(),
    };
    let mut out = Cursor::new(Vec::new());
    if png {
        img.write_to(&mut out, ImageFormat::Png)
            .map_err(|e| e.to_string())?;
    } else {
        JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY)
            .encode_image(&DynamicImage::ImageRgb8(img.to_rgb8()))
            .map_err(|e| e.to_string())?;
    }
    Ok(Picture {
        data: out.into_inner(),
        mime: if png { "image/png" } else { "image/jpeg" }.to_owned(),
        size,
    })
}

#[cfg(test)]
mod tests;
