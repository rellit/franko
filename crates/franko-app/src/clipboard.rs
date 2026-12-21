//! Zwischenablage mit HTML und Bildern für den Modus *Formatiert* (`arboard`, ADR 0021 Punkt 4);
//! die Iced-Zwischenablage kann nur Text. Alle Aufrufe blockieren und gehören in
//! `engines::blocking`.

use std::sync::{Mutex, PoisonError};

/// Inhalt der Zwischenablage beim Einfügen.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Pasted {
    pub html: Option<String>,
    pub text: Option<String>,
    /// Bild als PNG.
    pub image: Option<Vec<u8>>,
}

impl std::fmt::Debug for Pasted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Keine Inhalte ins Protokoll, nur was da ist.
        f.debug_struct("Pasted")
            .field("html", &self.html.as_ref().map(String::len))
            .field("text", &self.text.as_ref().map(String::len))
            .field("image", &self.image.as_ref().map(Vec::len))
            .finish()
    }
}

/// Was beim Kopieren in die Zwischenablage geht.
pub enum Copied {
    /// Formatierter Text mit Textfassung für Programme ohne HTML.
    Html { html: String, text: String },
    /// Ein einzelnes gewähltes Bild.
    Image {
        width: usize,
        height: usize,
        rgba: Vec<u8>,
    },
}

/// Eine Zwischenablage für die ganze Laufzeit: Unter X11 und Wayland bleibt Kopiertes nur so
/// lange verfügbar, wie sie lebt. Der Mutex hält zugleich Windows davon ab, sie aus zwei Threads
/// zu öffnen.
static CLIPBOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut arboard::Clipboard) -> T) -> Result<T, String> {
    let mut guard = CLIPBOARD.lock().unwrap_or_else(PoisonError::into_inner);
    let clipboard = match guard.as_mut() {
        Some(c) => c,
        None => guard.insert(arboard::Clipboard::new().map_err(|e| e.to_string())?),
    };
    Ok(f(clipboard))
}

/// Liest HTML, Text und Bild; was fehlt, bleibt `None`.
pub fn read() -> Pasted {
    let read = with(|c| {
        let html = c.get().html().ok().filter(|h| !h.trim().is_empty());
        let text = c.get_text().ok().filter(|t| !t.is_empty());
        // Ein Bild nur, wenn es keinen Text gibt: Office-Programme legen zum Text ein Bild
        // der Auswahl dazu.
        let image = if html.is_none() && text.is_none() {
            c.get_image().ok().and_then(|i| {
                franko_mime::pictures::png(
                    u32::try_from(i.width).ok()?,
                    u32::try_from(i.height).ok()?,
                    &i.bytes,
                )
            })
        } else {
            None
        };
        Pasted { html, text, image }
    });
    read.unwrap_or_else(|e| {
        tracing::warn!(error = %e, "Zwischenablage nicht lesbar");
        Pasted::default()
    })
}

/// Schreibt in die Zwischenablage.
pub fn write(copied: Copied) -> Result<(), String> {
    with(|c| match copied {
        Copied::Html { html, text } => c.set_html(html, Some(text)),
        Copied::Image {
            width,
            height,
            rgba,
        } => c.set_image(arboard::ImageData {
            width,
            height,
            bytes: rgba.into(),
        }),
    })?
    .map_err(|e| e.to_string())
}
