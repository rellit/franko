//! Konversationen nach dem JWZ-Verfahren (M06, <https://www.jwz.org/doc/threading.html>), rein
//! und ohne Netz: Grundlage sind `References` und `In-Reply-To`; der Betreff hilft nur Antworten
//! ohne diese Angaben.
//!
//! Abweichungen von JWZ, damit unverbundene Mails nicht zusammenrutschen:
//! - Zwei Mails mit gleichem Betreff, die beide **keine** Antwort sind (z. B. zweimal
//!   „Rechnung“), bleiben getrennt.
//! - Eine Antwort („Re:“, „AW:“, „Fwd:“ …) ohne jeden Verweis hängt sich an die Konversation mit
//!   demselben Grundbetreff – bevorzugt an eine, die nicht mit einer Antwort beginnt, dann an
//!   eine mit Verweisen (deren Anfang fehlt), sonst an die älteste.
//! - Mehrfach vorhandene Message-IDs (dieselbe Mail in zwei Ordnern) landen in derselben
//!   Konversation.

use std::borrow::Cow;
use std::collections::HashMap;

/// Ist der Betreff einer Mail der einer Antwort („Re:“ …), und nennt sie, worauf sie antwortet?
///
/// Die Reihenfolge ist zugleich die, in der eine lose Antwort ihre Konversation sucht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum ReplyKind {
    #[default]
    None,
    /// Antwort mit Verweisen.
    Linked,
    /// Antwort ohne jeden Verweis: Nur der Betreff ordnet sie zu.
    Loose,
}

/// Eine Mail, deren Zusammenhang über Verweise schon bekannt ist (der Cache rechnet ihn beim
/// Schreiben aus).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mail {
    pub id: i64,
    pub date: i64,
    /// Gleiche Nummer: über Verweise verbunden. `None`: steht für sich.
    pub thread: Option<i64>,
    /// Streuwert des Grundbetreffs, 0 ohne.
    pub subject: i64,
    pub kind: ReplyKind,
}

/// Fasst eine Ansicht zusammen: zu jeder Mail die Nummer ihrer Konversation (ab 0, mit Lücken).
/// Dieselben Regeln wie [`build`], aber ohne Verweise und Texte noch einmal zu lesen.
pub fn group(mails: &[Mail]) -> Vec<usize> {
    let mut number: HashMap<i64, usize> = HashMap::with_capacity(mails.len());
    // Älteste Mail je Konversation; sie steht für deren Betreff.
    let mut first: Vec<usize> = Vec::new();
    let mut of = Vec::with_capacity(mails.len());
    for (i, m) in mails.iter().enumerate() {
        let next = first.len();
        let n = m
            .thread
            .map_or(next, |thread| *number.entry(thread).or_insert(next));
        if n == next {
            first.push(i);
        } else if (m.date, m.id) < (mails[first[n]].date, mails[first[n]].id) {
            first[n] = i;
        }
        of.push(n);
    }
    let loose = |n: usize| {
        let m = &mails[first[n]];
        m.kind == ReplyKind::Loose && m.subject != 0
    };
    if !(0..first.len()).any(loose) {
        return of;
    }
    // Ziel je Betreff: nach Art der ersten Mail, dann die älteste.
    let rank = |n: usize| {
        let m = &mails[first[n]];
        (m.kind, m.date, m.id)
    };
    let mut by_subject: HashMap<i64, usize> = HashMap::new();
    for n in (0..first.len()).filter(|n| mails[first[*n]].subject != 0) {
        by_subject
            .entry(mails[first[n]].subject)
            .and_modify(|best| {
                if rank(n) < rank(*best) {
                    *best = n;
                }
            })
            .or_insert(n);
    }
    let target: Vec<usize> = (0..first.len())
        .map(|n| match by_subject.get(&mails[first[n]].subject) {
            Some(best) if loose(n) => *best,
            _ => n,
        })
        .collect();
    of.into_iter().map(|n| target[n]).collect()
}

/// Was zum Einordnen einer Mail gebraucht wird.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThreadInput {
    /// Kennung der Mail (z. B. Zeilen-ID im Cache).
    pub id: i64,
    pub message_id: Option<String>,
    pub in_reply_to: Option<String>,
    /// Inhalt von `References` (roh oder schon zerlegt; beides geht).
    pub references: Vec<String>,
    /// Betreff, dekodiert.
    pub subject: String,
    /// Zeitpunkt (Unix-Sekunden) für die Reihenfolge der Antworten.
    pub date: i64,
}

