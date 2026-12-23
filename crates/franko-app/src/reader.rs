//! Lesen (M04): was die Liste zeigt, die geöffnete Mail und das Speichern von Anhängen.
//!
//! Die Liste hält nur die IDs aller Mails der Ansicht und die Zeilen des sichtbaren Bereichs;
//! beides kommt aus dem Cache, gelesen in Hintergrund-Tasks.

use crate::crypto::{Crypt, Opener};
use franko_crypto::CryptoKind;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use franko_core::i18n::{Lang, current, tr};
use franko_mime::{Attachment, Line, ParsedMail};
use franko_store::{FolderId, ListQuery, MessageSummary, Store};

use crate::folders::Role;
use crate::ui::virtual_list;

/// Was in der Liste steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Gemeinsame Ansicht einer Rolle über alle Konten (z. B. Posteingang).
    Shared(Role),
    /// Ein Ordner eines Kontos.
    Folder(FolderId),
    /// Eine Rolle eines Kontos (Index in den Konten) mit allen ihren Quellordnern.
    Role(usize, Role),
}

impl Default for Source {
    fn default() -> Self {
        Self::Shared(Role::Inbox)
    }
}

/// Schnellfilter über der Liste.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    Unread,
    Flagged,
    Attachments,
}

/// Eine Konversation in der Liste (M06).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadEntry {
    /// Schlüssel der Zeile: negativ (`-` kleinste Mail-ID), damit er nie mit einer Mail-ID
    /// zusammenfällt.
    pub key: i64,
    /// Mails, älteste zuerst – einschließlich eigener Antworten aus Gesendet.
    pub members: Vec<i64>,
    /// Davon eigene Antworten aus Gesendet (nur angezeigt, Aktionen wirken nicht auf sie).
    pub own: BTreeSet<i64>,
    pub subject: String,
    /// Beteiligte in der Reihenfolge ihres ersten Auftretens („ich“ für eigene Antworten).
    pub participants: Vec<String>,
    /// Ungelesene Mails (ohne eigene Antworten).
    pub unread: usize,
    /// Datum der neuesten Mail.
    pub latest: Option<i64>,
    pub flagged: bool,
    pub attachments: bool,
    /// Ordner der neuesten Mail der Ansicht (Kontostreifen).
    pub folder: FolderId,
}

impl ThreadEntry {
    /// Mails, auf die Aktionen wirken: alle außer eigenen Antworten aus Gesendet.
    pub fn targets(&self) -> impl Iterator<Item = i64> + '_ {
        self.members
            .iter()
            .copied()
            .filter(|id| !self.own.contains(id))
    }

    /// Betreff und Beteiligte sind geladen.
    pub fn titled(&self) -> bool {
        !self.participants.is_empty()
    }

    /// Beschriftet die Konversation mit Betreff und Absendern ihrer Mails.
    fn set_title(&mut self, mails: Vec<(i64, String, String)>) {
        self.subject.clear();
        self.participants.clear();
        for (id, subject, from) in mails {
            if self.subject.is_empty() && !subject.trim().is_empty() {
                self.subject = subject;
            }
            let name = if self.own.contains(&id) {
                tr(ME).to_owned()
            } else if from.is_empty() {
                tr("(unbekannt)").to_owned()
            } else {
                from
            };
            if !self.participants.contains(&name) {
                self.participants.push(name);
            }
        }
        // Mails inzwischen fort: trotzdem beschriftet, sonst fragte die Liste endlos nach.
        if self.participants.is_empty() {
            self.participants.push(tr("(unbekannt)").to_owned());
        }
    }

    /// Neueste Mail der Ansicht (ohne eigene Antworten).
    pub fn newest(&self) -> Option<i64> {
        self.targets().last()
    }
}

/// Ist dieser Listenschlüssel eine Konversation?
pub fn is_thread(key: i64) -> bool {
    key < 0
}

/// Konversationen einer Ansicht.
#[derive(Debug, Clone, Default)]
pub struct Threads {
    pub entries: HashMap<i64, ThreadEntry>,
    /// Mail → Schlüssel ihrer Konversation (nur Konversationen mit mehreren Mails).
    pub of: HashMap<i64, i64>,
}

impl Threads {
    fn set_titles(&mut self, titles: Titles) {
        for (key, mails) in titles {
            if let Some(entry) = self.entries.get_mut(&key) {
                entry.set_title(mails);
            }
        }
    }
}

/// „ich“ in der Liste der Beteiligten.
pub const ME: &str = "ich";

/// Zustand der Nachrichtenliste.
#[derive(Debug, Default)]
pub struct ListState {
    pub source: Source,
    pub query: ListQuery,
    /// Ordner, aus denen die IDs stammen.
    pub folders: Vec<FolderId>,
    /// Gesendet-Ordner, deren Mails als eigene Antworten in Konversationen stehen.
    pub own: Vec<FolderId>,
    /// Alle Zeilen der Ansicht in Listenreihenfolge: Mail-IDs, Konversationen (negativ) und
    /// darunter die Mails aufgeklappter Konversationen.
    pub ids: Arc<Vec<i64>>,
    /// Zeilen der obersten Ebene (Mails und Konversationen).
    pub order: Arc<Vec<i64>>,
    pub threads: Arc<Threads>,
    /// Aufgeklappte Konversationen.
    pub expanded: std::collections::HashSet<i64>,
    /// Präfixsummen der Zeilenhöhen zu `ids` (leer: alle Zeilen gleich hoch).
    pub offsets: Arc<Vec<f32>>,
    /// Zahl der Mails in der Ansicht (ohne eigene Antworten).
    pub count: usize,
    /// Zeilen des sichtbaren Bereichs (und was zuletzt sichtbar war).
    pub rows: HashMap<i64, MessageSummary>,
    /// Scrollversatz und sichtbare Höhe in px.
    pub offset: f32,
    pub height: f32,
    pub selected: Option<i64>,
    /// Mehrfachauswahl (M08): Zeilen zusätzlich zur `selected` (Strg+Klick, Shift+Klick, Strg+A).
    /// Leer heißt: nur `selected`.
    pub marked: std::collections::BTreeSet<i64>,
    /// Ausgangspunkt für Shift+Klick und Shift+Pfeil.
    pub anchor: Option<i64>,
    /// Zählt Neuladungen hoch; ältere Ergebnisse werden verworfen.
    pub generation: u64,
    /// Zählt angekommene Ladevorgänge (eine lokale Änderung, die währenddessen geschrieben wurde,
    /// braucht danach einen frischen Stand).
    pub loads: u64,
    /// IDs sind geladen (sonst „wird geladen“ statt „Keine Nachrichten“).
    pub loaded: bool,
    pub loading: bool,
    /// Während des Ladens hat sich etwas geändert: danach noch einmal laden.
    pub stale: bool,
    pub rows_pending: bool,
    /// Suche: Treffer, die nur die Server-Suche gefunden hat (gekennzeichnet).
    pub server: Arc<std::collections::HashSet<i64>>,
    /// Mails, die eine Aktion gerade aus der Ansicht nimmt (Löschen, Archiv, Spam, Verschieben):
    /// Sie verschwinden sofort, nicht erst, wenn der Cache die Aktion bestätigt hat, und bleiben
    /// auch aus Ladevorgängen weg, die vorher losgingen (bis [`ListState::unhide`]).
    pub hidden: std::collections::HashSet<i64>,
}

