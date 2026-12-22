//! Modus *Formatiert* im Verfassen-Fenster (M16, ADR 0021): Aktionen des Editors, Formatleiste,
//! Bilder (Knopf, Drag & Drop, Größe), Links, Kontextmenü, Wechsel der Modi und die Blitz-
//! Darstellung der Originale in Antworten auf HTML-Mails.
//!
//! Das Widget steht in [`crate::ui::rich_editor`], das Modell in `franko_core::richtext`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use franko_core::account::EditorMode;
use franko_core::i18n::{tr, trf};
use franko_core::richtext::{self, Content, Document, Editor, ImageSize, Kind, Mark, Pos};
use franko_html::{Page, Resources, Tile};
use franko_mime::pictures::{self, Preview};
use franko_store::DraftFile;
use iced::widget::image::Handle;
use iced::widget::{operation, text_editor};
use iced::{Point, Task, window};

use super::compose::{ComposeMsg, Composer, ids};
use super::spell::SpellMenu;
use super::{Franko, Message, unix_now};
use crate::clipboard::{self, Copied, Pasted};
use crate::compose::{self, FileRef, Format};
use crate::sync as engines;
use crate::ui::rich_editor::{self, Action, OriginalView, Outcome};

/// Vorschauen werden höchstens so breit dekodiert (größtes Format × 2 für dichte Bildschirme).
const PREVIEW_WIDTH: u32 = 1440;
/// Höchstens so viele Kacheln je Original (darunter bleibt der Textersatz).
const MAX_ORIGINAL_TILES: u32 = 64;
/// Dateiendungen, die im Modus *Formatiert* als Bild in den Text kommen.
pub const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp"];

#[derive(Debug, Clone)]
pub enum RichMsg {
    Edit(Action),
    /// Knopf „Bild“: Dateien wählen.
    PickImage,
    Images(Vec<PathBuf>),
    ImagesRead(Result<Vec<NewImage>, String>),
    Previews(Vec<(i64, Option<Preview>)>),
    /// Größe des gewählten Bilds (Leiste, Kontextmenü).
    ImageSize(ImageSize),
    LinkInput(String),
    LinkApply,
    LinkRemove,
    LinkCancel,
    /// Ausgelegtes Original (Schlüssel, Breite, Ergebnis).
    Original(u64, f32, Result<LaidOriginal, String>),
    /// Inhalt der Zwischenablage zum Einfügen.
    Pasted(Pasted),
    CloseMenu,
}

/// Woher ein neues Bild kommt.
pub(crate) enum ImageSource {
    Path(PathBuf),
    /// Aus der Zwischenablage (Name, PNG).
    Data(String, Vec<u8>),
}

/// Hat ein eingefügtes Dokument etwas außer leeren Absätzen?
fn has_text(doc: &Document) -> bool {
    doc.blocks
        .iter()
        .any(|b| !matches!(b.content, Content::Text { .. }) || !b.plain().trim().is_empty())
}

/// Kopiert die Auswahl: ein einzelnes Bild als Bild (`data` liefert seine Datei), sonst als
/// HTML mit Textfassung.
pub(crate) fn copy(e: &Editor, data: impl Fn(i64) -> Option<Arc<Vec<u8>>>) -> Task<Message> {
    let image = selected_image(e).and_then(|b| match e.doc().blocks[b].content {
        Content::Image { image, natural, .. } => Some((data(image)?, natural.0)),
        _ => None,
    });
    let html = franko_mime::rich::to_html(&e.selected_document(), &|_| None);
    let text = e.selected_text();
    Task::perform(
        engines::blocking(move || {
            let copied = match image.and_then(|(data, width)| pictures::preview(&data, width)) {
                Some(p) => Copied::Image {
                    width: p.width as usize,
                    height: p.height as usize,
                    rgba: p.rgba,
                },
                None => Copied::Html { html, text },
            };
            clipboard::write(copied)
        }),
        |r| {
            if let Err(e) = r {
                tracing::warn!(error = %e, "Zwischenablage nicht beschreibbar");
            }
            Message::Noop
        },
    )
}

