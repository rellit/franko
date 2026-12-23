//! Postfach-Befehle des Mock-Servers (nach der Anmeldung).

use std::io;

use tokio::sync::broadcast;

use super::mailstore::{body_structure, envelope, same_name};
use super::{Conn, EventKind, MockEvent};
use crate::proto::{format_internal_date, parse_internal_date, parse_set, uid_set};

/// Ab dieser Größe schreibt FETCH seinen Puffer weg.
const FLUSH_AT: usize = 64 * 1024;

fn flag_list(flags: &[String]) -> String {
    format!("({})", flags.join(" "))
}

fn text(a: &[u8]) -> String {
    String::from_utf8_lossy(a).into_owned()
}

fn in_set(set: &[std::ops::RangeInclusive<u32>], uid: u32) -> bool {
    set.iter().any(|r| r.contains(&uid))
}

/// Wert einer Kopfzeile (entfaltet, klein geschrieben), leer, wenn sie fehlt.
fn header_value(raw: &[u8], name: &str) -> String {
    let text = String::from_utf8_lossy(raw);
    let head = text.split("\r\n\r\n").next().unwrap_or_default();
    let mut out = String::new();
    let mut inside = false;
    for line in head.split("\r\n") {
        if line.starts_with([' ', '\t']) {
            if inside {
                out.push_str(line);
            }
            continue;
        }
        inside = line
            .split_once(':')
            .is_some_and(|(k, _)| k.eq_ignore_ascii_case(name));
        if inside {
            out.push(' ');
            out.push_str(line.split_once(':').map(|(_, v)| v).unwrap_or_default());
        }
    }
    out.to_lowercase()
}

/// Ein Suchschlüssel (RFC 3501 6.4.4), so weit Franko ihn braucht.
enum Key {
    All,
    Uids(Vec<std::ops::RangeInclusive<u32>>),
    Header(String, String),
    Text(String),
    Body(String),
    Flag(String, bool),
    Or(Box<Key>, Box<Key>),
    Not(Box<Key>),
    And(Vec<Key>),
}

impl Key {
    fn matches(&self, m: &super::mailstore::MockMessage) -> bool {
        let has_flag = |f: &str| m.flags.iter().any(|x| x.eq_ignore_ascii_case(f));
        match self {
            Key::All => true,
            Key::Uids(set) => in_set(set, m.uid),
            Key::Header(name, v) => header_value(&m.raw, name).contains(v.as_str()),
            Key::Text(v) => String::from_utf8_lossy(&m.raw)
                .to_lowercase()
                .contains(v.as_str()),
            Key::Body(v) => {
                let text = String::from_utf8_lossy(&m.raw);
                text.split_once("\r\n\r\n")
                    .is_some_and(|(_, b)| b.to_lowercase().contains(v.as_str()))
            }
            Key::Flag(f, set) => has_flag(f) == *set,
            Key::Or(a, b) => a.matches(m) || b.matches(m),
            Key::Not(k) => !k.matches(m),
            Key::And(keys) => keys.iter().all(|k| k.matches(m)),
        }
    }
}

/// Liest einen Schlüssel; `None` bei Unbekanntem.
fn search_key(args: &mut std::slice::Iter<'_, Vec<u8>>, max: u32) -> Option<Key> {
    let word = text(args.next()?);
    let mut value = || args.next().map(|v| text(v).to_lowercase());
    Some(match word.to_ascii_uppercase().as_str() {
        "ALL" => Key::All,
        "UID" => Key::Uids(parse_set(&value()?, max)),
        "FROM" => Key::Header("from".into(), value()?),
        "TO" => Key::Header("to".into(), value()?),
        "CC" => Key::Header("cc".into(), value()?),
        "SUBJECT" => Key::Header("subject".into(), value()?),
        "HEADER" => {
            let field = value()?;
            Key::Header(field, value()?)
        }
        "TEXT" => Key::Text(value()?),
        "BODY" => Key::Body(value()?),
        "UNSEEN" => Key::Flag("\\Seen".into(), false),
        "SEEN" => Key::Flag("\\Seen".into(), true),
        "FLAGGED" => Key::Flag("\\Flagged".into(), true),
        "OR" => {
            let a = search_key(args, max)?;
            let b = search_key(args, max)?;
            Key::Or(Box::new(a), Box::new(b))
        }
        "NOT" => Key::Not(Box::new(search_key(args, max)?)),
        n if n.chars().next().is_some_and(|c| c.is_ascii_digit()) => {
            // Sequenznummern: Franko sucht nur per UID; als UID-Menge gelesen genügt das.
            Key::Uids(parse_set(&word, max))
        }
        _ => return None,
    })
}

