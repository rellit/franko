//! Symbol für Infobereich und Dock: das Logo (Umschlag auf Akzentfläche, `docs/design/logo.svg`)
//! mit Plakette für die Zahl ungelesener Mails. Gezeichnet mit `tiny-skia`, Ziffern aus einer
//! 3×5-Pixelschrift – das bleibt auch bei 22 px scharf.

use iced::Color;
use tiny_skia::{FillRule, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

/// Farben aus den Design-Tokens.
#[derive(Debug, Clone, Copy)]
pub struct IconColors {
    pub accent: Color,
    pub on_accent: Color,
    pub badge: Color,
}

/// Bild mit geraden (nicht vormultiplizierten) RGBA-Bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl Rgba {
    /// ARGB32 in Netzwerk-Byte-Reihenfolge (StatusNotifierItem).
    pub fn argb(&self) -> Vec<u8> {
        self.data
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|[r, g, b, a]| [*a, *r, *g, *b])
            .collect()
    }
}

/// Text der Plakette: nichts bei 0, bis 99 die Zahl, darüber „+“.
pub fn badge_text(unread: u32) -> Option<String> {
    match unread {
        0 => None,
        1..=99 => Some(unread.to_string()),
        _ => Some("+".to_owned()),
    }
}

/// 3×5-Pixelschrift, Zeilen von oben, höchstwertiges Bit links.
fn glyph(c: char) -> [u8; 5] {
    match c {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b001, 0b001, 0b001],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        '+' => [0b000, 0b010, 0b111, 0b010, 0b000],
        _ => [0; 5],
    }
}

fn paint(color: Color) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(
        tiny_skia::Color::from_rgba(color.r, color.g, color.b, color.a)
            .unwrap_or(tiny_skia::Color::BLACK),
    );
    paint.anti_alias = true;
    paint
}

/// Zeichnet das Symbol in `size`×`size` Pixeln (ab 16).
pub fn render(size: u32, colors: IconColors, unread: u32) -> Option<Rgba> {
    let size = size.max(16);
    let mut pixmap = Pixmap::new(size, size)?;
    let s = size as f32 / 32.0;
    let t = Transform::from_scale(s, s);

    // Akzentfläche mit runden Ecken (r = 8 von 32).
    let r = 8.0;
    let mut pb = PathBuilder::new();
    pb.move_to(r, 0.0);
    pb.line_to(32.0 - r, 0.0);
    pb.quad_to(32.0, 0.0, 32.0, r);
    pb.line_to(32.0, 32.0 - r);
    pb.quad_to(32.0, 32.0, 32.0 - r, 32.0);
    pb.line_to(r, 32.0);
    pb.quad_to(0.0, 32.0, 0.0, 32.0 - r);
    pb.line_to(0.0, r);
    pb.quad_to(0.0, 0.0, r, 0.0);
    pb.close();
    pixmap.fill_path(
        &pb.finish()?,
        &paint(colors.accent),
        FillRule::Winding,
        t,
        None,
    );

    // Umschlag.
    let stroke = Stroke {
        width: 2.0,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    let body = PathBuilder::from_rect(Rect::from_xywh(7.0, 10.0, 18.0, 13.0)?);
    pixmap.stroke_path(&body, &paint(colors.on_accent), &stroke, t, None);
    let mut flap = PathBuilder::new();
    flap.move_to(8.0, 11.5);
    flap.line_to(16.0, 17.5);
    flap.line_to(24.0, 11.5);
    pixmap.stroke_path(&flap.finish()?, &paint(colors.on_accent), &stroke, t, None);

    // Plakette oben rechts.
    if let Some(text) = badge_text(unread) {
        let px = size as f32;
        let radius = px * 0.3;
        let (cx, cy) = (px - radius, radius);
        let circle = PathBuilder::from_circle(cx, cy, radius)?;
        pixmap.fill_path(
            &circle,
            &paint(colors.badge),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        let k = (size / 16).max(1) as f32;
        let glyphs: Vec<[u8; 5]> = text.chars().map(glyph).collect();
        let width = glyphs.len() as f32 * 4.0 * k - k;
        let (x0, y0) = ((cx - width / 2.0).round(), (cy - 2.5 * k).round());
        let mut white = paint(colors.on_accent);
        white.anti_alias = false;
        for (n, rows) in glyphs.iter().enumerate() {
            for (row, bits) in rows.iter().enumerate() {
                for col in 0..3 {
                    if bits & (0b100 >> col) != 0
                        && let Some(rect) = Rect::from_xywh(
                            x0 + (n as f32 * 4.0 + col as f32) * k,
                            y0 + row as f32 * k,
                            k,
                            k,
                        )
                    {
                        pixmap.fill_rect(rect, &white, Transform::identity(), None);
                    }
                }
            }
        }
    }

    let data = pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    Some(Rgba {
        width: size,
        height: size,
        data,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    const COLORS: IconColors = IconColors {
        accent: Color::from_rgb(0.0, 0.4, 0.45),
        on_accent: Color::WHITE,
        badge: Color::from_rgb(0.8, 0.1, 0.1),
    };

    fn pixel(img: &Rgba, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * img.width + x) * 4) as usize;
        [
            img.data[i],
            img.data[i + 1],
            img.data[i + 2],
            img.data[i + 3],
        ]
    }

    #[test]
    fn badge_texts() {
        assert_eq!(badge_text(0), None);
        assert_eq!(badge_text(7).as_deref(), Some("7"));
        assert_eq!(badge_text(99).as_deref(), Some("99"));
        assert_eq!(badge_text(100).as_deref(), Some("+"));
    }

    #[test]
    fn logo_and_badge_are_drawn() {
        let plain = render(32, COLORS, 0).unwrap();
        assert_eq!(plain.data.len(), 32 * 32 * 4);
        // Ecke durchsichtig, Fläche in Akzentfarbe.
        assert_eq!(pixel(&plain, 0, 0)[3], 0);
        assert_eq!(pixel(&plain, 3, 28), [0, 102, 115, 255]);

        let badged = render(32, COLORS, 5).unwrap();
        assert_ne!(plain, badged);
        // Rand der Plakette rot, Mitte trägt die weiße Ziffer.
        assert_eq!(pixel(&badged, 28, 9), [204, 26, 26, 255]);
        assert!(
            (0..32)
                .flat_map(|x| (0..20).map(move |y| (x, y)))
                .any(|(x, y)| x > 16 && pixel(&badged, x, y) == [255, 255, 255, 255])
        );
        // ARGB für D-Bus.
        assert_eq!(&badged.argb()[..4], &[0, 0, 0, 0]);
    }
}