/// Ansicht der Liste vor einer Suche (M09): Esc stellt sie samt Auswahl und Scrollstand wieder
/// her, ohne auf das Neuladen zu warten.
#[derive(Debug, Clone)]
pub struct ListSnapshot {
    pub source: Source,
    pub query: ListQuery,
    folders: Vec<FolderId>,
    own: Vec<FolderId>,
    ids: Arc<Vec<i64>>,
    order: Arc<Vec<i64>>,
    threads: Arc<Threads>,
    expanded: std::collections::HashSet<i64>,
    offsets: Arc<Vec<f32>>,
    count: usize,
    rows: HashMap<i64, MessageSummary>,
    pub offset: f32,
    pub selected: Option<i64>,
    pub marked: BTreeSet<i64>,
    anchor: Option<i64>,
}

/// Höchstens so viele Zeilen bleiben im Speicher.
const MAX_ROWS: usize = 2_000;

impl ListState {
    /// Zu zeichnende Zeilen.
    pub fn range(&self, row_height: f32) -> Range<usize> {
        if self.has_offsets() {
            return virtual_list::visible_at(
                &self.offsets,
                self.offset,
                self.height,
                virtual_list::BUFFER,
            );
        }
        virtual_list::visible(
            self.ids.len(),
            row_height,
            self.offset,
            self.height,
            virtual_list::BUFFER,
        )
    }

    pub fn has_offsets(&self) -> bool {
        self.offsets.len() == self.ids.len() + 1
    }

    /// Gesamthöhe der Liste.
    pub fn total_height(&self, row_height: f32) -> f32 {
        if self.has_offsets() {
            self.offsets.last().copied().unwrap_or(0.0)
        } else {
            self.ids.len() as f32 * row_height
        }
    }

    /// Neuer Versatz, damit Zeile `index` sichtbar ist.
    pub fn scroll_to_show(&self, index: usize, row_height: f32) -> Option<f32> {
        if self.has_offsets() {
            virtual_list::show_at(&self.offsets, index, self.offset, self.height)
        } else {
            virtual_list::scroll_to_show(index, row_height, self.offset, self.height)
        }
    }

    /// Übernimmt eine neu geladene Ansicht (Konversationen bleiben auf- bzw. zugeklappt).
    pub fn set_page(&mut self, page: &ListPage, row_height: f32, member_height: f32) {
        self.order = page.ids.clone();
        self.threads = page.threads.clone();
        self.count = page.count;
        self.server = page.server.clone();
        self.drop_hidden();
        let threads = &self.threads;
        self.expanded.retain(|k| threads.entries.contains_key(k));
        self.flatten(row_height, member_height);
    }

    /// Nimmt Mails sofort aus der Ansicht, während eine Aktion sie verschiebt oder löscht.
    pub fn hide(
        &mut self,
        mails: impl IntoIterator<Item = i64>,
        row_height: f32,
        member_height: f32,
    ) {
        self.hidden.extend(mails);
        self.drop_hidden();
        self.flatten(row_height, member_height);
        self.prune_selection();
        let max = (self.total_height(row_height) - self.height).max(0.0);
        self.offset = self.offset.min(max);
    }

    /// Die Aktion ist geschrieben: Was ab jetzt geladen wird, gilt wieder (Rückgängig bringt
    /// die Mails so zurück).
    pub fn unhide(&mut self) {
        self.hidden.clear();
    }

    /// Nimmt ausgeblendete Mails aus `order` und den Konversationen; Konversationen, deren Mails
    /// alle ausgeblendet sind, verschwinden ganz.
    fn drop_hidden(&mut self) {
        if self.hidden.is_empty() {
            return;
        }
        let hidden = &self.hidden;
        let mut gone = 0;
        let mut empty = std::collections::HashSet::new();
        let threads = Arc::make_mut(&mut self.threads);
        for (key, entry) in &mut threads.entries {
            let before = entry.targets().count();
            entry.members.retain(|id| !hidden.contains(id));
            let after = entry.targets().count();
            gone += before - after;
            if after == 0 {
                empty.insert(*key);
            }
        }
        threads.entries.retain(|key, _| !empty.contains(key));
        threads
            .of
            .retain(|id, key| !hidden.contains(id) && !empty.contains(key));
        Arc::make_mut(&mut self.order).retain(|key| {
            if is_thread(*key) {
                !empty.contains(key)
            } else if hidden.contains(key) {
                gone += 1;
                false
            } else {
                true
            }
        });
        self.expanded.retain(|key| !empty.contains(key));
        self.count = self.count.saturating_sub(gone);
    }

    /// Baut `ids` und `offsets` aus `order` und den aufgeklappten Konversationen.
    pub fn flatten(&mut self, row_height: f32, member_height: f32) {
        let mut ids = Vec::with_capacity(self.order.len());
        let mut heights = Vec::with_capacity(self.order.len());
        for key in self.order.iter() {
            ids.push(*key);
            heights.push(row_height);
            if self.expanded.contains(key)
                && let Some(entry) = self.threads.entries.get(key)
            {
                for id in &entry.members {
                    ids.push(*id);
                    heights.push(member_height);
                }
            }
        }
        self.ids = Arc::new(ids);
        self.offsets = Arc::new(virtual_list::offsets(heights));
    }

    /// Konversation, zu der diese Zeile als aufgeklappte Mail gehört.
    pub fn parent_of(&self, id: i64) -> Option<i64> {
        self.threads
            .of
            .get(&id)
            .copied()
            .filter(|k| self.expanded.contains(k))
    }

    /// Zeilen im Bereich (großzügig erweitert), die noch fehlen.
    pub fn missing(&self, row_height: f32) -> Wanted {
        let range = self.range(row_height);
        let start = range.start.saturating_sub(32);
        let end = (range.end + 32).min(self.ids.len());
        let mut wanted = Wanted::of(&self.ids[start..end], &self.threads);
        if wanted.mails.iter().all(|id| self.rows.contains_key(id)) {
            wanted.mails.clear();
        }
        wanted
    }

    /// Übernimmt nachgeladene Beschriftungen von Konversationen.
    pub fn add_titles(&mut self, titles: Titles) {
        if !titles.is_empty() {
            Arc::make_mut(&mut self.threads).set_titles(titles);
        }
    }

    pub fn index_of(&self, id: i64) -> Option<usize> {
        self.ids.iter().position(|i| *i == id)
    }

    /// Ausgewählte Zeilen in Listenreihenfolge (Mails und Konversationen).
    pub fn selection(&self) -> Vec<i64> {
        if self.marked.is_empty() {
            return self.selected.into_iter().collect();
        }
        self.ids
            .iter()
            .copied()
            .filter(|id| self.marked.contains(id))
            .collect()
    }

    pub fn is_selected(&self, key: i64) -> bool {
        self.selected == Some(key) || self.marked.contains(&key)
    }

    /// Mehr als eine Zeile ausgewählt?
    pub fn multiple(&self) -> bool {
        self.marked.len() > 1
    }

    /// Eine Zeile allein auswählen.
    pub fn select_single(&mut self, key: i64) {
        self.selected = Some(key);
        self.marked.clear();
        self.anchor = Some(key);
    }

