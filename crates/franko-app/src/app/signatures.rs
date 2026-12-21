//! Seite „Signaturen“ (M11, M16): zentrale Liste benannter Signaturen und die Trennzeile `-- `.
//! Formatierte Signaturen bearbeitet derselbe Editor wie das Verfassen-Fenster, mit Bildern
//! (ADR 0021). Die Bilder liegen als Dateien im Ordner `signatures` neben den Einstellungen.
//! Entfernen ohne Rückfrage, mit Rückgängig.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use franko_core::richtext::{Document, Editor};
use franko_core::signature::{self, Signature, Signatures};
use franko_mime::pictures;
use franko_mime::rich::ImageRef;
use iced::Task;
use iced::widget::image::Handle;
use iced::widget::{operation, text_editor};

use super::compose_rich::{self, ImageSource, LinkEdit, NewImage, Pasting, RichMsg, Step};
use super::{Franko, Message};
use crate::compose::Format;
use crate::sync as engines;
use crate::ui::rich_editor::{self, Action, Outcome};
use crate::ui::signatures_page::ids;

/// Ordner der Signaturbilder neben der Einstellungsdatei.
const IMAGE_DIR: &str = "signatures";

/// Bearbeitungszustand der Seite.
#[derive(Debug, Default)]
pub struct SignatureEditor {
    /// Kennung der Signatur, die gerade offen ist.
    pub editing: Option<String>,
    /// Reiner Text.
    pub content: text_editor::Content,
    /// Formatierte Signatur.
    pub rich: Editor,
    /// Bilder im Editor: Kennung → Datei (Schlüssel in `Franko::signature_images`).
    pub files: HashMap<i64, String>,
    /// Vorschauen der Bilder.
    pub images: HashMap<i64, Handle>,
    pub link: Option<LinkEdit>,
    /// Zuletzt entfernt (Platz in der Liste, Signatur) – für Rückgängig.
    pub removed: Option<(usize, Signature)>,
    next_image: i64,
}

#[derive(Debug, Clone)]
pub enum SignatureMsg {
    Add,
    Edit(Option<String>),
    Name(String),
    Body(text_editor::Action),
    Formatted(bool),
    Remove(String),
    Restore,
    Separator(bool),
    /// Formatierte Signatur: Editor, Bilder, Links, Zwischenablage (wie im Verfassen-Fenster).
    Rich(RichMsg),
    Format(Format),
}

fn rich(m: RichMsg) -> Message {
    Message::Signatures(SignatureMsg::Rich(m))
}

/// Ordner der Signaturbilder zur Einstellungsdatei.
pub fn image_dir(settings_path: &Path) -> Option<PathBuf> {
    Some(settings_path.parent()?.join(IMAGE_DIR))
}

/// Dateien, auf die Signaturen verweisen (`cid:<Datei>`).
fn referenced(signatures: &Signatures) -> Vec<String> {
    let mut names = Vec::new();
    for s in &signatures.list {
        let _ = franko_mime::rich::from_html(&s.html, &mut |src| {
            names.push(src.strip_prefix("cid:")?.to_owned());
            None
        });
    }
    names
}

/// Beim Start: Bilder der Signaturen lesen und Dateien entfernen, auf die keine Signatur mehr
/// verweist (Rückgängig gilt nur bis zum Beenden).
pub fn load_images(
    settings_path: Option<&Path>,
    signatures: &Signatures,
) -> HashMap<String, Arc<Vec<u8>>> {
    let mut images = HashMap::new();
    let Some(dir) = settings_path.and_then(image_dir) else {
        return images;
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return images;
    };
    let wanted = referenced(signatures);
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !wanted.contains(&name) {
            if let Err(e) = std::fs::remove_file(entry.path()) {
                tracing::warn!(error = %e, "Signaturbild nicht entfernt");
            }
            continue;
        }
        match std::fs::read(entry.path()) {
            Ok(data) => {
                images.insert(name, Arc::new(data));
            }
            Err(e) => tracing::warn!(error = %e, "Signaturbild nicht lesbar"),
        }
    }
    images
}

/// Dateiendung zum Format eines Bilds.
fn extension(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        _ => "png",
    }
}