/// `UID SEARCH [RETURN (…)] [CHARSET x] Schlüssel…`; mit ESEARCH-Antwort, wenn verlangt.
async fn search(c: &mut Conn, tag: &str, args: &[Vec<u8>]) -> io::Result<()> {
    let Some(sel) = c.selected.clone() else {
        return c.finish(tag, "BAD Kein Ordner gewählt").await;
    };
    let mut it = args.iter();
    let mut esearch = false;
    let mut keys = Vec::new();
    let max = {
        let store = c.shared.store();
        store.folder(&sel).map_or(0, |f| f.max_uid())
    };
    let mut rest = it.clone();
    while let Some(a) = rest.next() {
        let w = text(a).to_ascii_uppercase();
        if w == "RETURN" {
            if !c.cfg.esearch {
                return c.finish(tag, "BAD ESEARCH unbekannt").await;
            }
            esearch = true;
            rest.next();
            it = rest.clone();
        } else if w == "CHARSET" {
            if !rest
                .next()
                .is_some_and(|cs| text(cs).eq_ignore_ascii_case("UTF-8"))
            {
                return c
                    .finish(tag, "NO [BADCHARSET (UTF-8)] Zeichensatz unbekannt")
                    .await;
            }
            it = rest.clone();
        } else {
            break;
        }
    }
    while it.len() > 0 {
        match search_key(&mut it, max) {
            Some(k) => keys.push(k),
            None => return c.finish(tag, "BAD Suchschlüssel unbekannt").await,
        }
    }
    let key = Key::And(keys);
    let uids: Vec<u32> = {
        let store = c.shared.store();
        let f = store.folder(&sel).expect("gewählt");
        f.messages
            .iter()
            .filter(|m| key.matches(m))
            .map(|m| m.uid)
            .collect()
    };
    let line = if esearch {
        let mut l = format!("* ESEARCH (TAG \"{tag}\") UID");
        if !uids.is_empty() {
            l.push_str(&format!(" ALL {}", uid_set(&uids)));
        }
        l
    } else {
        let mut l = String::from("* SEARCH");
        for u in &uids {
            l.push_str(&format!(" {u}"));
        }
        l
    };
    c.send(&format!("{line}\r\n")).await?;
    c.finish(tag, "OK SEARCH erledigt").await
}

