//! Seite „Signaturen“ (M11): zentrale Liste benannter Signaturen und die Trennzeile `-- `.
//! Entfernen ohne Rückfrage, mit Rückgängig.

use franko_core::signature::{self, Signature};
use iced::Task;
use iced::widget::text_editor;

use super::{Franko, Message};

/// Bearbeitungszustand der Seite.
#[derive(Debug, Default)]
pub struct SignatureEditor {
    /// Kennung der Signatur, die gerade offen ist.
    pub editing: Option<String>,
    pub content: text_editor::Content,
    /// Zuletzt entfernt (Platz in der Liste, Signatur) – für Rückgängig.
    pub removed: Option<(usize, Signature)>,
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

    pub fn signatures_update(&mut self, m: SignatureMsg) -> Task<Message> {
        match m {
            SignatureMsg::Add => {
                let list = &mut self.settings.signatures.list;
                let id = signature::new_id(list);
                let name = franko_core::i18n::trf(
                    "Signatur {n}",
                    &[("n", &(list.len() + 1).to_string())],
                );
                list.push(Signature {
                    id: id.clone(),
                    name,
                    text: String::new(),
                    formatted: false,
                });
                self.signature_editor.editing = Some(id);
                self.signature_editor.content = text_editor::Content::new();
                self.save_settings();
            }
            SignatureMsg::Edit(id) => {
                let text = id
                    .as_deref()
                    .and_then(|id| signature::find(&self.settings.signatures.list, Some(id)))
                    .map(|s| s.text.clone())
                    .unwrap_or_default();
                self.signature_editor.content = text_editor::Content::with_text(&text);
                self.signature_editor.editing = id;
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
                if let Some(s) = self.editing_signature() {
                    s.formatted = on;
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
        }
        Task::none()
    }
}