/// Ein Knoten im Baum: eine Mail oder ein Platzhalter für eine fehlende Mail, die mehrere
/// Antworten verbindet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// `None`: Platzhalter.
    pub id: Option<i64>,
    /// Nach Datum, älteste zuerst.
    pub children: Vec<Node>,
}

impl Node {
    /// Alle Mails des Teilbaums (vorne zuerst, Tiefensuche).
    pub fn ids(&self) -> Vec<i64> {
        let mut out = Vec::new();
        self.collect(&mut out);
        out
    }

    fn collect(&self, out: &mut Vec<i64>) {
        out.extend(self.id);
        for c in &self.children {
            c.collect(out);
        }
    }
}

/// Grundbetreff ohne „Re:“, „AW:“, „Fwd:“ usw. (auch mehrfach, auch „Re[2]:“), klein geschrieben,
/// Leerraum zusammengefasst. Zweiter Wert: War ein solches Präfix da?
pub fn base_subject(subject: &str) -> (String, bool) {
    const PREFIXES: [&str; 13] = [
        "re", "aw", "fwd", "fw", "wg", "sv", "antw", "vs", "ref", "tr", "rif", "r", "res",
    ];
    let mut rest = subject.trim();
    let mut reply = false;
    loop {
        let before = rest;
        // Listen-Tags wie „[verein]“ vor dem Präfix überspringen.
        if let Some(stripped) = rest.strip_prefix('[')
            && let Some(end) = stripped.find(']')
        {
            let after = stripped[end + 1..].trim_start();
            if starts_with_prefix(after, &PREFIXES).is_some() {
                rest = after;
            }
        }
        if let Some(after) = starts_with_prefix(rest, &PREFIXES) {
            rest = after.trim_start();
            reply = true;
        }
        if rest == before {
            break;
        }
    }
    let base = rest.split_whitespace().collect::<Vec<_>>().join(" ");
    (base.to_lowercase(), reply)
}

/// Rest hinter einem Präfix wie „Re:“, „AW :“, „Re[2]:“, „Re(2):“.
fn starts_with_prefix<'a>(text: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    let word_end = text
        .char_indices()
        .find(|(_, c)| !c.is_ascii_alphabetic())
        .map_or(text.len(), |(i, _)| i);
    let word = &text[..word_end];
    if !prefixes.iter().any(|p| word.eq_ignore_ascii_case(p)) {
        return None;
    }
    let mut rest = &text[word_end..];
    for (open, close) in [('[', ']'), ('(', ')')] {
        if let Some(inner) = rest.strip_prefix(open)
            && let Some(end) = inner.find(close)
            && inner[..end].chars().all(|c| c.is_ascii_digit())
        {
            rest = &inner[end + 1..];
        }
    }
    rest.trim_start().strip_prefix(':')
}

/// Message-IDs aus einem Kopfzeilenwert (`<a@b> <c@d>`); ohne spitze Klammern, getrimmt.
pub fn message_ids(value: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = value;
    while let Some(start) = rest.find('<') {
        let Some(len) = rest[start + 1..].find('>') else {
            break;
        };
        let id = rest[start + 1..start + 1 + len].trim();
        if !id.is_empty() {
            out.push(id.to_owned());
        }
        rest = &rest[start + 1 + len + 1..];
    }
    if out.is_empty() {
        // Ohne Klammern: durch Leerraum getrennte Werte, sofern sie wie Adressen aussehen.
        out.extend(
            value
                .split_whitespace()
                .filter(|w| w.contains('@'))
                .map(|w| w.trim_matches(|c| c == '<' || c == '>').to_owned()),
        );
    }
    out
}

fn normalize(id: &str) -> Option<String> {
    let id = id
        .trim()
        .trim_start_matches('<')
        .trim_end_matches('>')
        .trim();
    (!id.is_empty()).then(|| id.to_owned())
}

#[derive(Debug, Default)]
struct Container {
    message: Option<usize>,
    parent: Option<usize>,
    children: Vec<usize>,
}

struct Arena {
    c: Vec<Container>,
}

impl Arena {
    fn add(&mut self, message: Option<usize>) -> usize {
        self.c.push(Container {
            message,
            ..Container::default()
        });
        self.c.len() - 1
    }

    /// Ist `node` gleich `ancestor` oder liegt darunter?
    fn is_within(&self, node: usize, ancestor: usize) -> bool {
        let mut cur = Some(node);
        let mut steps = 0;
        while let Some(n) = cur {
            if n == ancestor {
                return true;
            }
            cur = self.c[n].parent;
            steps += 1;
            if steps > self.c.len() {
                // Sollte nie passieren (Zyklen werden verhindert); sicherheitshalber abbrechen.
                return true;
            }
        }
        false
    }

