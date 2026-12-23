//! HTML-Fassung einer Mail in Vorschau und Mail-Fenster (M05): Layout und Kacheln im
//! Render-Thread, externe Inhalte nach der Bilder-Regel über den eigenen HTTP-Client,
//! Textauswahl (B11) im Dokument des Render-Threads.

use std::sync::Arc;

use franko_core::external::{self, Situation};
use franko_html::{Layout, Page, Select, Selected, TILE_HEIGHT, Tile};
use iced::Point;
use iced::Task;
use iced::futures::StreamExt as _;
use iced::widget::image::Handle;

use super::{Franko, Message, Pane};
use crate::folders::Role;
use crate::reader::{DocGuard, Format, Loaded, MAX_FETCH_ROUNDS, MailResources};
use crate::sync as engines;
use crate::ui::html_view::Pick;
use crate::ui::mail_view::{Part, TextMenu};

/// Kacheln außerhalb des sichtbaren Bereichs, die noch behalten werden (je Richtung).
const KEEP_AROUND: u32 = 2;
/// Höchstens so viele externe Adressen je Mail und Runde.
const MAX_EXTERNAL: usize = 64;
/// Gleichzeitige Abrufe.
const PARALLEL: usize = 6;
/// Breite, bis das Widget seine echte meldet.
const DEFAULT_WIDTH: f32 = 640.0;

/// Freigabe aus der Hinweisleiste.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Release {
    /// „Einmal laden“
    Once,
    /// „Immer für diesen Absender“
    Sender,
    /// „Immer für diese Domain“
    Domain,
}

#[derive(Debug, Clone)]
pub enum HtmlMsg {
    /// Breite des Widgets (logische Pixel).
    Width(f32),
    /// Sichtbare Kacheln (erste, letzte).
    Visible(u32, u32),
    /// Zeiger über dem Dokument (Dokumentkoordinaten) oder weg.
    Pointer(Option<Point>),
    Click(Point),
    Laid(u64, Result<Layout, String>),
    Tile(u64, Result<Option<Arc<Tile>>, String>),
    /// Linkziel unter dem Zeiger (Generation, Ziel).
    Hover(u64, Option<String>),
    /// Geladene externe Inhalte (Mail-ID, Adresse, Inhalt oder Fehler).
    Fetched(i64, Vec<(String, Option<Vec<u8>>)>),
    Release(Release),
    Format(Format),
    /// Geste der Textauswahl aus der Anzeige.
    Pick(Pick),
    /// Auswahl im Render-Thread geändert (Generation, Ergebnis).
    Selected(u64, Result<Selected, String>),
}

impl Franko {
    /// Nach dem Laden einer Mail: Fassung wählen, Bilder-Regel anwenden, HTML layouten.
    pub(super) fn html_prepare(&mut self, pane: Pane, wrote_to_sender: bool) -> Task<Message> {
        let prefer_html = self.settings.reading.prefer == franko_core::settings::Preferred::Html;
        let (folder, sender, has_html) = match self.reader(pane) {
            Some(r) => match r.loaded() {
                Some(l) => (
                    r.summary.as_ref().map(|s| s.folder),
                    sender_of(l),
                    l.mail.html.is_some(),
                ),
                None => return Task::none(),
            },
            None => return Task::none(),
        };
        let spam = folder.is_some_and(|f| self.folder_role(f) == Role::Junk);
        let rule = folder
            .and_then(|f| self.folder_account.get(&f))
            .and_then(|i| self.settings.accounts.get(*i))
            .map_or(self.settings.reading.external, |a| {
                a.images.resolve(self.settings.reading.external)
            });
        let allowed = external::loads_automatically(
            rule,
            &self.settings.reading.approved,
            Situation {
                sender: sender.as_deref(),
                spam,
                wrote_to_sender,
            },
        );
        let Some(r) = self.reader_mut(pane) else {
            return Task::none();
        };
        r.format = if has_html && prefer_html {
            Format::Html
        } else {
            Format::Text
        };
        r.html.allowed = allowed;
        self.html_layout(pane)
    }

    /// Startet (erneut) das Layout der HTML-Fassung.
    pub(super) fn html_layout(&mut self, pane: Pane) -> Task<Message> {
        let width = self.html_width.get(&pane).copied().unwrap_or(DEFAULT_WIDTH);
        let scale = self.scale;
        let renderer = self.html.clone();
        let Some(r) = self.reader_mut(pane) else {
            return Task::none();
        };
        let Some(loaded) = r.loaded().cloned() else {
            return Task::none();
        };
        let Some(html) = loaded.mail.html.clone() else {
            return Task::none();
        };
        if r.format != Format::Html {
            return Task::none();
        }
        r.html.generation += 1;
        let generation = r.html.generation;
        let page = Page {
            html,
            width,
            scale,
            resources: Arc::new(MailResources {
                mail: loaded,
                fetched: r.html.fetched.clone(),
            }),
        };
        Task::perform(
            engines::blocking(move || renderer.layout(page).map_err(|e| e.to_string())),
            move |result| Message::Html(pane, HtmlMsg::Laid(generation, result)),
        )
    }