    /// Strg+Klick: Zeile dazu oder weg. Die zuletzt dazugenommene Zeile steht in der Vorschau.
    pub fn toggle_marked(&mut self, key: i64) {
        let mut set: std::collections::BTreeSet<i64> = if self.marked.is_empty() {
            self.selected.into_iter().collect()
        } else {
            std::mem::take(&mut self.marked)
        };
        if set.remove(&key) {
            if self.selected == Some(key) {
                self.selected = self.ids.iter().rev().find(|id| set.contains(id)).copied();
            }
        } else {
            set.insert(key);
            self.selected = Some(key);
        }
        self.anchor = Some(key);
        if set.len() > 1 {
            self.marked = set;
        } else {
            self.selected = set.first().copied();
        }
    }

    /// Shift+Klick bzw. Shift+Pfeil: Bereich vom Ausgangspunkt bis `key`.
    pub fn select_range(&mut self, key: i64) {
        let anchor = self.anchor.or(self.selected).unwrap_or(key);
        let (Some(a), Some(b)) = (self.index_of(anchor), self.index_of(key)) else {
            self.select_single(key);
            return;
        };
        let (from, to) = if a <= b { (a, b) } else { (b, a) };
        self.marked = self.ids[from..=to].iter().copied().collect();
        self.selected = Some(key);
        self.anchor = Some(anchor);
        if self.marked.len() <= 1 {
            self.marked.clear();
        }
    }

    /// Strg+A: alles.
    pub fn select_all(&mut self) {
        self.marked = self.ids.iter().copied().collect();
        if self.selected.is_none() {
            self.selected = self.ids.first().copied();
        }
        if self.marked.len() <= 1 {
            self.marked.clear();
        }
    }

    /// Nach dem Neuladen: verschwundene Zeilen aus der Auswahl nehmen.
    pub fn prune_selection(&mut self) {
        let ids: std::collections::HashSet<i64> = self.ids.iter().copied().collect();
        self.marked.retain(|k| ids.contains(k));
        if self.marked.len() <= 1 {
            self.marked.clear();
        }
    }

    /// Mail-IDs hinter einer Auswahl: Konversationen stehen für ihre Mails in dieser Ansicht
    /// (ohne eigene Antworten aus Gesendet); doppelte fallen weg.
    pub fn mails_of(&self, keys: &[i64]) -> Vec<i64> {
        let mut out = Vec::new();
        for key in keys {
            if is_thread(*key) {
                if let Some(entry) = self.threads.entries.get(key) {
                    out.extend(entry.targets());
                }
            } else {
                out.push(*key);
            }
        }
        let mut seen = std::collections::HashSet::new();
        out.retain(|id| seen.insert(*id));
        out
    }

    /// Nachbar der Auswahl (`delta` Zeilen weiter), am Rand begrenzt; ohne Auswahl die erste
    /// bzw. letzte Zeile.
    pub fn neighbour(&self, delta: isize) -> Option<i64> {
        if self.ids.is_empty() {
            return None;
        }
        let last = self.ids.len() - 1;
        let index = match self.selected.and_then(|id| self.index_of(id)) {
            Some(i) => i.saturating_add_signed(delta).min(last),
            None if delta >= 0 => 0,
            None => last,
        };
        self.ids.get(index).copied()
    }

    /// Übernimmt geladene Zeilen und vergisst weit entfernte, wenn es zu viele werden.
    pub fn add_rows(&mut self, rows: Vec<MessageSummary>, row_height: f32) {
        for row in rows {
            self.rows.insert(row.id, row);
        }
        if self.rows.len() > MAX_ROWS {
            let range = self.range(row_height);
            let start = range.start.saturating_sub(MAX_ROWS / 4);
            let end = (range.end + MAX_ROWS / 4).min(self.ids.len());
            let keep: std::collections::HashSet<i64> =
                self.ids[start..end].iter().copied().collect();
            let selected = self.selected;
            self.rows
                .retain(|id, _| keep.contains(id) || Some(*id) == selected);
        }
    }

    /// Merkt sich die Ansicht (vor einer Suche).
    pub fn snapshot(&self) -> ListSnapshot {
        ListSnapshot {
            source: self.source,
            query: self.query,
            folders: self.folders.clone(),
            own: self.own.clone(),
            ids: self.ids.clone(),
            order: self.order.clone(),
            threads: self.threads.clone(),
            expanded: self.expanded.clone(),
            offsets: self.offsets.clone(),
            count: self.count,
            rows: self.rows.clone(),
            offset: self.offset,
            selected: self.selected,
            marked: self.marked.clone(),
            anchor: self.anchor,
        }
    }

    /// Stellt eine gemerkte Ansicht wieder her (Neuladen bringt sie danach auf den neuesten Stand).
    pub fn restore(&mut self, s: ListSnapshot) {
        self.source = s.source;
        self.query = s.query;
        self.folders = s.folders;
        self.own = s.own;
        self.ids = s.ids;
        self.order = s.order;
        self.threads = s.threads;
        self.expanded = s.expanded;
        self.offsets = s.offsets;
        self.count = s.count;
        self.rows = s.rows;
        self.offset = s.offset;
        self.selected = s.selected;
        self.marked = s.marked;
        self.anchor = s.anchor;
        self.server = Arc::default();
        self.loaded = true;
    }

    /// Schaltet einen Schnellfilter um.
    pub fn toggle(&mut self, filter: Filter) {
        let q = &mut self.query;
        match filter {
            Filter::Unread => q.unread = !q.unread,
            Filter::Flagged => q.flagged = !q.flagged,
            Filter::Attachments => q.attachments = !q.attachments,
        }
    }

    pub fn has_filter(&self) -> bool {
        self.query.unread || self.query.flagged || self.query.attachments
    }
}

/// Ergebnis eines Listen-Ladevorgangs.
#[derive(Debug, Clone)]
pub struct ListPage {
    /// Zeilen der obersten Ebene (Mails, Konversationen als negative Schlüssel).
    pub ids: Arc<Vec<i64>>,
    pub rows: Vec<MessageSummary>,
    pub threads: Arc<Threads>,
    /// Zahl der Mails in der Ansicht.
    pub count: usize,
    /// Suche: Treffer, die nur die Server-Suche gefunden hat.
    pub server: Arc<std::collections::HashSet<i64>>,
}

/// Lädt die IDs einer Ansicht und die Zeilen rund um `around` (Index der Auswahl bzw. erste
/// sichtbare Zeile).
pub fn load_list(
    store: &Store,
    folders: &[FolderId],
    query: ListQuery,
    window: Range<usize>,
) -> Result<ListPage, String> {
    let ids = store
        .message_ids(folders, query)
        .map_err(|e| e.to_string())?;
    let start = window.start.min(ids.len());
    let end = window.end.min(ids.len()).max(start);
    let rows = store
        .summaries(&ids[start..end])
        .map_err(|e| e.to_string())?;
    Ok(ListPage {
        count: ids.len(),
        ids: Arc::new(ids),
        rows,
        threads: Arc::default(),
        server: Arc::default(),
    })
}