/// Liest die Zwischenablage (blockierend, im Hintergrund).
pub(crate) fn read_clipboard(to: impl Fn(Pasted) -> Message + Send + 'static) -> Task<Message> {
    Task::perform(
        engines::blocking(|| Ok::<_, String>(clipboard::read())),
        move |r| to(r.unwrap_or_default()),
    )
}

/// Dateiauswahl für Bilder.
pub(crate) fn pick_images(to: impl Fn(Vec<PathBuf>) -> Message + Send + 'static) -> Task<Message> {
    Task::perform(
        async {
            rfd::AsyncFileDialog::new()
                .set_title(tr("Bild einfügen"))
                .add_filter(tr("Bilder"), IMAGE_EXTENSIONS)
                .pick_files()
                .await
                .map(|files| files.iter().map(|f| f.path().to_path_buf()).collect())
                .unwrap_or_default()
        },
        to,
    )
}

/// Was ein Knopf der Formatleiste am Editor bewirkt hat.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// Text geändert.
    Changed,
    /// Dateiauswahl für ein Bild öffnen.
    PickImage,
    /// Linkleiste ist offen.
    Link,
}

/// Formatleiste und Kürzel am Editor.
pub(crate) fn format_editor(e: &mut Editor, link: &mut Option<LinkEdit>, format: Format) -> Step {
    let kind = match format {
        Format::Bold => {
            e.toggle(Mark::Bold);
            return Step::Changed;
        }
        Format::Italic => {
            e.toggle(Mark::Italic);
            return Step::Changed;
        }
        Format::Underline => {
            e.toggle(Mark::Underline);
            return Step::Changed;
        }
        Format::Heading => Kind::Heading,
        Format::Bullets => Kind::Bullet,
        Format::Numbers => Kind::Number,
        Format::Quote => Kind::Quote,
        Format::Image => return Step::PickImage,
        Format::Link => {
            // Im Link ohne Auswahl: den ganzen Link bearbeiten.
            if !e.has_selection()
                && let Some((from, to)) = e.link_range(e.head())
            {
                e.select(from, to);
            }
            let existing = e.link_at(e.selection().0).or_else(|| {
                e.has_selection()
                    .then(|| e.link_at(e.left(e.selection().1)))
                    .flatten()
            });
            *link = Some(LinkEdit {
                existing: existing.is_some(),
                url: existing.unwrap_or_default(),
            });
            return Step::Link;
        }
    };
    e.toggle_kind(kind);
    Step::Changed
}

/// Linkleiste „Übernehmen“: setzt den Link auf die Auswahl oder fügt ihn ein; eine leere Adresse
/// entfernt einen bestehenden Link. `true`, wenn sich der Text geändert hat.
pub(crate) fn apply_link(e: &mut Editor, link: LinkEdit) -> bool {
    let Some(url) = link_target(&link.url) else {
        return link.existing && remove_link(e);
    };
    if e.has_selection() {
        e.set_link(Some(url));
    } else {
        let text = url.strip_prefix("mailto:").unwrap_or(&url).to_owned();
        e.insert_link(&text, &url);
    }
    true
}

/// Entfernt den Link der Auswahl oder den, in dem der Cursor steht.
pub(crate) fn remove_link(e: &mut Editor) -> bool {
    if !e.has_selection()
        && let Some((from, to)) = e.link_range(e.head())
    {
        e.select(from, to);
    }
    if !e.has_selection() {
        return false;
    }
    e.set_link(None);
    true
}

/// Größe des gewählten Bilds.
pub(crate) fn size_image(e: &mut Editor, size: ImageSize) -> bool {
    let Some(b) = selected_image(e) else {
        return false;
    };
    let Content::Image { natural, .. } = e.doc().blocks[b].content else {
        return false;
    };
    e.resize_image(b, size.width(natural), true);
    true
}

/// Setzt ein neues Bild an den Cursor; ein gewähltes Bild (etwa das eben eingefügte) bleibt, das
/// neue kommt dahinter.
pub(crate) fn place_image(e: &mut Editor, id: i64, natural: (u32, u32)) {
    if selected_image(e).is_some() {
        let end = e.selection().1;
        e.move_to(end, false);
    }
    e.insert_image(id, natural, richtext::default_width(natural));
}