    pub(super) fn html_update(&mut self, pane: Pane, msg: HtmlMsg) -> Task<Message> {
        match msg {
            HtmlMsg::Width(width) => {
                let known = self.html_width.insert(pane, width);
                if let Some(r) = self.reader_mut(pane) {
                    r.html.width = Some(width);
                }
                let laid = self
                    .reader(pane)
                    .and_then(|r| r.html.layout.as_ref())
                    .map(|l| l.width);
                let changed = laid.map_or(known.is_none_or(|w| (w - width).abs() > 0.5), |w| {
                    (w - width).abs() > 0.5
                });
                if changed {
                    self.html_layout(pane)
                } else {
                    Task::none()
                }
            }
            HtmlMsg::Visible(first, last) => {
                if let Some(r) = self.reader_mut(pane) {
                    r.html.range = Some((first, last));
                    let keep = first.saturating_sub(KEEP_AROUND)..=last + KEEP_AROUND;
                    r.html.tiles.retain(|i, _| keep.contains(i));
                }
                self.request_tiles(pane)
            }
            HtmlMsg::Laid(generation, result) => self.html_laid(pane, generation, result),
            HtmlMsg::Tile(generation, result) => {
                let Some(r) = self.reader_mut(pane) else {
                    return Task::none();
                };
                if generation != r.html.generation {
                    return Task::none();
                }
                match result {
                    Ok(Some(tile)) => {
                        r.html.pending.remove(&tile.index);
                        let handle = Handle::from_rgba(tile.width, tile.height, tile.rgba.clone());
                        r.html.tiles.insert(tile.index, handle);
                    }
                    Ok(None) => {}
                    Err(e) => {
                        r.html.pending.clear();
                        r.html.error = Some(e);
                    }
                }
                // Während die Kachel unterwegs war, hat sich die Auswahl geändert: neu zeichnen.
                if r.html.dirty.is_empty() {
                    Task::none()
                } else {
                    self.request_tiles(pane)
                }
            }
            HtmlMsg::Pick(pick) => self.html_pick(pane, pick),
            HtmlMsg::Selected(generation, result) => self.html_selected(pane, generation, result),
            HtmlMsg::Pointer(point) => match (point, self.html_doc(pane)) {
                (Some(p), Some((generation, doc))) => {
                    let renderer = self.html.clone();
                    Task::perform(
                        engines::blocking(move || Ok(renderer.link_at(doc, p.x, p.y))),
                        move |link: Result<Option<String>, String>| {
                            Message::Html(pane, HtmlMsg::Hover(generation, link.ok().flatten()))
                        },
                    )
                }
                _ => {
                    if let Some(r) = self.reader_mut(pane) {
                        r.hover = None;
                    }
                    Task::none()
                }
            },
            HtmlMsg::Hover(generation, link) => {
                if let Some(r) = self.reader_mut(pane)
                    && r.html.generation == generation
                {
                    r.hover = link;
                }
                Task::none()
            }
            HtmlMsg::Click(p) => {
                let Some((_, doc)) = self.html_doc(pane) else {
                    return Task::none();
                };
                let renderer = self.html.clone();
                Task::perform(
                    engines::blocking(move || Ok(renderer.link_at(doc, p.x, p.y))),
                    |link: Result<Option<String>, String>| match link.ok().flatten() {
                        Some(url) => Message::OpenLink(url),
                        None => Message::Noop,
                    },
                )
            }
            HtmlMsg::Fetched(id, results) => {
                let Some(r) = self.reader_mut(pane) else {
                    return Task::none();
                };
                if r.id != id {
                    return Task::none();
                }
                r.html.fetching = false;
                let fetched = Arc::make_mut(&mut r.html.fetched);
                for (url, body) in results {
                    match body {
                        Some(body) => {
                            fetched.insert(url, body);
                        }
                        None => {
                            r.html.failed.insert(url);
                        }
                    }
                }
                self.html_layout(pane)
            }
            HtmlMsg::Release(release) => self.release_external(pane, release),
            HtmlMsg::Format(format) => {
                let Some(r) = self.reader_mut(pane) else {
                    return Task::none();
                };
                r.menu = false;
                r.files = false;
                if r.format == format {
                    return Task::none();
                }
                r.format = format;
                r.hover = None;
                if format == Format::Html && r.html.layout.is_none() {
                    self.html_layout(pane)
                } else {
                    Task::none()
                }
            }
        }
    }