/// Suchergebnis (M09): lokale Treffer und die der Server-Suche (`server`, Mail-IDs), flach in
/// der Sortierung der Liste.
pub fn load_search(
    store: &Store,
    folders: &[FolderId],
    search: &franko_store::search::Query,
    query: ListQuery,
    server: &[i64],
    window: Range<usize>,
) -> Result<ListPage, String> {
    let err = |e: franko_store::StoreError| e.to_string();
    let local = store.search(folders, search, query).map_err(err)?;
    let (ids, only_server) = if server.is_empty() {
        (local, Default::default())
    } else {
        let all = store
            .search_including(folders, search, query, server)
            .map_err(err)?;
        let local: std::collections::HashSet<i64> = local.into_iter().collect();
        let only: std::collections::HashSet<i64> = all
            .iter()
            .copied()
            .filter(|id| !local.contains(id))
            .collect();
        (all, only)
    };
    let start = window.start.min(ids.len());
    let end = window.end.min(ids.len()).max(start);
    let rows = store.summaries(&ids[start..end]).map_err(err)?;
    Ok(ListPage {
        count: ids.len(),
        ids: Arc::new(ids),
        rows,
        threads: Arc::default(),
        server: Arc::new(only_server),
    })
}

/// Wie [`load_list`], aber zu Konversationen zusammengefasst. `own`: Gesendet-Ordner, deren
/// Mails als eigene Antworten in die Konversationen kommen (leer = keine).
pub fn load_threaded(
    store: &Store,
    folders: &[FolderId],
    own: &[FolderId],
    query: ListQuery,
    window: Range<usize>,
) -> Result<ListPage, String> {
    let ids = store
        .message_ids(folders, query)
        .map_err(|e| e.to_string())?;
    let count = ids.len();
    let mut all: Vec<FolderId> = folders.to_vec();
    let own: Vec<FolderId> = own
        .iter()
        .copied()
        .filter(|f| !folders.contains(f))
        .collect();
    all.extend(&own);
    let marks = store.thread_marks(&all).map_err(|e| e.to_string())?;
    let (order, mut threads) = group(&ids, &marks, &own);
    let start = window.start.min(order.len());
    let end = window.end.min(order.len()).max(start);
    let wanted = Wanted::of(&order[start..end], &threads);
    let rows = load_rows(store, &wanted)?;
    threads.set_titles(rows.titles);
    Ok(ListPage {
        ids: Arc::new(order),
        rows: rows.mails,
        threads: Arc::new(threads),
        server: Arc::default(),
        count,
    })
}

/// Zeilen, die noch zu laden sind.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wanted {
    pub mails: Vec<i64>,
    /// Konversationen ohne Beschriftung mit ihren Mails.
    pub threads: Vec<(i64, Vec<i64>)>,
}

impl Wanted {
    fn of(keys: &[i64], threads: &Threads) -> Self {
        Self {
            mails: keys.iter().copied().filter(|k| !is_thread(*k)).collect(),
            threads: keys
                .iter()
                .filter_map(|k| threads.entries.get(k))
                .filter(|e| !e.titled())
                .map(|e| (e.key, e.members.clone()))
                .collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.mails.is_empty() && self.threads.is_empty()
    }
}

/// Betreff und Absender der Mails einer Konversation, in ihrer Reihenfolge.
pub type Titles = Vec<(i64, Vec<(i64, String, String)>)>;

/// Nachgeladene Zeilen.
#[derive(Debug, Clone, Default)]
pub struct Rows {
    pub mails: Vec<MessageSummary>,
    pub titles: Titles,
}

/// Lädt fehlende Zeilen aus dem Cache.
pub fn load_rows(store: &Store, wanted: &Wanted) -> Result<Rows, String> {
    let titles = wanted
        .threads
        .iter()
        .map(|(key, members)| Ok((*key, store.titles(members)?)))
        .collect::<Result<_, franko_store::StoreError>>()
        .map_err(|e| e.to_string())?;
    Ok(Rows {
        mails: store.summaries(&wanted.mails).map_err(|e| e.to_string())?,
        titles,
    })
}

/// Fasst die Mails der Ansicht (`ids`, in Listenreihenfolge) zu Konversationen zusammen. Eine
/// Konversation steht dort, wo ihre erste Mail in `ids` steht; Mails aus `own` (Gesendet) kommen
/// nur in Konversationen, die schon eine Mail der Ansicht haben. Betreff und Beteiligte fehlen
/// noch: Sie kommen mit den sichtbaren Zeilen ([`load_rows`]).
pub fn group(
    ids: &[i64],
    marks: &[franko_store::ThreadMark],
    own: &[FolderId],
) -> (Vec<i64>, Threads) {
    let mails: Vec<_> = marks.iter().map(|m| m.mail).collect();
    let number = franko_core::thread::group(&mails);
    // Mails je Konversation, älteste zuerst, hintereinander in einer Liste.
    let mut sorted: Vec<usize> = (0..marks.len()).collect();
    sorted.sort_unstable_by_key(|i| (number[*i], mails[*i].date, mails[*i].id));
    let mut spans: Vec<Range<usize>> = vec![0..0; marks.len()];
    for (at, i) in sorted.iter().enumerate() {
        let span = &mut spans[number[*i]];
        if span.end == 0 {
            *span = at..at;
        }
        span.end = at + 1;
    }
    let number_of: HashMap<i64, usize> = mails.iter().map(|m| m.id).zip(number).collect();

    let mut order = Vec::with_capacity(ids.len());
    let mut threads = Threads::default();
    let mut done = vec![false; marks.len()];
    for id in ids {
        let Some(&n) = number_of.get(id) else {
            order.push(*id);
            continue;
        };
        if std::mem::replace(&mut done[n], true) {
            continue;
        }
        let members = &sorted[spans[n].clone()];
        if members.len() < 2 {
            order.push(*id);
            continue;
        }
        let list: Vec<i64> = members.iter().map(|i| mails[*i].id).collect();
        let mut entry = ThreadEntry {
            key: -list.iter().copied().min().unwrap_or(*id),
            members: list,
            own: BTreeSet::new(),
            subject: String::new(),
            participants: Vec::new(),
            unread: 0,
            latest: None,
            flagged: false,
            attachments: false,
            folder: FolderId(0),
        };
        for m in members.iter().map(|i| &marks[*i]) {
            if own.contains(&m.folder) {
                entry.own.insert(m.mail.id);
            } else {
                entry.unread += usize::from(!m.seen);
                entry.folder = m.folder;
            }
            entry.latest = entry.latest.max(m.internal_date);
            entry.flagged |= m.flagged;
            entry.attachments |= m.has_attachments;
            threads.of.insert(m.mail.id, entry.key);
        }
        order.push(entry.key);
        threads.entries.insert(entry.key, entry);
    }
    (order, threads)
}

// ------------------------------------------------------------------------------------------------
// Geöffnete Mail

/// Zusammenhängende Zeilen derselben Zitatebene, als Textstücke mit optionalem Linkziel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub depth: u8,
    pub spans: Vec<(String, Option<String>)>,
}

/// Fasst Zeilen zu Blöcken je Zitatebene zusammen.
pub fn blocks(lines: &[Line]) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    for line in lines {
        let start_new = out.last().is_none_or(|b| b.depth != line.depth);
        if start_new {
            out.push(Block {
                depth: line.depth,
                spans: Vec::new(),
            });
        }
        let Some(block) = out.last_mut() else {
            continue;
        };
        if !start_new {
            push_text(&mut block.spans, "\n");
        }
        for seg in franko_mime::segments(&line.text) {
            match seg.link {
                Some(link) => block.spans.push((seg.text.to_owned(), Some(link))),
                None => push_text(&mut block.spans, seg.text),
            }
        }
    }
    // Leere Zeilen am Ende eines Blocks tragen nichts bei.
    for block in &mut out {
        if let Some((text, None)) = block.spans.last_mut() {
            let trimmed = text.trim_end_matches('\n').len();
            text.truncate(trimmed);
        }
    }
    out.retain(|b| b.spans.iter().any(|(t, _)| !t.trim().is_empty()));
    out
}

