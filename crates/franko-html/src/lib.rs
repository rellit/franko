//! HTML-Mails bereinigen und darstellen (M05, ADR 0002).
//!
//! - [`sanitize::clean`] entfernt alles Ausführbare, bevor eine Engine das HTML sieht.
//! - [`HtmlRenderer`] ist die austauschbare Engine-Schnittstelle; [`BlitzEngine`] der Adapter für
//!   Blitz (Stylo, Taffy, Parley, gezeichnet auf der CPU mit vello).
//! - [`Renderer`] betreibt eine Engine auf einem eigenen Thread. Die Oberfläche bekommt nur Maße,
//!   Kacheln (RGBA), Linkziele und ausgewählten Text – Dokumente der Engine müssen nicht zwischen
//!   Threads wandern. Die Textauswahl lebt im Dokument; die Kacheln zeichnen sie mit.
//!
//! Netz gibt es hier nicht: Bilder aus der Mail (`cid:`) und bereits geladene externe Inhalte
//! liefert der Aufrufer über [`Resources`]. Was die Engine extern anfordert, aber nicht bekommt,
//! steht in [`Layout::external`] – daraus entsteht die Hinweisleiste bzw. der Abruf nach der
//! Bilder-Regel.

mod blitz;
pub mod sanitize;
mod tables;

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::mpsc;

pub use blitz::BlitzEngine;

/// Höhe einer Kachel in logischen Pixeln.
pub const TILE_HEIGHT: f32 = 512.0;

/// Höchste dargestellte Höhe in logischen Pixeln; darunter wird abgeschnitten.
pub const MAX_HEIGHT: f32 = 60_000.0;

/// Höchste dargestellte Breite in logischen Pixeln; rechts davon wird abgeschnitten.
pub const MAX_WIDTH: f32 = 4_000.0;

/// Ersatzbreite in logischen Pixeln: Zerfällt eine Mail in einer schmaleren Anzeige (ihre
/// `@media`-Regeln für kleine Bildschirme bekommt die Engine nicht hin), wird sie so breit
/// gelayoutet und die Anzeige scrollt waagerecht. Newsletter sind meist für 600 px gestaltet.
pub const WIDE: f32 = 680.0;

/// Wie viele Dokumente der Render-Thread höchstens hält (die zuletzt benutzten bleiben).
const MAX_DOCUMENTS: usize = 8;

/// Inhalte, die eine Mail beim Darstellen braucht.
pub trait Resources: Send + Sync + 'static {
    /// Teil der Mail mit dieser Content-ID (ohne spitze Klammern).
    fn cid(&self, id: &str) -> Option<Vec<u8>>;
    /// Bereits geladener externer Inhalt. `None`: blockiert oder (noch) nicht geladen.
    fn external(&self, url: &str) -> Option<Vec<u8>>;
}

/// Keine Ressourcen: nur `data:`-URLs funktionieren.
pub struct NoResources;

impl Resources for NoResources {
    fn cid(&self, _id: &str) -> Option<Vec<u8>> {
        None
    }
    fn external(&self, _url: &str) -> Option<Vec<u8>> {
        None
    }
}

/// Ein darzustellendes Dokument.
#[derive(Clone)]
pub struct Page {
    /// HTML der Mail, unbereinigt – die Engine bereinigt vor dem Parsen.
    pub html: String,
    /// Breite in logischen Pixeln.
    pub width: f32,
    /// Skalierung des Bildschirms (Gerätepixel je logischem Pixel).
    pub scale: f32,
    pub resources: Arc<dyn Resources>,
}

impl std::fmt::Debug for Page {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Page")
            .field("bytes", &self.html.len())
            .field("width", &self.width)
            .field("scale", &self.scale)
            .finish()
    }
}

/// Ergebnis einer Engine für ein geladenes Dokument.
#[derive(Debug, Clone, PartialEq)]
pub struct Measured {
    /// Höhe in logischen Pixeln (höchstens [`MAX_HEIGHT`]).
    pub height: f32,
    /// Breite des Inhalts in logischen Pixeln, mindestens [`Page::width`]: breiter, wenn die
    /// Mail über den Rand ragt oder in [`WIDE`] gelayoutet wurde (höchstens [`MAX_WIDTH`]).
    /// So breit sind die Kacheln.
    pub width: f32,
    /// Externe Adressen (http/https), die angefordert, aber nicht geliefert wurden.
    pub external: Vec<String>,
}

/// Ein gezeichneter Ausschnitt in Gerätepixeln, deckend (RGBA, nicht vormultipliziert).
#[derive(Clone)]
pub struct Tile {
    pub index: u32,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for Tile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Tile({} {}×{})", self.index, self.width, self.height)
    }
}