/// Was beim Einfügen aus der Zwischenablage zu tun bleibt.
pub(crate) enum Pasting {
    Nothing,
    Changed,
    /// Ein Bild (Name, PNG) muss erst eingelesen werden.
    Image(String, Vec<u8>),
}

/// Fügt ein: HTML (bereinigt, ins Modell), sonst Text, sonst ein Bild.
pub(crate) fn paste(e: &mut Editor, pasted: Pasted) -> Pasting {
    let doc = pasted
        .html
        .as_deref()
        .map(|html| franko_mime::rich::from_html(html, &mut |_| None))
        .filter(has_text);
    if let Some(doc) = doc {
        e.insert_document(doc);
        Pasting::Changed
    } else if let Some(text) = pasted.text {
        e.insert(&text);
        Pasting::Changed
    } else if let Some(png) = pasted.image {
        Pasting::Image(format!("{}.png", tr("Bild")), png)
    } else {
        Pasting::Nothing
    }
}

/// Ein eingelesenes Bild vor der Ablage.
pub(crate) struct Loaded {
    pub name: String,
    pub data: Vec<u8>,
    pub mime: String,
    pub natural: (u32, u32),
    pub preview: Option<Preview>,
}

/// Liest ein Bild ein und prüft es (blockierend).
pub(crate) fn load_image(source: ImageSource) -> Result<Loaded, String> {
    let (name, data) = match source {
        ImageSource::Path(path) => (
            path.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| tr("Bild").to_owned()),
            std::fs::read(&path).map_err(|e| e.to_string())?,
        ),
        ImageSource::Data(name, data) => (name, data),
    };
    let Some((mime, natural)) = pictures::probe(&data) else {
        return Err(trf(
            "{name} ist kein Bild, das Franko einbetten kann",
            &[("name", &name)],
        ));
    };
    let preview = pictures::preview(&data, PREVIEW_WIDTH);
    Ok(Loaded {
        name,
        data,
        mime,
        natural,
        preview,
    })
}

/// Vorschauen dekodieren (blockierend, im Hintergrund).
pub(crate) fn decode_previews(
    wanted: Vec<(i64, Arc<Vec<u8>>)>,
    to: impl Fn(Vec<(i64, Option<Preview>)>) -> Message + Send + 'static,
) -> Task<Message> {
    if wanted.is_empty() {
        return Task::none();
    }
    Task::perform(
        engines::blocking(move || {
            Ok(wanted
                .into_iter()
                .map(|(id, data)| (id, pictures::preview(&data, PREVIEW_WIDTH)))
                .collect())
        }),
        move |r: Result<Vec<_>, String>| to(r.unwrap_or_default()),
    )
}

/// Ein eingelesenes Bild.
#[derive(Debug, Clone)]
pub struct NewImage {
    pub file: DraftFile,
    pub natural: (u32, u32),
    pub preview: Option<Preview>,
}

/// Original, von Blitz ausgelegt und gezeichnet.
#[derive(Debug, Clone)]
pub struct LaidOriginal {
    /// Breite der Kacheln.
    pub width: f32,
    pub height: f32,
    pub tiles: Vec<Arc<Tile>>,
}

/// Linkleiste unter der Formatleiste.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkEdit {
    pub url: String,
    /// Es gab schon einen Link (dann bietet die Leiste „Link entfernen“ an).
    pub existing: bool,
}

/// Kontextmenü im Modus *Formatiert* (Rechtschreibung steht in `spell.menu`).
#[derive(Debug, Clone, PartialEq)]
pub struct RichMenu {
    /// Stelle im Editor.
    pub at: Point,
    pub selection: bool,
    pub link: bool,
    /// Block des gewählten Bilds.
    pub image: Option<usize>,
}

/// Block des gewählten Bilds (Auswahl genau über einem Bild).
pub fn selected_image(e: &Editor) -> Option<usize> {
    let (from, to) = e.selection();
    (from != to && from.block == to.block && e.doc().is_image(from.block)).then_some(from.block)
}