impl Franko {
    fn editing_signature(&mut self) -> Option<&mut Signature> {
        let id = self.signature_editor.editing.as_deref()?;
        self.settings
            .signatures
            .list
            .iter_mut()
            .find(|s| s.id == id)
    }

    /// Öffnet eine formatierte Signatur im Editor: aus ihrem HTML, aus Markdown (0.9) oder aus
    /// Text; Bilder bekommen Kennungen im Editor.
    fn open_rich(&mut self, sig: &Signature) -> Task<Message> {
        let ed = &mut self.signature_editor;
        ed.files.clear();
        ed.images.clear();
        ed.link = None;
        let images = &self.signature_images;
        let mut wanted = Vec::new();
        let doc = if !sig.html.trim().is_empty() {
            franko_mime::rich::from_html(&sig.html, &mut |src| {
                let name = src.strip_prefix("cid:")?;
                let data = images.get(name)?;
                let (_, natural) = pictures::probe(data)?;
                ed.next_image += 1;
                let id = ed.next_image;
                ed.files.insert(id, name.to_owned());
                wanted.push((id, Arc::clone(data)));
                Some(ImageRef { image: id, natural })
            })
        } else if sig.formatted {
            franko_mime::rich::from_markdown(&sig.text)
        } else {
            Document::from_plain(&sig.text)
        };
        ed.rich = Editor::new(doc);
        compose_rich::decode_previews(wanted, |list| rich(RichMsg::Previews(list)))
    }

    /// Schreibt die formatierte Signatur aus dem Editor in die Einstellungen.
    fn store_rich(&mut self) {
        let ed = &self.signature_editor;
        let doc = ed.rich.doc();
        let html = franko_mime::rich::to_html(doc, &|id| ed.files.get(&id).cloned());
        let text = doc.to_plain();
        if let Some(s) = self.editing_signature() {
            s.html = html;
            s.text = text;
            self.save_settings();
        }
    }

    /// Nach einer Änderung im Editor: sichern und den Editor wieder fokussieren.
    fn rich_changed(&mut self) -> Task<Message> {
        self.store_rich();
        operation::focus(ids::BODY)
    }

    /// Liest neue Bilder ein und legt sie (falls es eine Einstellungsdatei gibt) als Datei ab.
    fn read_signature_images(&mut self, sources: Vec<ImageSource>) -> Task<Message> {
        let Some(sig) = self.signature_editor.editing.clone() else {
            return Task::none();
        };
        if sources.is_empty() {
            return Task::none();
        }
        let first = self.signature_editor.next_image + 1;
        self.signature_editor.next_image += sources.len() as i64;
        let dir = self.settings_path.as_deref().and_then(image_dir);
        Task::perform(
            engines::blocking(move || {
                let mut out = Vec::new();
                for (n, source) in sources.into_iter().enumerate() {
                    let compose_rich::Loaded {
                        data,
                        mime,
                        natural,
                        preview,
                        ..
                    } = compose_rich::load_image(source)?;
                    let name = format!("{sig}-{}.{}", crate::compose::unique(), extension(&mime));
                    if let Some(dir) = &dir {
                        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                        std::fs::write(dir.join(&name), &data).map_err(|e| e.to_string())?;
                    }
                    out.push(NewImage {
                        file: franko_store::DraftFile {
                            file: first + n as i64,
                            name,
                            mime,
                            data,
                        },
                        natural,
                        preview,
                    });
                }
                Ok(out)
            }),
            |r| rich(RichMsg::ImagesRead(r)),
        )
    }