fn push_text(spans: &mut Vec<(String, Option<String>)>, text: &str) {
    match spans.last_mut() {
        Some((last, None)) => last.push_str(text),
        _ => spans.push((text.to_owned(), None)),
    }
}

/// So viel der Rohmail zeigt die Quelltext-Ansicht; der Rest lässt sich als Datei speichern.
pub const SOURCE_LIMIT: usize = 1 << 20;

/// Rohmail als Text für die Quelltext-Ansicht: unverändert bis auf die Zeilenenden (CRLF → LF);
/// ungültiges UTF-8 wird ersetzt. `true`, wenn gekürzt.
pub fn source_text(raw: &[u8]) -> (String, bool) {
    let cut = raw.len().min(SOURCE_LIMIT);
    let text = String::from_utf8_lossy(&raw[..cut]).replace("\r\n", "\n");
    (text, cut < raw.len())
}

/// Eine geladene, zerlegte Mail.
#[derive(Debug)]
pub struct Loaded {
    pub raw: Vec<u8>,
    pub mail: ParsedMail,
    pub body: Vec<Block>,
    /// Blöcke je eingebetteter Mail (gleiche Reihenfolge wie `mail.embedded`).
    pub embedded: Vec<Vec<Block>>,
    pub source: String,
    pub source_truncated: bool,
    /// Signatur und Verschlüsselung (M12). Bei entschlüsselten Mails stammen `mail`, `body` und
    /// `embedded` aus dem Klartext – nur im Speicher; `raw` und `source` bleiben die Mail, wie
    /// sie am Server liegt.
    pub crypt: Crypt,
    pub crypto_kind: CryptoKind,
    /// Der Absender hat einen OpenPGP-Schlüssel mitgeschickt, der noch nicht übernommen ist
    /// (ADR 0023; Angebote aus Gossip stehen nicht hier).
    pub offer: Option<franko_crypto::Offer>,
    /// Für den Absender gibt es schon einen anderen angenommenen Schlüssel.
    pub offer_changes: bool,
    /// Bestätigungsmail, WKS-Anfrage oder Setup Message zu eigenen Schlüsseln (ADR 0023 §5, §6).
    pub key_mail: Option<crate::crypto::KeyMail>,
}

impl Loaded {
    pub fn new(raw: Vec<u8>) -> Self {
        let mail = franko_mime::parse(&raw);
        Self::with_mail(raw, mail, Crypt::None, CryptoKind::None)
    }

    fn with_mail(raw: Vec<u8>, mail: ParsedMail, crypt: Crypt, crypto_kind: CryptoKind) -> Self {
        let body = blocks(&mail.text);
        let embedded = mail.embedded.iter().map(|e| blocks(&e.mail.text)).collect();
        let (source, source_truncated) = source_text(&raw);
        Self {
            raw,
            mail,
            body,
            embedded,
            source,
            source_truncated,
            crypt,
            crypto_kind,
            offer: None,
            offer_changes: false,
            key_mail: None,
        }
    }

    /// Lädt eine Mail und öffnet signierte bzw. verschlüsselte Inhalte im Speicher (blockierend).
    pub fn open(raw: Vec<u8>, opener: Option<&Opener>) -> Self {
        let kind = franko_crypto::detect(&raw);
        let (plain, crypt) = crate::crypto::open_raw(&raw, opener);
        let mail = match &plain {
            Some(plain) => franko_mime::parse(plain),
            None => franko_mime::parse(&raw),
        };
        let offer = opener.and_then(|o| {
            let sender = mail.from.first()?.email.as_deref()?;
            o.crypto
                .offer_for(sender)
                .filter(|offer| offer.source != franko_crypto::KeySource::Gossip)
        });
        let offer_changes = match (&offer, opener) {
            (Some(offer), Some(o)) => o.crypto.has_accepted(&offer.email),
            _ => false,
        };
        let key_mail = opener.and_then(|o| {
            o.crypto.key_mail(
                &raw,
                plain.as_deref().map(|p| p.as_slice()),
                &mail,
                &o.own_addresses,
                o.secrets.as_deref(),
            )
        });
        Self {
            offer,
            offer_changes,
            key_mail,
            ..Self::with_mail(raw, mail, crypt, kind)
        }
    }

    /// Verschlüsselt und nicht entschlüsselt: Inhalt nicht zeigen.
    pub fn hides_content(&self) -> bool {
        self.crypt.hides_content(self.crypto_kind)
    }

    /// War die Mail verschlüsselt (und ist jetzt entschlüsselt oder gesperrt)?
    pub fn was_encrypted(&self) -> bool {
        self.crypto_kind.is_encrypted()
    }
}

/// Zeile und Inhalt einer Mail aus dem Cache.
#[derive(Debug, Clone)]
pub struct Fetched {
    pub summary: Option<MessageSummary>,
    /// `None`, wenn der Inhalt noch nicht im Cache liegt.
    pub mail: Option<Arc<Loaded>>,
    /// Man hat selbst schon an den Absender geschrieben (Bilder-Regel).
    pub wrote_to_sender: bool,
}

/// Liest und zerlegt eine Mail aus dem Cache. `sent`: Gesendet-Ordner für die Frage, ob man dem
/// Absender schon geschrieben hat (leer = nicht nachsehen).
pub fn fetch(
    store: &Store,
    id: i64,
    sent: &[FolderId],
    opener: Option<&Opener>,
) -> Result<Fetched, String> {
    let summary = store.summary(id).map_err(|e| e.to_string())?;
    let raw = store.body_by_id(id).map_err(|e| e.to_string())?;
    let mail = raw.map(|raw| Arc::new(Loaded::open(raw, opener)));
    let sender = mail
        .as_ref()
        .and_then(|m| m.mail.from.first())
        .and_then(|f| f.email.clone());
    let wrote_to_sender = match sender {
        Some(address) if !sent.is_empty() => {
            store.wrote_to(sent, &address).map_err(|e| e.to_string())?
        }
        _ => false,
    };
    Ok(Fetched {
        summary,
        mail,
        wrote_to_sender,
    })
}

/// Welche Fassung einer Mail zu sehen ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    #[default]
    Text,
    Html,
}

/// HTML-Darstellung einer Mail (M05): Layout im Render-Thread, Kacheln als Bilder, externe
/// Inhalte nach der Bilder-Regel.
#[derive(Debug, Clone, Default)]
pub struct HtmlState {
    /// Zählt Layout-Aufträge; ältere Antworten werden verworfen.
    pub generation: u64,
    pub layout: Option<franko_html::Layout>,
    /// Gibt das Dokument im Render-Thread frei, wenn die Anzeige es nicht mehr braucht.
    pub guard: Option<Arc<DocGuard>>,
    pub tiles: BTreeMap<u32, iced::widget::image::Handle>,
    pub pending: BTreeSet<u32>,
    /// Zuletzt sichtbare Kacheln.
    pub range: Option<(u32, u32)>,
    /// Zuletzt gemeldete Breite der Anzeige.
    pub width: Option<f32>,
    /// Externe Inhalte dürfen geladen werden (Regel oder „Einmal laden“).
    pub allowed: bool,
    /// Geladene externe Inhalte.
    pub fetched: Arc<HashMap<String, Vec<u8>>>,
    /// Externe Adressen, deren Abruf fehlschlug.
    pub failed: BTreeSet<String>,
    pub fetching: bool,
    /// Abrufrunden (Stylesheets können weitere Inhalte nachziehen).
    pub rounds: u8,
    pub error: Option<String>,
    /// Markierter Text (B11).
    pub selected: Option<String>,
    /// Maustaste beim Markieren gedrückt.
    pub selecting: bool,
    /// Ein Auswahl-Auftrag ist beim Render-Thread; weitere warten, Ziehen wird zusammengefasst.
    pub select_busy: bool,
    pub select_queue: std::collections::VecDeque<franko_html::Select>,
    /// Kacheln, deren Bild sich durch die Auswahl geändert hat.
    pub dirty: BTreeSet<u32>,
}