/// Ist der Pfad ein Bild, das in den Text kommt?
pub fn is_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| IMAGE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Adresse aus der Linkleiste: ohne Schema `https://`, mit `@` `mailto:`.
pub fn link_target(input: &str) -> Option<String> {
    let url = input.trim();
    if url.is_empty() {
        return None;
    }
    let has_scheme = url
        .split_once(':')
        .is_some_and(|(s, _)| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric()));
    Some(if has_scheme {
        url.to_owned()
    } else if url.contains('@') && !url.contains('/') {
        format!("mailto:{url}")
    } else {
        format!("https://{url}")
    })
}

/// Bilder der Originale für Blitz: `cid:franko-file-<n>` → Datei des Entwurfs.
struct DraftImages(HashMap<String, Arc<Vec<u8>>>);

impl Resources for DraftImages {
    fn cid(&self, id: &str) -> Option<Vec<u8>> {
        self.0.get(id).map(|d| d.as_ref().clone())
    }
    fn external(&self, _url: &str) -> Option<Vec<u8>> {
        None
    }
}

impl Composer {
    /// Bringt den Entwurf auf den Stand des Editors (formatierter Text und Textfassung).
    pub fn sync_rich(&mut self) {
        if self.draft.mode == EditorMode::Formatted {
            let doc = self.rich.doc();
            self.draft.text = doc.to_plain();
            self.draft.rich = Some(doc.clone());
        }
    }

    /// Setzt einen neuen formatierten Text (Signatur, Weiterleitung, Moduswechsel).
    pub fn set_rich(&mut self, doc: Document) {
        self.rich = Editor::new(doc);
        self.sync_rich();
    }
}

impl Franko {
    pub(super) fn rich_update(&mut self, window: window::Id, msg: RichMsg) -> Task<Message> {
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        match msg {
            RichMsg::Edit(action) => self.rich_edit(window, action),
            RichMsg::PickImage => {
                c.rich_menu = None;
                pick_images(move |paths| {
                    Message::Compose(window, ComposeMsg::Rich(RichMsg::Images(paths)))
                })
            }
            RichMsg::Images(paths) => {
                self.read_images(window, paths.into_iter().map(ImageSource::Path).collect())
            }
            RichMsg::ImagesRead(Ok(images)) => {
                for image in images {
                    let id = image.file.file;
                    c.draft.files.push(FileRef {
                        file: id,
                        name: image.file.name.clone(),
                        mime: image.file.mime.clone(),
                        size: image.file.data.len() as u64,
                        inline: true,
                    });
                    c.inline.insert(id, Arc::new(image.file.data));
                    if let Some(p) = image.preview {
                        c.images
                            .insert(id, Handle::from_rgba(p.width, p.height, p.rgba));
                    }
                    place_image(&mut c.rich, id, image.natural);
                }
                c.sync_rich();
                c.warnings.clear();
                Task::batch([self.after_change(window), operation::focus(ids::EDITOR)])
            }
            RichMsg::ImagesRead(Err(e)) => {
                c.problem = Some(trf("Bild nicht eingefügt: {error}", &[("error", &e)]));
                Task::none()
            }
            RichMsg::Previews(list) => {
                for (id, preview) in list {
                    if let Some(p) = preview {
                        c.images
                            .insert(id, Handle::from_rgba(p.width, p.height, p.rgba));
                    }
                }
                Task::none()
            }
            RichMsg::ImageSize(size) => {
                c.rich_menu = None;
                if !size_image(&mut c.rich, size) {
                    return Task::none();
                }
                c.sync_rich();
                Task::batch([self.after_change(window), operation::focus(ids::EDITOR)])
            }
            RichMsg::LinkInput(url) => {
                if let Some(link) = c.link.as_mut() {
                    link.url = url;
                }
                Task::none()
            }
            RichMsg::LinkApply => {
                let Some(link) = c.link.take() else {
                    return Task::none();
                };
                if !apply_link(&mut c.rich, link) {
                    return operation::focus(ids::EDITOR);
                }
                c.sync_rich();
                Task::batch([self.after_change(window), operation::focus(ids::EDITOR)])
            }
            RichMsg::LinkRemove => {
                c.link = None;
                c.rich_menu = None;
                if !remove_link(&mut c.rich) {
                    return operation::focus(ids::EDITOR);
                }
                c.sync_rich();
                Task::batch([self.after_change(window), operation::focus(ids::EDITOR)])
            }
            RichMsg::LinkCancel => {
                c.link = None;
                operation::focus(ids::EDITOR)
            }
            RichMsg::Original(key, width, result) => {
                match result {
                    Ok(laid) => {
                        let tiles = laid
                            .tiles
                            .iter()
                            .map(|t| {
                                (
                                    t.index,
                                    Handle::from_rgba(t.width, t.height, t.rgba.clone()),
                                )
                            })
                            .collect();
                        c.originals.insert(
                            key,
                            OriginalView {
                                width,
                                content_width: laid.width,
                                height: laid.height,
                                tiles,
                            },
                        );
                    }
                    Err(e) => {
                        // Der Textersatz bleibt stehen.
                        tracing::warn!(error = %e, "Original nicht dargestellt");
                    }
                }
                Task::none()
            }
            RichMsg::Pasted(pasted) => match paste(&mut c.rich, pasted) {
                Pasting::Nothing => Task::none(),
                Pasting::Changed => {
                    c.sync_rich();
                    self.after_change(window)
                }
                Pasting::Image(name, png) => {
                    self.read_images(window, vec![ImageSource::Data(name, png)])
                }
            },
            RichMsg::CloseMenu => {
                c.rich_menu = None;
                c.spell.menu = None;
                Task::none()
            }
        }
    }