    /// Generation und Dokument der angezeigten HTML-Fassung.
    fn html_doc(&self, pane: Pane) -> Option<(u64, franko_html::DocId)> {
        let r = self.reader(pane)?;
        let layout = r.html.layout.as_ref()?;
        Some((r.html.generation, layout.doc))
    }

    fn html_laid(
        &mut self,
        pane: Pane,
        generation: u64,
        result: Result<Layout, String>,
    ) -> Task<Message> {
        let renderer = self.html.clone();
        let Some(r) = self.reader_mut(pane) else {
            if let Ok(layout) = result {
                renderer.release(layout.doc);
            }
            return Task::none();
        };
        if generation != r.html.generation {
            if let Ok(layout) = result {
                renderer.release(layout.doc);
            }
            return Task::none();
        }
        match result {
            Err(e) => {
                r.html.error = Some(e);
                return Task::none();
            }
            Ok(layout) => {
                r.html.guard = Some(Arc::new(DocGuard::new(renderer, layout.doc)));
                r.html.layout = Some(layout);
                r.html.tiles.clear();
                r.html.pending.clear();
                r.html.error = None;
                // Neues Dokument, keine Auswahl.
                r.html.selected = None;
                r.html.selecting = false;
                r.html.select_busy = false;
                r.html.select_queue.clear();
                r.html.dirty.clear();
            }
        }
        Task::batch([self.request_tiles(pane), self.fetch_external(pane)])
    }

    /// Fordert sichtbare Kacheln an, die weder da noch unterwegs sind.
    fn request_tiles(&mut self, pane: Pane) -> Task<Message> {
        let renderer = self.html.clone();
        let Some(r) = self.reader_mut(pane) else {
            return Task::none();
        };
        let Some(layout) = r.html.layout.as_ref() else {
            return Task::none();
        };
        let count = layout.tiles();
        if count == 0 {
            return Task::none();
        }
        let doc = layout.doc;
        let generation = r.html.generation;
        let (first, last) = r.html.range.unwrap_or((0, 1));
        let mut tasks = Vec::new();
        for index in first..=last.min(count - 1) {
            let current = r.html.tiles.contains_key(&index) && !r.html.dirty.contains(&index);
            if current || !r.html.pending.insert(index) {
                continue;
            }
            r.html.dirty.remove(&index);
            let renderer = renderer.clone();
            tasks.push(Task::perform(
                engines::blocking(move || {
                    renderer
                        .tile(doc, index)
                        .map(|t| t.map(Arc::new))
                        .map_err(|e| e.to_string())
                }),
                move |result| Message::Html(pane, HtmlMsg::Tile(generation, result)),
            ));
        }
        Task::batch(tasks)
    }

    /// Geste der Textauswahl: an den Render-Thread, Kopieren, Menü „Kopieren“.
    fn html_pick(&mut self, pane: Pane, pick: Pick) -> Task<Message> {
        let Some(r) = self.reader_mut(pane) else {
            return Task::none();
        };
        match pick {
            Pick::Select(op) => {
                r.html.selecting = !matches!(op, Select::All | Select::Clear);
                // Beim Ziehen zählt nur die letzte Stelle.
                if matches!(op, Select::Extend(..))
                    && matches!(r.html.select_queue.back(), Some(Select::Extend(..)))
                {
                    r.html.select_queue.pop_back();
                }
                r.html.select_queue.push_back(op);
                self.html_select_next(pane)
            }
            Pick::Done => {
                r.html.selecting = false;
                match (
                    &r.html.selected,
                    r.html.select_busy || !r.html.select_queue.is_empty(),
                ) {
                    (Some(text), false) => super::copy_primary(text.clone()),
                    _ => Task::none(),
                }
            }
            Pick::Copy => match r.html.selected.clone() {
                Some(text) => self.update(Message::Copy(text)),
                None => Task::none(),
            },
            Pick::Menu(at) => {
                let mail = r.id;
                if let Some(text) = r.html.selected.clone() {
                    self.text_menu = Some(TextMenu {
                        pane,
                        mail,
                        part: Part::Html,
                        at,
                        text,
                    });
                }
                Task::none()
            }
        }
    }