    fn signature_rich(&mut self, m: RichMsg) -> Task<Message> {
        let ed = &mut self.signature_editor;
        match m {
            RichMsg::Edit(action) => {
                let preedit = matches!(action, Action::Preedit(_));
                match rich_editor::apply(&mut ed.rich, action) {
                    Outcome::Moved => Task::none(),
                    Outcome::Changed if preedit => Task::none(),
                    Outcome::Changed => {
                        self.store_rich();
                        Task::none()
                    }
                    Outcome::App(Action::Link) => self.signature_format(Format::Link),
                    Outcome::App(action @ (Action::Copy | Action::Cut)) => {
                        if !ed.rich.has_selection() {
                            return Task::none();
                        }
                        let (files, images) = (&ed.files, &self.signature_images);
                        let write =
                            compose_rich::copy(&ed.rich, |id| images.get(files.get(&id)?).cloned());
                        if action == Action::Cut {
                            ed.rich.delete();
                            self.store_rich();
                        }
                        write
                    }
                    Outcome::App(Action::Paste) => {
                        compose_rich::read_clipboard(|p| rich(RichMsg::Pasted(p)))
                    }
                    Outcome::App(_) => Task::none(),
                }
            }
            RichMsg::PickImage => compose_rich::pick_images(|paths| rich(RichMsg::Images(paths))),
            RichMsg::Images(paths) => {
                self.read_signature_images(paths.into_iter().map(ImageSource::Path).collect())
            }
            RichMsg::ImagesRead(Ok(images)) => {
                for image in images {
                    let id = image.file.file;
                    let name = image.file.name;
                    self.signature_images
                        .insert(name.clone(), Arc::new(image.file.data));
                    let ed = &mut self.signature_editor;
                    ed.files.insert(id, name);
                    if let Some(p) = image.preview {
                        ed.images
                            .insert(id, Handle::from_rgba(p.width, p.height, p.rgba));
                    }
                    compose_rich::place_image(&mut ed.rich, id, image.natural);
                }
                self.rich_changed()
            }
            RichMsg::ImagesRead(Err(e)) => {
                tracing::warn!(error = %e, "Signaturbild nicht eingefügt");
                Task::none()
            }
            RichMsg::Previews(list) => {
                for (id, preview) in list {
                    if let Some(p) = preview {
                        ed.images
                            .insert(id, Handle::from_rgba(p.width, p.height, p.rgba));
                    }
                }
                Task::none()
            }
            RichMsg::ImageSize(size) => {
                if compose_rich::size_image(&mut ed.rich, size) {
                    self.rich_changed()
                } else {
                    Task::none()
                }
            }
            RichMsg::LinkInput(url) => {
                if let Some(link) = ed.link.as_mut() {
                    link.url = url;
                }
                Task::none()
            }
            RichMsg::LinkApply => {
                let Some(link) = ed.link.take() else {
                    return Task::none();
                };
                if compose_rich::apply_link(&mut ed.rich, link) {
                    self.rich_changed()
                } else {
                    operation::focus(ids::BODY)
                }
            }
            RichMsg::LinkRemove => {
                ed.link = None;
                if compose_rich::remove_link(&mut ed.rich) {
                    self.rich_changed()
                } else {
                    operation::focus(ids::BODY)
                }
            }
            RichMsg::LinkCancel => {
                ed.link = None;
                operation::focus(ids::BODY)
            }
            RichMsg::Pasted(pasted) => match compose_rich::paste(&mut ed.rich, pasted) {
                Pasting::Nothing => Task::none(),
                Pasting::Changed => self.rich_changed(),
                Pasting::Image(name, png) => {
                    self.read_signature_images(vec![ImageSource::Data(name, png)])
                }
            },
            RichMsg::Original(..) | RichMsg::CloseMenu => Task::none(),
        }
    }

    fn signature_format(&mut self, format: Format) -> Task<Message> {
        let ed = &mut self.signature_editor;
        match compose_rich::format_editor(&mut ed.rich, &mut ed.link, format) {
            Step::Changed => self.rich_changed(),
            Step::PickImage => self.signature_rich(RichMsg::PickImage),
            Step::Link => operation::focus(ids::LINK),
        }
    }