    /// Eine Aktion des Editors.
    fn rich_edit(&mut self, window: window::Id, action: Action) -> Task<Message> {
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        let preedit = matches!(action, Action::Preedit(_));
        match rich_editor::apply(&mut c.rich, action) {
            Outcome::Moved => {
                c.rich_menu = None;
                c.spell.menu = None;
                Task::none()
            }
            Outcome::Changed if preedit => Task::none(),
            Outcome::Changed => {
                c.rich_menu = None;
                c.spell.menu = None;
                c.sync_rich();
                self.after_change(window)
            }
            Outcome::App(action) => match action {
                Action::Send => self.compose_update(window, ComposeMsg::Send),
                Action::Link => self.rich_format(window, Format::Link),
                Action::Context(pos, at) => self.rich_context(window, pos, at),
                Action::Width(width) => {
                    c.rich_width = Some(width);
                    self.layout_originals(window)
                }
                Action::Copy | Action::Cut => {
                    if !c.rich.has_selection() {
                        return Task::none();
                    }
                    let write = copy(&c.rich, |id| c.inline.get(&id).cloned());
                    if action == Action::Cut {
                        c.rich.delete();
                        c.sync_rich();
                        return Task::batch([write, self.after_change(window)]);
                    }
                    write
                }
                Action::Paste => read_clipboard(move |p| {
                    Message::Compose(window, ComposeMsg::Rich(RichMsg::Pasted(p)))
                }),
                _ => Task::none(),
            },
        }
    }

    /// Formatleiste und Kürzel im Modus *Formatiert*.
    pub(super) fn rich_format(&mut self, window: window::Id, format: Format) -> Task<Message> {
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        c.rich_menu = None;
        match format_editor(&mut c.rich, &mut c.link, format) {
            Step::PickImage => return self.rich_update(window, RichMsg::PickImage),
            Step::Link => return operation::focus(ids::LINK),
            Step::Changed => {}
        }
        c.sync_rich();
        Task::batch([self.after_change(window), operation::focus(ids::EDITOR)])
    }

    /// Rechtsklick: Wort unter dem Zeiger (Rechtschreibung), Bild oder Auswahl; Menü an der
    /// Stelle.
    fn rich_context(&mut self, window: window::Id, pos: Pos, at: Point) -> Task<Message> {
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        let (from, to) = c.rich.selection();
        let inside = c.rich.has_selection() && from <= pos && pos <= to;
        let mut word = None;
        if c.rich.doc().is_atomic(pos.block) {
            c.rich
                .select(Pos::new(pos.block, 0), Pos::new(pos.block, 1));
        } else if !inside {
            c.rich.select_word(pos);
            let w = c.rich.selected_text();
            let own = c.rich.doc().blocks[pos.block].role == richtext::Role::Own;
            if own && c.spell.misspelled.contains(&w) {
                word = Some(w);
            } else {
                c.rich.move_to(pos, false);
            }
        }
        let head = c.rich.head();
        let link = c.rich.link_at(head).is_some()
            || (c.rich.has_selection() && c.rich.link_at(c.rich.selection().0).is_some());
        c.rich_menu = Some(RichMenu {
            at,
            selection: c.rich.has_selection(),
            link,
            image: selected_image(&c.rich),
        });
        c.spell.menu = word.as_ref().map(|w| SpellMenu {
            word: w.clone(),
            at,
            suggestions: None,
        });
        match word {
            Some(w) => self.spell_suggest(window, w),
            None => Task::none(),
        }
    }