    fn unlink(&mut self, child: usize) {
        if let Some(p) = self.c[child].parent.take() {
            self.c[p].children.retain(|c| *c != child);
        }
    }

    fn link(&mut self, parent: usize, child: usize) {
        self.unlink(child);
        self.c[child].parent = Some(parent);
        self.c[parent].children.push(child);
    }
}

/// Das vollständige Verfahren aus den Kopfzeilen; Maßstab für [`group`] und den Cache.
///
/// Ordnet Mails zu Konversationen; jede Mail steht in genau einem Baum. Die Bäume sind nach dem
/// Datum ihrer neuesten Mail sortiert (neueste zuerst).
pub fn build(items: &[ThreadInput]) -> Vec<Node> {
    let mut arena = Arena {
        c: Vec::with_capacity(items.len() * 2),
    };
    let mut table: HashMap<String, usize> = HashMap::with_capacity(items.len() * 2);
    let mut container_of = vec![0usize; items.len()];

    for (i, item) in items.iter().enumerate() {
        // 1. Container der Mail.
        let own = item.message_id.as_deref().and_then(normalize);
        let c = match own.as_ref().and_then(|id| table.get(id).copied()) {
            Some(existing) if arena.c[existing].message.is_none() => {
                arena.c[existing].message = Some(i);
                existing
            }
            Some(existing) => {
                // Doppelte Message-ID: als Antwort auf die erste einhängen.
                let c = arena.add(Some(i));
                arena.link(existing, c);
                container_of[i] = c;
                continue;
            }
            None => {
                let c = arena.add(Some(i));
                if let Some(id) = own {
                    table.insert(id, c);
                }
                c
            }
        };
        container_of[i] = c;

        // 2. Verweiskette verbinden.
        // Aus dem Cache kommen die Verweise schon einzeln und ohne `<>`: dann nur ausleihen.
        let mut refs: Vec<Cow<'_, str>> = Vec::with_capacity(item.references.len() + 1);
        for r in &item.references {
            if r.contains('<') || r.contains(char::is_whitespace) {
                refs.extend(
                    message_ids(r)
                        .iter()
                        .filter_map(|x| normalize(x))
                        .map(Cow::Owned),
                );
            } else if !r.is_empty() {
                refs.push(Cow::Borrowed(r.as_str()));
            }
        }
        if let Some(irt) = item
            .in_reply_to
            .as_deref()
            .and_then(|v| message_ids(v).into_iter().next())
            .and_then(|v| normalize(&v))
            && refs.last().map(AsRef::as_ref) != Some(irt.as_str())
            && !refs.iter().any(|r| r.as_ref() == irt)
        {
            refs.push(Cow::Owned(irt));
        }
        let mut prev: Option<usize> = None;
        for r in &refs {
            let rc = match table.get(r.as_ref()) {
                Some(rc) => *rc,
                None => {
                    let rc = arena.add(None);
                    table.insert(r.clone().into_owned(), rc);
                    rc
                }
            };
            if let Some(p) = prev
                && p != rc
                && arena.c[rc].parent.is_none()
                && !arena.is_within(p, rc)
            {
                arena.link(p, rc);
            }
            prev = Some(rc);
        }

        // 3. Elternteil der Mail: der letzte Verweis (ersetzt eine vermutete Zuordnung).
        if let Some(p) = prev
            && p != c
            && !arena.is_within(p, c)
        {
            arena.link(p, c);
        }
    }

    // 4. Wurzeln, leere Platzhalter auflösen.
    let roots: Vec<usize> = (0..arena.c.len())
        .filter(|n| arena.c[*n].parent.is_none())
        .collect();
    let mut trees: Vec<Node> = Vec::new();
    for root in roots {
        trees.extend(prune(&arena, items, root, true));
    }

    // 5. Antworten ohne Verweise über den Betreff zuordnen.
    let index_of: HashMap<i64, usize> =
        items.iter().enumerate().map(|(i, it)| (it.id, i)).collect();
    let info = |node: &Node| -> Option<(String, ReplyKind)> {
        let i = *index_of.get(&node.id?)?;
        let (base, reply) = base_subject(&items[i].subject);
        let refs = !items[i].references.is_empty() || items[i].in_reply_to.is_some();
        let kind = match (reply, refs) {
            (false, _) => ReplyKind::None,
            (true, true) => ReplyKind::Linked,
            (true, false) => ReplyKind::Loose,
        };
        Some((base, kind))
    };
    // Grundbetreff → Ziel-Konversation (Index in `trees`).
    let mut by_subject: HashMap<String, (usize, ReplyKind, i64)> = HashMap::new();
    for (t, tree) in trees.iter().enumerate() {
        // Platzhalter als Wurzel: die älteste Mail darunter steht für die Konversation.
        let Some((base, kind)) = info(tree).or_else(|| tree.children.first().and_then(&info))
        else {
            continue;
        };
        if base.is_empty() {
            continue;
        }
        let date = oldest(tree, items, &index_of);
        let better =
            |(_, best, best_date): &(usize, ReplyKind, i64)| (kind, date) < (*best, *best_date);
        match by_subject.get(&base) {
            Some(current) if !better(current) => {}
            _ => {
                by_subject.insert(base, (t, kind, date));
            }
        }
    }
    let mut moves: Vec<(usize, usize)> = Vec::new();
    for (t, tree) in trees.iter().enumerate() {
        let Some((base, kind)) = info(tree) else {
            continue;
        };
        if kind != ReplyKind::Loose || base.is_empty() {
            continue;
        }
        if let Some((target, _, _)) = by_subject.get(&base)
            && *target != t
        {
            moves.push((t, *target));
        }
    }
    if !moves.is_empty() {
        let mut slots: Vec<Option<Node>> = trees.into_iter().map(Some).collect();
        for (from, to) in moves {
            if let Some(node) = slots[from].take()
                && let Some(Some(target)) = slots.get_mut(to)
            {
                target.children.push(node);
            }
        }
        trees = slots.into_iter().flatten().collect();
    }

    // 6. Sortieren: Antworten nach Datum, Konversationen nach neuester Mail.
    let mut keyed: Vec<(i64, Node)> = trees
        .into_iter()
        .map(|mut t| {
            let (_, newest) = sort_children(&mut t, items, &index_of);
            (newest, t)
        })
        .collect();
    keyed.sort_by_key(|a| std::cmp::Reverse(a.0));
    keyed.into_iter().map(|(_, t)| t).collect()
}