/// Änderung der Textauswahl (B11); Punkte in logischen Pixeln im Dokument.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Select {
    /// Neue Auswahl an dieser Stelle beginnen (Klick).
    Start(f32, f32),
    /// Auswahl bis hierhin ziehen (bzw. mit Umschalt+Klick erweitern).
    Extend(f32, f32),
    /// Wort an dieser Stelle (Doppelklick).
    Word(f32, f32),
    /// Absatz an dieser Stelle (Dreifachklick).
    Paragraph(f32, f32),
    /// Den ganzen Text.
    All,
    /// Auswahl aufheben.
    Clear,
}

/// Stand der Auswahl nach einer Änderung.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Selected {
    /// Ausgewählter Text, Absätze mit Zeilenumbruch verbunden; `None` ohne Auswahl.
    pub text: Option<String>,
    /// Senkrechter Bereich (oben, unten; logische Pixel), dessen Bild sich geändert hat.
    pub changed: Option<(f32, f32)>,
}

/// Austauschbare HTML-Engine. Läuft auf genau einem Thread.
pub trait HtmlRenderer {
    type Document;
    /// Bereinigt, parst und layoutet. Zerfällt die Mail in der angefragten Breite, layoutet die
    /// Engine sie in [`WIDE`] ([`Measured::width`] sagt, wie breit es geworden ist).
    fn load(&mut self, page: &Page) -> (Self::Document, Measured);
    /// Zeichnet Kachel `index` (Höhe [`TILE_HEIGHT`], die letzte kürzer, Breite
    /// [`Measured::width`]); `None` hinter dem Ende.
    fn tile(&mut self, doc: &mut Self::Document, index: u32) -> Option<Tile>;
    /// Ziel des Links an dieser Stelle (logische Pixel im Dokument).
    fn link_at(&self, doc: &Self::Document, x: f32, y: f32) -> Option<String>;
    /// Ändert die Textauswahl; die nächsten Kacheln zeigen sie.
    fn select(&mut self, doc: &mut Self::Document, op: Select) -> Selected;
}

/// Kennung eines Dokuments im Render-Thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DocId(u64);

/// Maße eines Dokuments im Render-Thread.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub doc: DocId,
    /// Angefragte Breite ([`Page::width`]).
    pub width: f32,
    /// Breite des Inhalts und der Kacheln ([`Measured::width`]); breiter als `width`, wenn die
    /// Anzeige waagerecht scrollen muss.
    pub content_width: f32,
    pub scale: f32,
    pub height: f32,
    pub external: Vec<String>,
}

impl Layout {
    /// Anzahl der Kacheln.
    pub fn tiles(&self) -> u32 {
        (self.height / TILE_HEIGHT).ceil().max(0.0) as u32
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("der Render-Thread läuft nicht mehr")]
    Stopped,
    #[error("die HTML-Engine ist bei dieser Mail abgestürzt")]
    Crashed,
    #[error("das Dokument ist nicht mehr geladen")]
    Gone,
}

enum Job {
    Layout(Page, mpsc::Sender<Result<Layout, Error>>),
    Tile(DocId, u32, mpsc::Sender<Result<Option<Tile>, Error>>),
    LinkAt(DocId, f32, f32, mpsc::Sender<Option<String>>),
    Select(DocId, Select, mpsc::Sender<Result<Selected, Error>>),
    Release(DocId),
}

/// Handle auf den Render-Thread. Klonbar; die Aufrufe blockieren, bis die Antwort da ist
/// (also aus einem Hintergrund-Task aufrufen, nicht aus dem UI-Thread).
#[derive(Clone)]
pub struct Renderer {
    jobs: mpsc::Sender<Job>,
}

impl std::fmt::Debug for Renderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Renderer")
    }
}

struct Slot<D> {
    doc: D,
    used: u64,
}

impl Renderer {
    /// Startet den Thread. `make` baut die Engine dort (Engines müssen nicht `Send` sein).
    pub fn spawn<E, F>(make: F) -> Self
    where
        E: HtmlRenderer + 'static,
        F: FnOnce() -> E + Send + 'static,
    {
        let (jobs, inbox) = mpsc::channel::<Job>();
        let spawned = std::thread::Builder::new()
            .name("franko-html".into())
            .spawn(move || run(make(), inbox));
        if let Err(e) = spawned {
            tracing::error!(error = %e, "Render-Thread nicht gestartet");
        }
        Self { jobs }
    }

    pub fn layout(&self, page: Page) -> Result<Layout, Error> {
        let (tx, rx) = mpsc::channel();
        self.jobs
            .send(Job::Layout(page, tx))
            .map_err(|_| Error::Stopped)?;
        rx.recv().map_err(|_| Error::Stopped)?
    }

