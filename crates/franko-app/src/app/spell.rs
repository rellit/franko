//! Rechtschreibprüfung im Verfassen-Fenster (M11, ADR 0007/0008).
//!
//! Die Prüfung läuft nie im UI-Thread: Wörterbuch laden, Text prüfen und Vorschläge holen gehen
//! über `spawn_blocking`. Nach jeder Änderung wartet Franko kurz ([`DELAY`]) und prüft dann den
//! ganzen Text; das Ergebnis ist die Menge der Fehlerwörter, die der Editor einfärbt.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use franko_spell::{SpellChecker, UserDictionary};
use iced::widget::text_editor;
use iced::{Point, Task, window};

use super::{Franko, Message};
use crate::sync::CacheLocation;

/// Pause nach dem letzten Tastendruck, bevor geprüft wird.
pub const DELAY: Duration = Duration::from_millis(400);
/// Höchstens so viele Vorschläge im Menü.
pub const MAX_SUGGESTIONS: usize = 6;

pub const IGNORE: &str = "Ignorieren";
pub const ADD_WORD: &str = "Zum Wörterbuch hinzufügen";
pub const NO_SUGGESTIONS: &str = "Keine Vorschläge";
pub const NO_DICTIONARY: &str = "Kein Wörterbuch installiert – Prüfung aus";
pub const OFF: &str = "Keine Prüfung";

/// Die Prüfung des Systems, geteilt zwischen den Hintergrund-Aufgaben.
#[derive(Clone)]
pub struct Shared(pub Arc<Mutex<Box<dyn SpellChecker>>>);

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Shared(..)")
    }
}

/// Zustand der Prüfung in Franko.
#[derive(Debug, Default)]
pub struct Spell {
    pub checker: Option<Shared>,
    /// Sprachen mit Wörterbuch; leer = Prüfung aus.
    pub languages: Vec<String>,
    /// Geladen (auch wenn es keine Sprachen gibt).
    pub ready: bool,
    pub user: Arc<Mutex<UserDictionary>>,
    /// Wörter des Benutzerwörterbuchs für die Einstellungsseite (Abbild von `user`).
    pub words: Vec<String>,
    /// Eingabefeld „Wort hinzufügen“.
    pub word_input: String,
    /// Zuletzt entferntes Wort (Rückgängig).
    pub word_removed: Option<String>,
    /// Ohne Sprachen unter Linux: was zu installieren ist (`None`: unbekanntes System oder nichts
    /// fehlt).
    pub setup: Option<franko_spell::setup::Hint>,
    /// Der Befehl aus `setup` ist kopiert („Kopiert“ statt „Befehl kopieren“).
    pub copied: bool,
    /// „Erneut suchen“ läuft.
    pub searching: bool,
}

impl Spell {
    pub fn load(cache: &CacheLocation) -> Self {
        let user = match cache {
            CacheLocation::Disk { data, .. } => UserDictionary::load(
                &data.join(franko_spell::user_dict::FILE_NAME),
            )
            .unwrap_or_else(|e| {
                tracing::warn!("Wörterbuch nicht lesbar: {e}");
                UserDictionary::default()
            }),
            _ => UserDictionary::default(),
        };
        let words = user.words().map(str::to_owned).collect();
        Self {
            user: Arc::new(Mutex::new(user)),
            words,
            ..Self::default()
        }
    }

    /// Nimmt ein Wort ins Benutzerwörterbuch auf (speichert sofort).
    fn learn(&mut self, word: &str) {
        if let Ok(mut user) = self.user.lock() {
            if let Err(e) = user.add(word) {
                tracing::warn!("Wörterbuch nicht gespeichert: {e}");
            }
            self.words = user.words().map(str::to_owned).collect();
        }
    }

    /// Entfernt ein Wort aus dem Benutzerwörterbuch (speichert sofort).
    fn forget(&mut self, word: &str) {
        if let Ok(mut user) = self.user.lock() {
            if let Err(e) = user.remove(word) {
                tracing::warn!("Wörterbuch nicht gespeichert: {e}");
            }
            self.words = user.words().map(str::to_owned).collect();
        }
    }
}