/// Hält ein Dokument im Render-Thread; beim Fallenlassen wird es freigegeben.
pub struct DocGuard {
    renderer: franko_html::Renderer,
    doc: franko_html::DocId,
}

impl DocGuard {
    pub fn new(renderer: franko_html::Renderer, doc: franko_html::DocId) -> Self {
        Self { renderer, doc }
    }
}

impl Drop for DocGuard {
    fn drop(&mut self) {
        self.renderer.release(self.doc);
    }
}

impl std::fmt::Debug for DocGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DocGuard({:?})", self.doc)
    }
}

/// Höchstens so viele Abrufrunden je Mail.
pub const MAX_FETCH_ROUNDS: u8 = 3;

impl HtmlState {
    /// Externe Inhalte sind blockiert (Hinweisleiste zeigen).
    pub fn blocked(&self) -> bool {
        !self.allowed && self.layout.as_ref().is_some_and(|l| !l.external.is_empty())
    }

    /// Externe Adressen, die angefordert, aber weder geladen noch fehlgeschlagen sind.
    pub fn missing(&self) -> Vec<String> {
        self.layout
            .as_ref()
            .map(|l| {
                l.external
                    .iter()
                    .filter(|u| !self.fetched.contains_key(*u) && !self.failed.contains(*u))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// Content-ID ohne spitze Klammern.
pub fn bare_cid(id: &str) -> &str {
    id.trim().trim_start_matches('<').trim_end_matches('>')
}

/// Inhalte für die HTML-Engine: `cid:`-Teile aus der Mail, geladene externe Inhalte.
pub struct MailResources {
    pub mail: Arc<Loaded>,
    pub fetched: Arc<HashMap<String, Vec<u8>>>,
}

impl franko_html::Resources for MailResources {
    fn cid(&self, id: &str) -> Option<Vec<u8>> {
        let id = bare_cid(id);
        let parts = &self.mail.mail.attachments;
        parts
            .iter()
            .find(|a| a.content_id.as_deref().map(bare_cid) == Some(id))
            .or_else(|| {
                parts.iter().find(|a| {
                    a.content_id
                        .as_deref()
                        .is_some_and(|c| bare_cid(c).eq_ignore_ascii_case(id))
                })
            })
            .map(|a| a.data.clone())
    }

    fn external(&self, url: &str) -> Option<Vec<u8>> {
        self.fetched.get(url).cloned()
    }
}

impl Loaded {
    /// Ist dieser Anhang ein Bild, das die HTML-Fassung über `cid:` einbindet?
    pub fn is_embedded_image(&self, index: usize) -> bool {
        let (Some(html), Some(a)) = (self.mail.html.as_deref(), self.mail.attachments.get(index))
        else {
            return false;
        };
        a.content_id
            .as_deref()
            .map(bare_cid)
            .is_some_and(|id| !id.is_empty() && html.contains(&format!("cid:{id}")))
    }
}

/// Vorschau eines Bild-Anhangs in der Anhangleiste, logische Pixel.
pub const THUMB_SIZE: (f32, f32) = (132.0, 84.0);

/// Bekommt dieser Anhang eine Vorschau?
pub fn has_thumbnail(a: &franko_mime::Attachment) -> bool {
    matches!(
        a.mime.as_str(),
        "image/png" | "image/jpeg" | "image/jpg" | "image/gif" | "image/webp" | "image/bmp"
    )
}

/// Vorschauen der Bild-Anhänge in Gerätepixeln (blockierend). Was sich nicht lesen lässt, fehlt.
pub fn thumbnails(mail: &Loaded, scale: f32) -> Vec<(usize, iced::widget::image::Handle)> {
    let px = |v: f32| (v * scale).round() as u32;
    mail.mail
        .attachments
        .iter()
        .enumerate()
        .filter(|(i, a)| has_thumbnail(a) && !mail.is_embedded_image(*i))
        .filter_map(|(i, a)| {
            let p = franko_mime::pictures::thumbnail(&a.data, px(THUMB_SIZE.0), px(THUMB_SIZE.1))?;
            let handle = iced::widget::image::Handle::from_rgba(p.width, p.height, p.rgba);
            Some((i, handle))
        })
        .collect()
}

/// Verlauf einer Konversation in der Vorschau (M06): alle Mails untereinander, gelesene
/// eingeklappt, die neueste offen.
#[derive(Debug, Clone)]
pub struct Conversation {
    pub entry: ThreadEntry,
    pub mails: HashMap<i64, ConversationMail>,
    /// Aufgeklappte Mails.
    pub open: BTreeSet<i64>,
    /// Linkziel unter dem Zeiger.
    pub hover: Option<String>,
}

/// Eine Mail im Verlauf.
#[derive(Debug, Clone)]
pub struct ConversationMail {
    pub summary: Option<MessageSummary>,
    pub state: MailState,
}

impl Conversation {
    pub fn new(entry: ThreadEntry) -> Self {
        let mut open = BTreeSet::new();
        open.extend(entry.members.last().copied());
        let mails = entry
            .members
            .iter()
            .map(|id| {
                (
                    *id,
                    ConversationMail {
                        summary: None,
                        state: MailState::Loading,
                    },
                )
            })
            .collect();
        Self {
            entry,
            mails,
            open,
            hover: None,
        }
    }

    pub fn key(&self) -> i64 {
        self.entry.key
    }
}

/// Zustand der angezeigten Mail.
#[derive(Debug, Clone)]
pub enum MailState {
    Loading,
    /// Inhalt liegt nicht im Cache und wird vom Server geholt.
    Fetching,
    /// Die Mail gibt es am Server nicht mehr.
    Missing,
    Failed(String),
    Ready(Arc<Loaded>),
}

/// Was von der Mail zu sehen ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReadView {
    #[default]
    Text,
    /// Alle Kopfzeilen.
    Details,
    /// Rohmail.
    Source,
}

/// Eine angezeigte Mail (Vorschau oder eigenes Fenster).
#[derive(Debug, Clone)]
pub struct Reader {
    pub id: i64,
    pub summary: Option<MessageSummary>,
    pub state: MailState,
    pub view: ReadView,
    /// Aufgeklappte eingebettete Mails.
    pub expanded: BTreeSet<usize>,
    /// Linkziel unter dem Mauszeiger (Statuszeile).
    pub hover: Option<String>,
    /// Meldung in der Statuszeile (z. B. „Gespeichert“).
    pub note: Option<String>,
    /// HTML- oder Textfassung.
    pub format: Format,
    pub html: HtmlState,
    /// Kleine Vorschauen der Bild-Anhänge (Nummer des Anhangs), nur im Speicher.
    pub thumbs: BTreeMap<usize, iced::widget::image::Handle>,
    /// Ist das „…“-Menü im Kopf offen?
    pub menu: bool,
    /// Ist die Liste der Anhänge aufgeklappt (ab drei Anhängen)?
    pub files: bool,
    /// Signatur und Schlüssel (M12): Details unter dem Siegel, Passphrase zum Entsperren.
    pub seal: SealState,
}

/// Bedienzustand rund um Siegel und Entsperren in der Leseansicht.
#[derive(Clone, Default)]
pub struct SealState {
    /// Details unter dem Siegel aufgeklappt.
    pub open: bool,
    /// Eingabe der Passphrase für einen gesperrten Schlüssel.
    pub passphrase: zeroize::Zeroizing<String>,
    /// Passphrase im Schlüsselbund ablegen.
    pub remember: bool,
    pub busy: bool,
    pub error: Option<String>,
    /// Gerade mit **Nicht übernehmen** abgelehnt (Adresse, Fingerabdruck): Hinweis mit
    /// **Rückgängig**.
    pub rejected: Option<(String, String)>,
    /// **Schlüssel suchen** läuft.
    pub lookup_busy: bool,
    /// Ergebnis von **Schlüssel suchen**.
    pub lookup_note: Option<String>,
    /// Setup-Code und (ohne Schlüsselbund) Passphrase für **Schlüssel einrichten**.
    pub setup_code: zeroize::Zeroizing<String>,
    pub setup_passphrase: zeroize::Zeroizing<String>,
    /// **Adresse bestätigen**, **Veröffentlichung bestätigen** bzw. **Schlüssel einrichten**
    /// läuft; Ergebnis bzw. Fehler.
    pub key_busy: bool,
    pub key_note: Option<String>,
    pub key_error: Option<String>,
}

impl std::fmt::Debug for SealState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SealState")
            .field("open", &self.open)
            .field("busy", &self.busy)
            .finish_non_exhaustive()
    }
}

impl Reader {
    pub fn new(id: i64, summary: Option<MessageSummary>) -> Self {
        Self {
            id,
            summary,
            state: MailState::Loading,
            view: ReadView::Text,
            expanded: BTreeSet::new(),
            hover: None,
            note: None,
            format: Format::Text,
            html: HtmlState::default(),
            thumbs: BTreeMap::new(),
            menu: false,
            files: false,
            seal: SealState {
                remember: true,
                ..SealState::default()
            },
        }
    }