    /// Schickt den nächsten wartenden Auswahl-Auftrag, wenn keiner unterwegs ist.
    fn html_select_next(&mut self, pane: Pane) -> Task<Message> {
        let renderer = self.html.clone();
        let doc = self.html_doc(pane);
        let Some(r) = self.reader_mut(pane) else {
            return Task::none();
        };
        let Some((generation, doc)) = doc else {
            r.html.select_queue.clear();
            return Task::none();
        };
        if r.html.select_busy {
            return Task::none();
        }
        let Some(op) = r.html.select_queue.pop_front() else {
            return Task::none();
        };
        r.html.select_busy = true;
        Task::perform(
            engines::blocking(move || renderer.select(doc, op).map_err(|e| e.to_string())),
            move |result| Message::Html(pane, HtmlMsg::Selected(generation, result)),
        )
    }

    /// Auswahl geändert: Text merken, betroffene Kacheln neu zeichnen, weiter mit dem nächsten
    /// Auftrag; ist die Auswahl fertig, unter Linux in die Primärauswahl.
    fn html_selected(
        &mut self,
        pane: Pane,
        generation: u64,
        result: Result<Selected, String>,
    ) -> Task<Message> {
        let Some(r) = self.reader_mut(pane) else {
            return Task::none();
        };
        if r.html.generation != generation {
            return Task::none();
        }
        r.html.select_busy = false;
        match result {
            Ok(selected) => {
                r.html.selected = selected.text;
                let count = r.html.layout.as_ref().map_or(0, Layout::tiles);
                if let (Some((top, bottom)), Some(last)) = (selected.changed, count.checked_sub(1))
                {
                    let first = (top.max(0.0) / TILE_HEIGHT).floor() as u32;
                    let end = ((bottom.max(0.0) / TILE_HEIGHT).floor() as u32).min(last);
                    for index in first..=end {
                        if r.html.tiles.contains_key(&index) || r.html.pending.contains(&index) {
                            r.html.dirty.insert(index);
                        }
                    }
                }
            }
            Err(e) => {
                tracing::debug!(error = %e, "Auswahl in der HTML-Fassung fehlgeschlagen");
                r.html.selected = None;
                r.html.select_queue.clear();
            }
        }
        let done = !r.html.selecting && r.html.select_queue.is_empty();
        let primary = match (&r.html.selected, done) {
            (Some(text), true) => super::copy_primary(text.clone()),
            _ => Task::none(),
        };
        Task::batch([
            self.html_select_next(pane),
            self.request_tiles(pane),
            primary,
        ])
    }

    /// Lädt fehlende externe Inhalte, wenn sie geladen werden dürfen.
    fn fetch_external(&mut self, pane: Pane) -> Task<Message> {
        let Some(fetcher) = self.fetcher.clone() else {
            return Task::none();
        };
        let Some(r) = self.reader_mut(pane) else {
            return Task::none();
        };
        if !r.html.allowed || r.html.fetching || r.html.rounds >= MAX_FETCH_ROUNDS {
            return Task::none();
        }
        let mut missing = r.html.missing();
        if missing.is_empty() {
            return Task::none();
        }
        missing.truncate(MAX_EXTERNAL);
        r.html.fetching = true;
        r.html.rounds += 1;
        let id = r.id;
        Task::perform(
            async move {
                iced::futures::stream::iter(missing)
                    .map(|url| {
                        let fetcher = fetcher.clone();
                        async move {
                            let body = match fetcher.get(&url).await {
                                Ok(body) => Some(body),
                                Err(e) => {
                                    tracing::debug!(error = %e, "externer Inhalt nicht geladen");
                                    None
                                }
                            };
                            (url, body)
                        }
                    })
                    .buffer_unordered(PARALLEL)
                    .collect::<Vec<_>>()
                    .await
            },
            move |results| Message::Html(pane, HtmlMsg::Fetched(id, results)),
        )
    }

    /// „Einmal laden“, „Immer für diesen Absender“, „Immer für diese Domain“.
    fn release_external(&mut self, pane: Pane, release: Release) -> Task<Message> {
        let sender = self
            .reader(pane)
            .and_then(|r| r.loaded().cloned())
            .and_then(|l| sender_of(&l));
        let changed = match (release, sender.as_deref()) {
            (Release::Once, _) => false,
            (Release::Sender, Some(s)) => self.settings.reading.approved.add_sender(s),
            (Release::Domain, Some(s)) => self.settings.reading.approved.add_domain_of(s),
            (_, None) => false,
        };
        if changed {
            self.save_settings();
        }
        let Some(r) = self.reader_mut(pane) else {
            return Task::none();
        };
        r.html.allowed = true;
        r.html.rounds = 0;
        self.fetch_external(pane)
    }
}

/// Absenderadresse einer Mail.
fn sender_of(l: &Loaded) -> Option<String> {
    l.mail.from.first().and_then(|f| f.email.clone())
}