/// Prüfzustand eines Verfassen-Fensters.
#[derive(Debug, Clone, Default)]
pub struct ComposerSpell {
    /// Gewählte Sprache; `None` = keine Prüfung.
    pub lang: Option<String>,
    /// Von Hand gewählt (dann wechselt sie nicht mehr mit der Identität).
    pub lang_manual: bool,
    pub misspelled: Arc<BTreeSet<String>>,
    /// In dieser Mail ignoriert.
    pub ignored: BTreeSet<String>,
    /// Fassung der Fehlerliste (für den Highlighter).
    pub generation: u64,
    /// Zähler der angestoßenen Prüfungen; nur die letzte zählt.
    pub pending: u64,
    /// Zeigerposition über dem Editor (für das Kontextmenü).
    pub pointer: Point,
    pub menu: Option<SpellMenu>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpellMenu {
    pub word: String,
    pub at: Point,
    pub suggestions: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub enum SpellMsg {
    /// Prüfung geladen: Sprachen und, falls es keine gibt, der Einrichtungs-Hinweis.
    Ready(Shared, Vec<String>, Option<franko_spell::setup::Hint>),
    /// „Erneut suchen“: Wörterbücher und Bibliothek neu suchen (nach dem Installieren).
    Rescan,
    /// „Befehl kopieren“ (Einrichtungs-Hinweis).
    CopyCommand,
    /// „Einrichten“ im Verfassen-Fenster: Einstellungen → Schreiben.
    SetUp,
    /// Laden der Prüfung ist abgebrochen (Hintergrund-Aufgabe).
    Failed,
    Due(window::Id, u64),
    Checked(window::Id, u64, Arc<BTreeSet<String>>),
    Language(window::Id, Option<String>),
    Pointer(window::Id, Point),
    /// Rechtsklick im Editor.
    Context(window::Id),
    Suggestions(window::Id, String, Vec<String>),
    Replace(window::Id, String),
    Ignore(window::Id),
    AddWord(window::Id),
    CloseMenu(window::Id),
    /// Einstellungen → Schreiben → Benutzerwörterbuch.
    WordInput(String),
    WordAdd,
    WordRemove(String),
    WordRestore,
}

fn msg(m: SpellMsg) -> Message {
    Message::Spell(m)
}

/// Sprache für ein neues Verfassen-Fenster: die der Identität, sonst die des Systems.
pub fn default_language(
    available: &[String],
    identity: Option<&str>,
    locale: Option<&str>,
) -> Option<String> {
    identity
        .and_then(|l| franko_spell::best_language(available, l))
        .or_else(|| locale.and_then(|l| franko_spell::best_language(available, l)))
        .or_else(|| available.first().cloned())
}

impl Franko {
    /// Lädt die Prüfung im Hintergrund (beim Start).
    pub fn spell_boot(&self) -> Task<Message> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(|| {
                    let checker = franko_spell::system();
                    let languages = checker.languages();
                    // Ohne Sprachen: Was fehlt, und wie installiert man es hier?
                    let hint = languages
                        .is_empty()
                        .then(|| {
                            let missing = franko_spell::missing();
                            franko_spell::setup::os_release()
                                .as_deref()
                                .and_then(franko_spell::setup::system)
                                .and_then(|system| franko_spell::setup::hint(&system, missing))
                        })
                        .flatten();
                    (Shared(Arc::new(Mutex::new(checker))), languages, hint)
                })
                .await
            },
            |r| match r {
                Ok((shared, languages, hint)) => msg(SpellMsg::Ready(shared, languages, hint)),
                Err(_) => msg(SpellMsg::Failed),
            },
        )
    }

    /// Nach einer Textänderung: Prüfung nach kurzer Pause anstoßen.
    pub fn spell_schedule(&mut self, window: window::Id) -> Task<Message> {
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        if c.spell.lang.is_none() || self.spell.checker.is_none() {
            return Task::none();
        }
        c.spell.pending += 1;
        let n = c.spell.pending;
        Task::perform(async { tokio::time::sleep(DELAY).await }, move |()| {
            msg(SpellMsg::Due(window, n))
        })
    }

    fn spell_check(&mut self, window: window::Id) -> Task<Message> {
        let (Some(c), Some(shared)) = (self.composers.get(&window), self.spell.checker.clone())
        else {
            return Task::none();
        };
        let Some(lang) = c.spell.lang.clone() else {
            return Task::none();
        };
        let n = c.spell.pending;
        // In beiden Modi die Textfassung (im Modus Formatiert aus dem Dokument).
        let text = c.draft.text.clone();
        let ignored = c.spell.ignored.clone();
        let user = self.spell.user.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let Ok(mut checker) = shared.0.lock() else {
                        return BTreeSet::new();
                    };
                    let Ok(user) = user.lock() else {
                        return BTreeSet::new();
                    };
                    franko_spell::misspelled(checker.as_mut(), &user, &lang, &text)
                        .into_iter()
                        .map(|r| text[r].to_owned())
                        .filter(|w| !ignored.contains(w))
                        .collect::<BTreeSet<String>>()
                })
                .await
                .unwrap_or_default()
            },
            move |set| msg(SpellMsg::Checked(window, n, Arc::new(set))),
        )
    }

    /// Ein Wort gilt wieder als richtig: Es verschwindet in allen offenen Fenstern.
    fn unmark(&mut self, word: &str) {
        for c in self.composers.values_mut() {
            if c.spell.misspelled.contains(word) {
                let mut set = (*c.spell.misspelled).clone();
                set.remove(word);
                c.spell.misspelled = Arc::new(set);
                c.spell.generation += 1;
            }
        }
    }

    /// Prüft alle offenen Fenster neu (nach dem Entfernen eines Worts aus dem Wörterbuch).
    fn recheck_all(&mut self) -> Task<Message> {
        let ids: Vec<window::Id> = self.composers.keys().copied().collect();
        Task::batch(ids.into_iter().map(|id| self.spell_schedule(id)))
    }

    pub fn spell_update(&mut self, m: SpellMsg) -> Task<Message> {
        match m {
            SpellMsg::Ready(shared, languages, setup) => {
                self.spell.checker = Some(shared);
                self.spell.languages = languages;
                self.spell.setup = setup;
                self.spell.ready = true;
                self.spell.searching = false;
                self.spell.copied = false;
                // Offene Fenster bekommen ihre Sprache und werden geprüft.
                let ids: Vec<window::Id> = self.composers.keys().copied().collect();
                let mut tasks = Vec::new();
                for id in ids {
                    let lang = self.composer_language(id);
                    if let Some(c) = self.composers.get_mut(&id)
                        && !c.spell.lang_manual
                    {
                        c.spell.lang = lang;
                    }
                    tasks.push(self.spell_schedule(id));
                }
                Task::batch(tasks)
            }
            SpellMsg::Due(window, n) => {
                if self
                    .composers
                    .get(&window)
                    .is_some_and(|c| c.spell.pending == n)
                {
                    self.spell_check(window)
                } else {
                    Task::none()
                }
            }
            SpellMsg::Checked(window, n, set) => {
                if let Some(c) = self.composers.get_mut(&window)
                    && c.spell.pending == n
                {
                    c.spell.misspelled = set;
                    c.spell.generation += 1;
                }
                Task::none()
            }
            SpellMsg::Language(window, lang) => {
                if let Some(c) = self.composers.get_mut(&window) {
                    c.draft.spell_language = lang.clone();
                    c.spell.lang = lang;
                    c.spell.lang_manual = true;
                    c.spell.misspelled = Arc::default();
                    c.spell.generation += 1;
                }
                self.spell_schedule(window)
            }
            SpellMsg::Pointer(window, at) => {
                if let Some(c) = self.composers.get_mut(&window) {
                    c.spell.pointer = at;
                }
                Task::none()
            }
            SpellMsg::Context(window) => {
                let at = self.composers.get(&window).map(|c| c.spell.pointer);
                self.spell_context(window, at)
            }
            SpellMsg::Suggestions(window, word, list) => {
                if let Some(menu) = self
                    .composers
                    .get_mut(&window)
                    .and_then(|c| c.spell.menu.as_mut())
                    && menu.word == word
                {
                    menu.suggestions = Some(list);
                }
                Task::none()
            }
            SpellMsg::Replace(window, word) => {
                if let Some(c) = self.composers.get_mut(&window) {
                    c.spell.menu = None;
                    c.rich_menu = None;
                    if c.draft.mode == franko_core::account::EditorMode::Formatted {
                        // Das Wort ist gewählt (Rechtsklick).
                        c.rich.type_text(&word);
                        c.sync_rich();
                    } else {
                        c.editor
                            .perform(text_editor::Action::Edit(text_editor::Edit::Paste(
                                Arc::new(word),
                            )));
                        c.draft.text = c.editor.text();
                    }
                }
                // Sichern und neu prüfen wie nach dem Tippen.
                self.after_change(window)
            }
            SpellMsg::Ignore(window) => {
                if let Some(c) = self.composers.get_mut(&window)
                    && let Some(menu) = c.spell.menu.take()
                {
                    c.rich_menu = None;
                    c.spell.ignored.insert(menu.word.clone());
                    let mut set = (*c.spell.misspelled).clone();
                    set.remove(&menu.word);
                    c.spell.misspelled = Arc::new(set);
                    c.spell.generation += 1;
                }
                Task::none()
            }
            SpellMsg::AddWord(window) => {
                let Some(menu) = self.composers.get_mut(&window).and_then(|c| {
                    c.rich_menu = None;
                    c.spell.menu.take()
                }) else {
                    return Task::none();
                };
                self.spell.learn(&menu.word);
                self.unmark(&menu.word);
                Task::none()
            }
            SpellMsg::WordInput(v) => {
                self.spell.word_input = v;
                Task::none()
            }
            SpellMsg::WordAdd => {
                let word = std::mem::take(&mut self.spell.word_input);
                let word = word.trim();
                if word.is_empty() || word.contains(char::is_whitespace) {
                    self.spell.word_input = word.to_owned();
                    return Task::none();
                }
                self.spell.learn(word);
                self.unmark(word);
                Task::none()
            }
            SpellMsg::WordRemove(word) => {
                self.spell.forget(&word);
                self.spell.word_removed = Some(word);
                self.recheck_all()
            }
            SpellMsg::Rescan => {
                if self.spell.searching {
                    return Task::none();
                }
                self.spell.searching = true;
                self.spell_boot()
            }
            SpellMsg::Failed => {
                self.spell.searching = false;
                Task::none()
            }
            SpellMsg::CopyCommand => match &self.spell.setup {
                Some(setup) => {
                    self.spell.copied = true;
                    iced::clipboard::write(setup.command.clone())
                }
                None => Task::none(),
            },
            SpellMsg::SetUp => {
                self.settings_page = crate::ui::settings_window::Page::Writing;
                self.update(Message::OpenSettings)
            }
            SpellMsg::WordRestore => {
                let Some(word) = self.spell.word_removed.take() else {
                    return Task::none();
                };
                self.spell.learn(&word);
                self.unmark(&word);
                Task::none()
            }
            SpellMsg::CloseMenu(window) => {
                if let Some(c) = self.composers.get_mut(&window) {
                    c.spell.menu = None;
                    c.rich_menu = None;
                }
                Task::none()
            }
        }
    }

    /// Rechtsklick (`pointer`): Wort unter dem Zeiger wählen, mit der Menütaste das am Cursor;
    /// ist es ein Fehler, Menü mit Vorschlägen.
    pub(super) fn spell_context(
        &mut self,
        window: window::Id,
        pointer: Option<Point>,
    ) -> Task<Message> {
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        let at = match pointer {
            Some(at) => {
                c.editor.perform(text_editor::Action::Click(at));
                at
            }
            // Iced verrät die Lage des Cursors nicht: Zeile × Zeilenhöhe, höchstens der Rand.
            None => {
                let line = c.editor.cursor().position.line as f32;
                Point::new(
                    0.0,
                    line * self.tokens.typography.scale.mail_body.size * 1.3,
                )
            }
        };
        c.editor.perform(text_editor::Action::SelectWord);
        let word = c.editor.selection().unwrap_or_default();
        if !c.spell.misspelled.contains(&word) {
            c.spell.menu = None;
            return Task::none();
        }
        c.spell.menu = Some(SpellMenu {
            word: word.clone(),
            at,
            suggestions: None,
        });
        self.spell_suggest(window, word)
    }

    /// Sucht Vorschläge für das Wort im offenen Menü.
    pub(super) fn spell_suggest(&mut self, window: window::Id, word: String) -> Task<Message> {
        let checker = self.spell.checker.clone();
        let Some(c) = self.composers.get(&window) else {
            return Task::none();
        };
        let (Some(shared), Some(lang)) = (checker, c.spell.lang.clone()) else {
            return Task::none();
        };
        Task::perform(
            async move {
                let w = word.clone();
                let list = tokio::task::spawn_blocking(move || {
                    shared
                        .0
                        .lock()
                        .map(|mut ch| ch.suggest(&lang, &w))
                        .unwrap_or_default()
                })
                .await
                .unwrap_or_default();
                (word, list)
            },
            move |(word, mut list)| {
                list.truncate(MAX_SUGGESTIONS);
                msg(SpellMsg::Suggestions(window, word, list))
            },
        )
    }

    /// Sprache für ein Fenster aus Identität und System.
    pub fn composer_language(&self, window: window::Id) -> Option<String> {
        let c = self.composers.get(&window)?;
        let identity = c
            .draft
            .account
            .as_ref()
            .and_then(|a| self.settings.accounts.iter().find(|x| &x.id == a))
            .and_then(|a| a.identities.get(c.draft.identity))
            .and_then(|i| i.spell_language.clone());
        default_language(
            &self.spell.languages,
            identity.as_deref(),
            self.locale.as_deref(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_from_identity_then_system() {
        let available = vec!["de-DE".to_owned(), "en-US".to_owned()];
        assert_eq!(
            default_language(&available, Some("en"), Some("de-DE")).as_deref(),
            Some("en-US")
        );
        assert_eq!(
            default_language(&available, None, Some("de_AT.UTF-8")).as_deref(),
            Some("de-DE")
        );
        assert_eq!(
            default_language(&available, Some("fr"), Some("fr-FR")).as_deref(),
            Some("de-DE"),
            "sonst die erste vorhandene"
        );
        assert_eq!(default_language(&[], Some("de"), Some("de")), None);
    }
}