    pub fn signatures_update(&mut self, m: SignatureMsg) -> Task<Message> {
        match m {
            SignatureMsg::Add => {
                let list = &mut self.settings.signatures.list;
                let id = signature::new_id(list);
                let name =
                    franko_core::i18n::trf("Signatur {n}", &[("n", &(list.len() + 1).to_string())]);
                list.push(Signature {
                    id: id.clone(),
                    name,
                    text: String::new(),
                    formatted: false,
                    html: String::new(),
                });
                self.signature_editor.editing = Some(id);
                self.signature_editor.content = text_editor::Content::new();
                self.save_settings();
            }
            SignatureMsg::Edit(id) => {
                let sig = id
                    .as_deref()
                    .and_then(|id| signature::find(&self.settings.signatures.list, Some(id)))
                    .cloned();
                self.signature_editor.content =
                    text_editor::Content::with_text(sig.as_ref().map_or("", |s| s.text.as_str()));
                self.signature_editor.editing = id;
                if let Some(sig) = sig.filter(|s| s.formatted) {
                    return self.open_rich(&sig);
                }
            }
            SignatureMsg::Name(name) => {
                if let Some(s) = self.editing_signature() {
                    s.name = name;
                    self.save_settings();
                }
            }
            SignatureMsg::Body(action) => {
                let edit = action.is_edit();
                self.signature_editor.content.perform(action);
                if edit {
                    let text = self.signature_editor.content.text();
                    if let Some(s) = self.editing_signature() {
                        s.text = text;
                        self.save_settings();
                    }
                }
            }
            SignatureMsg::Formatted(on) => {
                let Some(sig) = self.editing_signature().map(|s| s.clone()) else {
                    return Task::none();
                };
                if sig.formatted == on {
                    return Task::none();
                }
                if on {
                    // Text wird Absätze; ab jetzt HTML mit Textfassung.
                    let task = self.open_rich(&Signature {
                        formatted: false,
                        ..sig
                    });
                    if let Some(s) = self.editing_signature() {
                        s.formatted = true;
                    }
                    self.store_rich();
                    return task;
                }
                // Zurück zu Text: die Textfassung bleibt, Formatierung und Bilder fallen weg.
                let text = self.signature_editor.rich.doc().to_plain();
                self.signature_editor.content = text_editor::Content::with_text(&text);
                if let Some(s) = self.editing_signature() {
                    s.formatted = false;
                    s.html.clear();
                    s.text = text;
                    self.save_settings();
                }
            }
            SignatureMsg::Remove(id) => {
                let list = &mut self.settings.signatures.list;
                if let Some(at) = list.iter().position(|s| s.id == id) {
                    let removed = list.remove(at);
                    self.signature_editor.removed = Some((at, removed));
                    if self.signature_editor.editing.as_deref() == Some(id.as_str()) {
                        self.signature_editor.editing = None;
                    }
                    self.save_settings();
                }
            }
            SignatureMsg::Restore => {
                if let Some((at, s)) = self.signature_editor.removed.take() {
                    let list = &mut self.settings.signatures.list;
                    list.insert(at.min(list.len()), s);
                    self.save_settings();
                }
            }
            SignatureMsg::Separator(on) => {
                self.settings.signatures.separator = on;
                self.save_settings();
            }
            SignatureMsg::Rich(m) => return self.signature_rich(m),
            SignatureMsg::Format(f) => return self.signature_format(f),
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unused_signature_pictures_are_removed_at_start() {
        let dir = std::env::temp_dir().join(format!("franko-sig-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let pictures = dir.join(IMAGE_DIR);
        std::fs::create_dir_all(&pictures).unwrap();
        std::fs::write(pictures.join("sig-1-a.png"), b"logo").unwrap();
        std::fs::write(pictures.join("sig-2-b.png"), b"alt").unwrap();
        let signatures = Signatures {
            separator: true,
            list: vec![Signature {
                id: "sig-1".into(),
                formatted: true,
                html: "<p><img src=\"cid:sig-1-a.png\" width=\"10\" height=\"10\"></p>".into(),
                ..Signature::default()
            }],
        };
        let images = load_images(Some(&dir.join("settings.toml")), &signatures);
        assert_eq!(images.len(), 1);
        assert_eq!(images["sig-1-a.png"].as_slice(), b"logo");
        assert!(!pictures.join("sig-2-b.png").exists(), "verwaist: entfernt");
        assert!(load_images(None, &signatures).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pictures_keep_their_format_in_the_file_name() {
        assert_eq!(extension("image/jpeg"), "jpg");
        assert_eq!(extension("image/png"), "png");
        assert_eq!(extension("image/webp"), "webp");
    }
}