    pub fn loaded(&self) -> Option<&Arc<Loaded>> {
        match &self.state {
            MailState::Ready(l) => Some(l),
            _ => None,
        }
    }

    /// Ordner und UID der Mail, falls bekannt.
    pub fn location(&self) -> Option<(FolderId, u32)> {
        self.summary.as_ref().map(|s| (s.folder, s.uid))
    }
}

/// Ein Fenster mit einer Mail; Vor/Zurück folgt `order` (Listenreihenfolge beim Öffnen).
#[derive(Debug, Clone)]
pub struct MailWindow {
    pub reader: Reader,
    pub order: Arc<Vec<i64>>,
    /// Breite des Fensters (für die Aktionsleiste).
    pub width: f32,
    /// „…“-Menü der Aktionsleiste offen.
    pub overflow: bool,
}

impl MailWindow {
    pub fn new(reader: Reader, order: Arc<Vec<i64>>, width: f32) -> Self {
        Self {
            reader,
            order,
            width,
            overflow: false,
        }
    }

    /// Nachbar in der Listenreihenfolge.
    pub fn neighbour(&self, delta: isize) -> Option<i64> {
        let index = self.order.iter().position(|id| *id == self.reader.id)?;
        let next = index.checked_add_signed(delta)?;
        self.order.get(next).copied()
    }
}

// ------------------------------------------------------------------------------------------------
// Anhänge

/// Freier Pfad für `name` in `dir`: „a.pdf“, sonst „a (2).pdf“, „a (3).pdf“ …
pub fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let name = franko_mime::sanitize_file_name(name);
    let name = if name.is_empty() {
        tr("Anhang").to_owned()
    } else {
        name
    };
    let first = dir.join(&name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name.as_str(), ""),
    };
    (2..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// Schreibt einen Anhang byte-genau nach `path`.
pub fn save_attachment(attachment: &Attachment, path: &Path) -> std::io::Result<()> {
    std::fs::write(path, &attachment.data)
}

/// Schreibt alle Anhänge nach `dir` (vorhandene Dateien werden nicht überschrieben).
pub fn save_all(attachments: &[Attachment], dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    std::fs::create_dir_all(dir)?;
    attachments
        .iter()
        .map(|a| {
            let path = unique_path(dir, &a.name);
            save_attachment(a, &path).map(|()| path)
        })
        .collect()
}

/// Legt einen Anhang in ein eigenes temporäres Verzeichnis und öffnet ihn mit dem Programm des
/// Systems.
pub fn open_attachment(attachment: &Attachment) -> Result<PathBuf, String> {
    use rand::RngCore as _;
    let mut raw = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut raw);
    let dir = std::env::temp_dir()
        .join("franko")
        .join(raw.iter().map(|b| format!("{b:02x}")).collect::<String>());
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = unique_path(&dir, &attachment.name);
    save_attachment(attachment, &path).map_err(|e| e.to_string())?;
    opener::open(&path).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Größe lesbar: „830 B“, „12 KB“, „3,4 MB“ (englisch „3.4 MB“).
pub fn human_size(bytes: usize) -> String {
    human_size_in(current(), bytes)
}

/// Wie [`human_size`], für eine bestimmte Sprache (Dezimalkomma bzw. -punkt).
pub fn human_size_in(lang: Lang, bytes: usize) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{bytes} B")
    } else if b < KB * KB {
        format!("{:.0} KB", b / KB)
    } else {
        let mb = format!("{:.1} MB", b / KB / KB);
        match lang {
            Lang::De => mb.replace('.', ","),
            Lang::En => mb,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn thread(key: i64, members: &[i64]) -> ThreadEntry {
        ThreadEntry {
            key,
            members: members.to_vec(),
            own: BTreeSet::new(),
            subject: String::new(),
            participants: Vec::new(),
            unread: 0,
            latest: None,
            flagged: false,
            attachments: false,
            folder: FolderId(1),
        }
    }

    /// Liste mit drei Mails und einer aufgeklappten Konversation aus zwei Mails.
    fn list() -> ListState {
        let page = list_page_with_everything();
        let mut list = ListState::default();
        list.expanded.insert(-4);
        list.set_page(&page, 30.0, 20.0);
        list
    }

    /// B4: Was eine Aktion aus der Ansicht nimmt, ist sofort weg – auch aus einer Seite, die vor
    /// dem Schreiben geladen wurde –, bis die Aktion geschrieben ist.
    #[test]
    fn hidden_mails_leave_the_list_at_once() {
        let mut list = list();
        assert_eq!(*list.ids, [1, 2, 3, -4, 4, 5]);
        list.hide([2], 30.0, 20.0);
        assert_eq!(*list.ids, [1, 3, -4, 4, 5]);
        assert_eq!(list.count, 4);
        assert_eq!(list.offsets.len(), list.ids.len() + 1, "Höhen passen");

        // Eine Mail der Konversation: Die Konversation bleibt mit der anderen.
        list.hide([4], 30.0, 20.0);
        assert_eq!(*list.ids, [1, 3, -4, 5]);
        assert_eq!(list.threads.entries[&-4].members, [5]);
        assert_eq!(list.count, 3);

        // Ältere Seite (noch mit 2 und 4): bleibt ohne sie.
        let stale = list_page_with_everything();
        list.set_page(&stale, 30.0, 20.0);
        assert_eq!(*list.ids, [1, 3, -4, 5]);
        assert_eq!(list.count, 3);

        // Geschrieben (oder rückgängig gemacht): Die nächste Seite gilt wieder.
        list.unhide();
        list.set_page(&stale, 30.0, 20.0);
        assert_eq!(*list.ids, [1, 2, 3, -4, 4, 5]);
        assert_eq!(list.count, 5);
    }

    #[test]
    fn hiding_all_mails_of_a_conversation_removes_it() {
        let mut list = list();
        list.select_all();
        list.hide([4, 5], 30.0, 20.0);
        assert_eq!(*list.ids, [1, 2, 3]);
        assert!(list.threads.entries.is_empty());
        assert!(list.expanded.is_empty());
        assert!(
            list.marked.iter().all(|k| list.ids.contains(k)),
            "Auswahl ohne verschwundene Zeilen"
        );
    }

    fn list_page_with_everything() -> ListPage {
        let mut threads = Threads::default();
        threads.entries.insert(-4, thread(-4, &[4, 5]));
        threads.of.insert(4, -4);
        threads.of.insert(5, -4);
        ListPage {
            ids: Arc::new(vec![1, 2, 3, -4]),
            rows: Vec::new(),
            threads: Arc::new(threads),
            count: 5,
            server: Arc::default(),
        }
    }

    fn line(depth: u8, text: &str) -> Line {
        Line::new(depth, text)
    }

    #[test]
    fn blocks_group_quote_levels_and_links() {
        let b = blocks(&[
            line(0, "Hallo,"),
            line(0, "siehe https://example.org/a."),
            line(1, "Zitat"),
            line(1, ""),
            line(2, "tiefer"),
            line(0, ""),
        ]);
        assert_eq!(b.len(), 3);
        assert_eq!(b[0].depth, 0);
        assert_eq!(
            b[0].spans,
            vec![
                ("Hallo,\nsiehe ".to_owned(), None),
                (
                    "https://example.org/a".to_owned(),
                    Some("https://example.org/a".to_owned())
                ),
                (".".to_owned(), None),
            ]
        );
        assert_eq!(b[1].spans, vec![("Zitat".to_owned(), None)]);
        assert_eq!(b[2].depth, 2);
    }

    #[test]
    fn source_is_unchanged_but_for_line_ends() {
        let raw = b"Subject: =?UTF-8?Q?Gr=C3=BC=C3=9Fe?=\r\n\r\nZeile 1\r\n\tZeile 2 \r\n";
        let (text, cut) = source_text(raw);
        assert!(!cut);
        assert_eq!(text.as_bytes(), &raw.replace_crlf()[..]);
        let big = vec![b'a'; SOURCE_LIMIT + 10];
        assert!(source_text(&big).1);
    }

    trait ReplaceCrlf {
        fn replace_crlf(&self) -> Vec<u8>;
    }
    impl ReplaceCrlf for [u8] {
        fn replace_crlf(&self) -> Vec<u8> {
            String::from_utf8(self.to_vec())
                .unwrap()
                .replace("\r\n", "\n")
                .into_bytes()
        }
    }

    #[test]
    fn multi_selection_with_ctrl_shift_and_all() {
        let mut l = ListState {
            ids: Arc::new(vec![10, 20, 30, 40, 50]),
            ..ListState::default()
        };
        l.select_single(20);
        assert_eq!(l.selection(), [20]);
        assert!(!l.multiple());
        // Strg+Klick nimmt dazu und wieder weg.
        l.toggle_marked(40);
        assert_eq!(l.selection(), [20, 40]);
        assert_eq!(l.selected, Some(40));
        l.toggle_marked(40);
        assert_eq!(l.selection(), [20]);
        assert_eq!(l.selected, Some(20));
        // Shift+Klick: Bereich vom Ausgangspunkt (zuletzt geklickt) bis hier.
        l.select_single(20);
        l.select_range(40);
        assert_eq!(l.selection(), [20, 30, 40]);
        l.select_range(10);
        assert_eq!(l.selection(), [10, 20]);
        assert!(l.is_selected(10) && !l.is_selected(30));
        // Strg+A und danach ein einfacher Klick.
        l.select_all();
        assert_eq!(l.selection().len(), 5);
        l.select_single(30);
        assert_eq!(l.selection(), [30]);
        // Verschwundene Zeilen fallen aus der Auswahl.
        l.select_all();
        l.ids = Arc::new(vec![30]);
        l.prune_selection();
        assert_eq!(l.selection(), [30]);
    }

    #[test]
    fn list_navigation_clamps() {
        let mut l = ListState {
            ids: Arc::new(vec![10, 20, 30]),
            ..ListState::default()
        };
        assert_eq!(l.neighbour(1), Some(10));
        assert_eq!(l.neighbour(-1), Some(30));
        l.selected = Some(20);
        assert_eq!(l.neighbour(1), Some(30));
        assert_eq!(l.neighbour(5), Some(30));
        assert_eq!(l.neighbour(-5), Some(10));
        let w = MailWindow::new(Reader::new(20, None), l.ids.clone(), 900.0);
        assert_eq!(w.neighbour(1), Some(30));
        assert_eq!(w.neighbour(-1), Some(10));
        let first = MailWindow::new(Reader::new(10, None), l.ids.clone(), 900.0);
        assert_eq!(first.neighbour(-1), None);
    }

    #[test]
    fn saving_keeps_bytes_and_avoids_overwriting() {
        let dir = std::env::temp_dir().join(format!("franko-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let data: Vec<u8> = (0..=255u8).cycle().take(5000).collect();
        let a = Attachment {
            name: "bericht.pdf".into(),
            mime: "application/pdf".into(),
            data: data.clone(),
            content_id: None,
            inline: false,
        };
        let paths = save_all(&[a.clone(), a.clone()], &dir).unwrap();
        assert_eq!(paths[0].file_name().unwrap(), "bericht.pdf");
        assert_eq!(paths[1].file_name().unwrap(), "bericht (2).pdf");
        for p in &paths {
            assert_eq!(std::fs::read(p).unwrap(), data);
        }
        assert_eq!(
            unique_path(&dir, "../../etc/passwd").file_name().unwrap(),
            "_.._etc_passwd"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sizes_are_readable() {
        assert_eq!(human_size(830), "830 B");
        assert_eq!(human_size(12 * 1024), "12 KB");
        assert_eq!(human_size(3_565_158), "3,4 MB");
    }

    #[test]
    fn sizes_follow_the_language() {
        assert_eq!(human_size_in(Lang::De, 3_565_158), "3,4 MB");
        assert_eq!(human_size_in(Lang::En, 3_565_158), "3.4 MB");
        assert_eq!(human_size_in(Lang::En, 12 * 1024), "12 KB");
        assert_eq!(human_size_in(Lang::En, 830), "830 B");
    }
}
