#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::Cursor;

use image::{DynamicImage, ImageFormat, RgbImage, RgbaImage};

use super::*;

fn encoded(img: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, format).unwrap();
    out.into_inner()
}

/// JPEG 40 × 20 mit EXIF: Ausrichtung 6 (90° im Uhrzeigersinn) und einem GPS-Eintrag.
fn jpeg_with_exif() -> Vec<u8> {
    let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(40, 20, image::Rgb([200, 30, 30])));
    let jpeg = encoded(&img, ImageFormat::Jpeg);
    let mut tiff: Vec<u8> = b"MM\0\x2a\0\0\0\x08".to_vec();
    // IFD0: Orientation = 6, GPS-IFD bei 38.
    tiff.extend([0, 2]);
    tiff.extend([0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0]);
    tiff.extend([0x88, 0x25, 0, 4, 0, 0, 0, 1, 0, 0, 0, 38]);
    tiff.extend([0, 0, 0, 0]);
    // GPS-IFD: GPSLatitudeRef = "N".
    tiff.extend([0, 1]);
    tiff.extend([0, 1, 0, 2, 0, 0, 0, 2, b'N', 0, 0, 0]);
    tiff.extend([0, 0, 0, 0]);
    let mut app1 = b"Exif\0\0".to_vec();
    app1.extend(tiff);
    let len = u16::try_from(app1.len() + 2).unwrap().to_be_bytes();
    let mut out = jpeg[..2].to_vec();
    out.extend([0xFF, 0xE1, len[0], len[1]]);
    out.extend(app1);
    out.extend(&jpeg[2..]);
    out
}

#[test]
fn probe_reports_the_rotated_size() {
    let (mime, size) = probe(&jpeg_with_exif()).unwrap();
    assert_eq!(mime, "image/jpeg");
    assert_eq!(size, (20, 40));
    assert!(probe(b"kein Bild").is_none());
}

#[test]
fn jpeg_is_rotated_and_loses_its_metadata() {
    let data = jpeg_with_exif();
    assert!(data.windows(6).any(|w| w == b"Exif\0\0"));
    let p = prepare(&data, 100).unwrap();
    assert_eq!(p.mime, "image/jpeg");
    assert_eq!(p.size, (20, 40), "nach EXIF gedreht");
    assert!(
        !p.data.windows(4).any(|w| w == b"Exif"),
        "keine EXIF-Daten mehr"
    );
    assert!(
        !p.data.windows(2).any(|w| w == [0xFF, 0xE1]),
        "kein APP1-Block"
    );
    let back = image::load_from_memory(&p.data).unwrap();
    assert_eq!((back.width(), back.height()), (20, 40));
}

#[test]
fn images_shrink_to_twice_the_chosen_width_but_never_grow() {
    let img = DynamicImage::ImageRgb8(RgbImage::new(1000, 500));
    let png = encoded(&img, ImageFormat::Png);
    assert_eq!(prepare(&png, 200).unwrap().size, (400, 200));
    assert_eq!(
        prepare(&png, 600).unwrap().size,
        (1000, 500),
        "nicht vergrößern"
    );
    let big = encoded(
        &DynamicImage::ImageRgb8(RgbImage::new(3000, 300)),
        ImageFormat::Png,
    );
    assert_eq!(
        prepare(&big, 1200).unwrap().size,
        (1600, 160),
        "höchstens 1600 px"
    );
}

#[test]
fn formats_for_sending() {
    let opaque = DynamicImage::ImageRgb8(RgbImage::new(10, 10));
    let clear = DynamicImage::ImageRgba8(RgbaImage::new(10, 10));
    assert_eq!(
        prepare(&encoded(&opaque, ImageFormat::Png), 50)
            .unwrap()
            .mime,
        "image/png"
    );
    assert_eq!(
        prepare(&encoded(&opaque, ImageFormat::WebP), 50)
            .unwrap()
            .mime,
        "image/jpeg"
    );
    assert_eq!(
        prepare(&encoded(&clear, ImageFormat::WebP), 50)
            .unwrap()
            .mime,
        "image/png"
    );
    let gif = encoded(&opaque, ImageFormat::Gif);
    let p = prepare(&gif, 50).unwrap();
    assert_eq!(p.mime, "image/gif");
    assert_eq!(p.data, gif, "GIFs bleiben (Animationen)");
    assert!(prepare(b"kein Bild", 50).is_err());
}

#[test]
fn previews_are_rotated_rgba_and_at_most_the_given_width() {
    let p = preview(&jpeg_with_exif(), 1000).unwrap();
    assert_eq!((p.width, p.height), (20, 40), "gedreht, nicht vergrößert");
    assert_eq!(p.rgba.len(), 20 * 40 * 4);
    assert_eq!(&p.rgba[..4], &[p.rgba[0], p.rgba[1], p.rgba[2], 255]);

    let wide = DynamicImage::ImageRgba8(RgbaImage::new(300, 100));
    let p = preview(&encoded(&wide, ImageFormat::Png), 150).unwrap();
    assert_eq!((p.width, p.height), (150, 50));
    assert!(preview(b"kein Bild", 100).is_none());
}

#[test]
fn pixels_from_the_clipboard_become_a_png() {
    let rgba: Vec<u8> = (0..6 * 4).flat_map(|_| [10u8, 20, 30, 255]).collect();
    let data = png(6, 4, &rgba).unwrap();
    assert_eq!(probe(&data), Some(("image/png".into(), (6, 4))));
    let back = preview(&data, 100).unwrap();
    assert_eq!(back.rgba, rgba);
    assert!(png(6, 4, &rgba[..10]).is_none(), "zu wenige Pixel");
    assert!(png(0, 0, &[]).is_none());
}