    /// Liest Bilddateien, legt sie zum Entwurf und dekodiert ihre Vorschau.
    fn read_images(&mut self, window: window::Id, sources: Vec<ImageSource>) -> Task<Message> {
        if sources.is_empty() {
            return Task::none();
        }
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        let first = c.draft.next_file.max(1);
        c.draft.next_file = first + sources.len() as i64;
        let id = c.draft.id.clone();
        let seal = self.seal_key(&self.composers[&window].draft);
        let now = unix_now();
        Task::perform(
            engines::blocking(move || {
                let mut out = Vec::new();
                for (n, source) in sources.into_iter().enumerate() {
                    let Loaded {
                        name,
                        data,
                        mime,
                        natural,
                        preview,
                    } = load_image(source)?;
                    let file = DraftFile {
                        file: first + n as i64,
                        name,
                        mime,
                        data,
                    };
                    super::compose_crypto::put_file(&store, &id, &file, now, seal.as_ref())?;
                    out.push(NewImage {
                        file,
                        natural,
                        preview,
                    });
                }
                Ok(out)
            }),
            move |r| Message::Compose(window, ComposeMsg::Rich(RichMsg::ImagesRead(r))),
        )
    }

    /// Beim Öffnen: Daten der Bilder merken und ihre Vorschauen dekodieren.
    pub(super) fn rich_open(&mut self, window: window::Id, files: &[DraftFile]) -> Task<Message> {
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        for f in files {
            if c.draft.files.iter().any(|r| r.file == f.file && r.inline) {
                c.inline.insert(f.file, Arc::new(f.data.clone()));
            }
        }
        self.rich_previews(window)
    }

    /// Dekodiert Vorschauen der Bilder im Text, die noch keine haben.
    pub(super) fn rich_previews(&mut self, window: window::Id) -> Task<Message> {
        let Some(c) = self.composers.get(&window) else {
            return Task::none();
        };
        let wanted: Vec<(i64, Arc<Vec<u8>>)> = c
            .rich
            .doc()
            .images()
            .into_iter()
            .filter(|id| !c.images.contains_key(id))
            .filter_map(|id| Some((id, c.inline.get(&id)?.clone())))
            .collect();
        decode_previews(wanted, move |list| {
            Message::Compose(window, ComposeMsg::Rich(RichMsg::Previews(list)))
        })
    }