    pub fn tile(&self, doc: DocId, index: u32) -> Result<Option<Tile>, Error> {
        let (tx, rx) = mpsc::channel();
        self.jobs
            .send(Job::Tile(doc, index, tx))
            .map_err(|_| Error::Stopped)?;
        rx.recv().map_err(|_| Error::Stopped)?
    }

    pub fn link_at(&self, doc: DocId, x: f32, y: f32) -> Option<String> {
        let (tx, rx) = mpsc::channel();
        self.jobs.send(Job::LinkAt(doc, x, y, tx)).ok()?;
        rx.recv().ok()?
    }

    pub fn select(&self, doc: DocId, op: Select) -> Result<Selected, Error> {
        let (tx, rx) = mpsc::channel();
        self.jobs
            .send(Job::Select(doc, op, tx))
            .map_err(|_| Error::Stopped)?;
        rx.recv().map_err(|_| Error::Stopped)?
    }

    /// Gibt ein Dokument frei (z. B. wenn die Vorschau eine andere Mail zeigt).
    pub fn release(&self, doc: DocId) {
        let _ = self.jobs.send(Job::Release(doc));
    }
}

fn run<E: HtmlRenderer>(mut engine: E, inbox: mpsc::Receiver<Job>) {
    let mut docs: HashMap<DocId, Slot<E::Document>> = HashMap::new();
    let mut next = 0u64;
    let mut clock = 0u64;
    while let Ok(job) = inbox.recv() {
        clock += 1;
        match job {
            Job::Layout(page, reply) => {
                let loaded = catch_unwind(AssertUnwindSafe(|| engine.load(&page)));
                let result = match loaded {
                    Ok((doc, measured)) => {
                        next += 1;
                        let id = DocId(next);
                        docs.insert(id, Slot { doc, used: clock });
                        if docs.len() > MAX_DOCUMENTS
                            && let Some(oldest) =
                                docs.iter().min_by_key(|(_, s)| s.used).map(|(id, _)| *id)
                        {
                            docs.remove(&oldest);
                        }
                        Ok(Layout {
                            doc: id,
                            width: page.width,
                            content_width: measured.width,
                            scale: page.scale,
                            height: measured.height,
                            external: measured.external,
                        })
                    }
                    Err(_) => {
                        tracing::warn!("HTML-Engine beim Laden abgestürzt");
                        Err(Error::Crashed)
                    }
                };
                let _ = reply.send(result);
            }
            Job::Tile(id, index, reply) => {
                let result = match docs.get_mut(&id) {
                    None => Err(Error::Gone),
                    Some(slot) => {
                        slot.used = clock;
                        let painted =
                            catch_unwind(AssertUnwindSafe(|| engine.tile(&mut slot.doc, index)));
                        painted.map_err(|_| {
                            tracing::warn!("HTML-Engine beim Zeichnen abgestürzt");
                            Error::Crashed
                        })
                    }
                };
                if result == Err(Error::Crashed) {
                    docs.remove(&id);
                }
                let _ = reply.send(result);
            }
            Job::LinkAt(id, x, y, reply) => {
                let link = docs.get(&id).and_then(|slot| {
                    catch_unwind(AssertUnwindSafe(|| engine.link_at(&slot.doc, x, y)))
                        .ok()
                        .flatten()
                });
                let _ = reply.send(link);
            }
            Job::Select(id, op, reply) => {
                let result = match docs.get_mut(&id) {
                    None => Err(Error::Gone),
                    Some(slot) => {
                        slot.used = clock;
                        catch_unwind(AssertUnwindSafe(|| engine.select(&mut slot.doc, op))).map_err(
                            |_| {
                                tracing::warn!("HTML-Engine beim Auswählen abgestürzt");
                                Error::Crashed
                            },
                        )
                    }
                };
                if result == Err(Error::Crashed) {
                    docs.remove(&id);
                }
                let _ = reply.send(result);
            }
            Job::Release(id) => {
                docs.remove(&id);
            }
        }
    }
}

impl PartialEq for Tile {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index
            && self.width == other.width
            && self.height == other.height
            && self.rgba == other.rgba
    }
}

/// `%XX`-Folgen dekodieren (Content-IDs in `cid:`-URLs).
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            out.push(h * 16 + l);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_decoding() {
        assert_eq!(percent_decode("logo%40firma.de"), "logo@firma.de");
        assert_eq!(percent_decode("a%2"), "a%2");
        assert_eq!(percent_decode("ohne"), "ohne");
        assert_eq!(percent_decode("%zz"), "%zz");
    }
}