/// Zahl nach einem Schlüsselwort, z. B. `CHANGEDSINCE 7`.
fn number_after(text: &str, key: &str) -> Option<u64> {
    let start = text.find(key)? + key.len();
    let digits: String = text[start..]
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

async fn send_bytes(c: &mut Conn, bytes: &[u8]) -> io::Result<()> {
    c.send_bytes(bytes).await
}

pub(super) async fn mailbox(
    c: &mut Conn,
    tag: &str,
    name: &str,
    args: &[Vec<u8>],
) -> io::Result<()> {
    // In einer UTF-8-Sitzung kommen Ordnernamen als UTF-8.
    let mut args = args.to_vec();
    if c.utf8 {
        let names: &[usize] = match name {
            "SELECT" | "EXAMINE" | "STATUS" | "CREATE" | "DELETE" | "SUBSCRIBE" | "UNSUBSCRIBE"
            | "APPEND" | "SETMETADATA" => &[0],
            "RENAME" => &[0, 1],
            "UID MOVE" | "UID COPY" => &[1],
            _ => &[],
        };
        for i in names {
            if let Some(a) = args.get_mut(*i) {
                *a = franko_core::mailbox::encode_mutf7(&text(a)).into_bytes();
            }
        }
    }
    let args = args.as_slice();
    let arg = |i: usize| args.get(i).map(|a| text(a)).unwrap_or_default();
    let rest = |from: usize| {
        args.get(from..)
            .unwrap_or_default()
            .iter()
            .map(|a| text(a))
            .collect::<Vec<_>>()
            .join(" ")
    };
    match name {
        "ENABLE" => {
            let mut enabled = Vec::new();
            for a in args {
                let a = text(a).to_ascii_uppercase();
                if a == "QRESYNC" && c.cfg.qresync {
                    c.qresync = true;
                    enabled.push(a);
                } else if a == "UTF8=ACCEPT" && c.cfg.utf8 {
                    c.utf8 = true;
                    enabled.push(a);
                } else if a == "CONDSTORE" && c.cfg.condstore {
                    enabled.push(a);
                }
            }
            if !enabled.is_empty() {
                c.send(&format!("* ENABLED {}\r\n", enabled.join(" ")))
                    .await?;
            }
            c.finish(tag, "OK ENABLE erledigt").await
        }
        "LIST" => {
            let extra = rest(2).to_ascii_uppercase();
            if extra.contains("RETURN") && !c.cfg.list_extended {
                return c.finish(tag, "BAD RETURN unbekannt").await;
            }
            let subscribed = extra.contains("SUBSCRIBED");
            let status = extra.contains("STATUS (");
            if status && !c.cfg.list_status {
                return c.finish(tag, "BAD STATUS unbekannt").await;
            }
            let mut out = list_lines(c, "LIST", subscribed, false);
            if status {
                let names: Vec<String> = {
                    let store = c.shared.store();
                    store.folders.iter().map(|f| f.name.clone()).collect()
                };
                out.extend(names.iter().filter_map(|n| status_line(c, n)));
            }
            c.send(&out).await?;
            c.finish(tag, "OK LIST erledigt").await
        }
        "LSUB" => {
            let out = list_lines(c, "LSUB", false, true);
            c.send(&out).await?;
            c.finish(tag, "OK LSUB erledigt").await
        }
        "SELECT" | "EXAMINE" => select(c, tag, name, &arg(0), &rest(1)).await,
        "STATUS" => {
            let line = status_line(c, &arg(0));
            match line {
                Some(l) => {
                    c.send(&l).await?;
                    c.finish(tag, "OK STATUS erledigt").await
                }
                None => c.finish(tag, "NO Ordner unbekannt").await,
            }
        }
        "UID FETCH" => fetch(c, tag, &arg(0), &rest(1)).await,
        "UID SEARCH" if c.utf8 && arg(0).eq_ignore_ascii_case("CHARSET") => {
            c.finish(tag, "BAD CHARSET in einer UTF-8-Sitzung").await
        }
        "UID SEARCH" => search(c, tag, args).await,
        "UID STORE" => store(c, tag, &arg(0), &arg(1), &rest(2)).await,
        "APPEND" => append(c, tag, args).await,
        "NOTIFY" => {
            if !c.cfg.notify {
                return c.finish(tag, "BAD NOTIFY unbekannt").await;
            }
            c.notify = !rest(0).eq_ignore_ascii_case("NONE");
            c.finish(tag, "OK NOTIFY erledigt").await
        }
        "SETMETADATA" if c.cfg.metadata => {
            // SETMETADATA <ordner> (/private/specialuse "\\Sent"); NIL entfernt.
            let folder = arg(0);
            let entries = rest(1);
            let Some(value) = entries
                .to_ascii_lowercase()
                .find("/private/specialuse")
                .map(|i| entries[i + "/private/specialuse".len()..].to_owned())
            else {
                return c
                    .finish(tag, "NO [METADATA TOOMANY] Nur /private/specialuse")
                    .await;
            };
            let word: String = value
                .trim_matches(|ch: char| ch == ' ' || ch == ')' || ch == '"' || ch == '\\')
                .to_owned();
            let attribute = if word.eq_ignore_ascii_case("NIL") {
                None
            } else {
                Some(format!("\\{word}"))
            };
            let found = {
                let mut store = c.shared.store();
                match store.folder_mut(&folder) {
                    Some(f) => {
                        f.special_use = attribute;
                        true
                    }
                    None => false,
                }
            };
            if found {
                c.finish(tag, "OK SETMETADATA erledigt").await
            } else {
                c.finish(tag, "NO [NONEXISTENT] Ordner unbekannt").await
            }
        }
        "UID MOVE" if c.cfg.move_ => copy_or_move(c, tag, &arg(0), &arg(1), true).await,
        "UID COPY" => copy_or_move(c, tag, &arg(0), &arg(1), false).await,
        "UID EXPUNGE" => expunge(c, tag, Some(&arg(0))).await,
        "EXPUNGE" => expunge(c, tag, None).await,
        "CREATE" => {
            let name = arg(0);
            let created = {
                let mut store = c.shared.store();
                if store.folder(&name).is_some() {
                    false
                } else {
                    let mut f = super::mailstore::MockFolder::new(&name, None, false);
                    f.uidvalidity = 2000 + store.folders.len() as u32;
                    store.folders.push(f);
                    true
                }
            };
            if created {
                c.finish(tag, "OK CREATE erledigt").await
            } else {
                c.finish(tag, "NO [ALREADYEXISTS] Ordner gibt es schon")
                    .await
            }
        }
        "DELETE" => {
            let name = arg(0);
            let removed = {
                let mut store = c.shared.store();
                let before = store.folders.len();
                store.folders.retain(|f| !same_name(&f.name, &name));
                before != store.folders.len()
            };
            if removed {
                c.finish(tag, "OK DELETE erledigt").await
            } else {
                c.finish(tag, "NO [NONEXISTENT] Ordner unbekannt").await
            }
        }
        "RENAME" => {
            let (from, to) = (arg(0), arg(1));
            let renamed = {
                let mut store = c.shared.store();
                let delimiter = store.delimiter;
                if store.folder(&from).is_none() || store.folder(&to).is_some() {
                    false
                } else {
                    let prefix = format!("{from}{delimiter}");
                    for f in &mut store.folders {
                        if f.name == from {
                            f.name.clone_from(&to);
                        } else if let Some(rest) = f.name.strip_prefix(&prefix) {
                            f.name = format!("{to}{delimiter}{rest}");
                        }
                    }
                    true
                }
            };
            if renamed {
                c.finish(tag, "OK RENAME erledigt").await
            } else {
                c.finish(tag, "NO Umbenennen nicht möglich").await
            }
        }
        "SUBSCRIBE" | "UNSUBSCRIBE" => {
            let on = name == "SUBSCRIBE";
            let found = {
                let mut store = c.shared.store();
                store
                    .folder_mut(&arg(0))
                    .map(|f| f.subscribed = on)
                    .is_some()
            };
            if found || !on {
                c.finish(tag, &format!("OK {name} erledigt")).await
            } else {
                c.finish(tag, "NO [NONEXISTENT] Ordner unbekannt").await
            }
        }
        "UNSELECT" | "CLOSE" => {
            c.selected = None;
            c.finish(tag, &format!("OK {name} erledigt")).await
        }
        _ => c.finish(tag, "BAD Unbekannter Befehl").await,
    }
}

fn status_line(c: &Conn, name: &str) -> Option<String> {
    let store = c.shared.store();
    let f = store.folder(name).filter(|f| f.selectable)?;
    let mut items = format!(
        "MESSAGES {} UIDNEXT {} UIDVALIDITY {} UNSEEN {}",
        f.messages.len(),
        f.uidnext,
        f.uidvalidity,
        f.unseen()
    );
    if c.cfg.condstore {
        items.push_str(&format!(" HIGHESTMODSEQ {}", f.highestmodseq));
    }
    Some(format!("* STATUS {} ({items})\r\n", c.mbox(&f.name)))
}

fn list_lines(c: &Conn, kind: &str, with_subscribed: bool, only_subscribed: bool) -> String {
    let store = c.shared.store();
    let delimiter = store.delimiter;
    let mut out = String::new();
    for f in &store.folders {
        if only_subscribed && !f.subscribed {
            continue;
        }
        let mut attrs: Vec<&str> = Vec::new();
        if !f.selectable {
            attrs.push("\\Noselect");
        }
        attrs.push(if store.has_children(&f.name) {
            "\\HasChildren"
        } else {
            "\\HasNoChildren"
        });
        if c.cfg.special_use
            && kind == "LIST"
            && let Some(su) = &f.special_use
        {
            attrs.push(su);
        }
        if with_subscribed && f.subscribed {
            attrs.push("\\Subscribed");
        }
        out.push_str(&format!(
            "* {kind} ({}) \"{delimiter}\" {}\r\n",
            attrs.join(" "),
            c.mbox(&f.name)
        ));
    }
    out
}

async fn select(c: &mut Conn, tag: &str, cmd: &str, name: &str, params: &str) -> io::Result<()> {
    let params = params.to_ascii_uppercase();
    if params.contains("QRESYNC") && !c.qresync {
        return c.finish(tag, "BAD QRESYNC nicht eingeschaltet").await;
    }
    if params.contains("CONDSTORE") && !c.cfg.condstore {
        return c.finish(tag, "BAD CONDSTORE unbekannt").await;
    }
    let out = {
        let store = c.shared.store();
        match store.folder(name).filter(|f| f.selectable) {
            None => None,
            Some(f) => {
                let mut out = String::from(
                    "* FLAGS (\\Answered \\Flagged \\Deleted \\Seen \\Draft)\r\n\
                     * OK [PERMANENTFLAGS (\\Answered \\Flagged \\Deleted \\Seen \\Draft \\*)] ok\r\n",
                );
                out.push_str(&format!("* {} EXISTS\r\n* 0 RECENT\r\n", f.messages.len()));
                out.push_str(&format!(
                    "* OK [UIDVALIDITY {}] UIDs valid\r\n",
                    f.uidvalidity
                ));
                out.push_str(&format!(
                    "* OK [UIDNEXT {}] Predicted next UID\r\n",
                    f.uidnext
                ));
                if c.cfg.condstore {
                    out.push_str(&format!(
                        "* OK [HIGHESTMODSEQ {}] Highest\r\n",
                        f.highestmodseq
                    ));
                }
                if let Some(start) = params.find("QRESYNC (") {
                    let inner = &params[start + "QRESYNC (".len()..];
                    let inner = inner.split(')').next().unwrap_or_default();
                    let mut parts = inner.split_whitespace();
                    let validity: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
                    let since: u64 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
                    let known = parts
                        .next()
                        .map(|s| parse_set(s.trim_matches('('), f.uidnext));
                    if validity == f.uidvalidity {
                        let mut gone: Vec<u32> = f
                            .expunged
                            .iter()
                            .filter(|(u, m)| {
                                *m > since && known.as_ref().is_none_or(|k| in_set(k, *u))
                            })
                            .map(|(u, _)| *u)
                            .collect();
                        gone.sort_unstable();
                        if !gone.is_empty() {
                            out.push_str(&format!("* VANISHED (EARLIER) {}\r\n", uid_set(&gone)));
                        }
                        for (i, m) in f.messages.iter().enumerate() {
                            if m.modseq > since {
                                out.push_str(&format!(
                                    "* {} FETCH (UID {} FLAGS {} MODSEQ ({}))\r\n",
                                    i + 1,
                                    m.uid,
                                    flag_list(&m.flags),
                                    m.modseq
                                ));
                            }
                        }
                    }
                }
                Some((out, f.name.clone()))
            }
        }
    };
    let Some((out, folder)) = out else {
        c.selected = None;
        return c.finish(tag, "NO Ordner unbekannt").await;
    };
    c.send(&out).await?;
    c.selected = Some(folder);
    c.read_only = cmd == "EXAMINE";
    let mode = if c.read_only {
        "READ-ONLY"
    } else {
        "READ-WRITE"
    };
    c.finish(tag, &format!("OK [{mode}] {cmd} erledigt")).await
}

async fn fetch(c: &mut Conn, tag: &str, set: &str, items: &str) -> io::Result<()> {
    let Some(sel) = c.selected.clone() else {
        return c.finish(tag, "BAD Kein Ordner gewählt").await;
    };
    let items = items.to_ascii_uppercase();
    let changed_since = number_after(&items, "CHANGEDSINCE");
    let want = |w: &str| items.contains(w);
    let (flags, envelope_, structure, date, size) = (
        want("FLAGS"),
        want("ENVELOPE"),
        want("BODYSTRUCTURE"),
        want("INTERNALDATE"),
        want("RFC822.SIZE"),
    );
    let modseq = c.cfg.condstore && (want("MODSEQ") || changed_since.is_some());
    let body = want("BODY[]") || want("BODY.PEEK[]");
    let references = want("HEADER.FIELDS (REFERENCES)");
    let messages: Vec<(usize, super::MockMessage)> = {
        let store = c.shared.store();
        let f = store.folder(&sel).expect("gewählt");
        let set = parse_set(set, f.max_uid());
        f.messages
            .iter()
            .enumerate()
            .filter(|(_, m)| in_set(&set, m.uid) && changed_since.is_none_or(|cs| m.modseq > cs))
            .map(|(i, m)| (i + 1, m.clone()))
            .collect()
    };
    let mut out: Vec<u8> = Vec::with_capacity(FLUSH_AT * 2);
    for (seq, m) in messages {
        out.extend_from_slice(format!("* {seq} FETCH (UID {}", m.uid).as_bytes());
        if flags {
            out.extend_from_slice(format!(" FLAGS {}", flag_list(&m.flags)).as_bytes());
        }
        if modseq {
            out.extend_from_slice(format!(" MODSEQ ({})", m.modseq).as_bytes());
        }
        if date {
            out.extend_from_slice(
                format!(
                    " INTERNALDATE \"{}\"",
                    format_internal_date(m.internal_date)
                )
                .as_bytes(),
            );
        }
        if size {
            out.extend_from_slice(format!(" RFC822.SIZE {}", m.raw.len()).as_bytes());
        }
        if envelope_ {
            out.extend_from_slice(format!(" ENVELOPE {}", envelope(&m.raw)).as_bytes());
        }
        if structure {
            out.extend_from_slice(format!(" BODYSTRUCTURE {}", body_structure(&m.raw)).as_bytes());
        }
        if references {
            let section = super::mailstore::references_section(&m.raw);
            out.extend_from_slice(
                format!(
                    " BODY[HEADER.FIELDS (REFERENCES)] {{{}}}\r\n",
                    section.len()
                )
                .as_bytes(),
            );
            out.extend_from_slice(section.as_bytes());
        }
        if body {
            out.extend_from_slice(format!(" BODY[] {{{}}}\r\n", m.raw.len()).as_bytes());
            out.extend_from_slice(&m.raw);
        }
        out.extend_from_slice(b")\r\n");
        if out.len() >= FLUSH_AT {
            send_bytes(c, &out).await?;
            out.clear();
        }
    }
    send_bytes(c, &out).await?;
    c.finish(tag, "OK FETCH erledigt").await
}

async fn store(c: &mut Conn, tag: &str, set: &str, op: &str, flags: &str) -> io::Result<()> {
    let Some(sel) = c.selected.clone() else {
        return c.finish(tag, "BAD Kein Ordner gewählt").await;
    };
    if c.read_only {
        return c.finish(tag, "NO Ordner nur lesend geöffnet").await;
    }
    let op = op.to_ascii_uppercase();
    let silent = op.ends_with(".SILENT");
    let flags: Vec<String> = flags
        .trim()
        .trim_start_matches('(')
        .trim_end_matches(')')
        .split_whitespace()
        .map(String::from)
        .collect();
    let (changed, out) = {
        let mut store = c.shared.store();
        let f = store.folder_mut(&sel).expect("gewählt");
        let set = parse_set(set, f.max_uid());
        let mut changed = Vec::new();
        let mut out = String::new();
        for i in 0..f.messages.len() {
            if !in_set(&set, f.messages[i].uid) {
                continue;
            }
            let before = f.messages[i].flags.clone();
            let mut now = before.clone();
            if op.starts_with('+') {
                for fl in &flags {
                    if !now.iter().any(|x| x.eq_ignore_ascii_case(fl)) {
                        now.push(fl.clone());
                    }
                }
            } else if op.starts_with('-') {
                now.retain(|x| !flags.iter().any(|fl| fl.eq_ignore_ascii_case(x)));
            } else {
                now.clone_from(&flags);
            }
            if now != before {
                let modseq = f.next_modseq();
                let m = &mut f.messages[i];
                m.flags = now;
                m.modseq = modseq;
                changed.push(m.uid);
            }
            if !silent {
                let m = &f.messages[i];
                out.push_str(&format!(
                    "* {} FETCH (UID {} FLAGS {})\r\n",
                    i + 1,
                    m.uid,
                    flag_list(&m.flags)
                ));
            }
        }
        (changed, out)
    };
    for uid in changed {
        c.shared.emit(c.id, &sel, EventKind::Flags(uid));
    }
    c.send(&out).await?;
    c.finish(tag, "OK STORE erledigt").await
}

/// `UID COPY`/`UID MOVE` mit COPYUID (RFC 4315, 6851).
async fn copy_or_move(
    c: &mut Conn,
    tag: &str,
    set: &str,
    target: &str,
    moving: bool,
) -> io::Result<()> {
    let Some(sel) = c.selected.clone() else {
        return c.finish(tag, "BAD Kein Ordner gewählt").await;
    };
    let result = {
        let mut store = c.shared.store();
        let src = store.folder(&sel).expect("gewählt");
        let set = parse_set(set, src.max_uid());
        let msgs: Vec<_> = src
            .messages
            .iter()
            .filter(|m| in_set(&set, m.uid))
            .cloned()
            .collect();
        match store.folder_mut(target).filter(|f| f.selectable) {
            None => None,
            Some(dst) => {
                let new: Vec<u32> = msgs
                    .iter()
                    .map(|m| dst.append(&m.raw, &m.flags, m.internal_date))
                    .collect();
                let validity = dst.uidvalidity;
                let dst_name = dst.name.clone();
                let mut gone = Vec::new();
                if moving {
                    let src = store.folder_mut(&sel).expect("gewählt");
                    for m in &msgs {
                        if let Some(seq) = src.expunge(m.uid) {
                            gone.push((m.uid, seq));
                        }
                    }
                }
                let join = |v: &[u32]| v.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
                let old: Vec<u32> = msgs.iter().map(|m| m.uid).collect();
                let code = (!new.is_empty())
                    .then(|| format!("[COPYUID {validity} {} {}] ", join(&old), join(&new)));
                Some((code, dst_name, gone))
            }
        }
    };
    let Some((code, dst, gone)) = result else {
        return c.finish(tag, "NO [TRYCREATE] Ziel unbekannt").await;
    };
    c.shared.emit(c.id, &dst, EventKind::New);
    let code = code.unwrap_or_default();
    if moving {
        let mut out = format!("* OK {code}Verschoben\r\n");
        out.push_str(&expunged_lines(c, &sel, &gone));
        c.send(&out).await?;
        c.finish(tag, "OK MOVE erledigt").await
    } else {
        c.finish(tag, &format!("OK {code}COPY erledigt")).await
    }
}

/// Meldet entfernte Mails an andere Verbindungen und liefert die Zeilen für diese.
fn expunged_lines(c: &Conn, folder: &str, gone: &[(u32, usize)]) -> String {
    let mut out = String::new();
    for (uid, seq) in gone {
        c.shared.emit(
            c.id,
            folder,
            EventKind::Expunge {
                uid: *uid,
                seq: *seq,
            },
        );
        if c.qresync {
            out.push_str(&format!("* VANISHED {uid}\r\n"));
        } else {
            out.push_str(&format!("* {seq} EXPUNGE\r\n"));
        }
    }
    out
}

/// `EXPUNGE` bzw. `UID EXPUNGE <set>`: entfernt Mails mit `\Deleted`.
async fn expunge(c: &mut Conn, tag: &str, set: Option<&str>) -> io::Result<()> {
    let Some(sel) = c.selected.clone() else {
        return c.finish(tag, "BAD Kein Ordner gewählt").await;
    };
    let gone = {
        let mut store = c.shared.store();
        let f = store.folder_mut(&sel).expect("gewählt");
        let set = set.map(|s| parse_set(s, f.max_uid()));
        let uids: Vec<u32> = f
            .messages
            .iter()
            .filter(|m| m.flags.iter().any(|x| x.eq_ignore_ascii_case("\\Deleted")))
            .filter(|m| set.as_ref().is_none_or(|s| in_set(s, m.uid)))
            .map(|m| m.uid)
            .collect();
        uids.into_iter()
            .filter_map(|uid| f.expunge(uid).map(|seq| (uid, seq)))
            .collect::<Vec<_>>()
    };
    let lines = expunged_lines(c, &sel, &gone);
    c.send(&lines).await?;
    c.finish(tag, "OK EXPUNGE erledigt").await
}

async fn append(c: &mut Conn, tag: &str, args: &[Vec<u8>]) -> io::Result<()> {
    if args.len() < 2 {
        return c.finish(tag, "BAD APPEND braucht Ordner und Mail").await;
    }
    let name = text(&args[0]);
    let raw = &args[args.len() - 1];
    let middle = args[1..args.len() - 1]
        .iter()
        .map(|a| text(a))
        .collect::<Vec<_>>()
        .join(" ");
    let (flags, date) = match middle.strip_prefix('(') {
        Some(rest) => {
            let (inside, after) = rest.split_once(')').unwrap_or((rest, ""));
            (
                inside.split_whitespace().map(String::from).collect(),
                after.trim().to_string(),
            )
        }
        None => (Vec::new(), middle.trim().to_string()),
    };
    let date = parse_internal_date(&date).unwrap_or(1_797_321_600);
    let result = {
        let mut store = c.shared.store();
        store.folder_mut(&name).filter(|f| f.selectable).map(|f| {
            let uid = f.append(raw, &flags, date);
            (f.uidvalidity, uid, f.name.clone())
        })
    };
    match result {
        Some((validity, uid, folder)) => {
            c.shared.emit(c.id, &folder, EventKind::New);
            c.finish(
                tag,
                &format!("OK [APPENDUID {validity} {uid}] APPEND erledigt"),
            )
            .await
        }
        None => c.finish(tag, "NO [TRYCREATE] Ordner unbekannt").await,
    }
}

/// IDLE bis `DONE`; meldet dabei Änderungen anderer Verbindungen. `false`: Verbindung zu.
pub(super) async fn idle(
    c: &mut Conn,
    tag: &str,
    events: &mut broadcast::Receiver<MockEvent>,
) -> io::Result<bool> {
    c.send("+ idling\r\n").await?;
    loop {
        tokio::select! {
            frame = c.read_frame() => {
                return match frame? {
                    Some(f) if f.trim_ascii().eq_ignore_ascii_case(b"DONE") => {
                        c.send(&format!("{tag} OK IDLE beendet\r\n")).await?;
                        Ok(true)
                    }
                    Some(_) => {
                        c.send(&format!("{tag} BAD DONE erwartet\r\n")).await?;
                        Ok(true)
                    }
                    None => Ok(false),
                };
            }
            ev = events.recv() => match ev {
                Ok(ev) => {
                    if let Some(line) = notification(c, &ev) {
                        c.send(&line).await?;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    let count = c.selected.as_ref().and_then(|s| {
                        c.shared.store().folder(s).map(|f| f.messages.len())
                    });
                    if let Some(n) = count {
                        c.send(&format!("* {n} EXISTS\r\n")).await?;
                    }
                }
                Err(broadcast::error::RecvError::Closed) => return Ok(false),
            },
        }
    }
}

/// Was eine Verbindung im IDLE über eine Änderung erfährt.
fn notification(c: &Conn, ev: &MockEvent) -> Option<String> {
    if ev.origin == c.id {
        return None;
    }
    let store = c.shared.store();
    let f = store.folder(&ev.folder)?;
    let selected = c.selected.as_deref().is_some_and(|s| same_name(s, &f.name));
    if selected {
        return Some(match &ev.kind {
            EventKind::New | EventKind::Reset => format!("* {} EXISTS\r\n", f.messages.len()),
            EventKind::Flags(uid) => {
                let seq = f.seq_of(*uid)?;
                let m = &f.messages[seq - 1];
                let modseq = if c.cfg.condstore {
                    format!(" MODSEQ ({})", m.modseq)
                } else {
                    String::new()
                };
                format!(
                    "* {seq} FETCH (UID {uid} FLAGS {}{modseq})\r\n",
                    flag_list(&m.flags)
                )
            }
            EventKind::Expunge { uid, seq } => {
                if c.qresync {
                    format!("* VANISHED {uid}\r\n")
                } else {
                    format!("* {seq} EXPUNGE\r\n")
                }
            }
        });
    }
    if c.notify {
        return Some(format!(
            "* STATUS {} (MESSAGES {} UIDNEXT {} UNSEEN {})\r\n",
            c.mbox(&f.name),
            f.messages.len(),
            f.uidnext,
            f.unseen()
        ));
    }
    None
}