    /// Legt die Originale im Text für die gemeldete Breite aus (Blitz, wie die Leseansicht).
    pub(super) fn layout_originals(&mut self, window: window::Id) -> Task<Message> {
        let scale = self.scale;
        let renderer = self.html.clone();
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        let Some(width) = c.rich_width.filter(|w| *w > 1.0) else {
            return Task::none();
        };
        let resources: Arc<dyn Resources> = Arc::new(DraftImages(
            c.inline
                .iter()
                .map(|(id, data)| {
                    (
                        format!("{}{id}", franko_mime::rich::ORIGINAL_IMAGE),
                        data.clone(),
                    )
                })
                .collect(),
        ));
        let mut tasks = Vec::new();
        for block in &c.rich.doc().blocks {
            let Content::Original { html, .. } = &block.content else {
                continue;
            };
            let key = rich_editor::original_key(html);
            if c.originals
                .get(&key)
                .is_some_and(|v| (v.width - width).abs() < 0.5)
            {
                continue;
            }
            // Platzhalter: in Arbeit (Höhe 0 – bis dahin steht der Textersatz).
            let old = c.originals.insert(
                key,
                OriginalView {
                    width,
                    ..OriginalView::default()
                },
            );
            if let Some(mut old) = old.filter(|o| o.height > 0.0) {
                // Alte Darstellung behalten, bis die neue da ist.
                old.width = width;
                c.originals.insert(key, old);
            }
            let page = Page {
                html: html.clone(),
                width,
                scale,
                resources: resources.clone(),
            };
            let renderer = renderer.clone();
            tasks.push(Task::perform(
                engines::blocking(move || {
                    let layout = renderer.layout(page).map_err(|e| e.to_string())?;
                    let mut tiles = Vec::new();
                    for index in 0..layout.tiles().min(MAX_ORIGINAL_TILES) {
                        match renderer.tile(layout.doc, index) {
                            Ok(Some(tile)) => tiles.push(Arc::new(tile)),
                            Ok(None) => break,
                            Err(e) => {
                                renderer.release(layout.doc);
                                return Err(e.to_string());
                            }
                        }
                    }
                    renderer.release(layout.doc);
                    let height = if layout.tiles() > MAX_ORIGINAL_TILES {
                        MAX_ORIGINAL_TILES as f32 * franko_html::TILE_HEIGHT
                    } else {
                        layout.height
                    };
                    Ok(LaidOriginal {
                        width: layout.content_width,
                        height,
                        tiles,
                    })
                }),
                move |r| {
                    Message::Compose(window, ComposeMsg::Rich(RichMsg::Original(key, width, r)))
                },
            ));
        }
        Task::batch(tasks)
    }

    /// Wechsel zwischen *Nur Text* und *Formatiert*. Eigene Bilder werden in *Nur Text*
    /// Anhänge; ist der Text beim Zurückwechseln unverändert, kommt der formatierte Stand zurück.
    pub(super) fn switch_mode(&mut self, window: window::Id, mode: EditorMode) -> Task<Message> {
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        if c.draft.mode == mode {
            return Task::none();
        }
        c.link = None;
        c.rich_menu = None;
        c.spell.menu = None;
        match mode {
            EditorMode::Plain => {
                c.sync_rich();
                let doc = c.rich.doc().clone();
                let own = doc.images();
                for f in &mut c.draft.files {
                    if own.contains(&f.file) {
                        f.inline = false;
                    }
                }
                let text = doc.to_plain();
                c.editor = text_editor::Content::with_text(&text);
                c.switched = Some((text.clone(), doc));
                c.draft.text = text;
                c.draft.rich = None;
                c.draft.mode = mode;
                Task::batch([self.after_change(window), operation::focus(ids::EDITOR)])
            }
            EditorMode::Formatted => {
                let text = c.editor.text();
                let doc = match c.switched.take() {
                    Some((before, doc)) if before == text => {
                        let own = doc.images();
                        for f in &mut c.draft.files {
                            if own.contains(&f.file) {
                                f.inline = true;
                            }
                        }
                        doc
                    }
                    _ => compose::rich_from_text(&text, c.draft.signature_block.as_deref(), false),
                };
                c.draft.mode = mode;
                c.set_rich(doc);
                let previews = self.rich_previews(window);
                Task::batch([
                    self.after_change(window),
                    previews,
                    operation::focus(ids::EDITOR),
                ])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_targets_get_a_scheme() {
        assert_eq!(link_target("  "), None);
        assert_eq!(
            link_target("example.org/a").as_deref(),
            Some("https://example.org/a")
        );
        assert_eq!(
            link_target("anna@example.org").as_deref(),
            Some("mailto:anna@example.org")
        );
        assert_eq!(
            link_target("https://example.org/?a=b@c").as_deref(),
            Some("https://example.org/?a=b@c")
        );
        assert_eq!(
            link_target("mailto:tim@example.org").as_deref(),
            Some("mailto:tim@example.org")
        );
    }

    #[test]
    fn only_embeddable_pictures_go_into_the_text() {
        assert!(is_image_path(Path::new("/x/Foto.JPG")));
        assert!(is_image_path(Path::new("a.webp")));
        assert!(!is_image_path(Path::new("a.pdf")));
        assert!(!is_image_path(Path::new("bild")));
    }
}