/// Leere Container ohne Kinder fallen weg, leere mit Kindern werden durch ihre Kinder ersetzt –
/// außer als Wurzel mit mehreren Kindern (dann bleibt ein Platzhalter, der sie verbindet).
fn prune(arena: &Arena, items: &[ThreadInput], n: usize, root: bool) -> Vec<Node> {
    let mut children: Vec<Node> = Vec::new();
    for &c in &arena.c[n].children {
        children.extend(prune(arena, items, c, false));
    }
    match arena.c[n].message {
        Some(m) => vec![Node {
            id: Some(items[m].id),
            children,
        }],
        None if children.is_empty() => Vec::new(),
        None if root && children.len() > 1 => vec![Node { id: None, children }],
        None => children,
    }
}

fn date_of(node: &Node, items: &[ThreadInput], index_of: &HashMap<i64, usize>) -> Option<i64> {
    node.id
        .and_then(|id| index_of.get(&id))
        .map(|i| items[*i].date)
}

fn oldest(node: &Node, items: &[ThreadInput], index_of: &HashMap<i64, usize>) -> i64 {
    node.children
        .iter()
        .map(|c| oldest(c, items, index_of))
        .chain(date_of(node, items, index_of))
        .min()
        .unwrap_or(i64::MAX)
}

/// Sortiert Antworten nach Datum (älteste zuerst); liefert ältestes und neuestes Datum des
/// Teilbaums.
fn sort_children(
    node: &mut Node,
    items: &[ThreadInput],
    index_of: &HashMap<i64, usize>,
) -> (i64, i64) {
    let own = date_of(node, items, index_of);
    let mut low = own.unwrap_or(i64::MAX);
    let mut high = own.unwrap_or(i64::MIN);
    let mut keyed: Vec<((i64, i64), Node)> = std::mem::take(&mut node.children)
        .into_iter()
        .map(|mut c| {
            let (lo, hi) = sort_children(&mut c, items, index_of);
            low = low.min(lo);
            high = high.max(hi);
            ((lo, c.id.unwrap_or(i64::MAX)), c)
        })
        .collect();
    keyed.sort_by_key(|(k, _)| *k);
    node.children = keyed.into_iter().map(|(_, c)| c).collect();
    (low, high)
}

#[cfg(test)]
mod tests;
