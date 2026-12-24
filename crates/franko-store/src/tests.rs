#![allow(clippy::unwrap_used)]

use franko_core::account::AccountId;
use franko_core::action::Action;

use super::*;

fn account() -> AccountId {
    AccountId::from_random([1; 8])
}

fn folder(name: &str) -> FolderInfo {
    FolderInfo {
        name: name.into(),
        delimiter: Some('/'),
        attributes: vec!["\\HasNoChildren".into()],
        special_use: None,
        subscribed: true,
        selectable: true,
    }
}

fn header(uid: u32, flags: &[&str], date: i64) -> MessageHeader {
    MessageHeader {
        uid,
        modseq: uid as u64,
        flags: flags.iter().map(|f| f.to_string()).collect(),
        internal_date: Some(date),
        size: 1000 + uid,
        envelope: Envelope {
            subject: Some(format!("Betreff {uid}")),
            from: vec![Address {
                name: Some("Anna".into()),
                mailbox: Some("anna".into()),
                host: Some("example.org".into()),
            }],
            message_id: Some(format!("<{uid}@example.org>")),
            ..Envelope::default()
        },
        structure: Some(Part {
            mime: "multipart/mixed".into(),
            children: vec![
                Part {
                    mime: "text/plain".into(),
                    ..Part::default()
                },
                Part {
                    mime: "application/pdf".into(),
                    disposition: Some("attachment".into()),
                    filename: Some("rechnung.pdf".into()),
                    ..Part::default()
                },
            ],
            ..Part::default()
        }),
        references: Vec::new(),
    }
}

#[test]
fn folder_list_is_merged_and_counted() {
    let s = Store::open_in_memory().unwrap();
    let a = account();
    assert!(
        s.sync_folder_list(
            &a,
            &[folder("INBOX"), folder("Archiv"), folder("Entw&APw-rfe")]
        )
        .unwrap()
    );
    assert!(
        !s.sync_folder_list(
            &a,
            &[folder("INBOX"), folder("Archiv"), folder("Entw&APw-rfe")]
        )
        .unwrap()
    );
    let inbox = s.folder_id(&a, "INBOX").unwrap().unwrap();
    s.upsert_headers(
        inbox,
        &[
            header(1, &["\\Seen"], 10),
            header(2, &[], 20),
            header(3, &["\\Deleted"], 30),
        ],
    )
    .unwrap();
    let folders = s.folders(&a).unwrap();
    assert_eq!(folders[0].info.name, "INBOX");
    assert_eq!(folders[0].display_name(), "Posteingang");
    assert_eq!((folders[0].total, folders[0].unseen), (2, 1));
    assert!(folders.iter().any(|f| f.display_name() == "Entwürfe"));

    // Archiv verschwindet am Server.
    let archiv = s.folder_id(&a, "Archiv").unwrap().unwrap();
    s.upsert_headers(archiv, &[header(1, &[], 1)]).unwrap();
    assert!(
        s.sync_folder_list(&a, &[folder("INBOX"), folder("Entw&APw-rfe")])
            .unwrap()
    );
    assert!(s.folder_id(&a, "Archiv").unwrap().is_none());
    assert_eq!(s.uids(archiv).unwrap(), Vec::<u32>::new());
}

#[test]
fn headers_flags_and_removal() {
    let s = Store::open_in_memory().unwrap();
    let a = account();
    s.sync_folder_list(&a, &[folder("INBOX")]).unwrap();
    let f = s.folder_id(&a, "INBOX").unwrap().unwrap();
    s.upsert_headers(f, &[header(5, &[], 50), header(7, &[], 70)])
        .unwrap();
    assert_eq!(s.max_uid(f).unwrap(), Some(7));
    let list = s.messages(f, 0, 10).unwrap();
    assert_eq!(list[0].uid, 7, "neueste zuerst");
    assert!(list[0].has_attachments);
    assert_eq!(list[0].from[0].email().as_deref(), Some("anna@example.org"));

    let n = s
        .update_flags(
            f,
            &[
                FlagUpdate {
                    uid: 5,
                    flags: vec!["\\Seen".into(), "$Work".into()],
                    modseq: 99,
                },
                FlagUpdate {
                    uid: 9,
                    flags: vec![],
                    modseq: 1,
                },
            ],
        )
        .unwrap();
    assert_eq!(n, 1, "unbekannte UID wird übergangen");
    assert_eq!(s.flags(f, 5).unwrap().unwrap(), vec!["\\Seen", "$Work"]);
    assert_eq!(s.folders(&a).unwrap()[0].unseen, 1);

    assert_eq!(s.remove_uids(f, &[5, 6]).unwrap(), 1);
    assert_eq!(s.uids(f).unwrap(), vec![7]);
}

#[test]
fn uidvalidity_reset_drops_messages_and_state() {
    let s = Store::open_in_memory().unwrap();
    let a = account();
    s.sync_folder_list(&a, &[folder("INBOX")]).unwrap();
    let f = s.folder_id(&a, "INBOX").unwrap().unwrap();
    s.upsert_headers(f, &[header(1, &[], 1)]).unwrap();
    s.set_body(f, 1, b"Subject: x\r\n\r\nHallo").unwrap();
    s.set_folder_state(
        f,
        FolderState {
            uidvalidity: Some(1),
            uidnext: Some(2),
            highestmodseq: Some(10),
        },
        0,
    )
    .unwrap();
    s.reset_folder(f, 2).unwrap();
    assert!(s.uids(f).unwrap().is_empty());
    assert_eq!(
        s.folder_state(f).unwrap(),
        FolderState {
            uidvalidity: Some(2),
            uidnext: None,
            highestmodseq: None
        }
    );
}

#[test]
fn bodies_are_shared_and_collected() {
    let dir = std::env::temp_dir().join(format!("franko-store-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let s = Store::open(&dir).unwrap();
    let a = account();
    s.sync_folder_list(&a, &[folder("INBOX"), folder("Kopie")])
        .unwrap();
    let inbox = s.folder_id(&a, "INBOX").unwrap().unwrap();
    let copy = s.folder_id(&a, "Kopie").unwrap().unwrap();
    s.upsert_headers(inbox, &[header(1, &[], 100)]).unwrap();
    s.upsert_headers(copy, &[header(1, &[], 100)]).unwrap();
    assert_eq!(s.uids_without_body(inbox, 50, 10_000).unwrap(), vec![1]);
    assert!(s.uids_without_body(inbox, 150, 10_000).unwrap().is_empty());
    assert!(
        s.uids_without_body(inbox, 50, 100).unwrap().is_empty(),
        "zu groß"
    );
    let raw = b"Subject: Hallo\r\n\r\nInhalt";
    s.set_body(inbox, 1, raw).unwrap();
    s.set_body(copy, 1, raw).unwrap();
    let files = || walk(&dir.join("blobs"));
    assert_eq!(files(), 1, "gleicher Inhalt nur einmal");
    s.remove_uids(inbox, &[1]).unwrap();
    assert_eq!(s.body(copy, 1).unwrap().unwrap(), raw);
    s.remove_uids(copy, &[1]).unwrap();
    assert_eq!(files(), 0, "unbenutzter Inhalt gelöscht");
    drop(s);
    // Wieder öffnen: Schema bleibt, kein zweites Anlegen.
    let s = Store::open(&dir).unwrap();
    assert!(s.folder_id(&a, "INBOX").unwrap().is_some());
    // Unter Windows lässt sich die geöffnete Datenbank nicht löschen.
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

fn walk(dir: &std::path::Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .filter_map(std::result::Result::ok)
        .map(|e| {
            if e.path().is_dir() {
                walk(&e.path())
            } else {
                1
            }
        })
        .sum()
}

#[test]
fn newer_schema_is_refused() {
    let dir = std::env::temp_dir().join(format!("franko-store-new-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let conn = rusqlite::Connection::open(dir.join("cache.sqlite")).unwrap();
    conn.pragma_update(None, "user_version", 99).unwrap();
    drop(conn);
    match Store::open(&dir) {
        Err(StoreError::TooNew { found: 99, .. }) => {}
        other => panic!("{other:?}"),
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn queue_keeps_order_and_survives_failures() {
    let s = Store::open_in_memory().unwrap();
    let a = account();
    let other = AccountId::from_random([2; 8]);
    let act = |uid| Action::SetFlags {
        folder: "INBOX".into(),
        uidvalidity: 1,
        uid,
        add: vec!["\\Seen".into()],
        remove: vec![],
    };
    let first = s.enqueue(&a, &act(1), 0).unwrap();
    s.enqueue(&other, &act(9), 0).unwrap();
    s.enqueue(&a, &act(2), 0).unwrap();
    s.queue_failed(first, "Server nicht erreichbar").unwrap();
    let q = s.queued(&a).unwrap();
    assert_eq!(
        q.iter().map(|e| e.action.clone()).collect::<Vec<_>>(),
        vec![act(1), act(2)]
    );
    assert_eq!(q[0].attempts, 1);
    s.dequeue(first).unwrap();
    assert_eq!(s.queued(&a).unwrap().len(), 1);
    s.delete_account(&a).unwrap();
    assert!(s.queued(&a).unwrap().is_empty());
    assert_eq!(s.queued(&other).unwrap().len(), 1);
}

#[test]
fn local_flags_change_immediately() {
    let s = Store::open_in_memory().unwrap();
    let a = account();
    s.sync_folder_list(&a, &[folder("INBOX")]).unwrap();
    let f = s.folder_id(&a, "INBOX").unwrap().unwrap();
    s.upsert_headers(f, &[header(1, &["\\Flagged"], 1)])
        .unwrap();
    assert!(
        s.set_flags_local(f, 1, &["\\Seen".into()], &["\\flagged".into()])
            .unwrap()
    );
    assert_eq!(s.flags(f, 1).unwrap().unwrap(), vec!["\\Seen"]);
    assert!(!s.set_flags_local(f, 2, &[], &[]).unwrap());
}

#[test]
fn attachment_detection() {
    let inline_image = Part {
        mime: "multipart/related".into(),
        children: vec![
            Part {
                mime: "text/html".into(),
                ..Part::default()
            },
            Part {
                mime: "image/png".into(),
                disposition: Some("inline".into()),
                filename: Some("logo.png".into()),
                ..Part::default()
            },
        ],
        ..Part::default()
    };
    assert!(!inline_image.has_attachments());
    let named = Part {
        mime: "application/zip".into(),
        filename: Some("a.zip".into()),
        ..Part::default()
    };
    assert!(named.has_attachments());
    let text_named = Part {
        mime: "text/plain".into(),
        filename: Some("notiz.txt".into()),
        ..Part::default()
    };
    assert!(!text_named.has_attachments());
}

#[test]
fn lost_blob_counts_as_not_loaded() {
    let root = std::env::temp_dir().join(format!("franko-store-split-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let s = Store::open_split(&root.join("data"), &root.join("cache")).unwrap();
    let account = AccountId::from_random([3; 8]);
    s.sync_folder_list(&account, &[folder("INBOX")]).unwrap();
    let inbox = s.folder_id(&account, "INBOX").unwrap().unwrap();
    s.upsert_headers(inbox, &[header(1, &[], 100)]).unwrap();
    s.set_body(inbox, 1, b"Inhalt").unwrap();
    assert!(root.join("data/cache.sqlite").exists());
    assert_eq!(s.body(inbox, 1).unwrap().as_deref(), Some(&b"Inhalt"[..]));
    std::fs::remove_dir_all(root.join("cache")).unwrap();
    assert_eq!(s.body(inbox, 1).unwrap(), None);
    assert_eq!(s.uids_without_body(inbox, 0, u32::MAX).unwrap(), vec![1]);
    let _ = std::fs::remove_dir_all(&root);
}

fn mail(
    uid: u32,
    subject: &str,
    from: &str,
    flags: &[&str],
    date: i64,
    size: u32,
) -> MessageHeader {
    let mut h = header(uid, flags, date);
    h.envelope.subject = Some(subject.into());
    h.envelope.from[0].name = Some(from.into());
    h.size = size;
    if uid.is_multiple_of(2) {
        h.structure = None;
    }
    h
}

#[test]
fn list_sorts_filters_and_decodes() {
    let s = Store::open_in_memory().unwrap();
    let a = account();
    s.sync_folder_list(&a, &[folder("INBOX")]).unwrap();
    let f = s.folder_id(&a, "INBOX").unwrap().unwrap();
    s.upsert_headers(
        f,
        &[
            mail(
                1,
                "Re: Zebra",
                "=?UTF-8?Q?=C3=96tzi?=",
                &["\\Seen"],
                10,
                300,
            ),
            mail(2, "apfel", "bert", &[], 30, 100),
            mail(3, "=?UTF-8?B?w4RyZ2Vy?=", "Carla", &["\\Flagged"], 20, 200),
        ],
    )
    .unwrap();
    let uids = |q: ListQuery| -> Vec<u32> {
        let ids = s.message_ids(&[f], q).unwrap();
        s.summaries(&ids).unwrap().iter().map(|m| m.uid).collect()
    };
    let q = |sort| ListQuery {
        sort,
        ..ListQuery::default()
    };
    assert_eq!(uids(q(SortKey::Date)), vec![2, 3, 1], "neueste zuerst");
    assert_eq!(uids(q(SortKey::From)), vec![2, 3, 1], "bert, Carla, Ötzi");
    assert_eq!(
        uids(q(SortKey::Subject)),
        vec![2, 3, 1],
        "apfel, Ärger, (Re:) Zebra"
    );
    assert_eq!(uids(q(SortKey::Size)), vec![1, 3, 2], "größte zuerst");
    assert_eq!(
        uids(ListQuery {
            reverse: true,
            ..q(SortKey::Date)
        }),
        vec![1, 3, 2]
    );
    assert_eq!(
        uids(ListQuery {
            unread: true,
            ..ListQuery::default()
        }),
        vec![2, 3]
    );
    assert_eq!(
        uids(ListQuery {
            flagged: true,
            ..ListQuery::default()
        }),
        vec![3]
    );
    assert_eq!(
        uids(ListQuery {
            attachments: true,
            ..ListQuery::default()
        }),
        vec![3, 1]
    );
    let ids = s.message_ids(&[f], ListQuery::default()).unwrap();
    let rows = s.summaries(&[ids[2], 999_999, ids[0]]).unwrap();
    assert_eq!(rows.len(), 2, "unbekannte ID fällt weg");
    assert_eq!(rows[0].from_text, "Ötzi");
    assert_eq!(rows[0].subject_text, "Re: Zebra");
    assert_eq!(rows[1].folder, f);
    assert_eq!(s.summary(ids[1]).unwrap().unwrap().subject_text, "Ärger");
    assert!(s.message_ids(&[], ListQuery::default()).unwrap().is_empty());

    s.set_body(f, 3, b"Subject: x\r\n\r\ny").unwrap();
    assert_eq!(
        s.body_by_id(ids[1]).unwrap().unwrap(),
        b"Subject: x\r\n\r\ny"
    );
    assert_eq!(s.body_by_id(ids[0]).unwrap(), None);
}

/// Ein Cache aus M03 (Schema 1) bekommt die Listentexte beim Öffnen nachgetragen.
#[test]
fn old_cache_gets_texts_backfilled() {
    let dir = std::env::temp_dir().join(format!("franko-store-v1-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    {
        let s = Store::open(&dir).unwrap();
        let a = account();
        s.sync_folder_list(&a, &[folder("INBOX")]).unwrap();
        let f = s.folder_id(&a, "INBOX").unwrap().unwrap();
        s.upsert_headers(
            f,
            &[mail(1, "=?UTF-8?Q?Gr=C3=BC=C3=9Fe?=", "Anna", &[], 1, 1)],
        )
        .unwrap();
        // So sähe eine Zeile aus, die M03 geschrieben hat.
        s.conn()
            .execute_batch(
                "UPDATE messages SET subject_text = NULL, from_text = NULL, \
                 subject_sort = NULL, from_sort = NULL",
            )
            .unwrap();
    }
    let s = Store::open(&dir).unwrap();
    let f = s.folder_id(&account(), "INBOX").unwrap().unwrap();
    let row = &s.messages(f, 0, 1).unwrap()[0];
    assert_eq!(row.subject_text, "Grüße");
    assert_eq!(row.from_text, "Anna");
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Ein Cache aus Schema 7 kann Betreffs mit Zeilenumbruch enthalten; sie werden einzeilig.
#[test]
fn old_cache_loses_line_breaks_in_texts() {
    let dir = std::env::temp_dir().join(format!("franko-store-v7-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    {
        let s = Store::open(&dir).unwrap();
        let a = account();
        s.sync_folder_list(&a, &[folder("INBOX")]).unwrap();
        let f = s.folder_id(&a, "INBOX").unwrap().unwrap();
        s.upsert_headers(
            f,
            &[
                mail(1, "=?UTF-8?Q?=0D=0ADein_Abo?=", "Anna", &[], 1, 1),
                mail(2, "Hallo", "Bob", &[], 2, 2),
            ],
        )
        .unwrap();
        // Zeile 2 trägt eine Marke: Unauffällige Texte rechnet die Migration nicht neu.
        s.conn()
            .execute_batch(
                "UPDATE messages SET subject_text = char(13, 10) || 'Dein Abo' WHERE uid = 1; \
                 UPDATE messages SET subject_text = 'unberührt' WHERE uid = 2; \
                 PRAGMA user_version = 7;",
            )
            .unwrap();
    }
    let s = Store::open(&dir).unwrap();
    let f = s.folder_id(&account(), "INBOX").unwrap().unwrap();
    let mut texts: Vec<String> = s
        .messages(f, 0, 2)
        .unwrap()
        .into_iter()
        .map(|r| r.subject_text)
        .collect();
    texts.sort();
    assert_eq!(texts, ["Dein Abo", "unberührt"]);
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn wrote_to_finds_recipients_in_sent_folders() {
    let s = Store::open_in_memory().unwrap();
    let a = account();
    s.sync_folder_list(&a, &[folder("INBOX"), folder("Sent")])
        .unwrap();
    let inbox = s.folder_id(&a, "INBOX").unwrap().unwrap();
    let sent = s.folder_id(&a, "Sent").unwrap().unwrap();
    let mut out = header(1, &["\\Seen"], 10);
    out.envelope.to = vec![Address {
        name: Some("Bob".into()),
        mailbox: Some("Bob".into()),
        host: Some("Example.ORG".into()),
    }];
    out.envelope.cc = vec![Address {
        name: None,
        mailbox: Some("carla".into()),
        host: Some("example.org".into()),
    }];
    s.upsert_headers(sent, &[out]).unwrap();
    let mut incoming = header(1, &[], 10);
    incoming.envelope.to = vec![Address {
        name: None,
        mailbox: Some("dora".into()),
        host: Some("example.org".into()),
    }];
    s.upsert_headers(inbox, &[incoming]).unwrap();
    assert!(s.wrote_to(&[sent], "bob@example.org").unwrap());
    assert!(s.wrote_to(&[sent], "CARLA@example.org").unwrap());
    assert!(
        !s.wrote_to(&[sent], "dora@example.org").unwrap(),
        "nur Gesendet zählt"
    );
    assert!(
        !s.wrote_to(&[sent], "ob@example.org").unwrap(),
        "ganze Adresse"
    );
    assert!(!s.wrote_to(&[], "bob@example.org").unwrap());
    assert!(!s.wrote_to(&[sent], "kein-at").unwrap());
}

#[test]
fn references_are_stored_for_threads() {
    let s = Store::open_in_memory().unwrap();
    let a = account();
    s.sync_folder_list(&a, &[folder("INBOX")]).unwrap();
    let f = s.folder_id(&a, "INBOX").unwrap().unwrap();
    let mut first = header(1, &["\\Seen"], 10);
    first.envelope.message_id = Some("<a@x>".into());
    let mut reply = header(2, &[], 20);
    reply.envelope.message_id = Some("<b@x>".into());
    reply.envelope.in_reply_to = Some("<a@x>".into());
    reply.references = vec!["root@x".into(), "a@x".into()];
    s.upsert_headers(f, &[first, reply]).unwrap();
    let mut rows = s.thread_rows(&[f]).unwrap();
    rows.sort_by_key(|r| r.internal_date);
    assert_eq!(rows.len(), 2);
    assert!(rows[0].references.is_empty());
    assert!(rows[0].seen);
    assert_eq!(rows[1].references, ["root@x", "a@x"]);
    assert_eq!(rows[1].in_reply_to.as_deref(), Some("<a@x>"));
    assert_eq!(rows[1].subject_text, "Betreff 2");
    assert_eq!(rows[1].from_text, "Anna");
    assert!(rows[1].has_attachments);
    assert!(s.thread_rows(&[]).unwrap().is_empty());
}

/// Die beim Schreiben berechneten Konversationen gleichen denen des vollständigen Verfahrens
/// (JWZ, `thread::build`) – in jeder Reihenfolge des Eintreffens und nach der Migration.
#[test]
fn stored_threads_match_the_full_algorithm() {
    for seed in 1..=20 {
        threads_match(seed);
    }
}

fn threads_match(seed: u64) {
    use franko_core::thread::{ThreadInput, build, group};
    let s = Store::open_in_memory().unwrap();
    let a = account();
    s.sync_folder_list(&a, &[folder("INBOX")]).unwrap();
    let f = s.folder_id(&a, "INBOX").unwrap().unwrap();
    let mut x = seed;
    let mut random = |n: u64| {
        x = x
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (x >> 33) % n
    };
    // Bäume aus Antworten: Jede Mail kennt die Kette ihrer Vorgänger, manche nur den letzten,
    // manche gar keinen (dann zählt der Betreff); jede siebte Mail fehlt im Cache.
    let mut chains: Vec<(u32, Vec<String>, u32)> = Vec::new();
    let mut mails = Vec::new();
    for uid in 1..=600u32 {
        let mut h = header(uid, &[], i64::from(uid) * 10);
        let parent = (random(3) > 0 && !chains.is_empty())
            .then(|| chains[random(chains.len() as u64) as usize].clone());
        let own = format!("{uid}@example.org");
        let (topic, chain) = match parent {
            None => (uid, vec![own]),
            Some((_, mut chain, topic)) => {
                h.envelope.subject = Some(format!("Re: Betreff {topic}"));
                let last = chain.last().cloned().unwrap();
                match random(6) {
                    0 => {}
                    1 => h.envelope.in_reply_to = Some(format!("<{last}>")),
                    _ => {
                        h.envelope.in_reply_to = Some(format!("<{last}>"));
                        h.references = chain.clone();
                    }
                }
                // Wer keine Verweise nennt, beginnt für die Nächsten eine neue Kette.
                if h.envelope.in_reply_to.is_none() {
                    chain.clear();
                }
                chain.push(own);
                (topic, chain)
            }
        };
        chains.push((uid, chain, topic));
        if !uid.is_multiple_of(7) {
            mails.push(h);
        }
    }
    let expected = || {
        let rows = s.thread_rows(&[f]).unwrap();
        let inputs: Vec<ThreadInput> = rows
            .iter()
            .map(|r| ThreadInput {
                id: r.id,
                message_id: r.message_id.clone(),
                in_reply_to: r.in_reply_to.clone(),
                references: r.references.clone(),
                subject: r.subject_text.clone(),
                date: r.internal_date.unwrap_or(0),
            })
            .collect();
        let mut sets: Vec<Vec<i64>> = build(&inputs).iter().map(|t| t.ids()).collect();
        sets.iter_mut().for_each(|t| t.sort_unstable());
        sets.sort();
        sets
    };
    let stored = || {
        let marks = s.thread_marks(&[f]).unwrap();
        let mails: Vec<_> = marks.iter().map(|m| m.mail).collect();
        let mut sets: std::collections::BTreeMap<usize, Vec<i64>> = Default::default();
        for (m, n) in mails.iter().zip(group(&mails)) {
            sets.entry(n).or_default().push(m.id);
        }
        let mut sets: Vec<Vec<i64>> = sets.into_values().collect();
        sets.iter_mut().for_each(|t| t.sort_unstable());
        sets.sort();
        sets
    };
    // Neueste zuerst (erster Abgleich), dann alles noch einmal in anderer Reihenfolge.
    mails.reverse();
    s.upsert_headers(f, &mails).unwrap();
    assert_eq!(stored(), expected(), "Zufallsreihe {seed}");
    assert!(expected().len() > 100 && expected().iter().any(|t| t.len() > 5));
    s.reset_folder(f, 9).unwrap();
    mails.sort_by_key(|h| h.uid.wrapping_mul(2_654_435_761));
    s.upsert_headers(f, &mails).unwrap();
    assert_eq!(stored(), expected(), "Zufallsreihe {seed}");
    // Älterer Cache: Die Migration rechnet dasselbe aus.
    s.tx(|tx| {
        tx.execute_batch(
            "UPDATE messages SET thread = NULL, thread_subject = 0, thread_kind = 0;
             DELETE FROM thread_refs;",
        )?;
        crate::threads::fill(tx)
    })
    .unwrap();
    assert_eq!(stored(), expected(), "Zufallsreihe {seed}");
    // Mit dem Konto verschwinden auch die Verweise.
    s.clear_cache(&a).unwrap();
    let left: i64 = s
        .conn()
        .query_row("SELECT COUNT(*) FROM thread_refs", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 0);
}

/// Zwei Ordner mit UIDVALIDITY, drei Mails im Posteingang.
fn moving_setup() -> (Store, AccountId, FolderId, FolderId, Vec<i64>) {
    let s = Store::open_in_memory().unwrap();
    let a = account();
    s.sync_folder_list(&a, &[folder("INBOX"), folder("Archiv"), folder("Junk")])
        .unwrap();
    let inbox = s.folder_id(&a, "INBOX").unwrap().unwrap();
    let archive = s.folder_id(&a, "Archiv").unwrap().unwrap();
    for f in [inbox, archive, s.folder_id(&a, "Junk").unwrap().unwrap()] {
        s.set_folder_state(
            f,
            FolderState {
                uidvalidity: Some(7),
                uidnext: Some(10),
                highestmodseq: None,
            },
            0,
        )
        .unwrap();
    }
    s.upsert_headers(
        inbox,
        &[
            header(1, &[], 100),
            header(2, &[], 200),
            header(3, &["$NotJunk"], 300),
        ],
    )
    .unwrap();
    let ids = s.message_ids(&[inbox], ListQuery::default()).unwrap();
    (s, a, inbox, archive, ids)
}

/// Eine noch wartende Flag-Änderung bleibt sichtbar, auch wenn der Abgleich vorher den alten
/// Stand vom Server holt; ist sie erledigt, gilt wieder der Server.
#[test]
fn pending_flag_changes_survive_server_flags() {
    let (s, a, inbox, archive, ids) = moving_setup();
    // Neueste zuerst: ids[2] ist UID 1, ids[1] UID 2.
    let seen = || vec!["\\Seen".to_owned()];
    assert_eq!(
        s.queue_flags(&a, ids[2], &seen(), &[], 1).unwrap(),
        Moved::Queued
    );
    // Eine Mail unterwegs ins Archiv, dabei als gelesen markiert.
    s.queue_move(&a, ids[1], archive, &seen(), &[], 1).unwrap();
    // Der Abgleich bringt den Stand vor den Änderungen.
    let stale = |uid| FlagUpdate {
        uid,
        flags: vec!["$Label".into()],
        modseq: 50,
    };
    s.update_flags(inbox, &[stale(1), stale(2), stale(3)])
        .unwrap();
    let mut first = s.flags(inbox, 1).unwrap().unwrap();
    first.sort();
    assert_eq!(first, ["$Label", "\\Seen"], "wartendes Gelesen bleibt");
    let mut second = s.flags(inbox, 2).unwrap().unwrap();
    second.sort();
    assert_eq!(
        second,
        ["$Label", "\\Seen"],
        "Flags des Verschiebens bleiben"
    );
    assert_eq!(s.flags(inbox, 3).unwrap().unwrap(), ["$Label"]);

    // Erledigt: wieder der Server.
    for e in s.queued(&a).unwrap() {
        s.dequeue(e.id).unwrap();
    }
    s.update_flags(inbox, &[stale(1)]).unwrap();
    assert_eq!(s.flags(inbox, 1).unwrap().unwrap(), ["$Label"]);
}

fn shown(s: &Store, f: FolderId) -> usize {
    s.message_ids(&[f], ListQuery::default()).unwrap().len()
}

fn counts(s: &Store, a: &AccountId, name: &str) -> (u32, u32) {
    let f = s
        .folders(a)
        .unwrap()
        .into_iter()
        .find(|f| f.info.name == name)
        .unwrap();
    (f.total, f.unseen)
}

#[test]
fn move_shows_in_target_until_the_server_did_it() {
    let (s, a, inbox, archive, ids) = moving_setup();
    let id = ids[0];
    assert_eq!(
        s.queue_move(&a, id, archive, &[], &[], 1).unwrap(),
        Moved::Queued
    );
    assert_eq!((shown(&s, inbox), shown(&s, archive)), (2, 1));
    assert_eq!(counts(&s, &a, "Archiv"), (1, 1));
    assert_eq!(counts(&s, &a, "INBOX"), (2, 2));
    let m = s.summary(id).unwrap().unwrap();
    assert_eq!((m.folder, m.shown_folder()), (inbox, archive));
    // Die echte UID bleibt: ein Abgleich des Posteingangs holt die Mail nicht erneut.
    assert!(s.uids(inbox).unwrap().contains(&m.uid));

    let queue = s.queued(&a).unwrap();
    assert_eq!(queue.len(), 1);
    let Action::Move { target, uid, .. } = &queue[0].action else {
        panic!("{queue:?}")
    };
    assert_eq!((target.as_str(), *uid), ("Archiv", m.uid));
    let old_uid = m.uid;

    // Server meldet COPYUID 42: die Zeile wandert mit neuer UID ins Archiv.
    s.finish_move(&a, queue[0].id, &queue[0].action, Some(42), 2)
        .unwrap();
    assert!(s.queued(&a).unwrap().is_empty());
    let m = s.summary(id).unwrap().unwrap();
    assert_eq!((m.folder, m.uid, m.moving_to), (archive, 42, None));
    assert!(!s.uids(inbox).unwrap().contains(&old_uid));
}

#[test]
fn undo_before_replay_cancels_and_after_replay_moves_back() {
    let (s, a, inbox, archive, ids) = moving_setup();
    let junk = s.folder_id(&a, "Junk").unwrap().unwrap();
    // Spam: Flags wandern mit.
    let id = ids[0];
    let spam = |s: &Store| {
        s.queue_move(&a, id, junk, &["$Junk".into()], &["$NotJunk".into()], 1)
            .unwrap()
    };
    assert_eq!(spam(&s), Moved::Queued);
    assert!(
        s.summary(id)
            .unwrap()
            .unwrap()
            .flags
            .contains(&"$Junk".into())
    );
    // Rückgängig, bevor der Server es tat: Eintrag weg, Flags zurück an den Server gemeldet.
    assert_eq!(
        s.queue_move(&a, id, inbox, &[], &["$Junk".into()], 2)
            .unwrap(),
        Moved::Cancelled
    );
    assert_eq!((shown(&s, inbox), shown(&s, junk)), (3, 0));
    let m = s.summary(id).unwrap().unwrap();
    assert!(m.moving_to.is_none() && !m.flags.contains(&"$Junk".into()));
    assert!(
        s.queued(&a)
            .unwrap()
            .iter()
            .all(|q| !matches!(q.action, Action::Move { .. })),
        "kein Verschieben mehr"
    );
    for q in s.queued(&a).unwrap() {
        s.dequeue(q.id).unwrap();
    }

    // Verschieben, Server führt aus, dann Rückgängig: neuer Eintrag aus dem Archiv zurück.
    s.queue_move(&a, id, archive, &[], &[], 3).unwrap();
    let q = s.queued(&a).unwrap().remove(0);
    s.finish_move(&a, q.id, &q.action, Some(42), 4).unwrap();
    assert_eq!(
        s.queue_move(&a, id, inbox, &[], &[], 5).unwrap(),
        Moved::Queued
    );
    let q = s.queued(&a).unwrap().remove(0);
    let Action::Move {
        folder,
        uid,
        target,
        ..
    } = &q.action
    else {
        panic!()
    };
    assert_eq!(
        (folder.as_str(), *uid, target.as_str()),
        ("Archiv", 42, "INBOX")
    );
    assert_eq!((shown(&s, inbox), shown(&s, archive)), (3, 0));
}

#[test]
fn undo_while_the_engine_moves_is_caught_up() {
    let (s, a, inbox, archive, ids) = moving_setup();
    let id = ids[1];
    s.queue_move(&a, id, archive, &[], &[], 1).unwrap();
    // Engine hat den Eintrag gelesen und verschiebt gerade …
    let q = s.queued(&a).unwrap().remove(0);
    // … da macht der Nutzer es rückgängig.
    assert_eq!(
        s.queue_move(&a, id, inbox, &[], &[], 2).unwrap(),
        Moved::Cancelled
    );
    // Engine meldet Erfolg: Mail liegt am Server im Archiv – also zurück in den Posteingang.
    s.finish_move(&a, q.id, &q.action, Some(50), 3).unwrap();
    let back = s.queued(&a).unwrap();
    assert_eq!(back.len(), 1);
    let Action::Move {
        folder,
        uid,
        target,
        ..
    } = &back[0].action
    else {
        panic!()
    };
    assert_eq!(
        (folder.as_str(), *uid, target.as_str()),
        ("Archiv", 50, "INBOX")
    );
    assert_eq!(
        (shown(&s, inbox), shown(&s, archive)),
        (3, 0),
        "zeigt den Wunsch"
    );

    // Umziehen, während unterwegs: Eintrag zeigt aufs neue Ziel.
    let other = ids[2];
    let junk = s.folder_id(&a, "Junk").unwrap().unwrap();
    s.queue_move(&a, other, archive, &[], &[], 4).unwrap();
    s.queue_move(&a, other, junk, &[], &[], 5).unwrap();
    assert_eq!(s.queued(&a).unwrap().len(), 2, "kein zweiter Eintrag");
    assert_eq!((shown(&s, archive), shown(&s, junk)), (0, 1));
}

#[test]
fn actions_queued_while_the_engine_moves_follow_the_mail() {
    let (s, a, inbox, archive, ids) = moving_setup();
    let junk = s.folder_id(&a, "Junk").unwrap().unwrap();
    // Spam, die Engine verschiebt gerade; „Kein Spam“ streicht und meldet die Flags.
    let id = ids[0];
    s.queue_move(&a, id, junk, &["$Junk".into()], &[], 1)
        .unwrap();
    let q = s.queued(&a).unwrap().remove(0);
    assert_eq!(
        s.queue_move(&a, id, inbox, &["$NotJunk".into()], &["$Junk".into()], 2)
            .unwrap(),
        Moved::Cancelled
    );
    s.finish_move(&a, q.id, &q.action, Some(60), 3).unwrap();
    let queue = s.queued(&a).unwrap();
    let steps: Vec<(&str, &str, u32)> = queue
        .iter()
        .map(|q| match &q.action {
            Action::SetFlags { folder, uid, .. } => ("flags", folder.as_str(), *uid),
            Action::Move { folder, uid, .. } => ("move", folder.as_str(), *uid),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        steps,
        [("flags", "Junk", 60), ("move", "Junk", 60)],
        "Flags am neuen Platz, dann zurück"
    );

    // Gestrichen und gleich woandershin: der neue Eintrag führt, kein Zurück.
    for q in queue {
        s.dequeue(q.id).unwrap();
    }
    let id = ids[1];
    s.queue_move(&a, id, junk, &[], &[], 4).unwrap();
    let q = s.queued(&a).unwrap().remove(0);
    s.queue_move(&a, id, inbox, &[], &[], 5).unwrap();
    s.queue_move(&a, id, archive, &[], &[], 6).unwrap();
    s.finish_move(&a, q.id, &q.action, Some(61), 7).unwrap();
    let queue = s.queued(&a).unwrap();
    assert_eq!(queue.len(), 1);
    let Action::Move {
        folder,
        uid,
        target,
        ..
    } = &queue[0].action
    else {
        panic!("{queue:?}")
    };
    assert_eq!(
        (folder.as_str(), *uid, target.as_str()),
        ("Junk", 61, "Archiv")
    );
    let m = s.summary(id).unwrap().unwrap();
    assert_eq!((m.folder, m.uid, m.moving_to), (junk, 61, Some(archive)));

    // … und wieder zurück ans Ziel der Engine: wird zum bloßen Abgleich, nichts mehr unterwegs.
    for q in queue {
        s.dequeue(q.id).unwrap();
    }
    let id = ids[2];
    s.queue_move(&a, id, junk, &[], &[], 8).unwrap();
    let q = s.queued(&a).unwrap().remove(0);
    s.queue_move(&a, id, inbox, &[], &[], 9).unwrap();
    s.queue_move(&a, id, junk, &[], &[], 10).unwrap();
    s.finish_move(&a, q.id, &q.action, Some(62), 11).unwrap();
    assert!(s.queued(&a).unwrap().is_empty());
    let m = s.summary(id).unwrap().unwrap();
    assert_eq!((m.folder, m.uid, m.moving_to), (junk, 62, None));
}

#[test]
fn copy_expunge_and_folder_actions() {
    let (s, a, inbox, archive, ids) = moving_setup();
    assert!(s.queue_copy(&a, ids[0], archive, 1).unwrap());
    assert_eq!(shown(&s, archive), 0, "Kopie erst nach dem Abgleich");
    assert!(!s.queue_copy(&a, ids[0], inbox, 1).unwrap(), "schon dort");

    s.queue_move(&a, ids[1], archive, &[], &[], 2).unwrap();
    assert!(s.queue_expunge(&a, ids[1], 3).unwrap());
    assert_eq!((shown(&s, inbox), shown(&s, archive)), (2, 0));
    let kinds: Vec<&str> = s
        .queued(&a)
        .unwrap()
        .iter()
        .map(|q| q.action.label())
        .collect();
    assert_eq!(kinds, ["copy", "expunge"], "Verschieben gestrichen");

    assert_eq!(counts(&s, &a, "INBOX"), (2, 2));
    let mut marked = s
        .queue_mark_all_seen(&a, inbox, 4)
        .unwrap()
        .expect("abgeglichen");
    marked.sort_unstable();
    let mut unseen = vec![ids[0], ids[2]];
    unseen.sort_unstable();
    assert_eq!(
        marked, unseen,
        "die bis eben ungelesenen Mails (für Rückgängig)"
    );
    assert_eq!(counts(&s, &a, "INBOX"), (2, 0));
    assert!(s.queue_empty(&a, inbox, 5).unwrap());
    assert_eq!(shown(&s, inbox), 0);
    let kinds: Vec<&str> = s
        .queued(&a)
        .unwrap()
        .iter()
        .map(|q| q.action.label())
        .collect();
    assert_eq!(kinds, ["copy", "expunge", "mark-all-seen", "empty"]);
}

#[test]
fn move_without_new_uid_drops_the_row_until_the_target_syncs() {
    let (s, a, inbox, archive, ids) = moving_setup();
    s.queue_move(&a, ids[0], archive, &[], &[], 1).unwrap();
    let q = s.queued(&a).unwrap().remove(0);
    s.finish_move(&a, q.id, &q.action, None, 2).unwrap();
    assert_eq!((shown(&s, inbox), shown(&s, archive)), (2, 0));
    assert!(s.summary(ids[0]).unwrap().is_none());
    // Mail am Server weg: Verschieben aufgegeben, Mail bleibt sichtbar bis zum Abgleich.
    s.queue_move(&a, ids[1], archive, &[], &[], 3).unwrap();
    let q = s.queued(&a).unwrap().remove(0);
    s.abandon_move(&a, &q.action).unwrap();
    s.dequeue(q.id).unwrap();
    assert_eq!(shown(&s, inbox), 2);
}

#[test]
fn transfer_appends_in_the_other_account_and_keeps_the_content() {
    let (s, a, inbox, archive, ids) = moving_setup();
    let b = AccountId::from_random([5; 8]);
    s.sync_folder_list(&b, &[folder("INBOX"), folder("Projekte")])
        .unwrap();
    let projekte = s.folder_id(&b, "Projekte").unwrap().unwrap();
    let uid = s.summary(ids[0]).unwrap().unwrap().uid;
    assert!(
        !s.queue_transfer(&b, ids[0], projekte, &[], 1).unwrap(),
        "ohne Inhalt im Cache nicht"
    );
    s.set_body(inbox, uid, b"Subject: x\r\n\r\nInhalt").unwrap();
    assert!(
        s.queue_transfer(&b, ids[0], projekte, &["\\Seen".into()], 2)
            .unwrap()
    );
    let q = s.queued(&b).unwrap().remove(0);
    let Action::Append {
        folder: name,
        blob,
        flags,
        ..
    } = &q.action
    else {
        panic!("{:?}", q.action)
    };
    assert_eq!(
        (name.as_str(), flags.as_slice()),
        ("Projekte", &["\\Seen".to_owned()][..])
    );
    // Das Original verschwindet (Papierkorb ohne neue UID): der Inhalt bleibt für das Anhängen.
    s.queue_move(&a, ids[0], archive, &[], &[], 3).unwrap();
    let m = s.queued(&a).unwrap().remove(0);
    s.finish_move(&a, m.id, &m.action, None, 4).unwrap();
    assert!(s.summary(ids[0]).unwrap().is_none());
    assert!(s.blob(blob).unwrap().is_some());
}

/// M09: Index aus Kopf und Inhalt, gefaltet; verschlüsselte Inhalte bleiben draußen; Filter,
/// Zeitraum, Löschen und Verschieben halten den Index stimmig.
#[test]
fn search_index_heads_bodies_and_skips_encrypted() {
    use crate::search::Query;
    let (s, a, inbox, archive, ids) = moving_setup();
    let find = |s: &Store, text: &str| {
        s.search(&[inbox, archive], &Query::parse(text), ListQuery::default())
            .unwrap()
    };
    // Mail 1: Text mit Umlauten, an team@beispiel.de; Mail 2: verschlüsselt; Mail 3: ohne Inhalt.
    let mut h1 = header(1, &["\\Seen"], 100);
    h1.envelope.subject = Some("=?utf-8?q?Angebot_f=C3=BCr_M=C3=A4rz?=".into());
    h1.envelope.to = vec![Address {
        name: Some("Team".into()),
        mailbox: Some("team".into()),
        host: Some("beispiel.de".into()),
    }];
    let mut h2 = header(2, &[], 200);
    h2.envelope.subject = Some("Vertraulich".into());
    h2.envelope.from[0].name = Some("Bernd".into());
    h2.envelope.from[0].mailbox = Some("bernd".into());
    s.upsert_headers(inbox, &[h1, h2]).unwrap();
    s.set_body(
        inbox,
        1,
        "From: anna@example.org\r\nSubject: x\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n\
         Die GRÖSSE passt, Übergabe am Freitag.\r\n"
            .as_bytes(),
    )
    .unwrap();
    s.set_body(
        inbox,
        2,
        b"From: bernd@example.org\r\nSubject: x\r\nContent-Type: text/plain\r\n\r\n\
          -----BEGIN PGP MESSAGE-----\r\ngeheimwort\r\n-----END PGP MESSAGE-----\r\n",
    )
    .unwrap();
    assert_eq!(s.index_backlog().unwrap(), 3);
    assert!(find(&s, "grosse").is_empty(), "vor dem Indexieren");
    while s.index_pending(2).unwrap() > 0 {}
    assert_eq!(s.index_backlog().unwrap(), 0);

    assert_eq!(find(&s, "größe"), [ids[2]], "Inhalt, gefaltet");
    assert_eq!(
        find(&s, "GROSSE uebergabe"),
        Vec::<i64>::new(),
        "ue ist nicht ü"
    );
    assert_eq!(
        find(&s, "Grö übergabe"),
        [ids[2]],
        "Wortanfänge, alle Wörter"
    );
    assert_eq!(find(&s, "marz"), [ids[2]], "Betreff dekodiert");
    assert_eq!(find(&s, "subject:angebot"), [ids[2]]);
    assert!(find(&s, "subject:freitag").is_empty(), "nur im Text");
    assert_eq!(find(&s, "\"passt übergabe\""), [ids[2]], "Wortgruppe");
    assert!(find(&s, "\"übergabe passt\"").is_empty());
    assert_eq!(find(&s, "to:team@beispiel.de"), [ids[2]]);
    assert_eq!(find(&s, "from:bernd"), [ids[1]]);
    assert_eq!(find(&s, "from:anna").len(), 2, "Mail 1 und 3");
    assert!(
        find(&s, "geheimwort").is_empty(),
        "verschlüsselt: kein Text im Index"
    );
    assert_eq!(find(&s, "vertraulich"), [ids[1]], "Kopf schon");
    assert_eq!(find(&s, "anna is:unread"), [ids[0]]);
    assert_eq!(find(&s, "has:attachment").len(), 3);
    let since = ListQuery {
        since: Some(150),
        ..ListQuery::default()
    };
    assert_eq!(
        s.search(&[inbox], &Query::parse("anna"), since).unwrap(),
        [ids[0]],
        "Zeitraum"
    );

    // Inhalt kommt später: wird nachgetragen.
    s.set_body(
        inbox,
        3,
        "From: anna@example.org\r\nSubject: x\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n\
         Nachzügler im Text\r\n"
            .as_bytes(),
    )
    .unwrap();
    assert!(find(&s, "nachzugler").is_empty());
    assert_eq!(s.index_pending(10).unwrap(), 1);
    assert_eq!(find(&s, "nachzugler"), [ids[0]]);

    // Treffer der Server-Suche kommen dazu, wenn sie zu Ordnern und Filtern passen.
    let with = |extra: &[i64], list: ListQuery| {
        s.search_including(&[inbox], &Query::parse("nachzugler"), list, extra)
            .unwrap()
    };
    let mut both = with(&[ids[2]], ListQuery::default());
    both.sort_unstable();
    let mut expected = vec![ids[0], ids[2]];
    expected.sort_unstable();
    assert_eq!(both, expected);
    let unread = ListQuery {
        unread: true,
        ..ListQuery::default()
    };
    assert_eq!(with(&[ids[2]], unread), [ids[0]], "Mail 1 ist gelesen");
    assert_eq!(
        s.search_including(
            &[archive],
            &Query::parse("nachzugler"),
            ListQuery::default(),
            &[ids[2]]
        )
        .unwrap(),
        Vec::<i64>::new(),
        "anderer Ordner"
    );

    // Verschieben behält den Eintrag, Löschen entfernt ihn.
    let q = || {
        s.queue_move(&a, ids[2], archive, &[], &[], 1).unwrap();
        let q = s.queued(&a).unwrap().remove(0);
        s.finish_move(&a, q.id, &q.action, Some(40), 2).unwrap();
    };
    q();
    assert_eq!(
        s.search(&[archive], &Query::parse("größe"), ListQuery::default())
            .unwrap(),
        [ids[2]]
    );
    s.remove_uids(archive, &[40]).unwrap();
    assert!(find(&s, "größe").is_empty());
    let orphans: i64 = s
        .conn()
        .query_row(
            "SELECT count(*) FROM search WHERE rowid NOT IN (SELECT id FROM messages)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(orphans, 0);
    assert_eq!(s.ids_for_uids(inbox, &[3, 99]).unwrap(), [ids[0]]);
    assert_eq!(
        s.folders_missing_bodies(&[inbox, archive]).unwrap(),
        Vec::<FolderId>::new()
    );
}

// ------------------------------------------------------------------------------------------------
// M10: Postausgang, Entwürfe, bekannte Adressen

fn outgoing<'a>(a: &'a AccountId, after: &'a [Action], copy: bool) -> NewOutgoing<'a> {
    NewOutgoing {
        account: Some(a),
        draft: Some("d1"),
        sender: "tim@example.org",
        recipients: &[],
        raw: b"Subject: Hallo\r\n\r\nText\r\n",
        copy: copy.then_some((
            b"Bcc: x@y\r\nSubject: Hallo\r\n\r\nText\r\n".as_slice(),
            "Gesendet",
        )),
        after,
        subject: "Hallo",
        recipients_text: "Anna",
        now: 100,
        not_before: 105,
    }
}

#[test]
fn outbox_sends_each_mail_once_and_queues_the_copy() {
    let s = Store::open_in_memory().unwrap();
    let a = account();
    let rcpts = vec!["anna@example.org".to_owned()];
    let after = vec![Action::SetFlags {
        folder: "INBOX".into(),
        uidvalidity: 1,
        uid: 7,
        add: vec!["\\Answered".into()],
        remove: Vec::new(),
    }];
    s.draft_save("d1", "{\"subject\":\"Hallo\"}", 100).unwrap();
    let id = s
        .outbox_add(&NewOutgoing {
            recipients: &rcpts,
            ..outgoing(&a, &after, true)
        })
        .unwrap();
    // Wartet im Postausgang: kein Wiederherstellen als offenes Fenster.
    assert!(s.open_drafts().unwrap().is_empty());
    assert!(s.outbox_claim(&a, 104).unwrap().is_empty(), "verzögert");
    let claimed = s.outbox_claim(&a, 105).unwrap();
    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].recipients, rcpts);
    assert_eq!(claimed[0].sender, "tim@example.org");
    assert!(s.outbox_claim(&a, 200).unwrap().is_empty(), "nie doppelt");
    assert!(s.outbox_list().unwrap()[0].sending);
    assert_eq!(
        s.outbox_take(id).unwrap(),
        None,
        "beim Senden nicht zurückholbar"
    );

    s.outbox_failed(id, "Verbindung verloren", false, 300)
        .unwrap();
    let row = &s.outbox_list().unwrap()[0];
    assert_eq!(
        (row.attempts, row.sending, row.permanent),
        (1, false, false)
    );
    assert_eq!(row.error.as_deref(), Some("Verbindung verloren"));
    assert!(s.outbox_claim(&a, 299).unwrap().is_empty());
    // Verbindung wieder da: sofort fällig.
    assert_eq!(s.outbox_wake(&a, 250).unwrap(), 1);
    let again = s.outbox_claim(&a, 250).unwrap();
    assert_eq!((again.len(), again[0].attempts), (1, 1));

    s.outbox_sent(id, 400).unwrap();
    assert!(s.outbox_list().unwrap().is_empty());
    assert_eq!(s.draft("d1").unwrap(), None, "Entwurf nach dem Versand weg");
    let queued = s.queued(&a).unwrap();
    assert_eq!(queued.len(), 2);
    let Action::Append {
        folder,
        blob,
        flags,
        internal_date,
    } = &queued[0].action
    else {
        panic!("{:?}", queued[0].action);
    };
    assert_eq!(folder, "Gesendet");
    assert_eq!(flags, &["\\Seen"]);
    assert_eq!(*internal_date, Some(400));
    assert_eq!(
        s.blob(blob).unwrap().unwrap(),
        b"Bcc: x@y\r\nSubject: Hallo\r\n\r\nText\r\n"
    );
    assert_eq!(queued[1].action, after[0]);
    // Ist das Hochladen erledigt, wird der Inhalt frei.
    s.dequeue(queued[0].id).unwrap();
    assert_eq!(s.blob(blob).unwrap(), None);
}

#[test]
fn outbox_without_copy_undo_retry_and_crash_recovery() {
    let s = Store::open_in_memory().unwrap();
    let a = account();
    let id = s.outbox_add(&outgoing(&a, &[], false)).unwrap();
    assert_eq!(s.outbox_take(id).unwrap(), Some(Some("d1".to_owned())));
    assert!(s.outbox_list().unwrap().is_empty());
    assert_eq!(s.outbox_take(id).unwrap(), None);

    let id = s.outbox_add(&outgoing(&a, &[], false)).unwrap();
    s.outbox_claim(&a, 105).unwrap();
    s.outbox_failed(id, "550 unbekannt", true, 105).unwrap();
    assert!(
        s.outbox_claim(&a, 10_000).unwrap().is_empty(),
        "dauerhaft: wartet"
    );
    s.outbox_retry(id, 500).unwrap();
    assert_eq!(s.outbox_claim(&a, 500).unwrap().len(), 1);
    // Absturz mitten im Versand: wartet danach auf den Nutzer.
    assert_eq!(s.outbox_recover().unwrap(), 1);
    let row = &s.outbox_list().unwrap()[0];
    assert!(row.permanent && !row.sending);
    assert_eq!(row.error.as_deref(), Some(INTERRUPTED));
    s.outbox_sent(id, 600).unwrap();
    assert!(s.queued(&a).unwrap().is_empty(), "keine Kopie gewünscht");
}

#[test]
fn queued_append_survives_a_cleared_blob_cache() {
    let root = std::env::temp_dir().join(format!("franko-store-held-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let a = account();
    {
        let s = Store::open_split(&root.join("db"), &root.join("blobs")).unwrap();
        s.queue_append(
            &a,
            "Entwürfe",
            b"Subject: Entwurf\r\n\r\n.\r\n",
            &["\\Draft".into()],
            9,
        )
        .unwrap();
    }
    // Der Cache-Ordner darf verschwinden; der Inhalt lag nie darin.
    let _ = std::fs::remove_dir_all(root.join("blobs"));
    let s = Store::open_split(&root.join("db"), &root.join("blobs")).unwrap();
    let queued = s.queued(&a).unwrap();
    let Action::Append { blob, flags, .. } = &queued[0].action else {
        panic!();
    };
    assert_eq!(flags, &["\\Draft"]);
    assert_eq!(
        s.blob(blob).unwrap().unwrap(),
        b"Subject: Entwurf\r\n\r\n.\r\n"
    );
    // Windows löscht keine offenen Dateien: erst die Datenbank schließen.
    drop(s);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn drafts_keep_text_and_files() {
    let s = Store::open_in_memory().unwrap();
    let file = |n: i64, name: &str| DraftFile {
        file: n,
        name: name.into(),
        mime: "application/pdf".into(),
        data: vec![n as u8; 3],
    };
    // Datei vor dem ersten Sichern: Entwurf entsteht mit.
    s.draft_file_put("d2", &file(2, "b.pdf"), 1).unwrap();
    s.draft_save("d1", "{\"a\":1}", 2).unwrap();
    s.draft_save("d2", "{\"b\":2}", 3).unwrap();
    s.draft_save("d1", "{\"a\":3}", 4).unwrap();
    s.draft_file_put("d1", &file(1, "a.pdf"), 4).unwrap();
    s.draft_file_put("d1", &file(5, "Übersicht.pdf"), 4)
        .unwrap();
    assert_eq!(
        s.open_drafts().unwrap(),
        [
            ("d2".to_owned(), "{\"b\":2}".to_owned()),
            ("d1".to_owned(), "{\"a\":3}".to_owned())
        ]
    );
    assert_eq!(
        s.draft_files("d1").unwrap(),
        [file(1, "a.pdf"), file(5, "Übersicht.pdf")]
    );
    s.draft_file_remove("d1", 1).unwrap();
    assert_eq!(s.draft_files("d1").unwrap(), [file(5, "Übersicht.pdf")]);
    s.draft_delete("d1").unwrap();
    assert_eq!(s.draft("d1").unwrap(), None);
    assert!(
        s.draft_files("d1").unwrap().is_empty(),
        "Dateien mit gelöscht"
    );
    assert_eq!(s.draft_files("d2").unwrap().len(), 1);
}

#[test]
fn known_addresses_come_from_cached_mails() {
    let s = Store::open_in_memory().unwrap();
    let a = account();
    s.sync_folder_list(&a, &[folder("INBOX")]).unwrap();
    let inbox = s.folder_id(&a, "INBOX").unwrap().unwrap();
    let addr = |name: Option<&str>, mailbox: &str| Address {
        name: name.map(str::to_owned),
        mailbox: Some(mailbox.into()),
        host: Some("Example.org".into()),
    };
    let mut h1 = header(1, &[], 10);
    h1.envelope.to = vec![addr(Some("Bernd"), "bernd"), addr(None, "carla")];
    let mut h2 = header(2, &[], 11);
    h2.envelope.cc = vec![addr(None, "Bernd")];
    let h3 = header(3, &[], 12);
    s.upsert_headers(inbox, &[h1, h2, h3]).unwrap();
    let known = s.known_addresses(10).unwrap();
    assert_eq!(
        known,
        [
            KnownAddress {
                name: Some("Anna".into()),
                email: "anna@example.org".into(),
                count: 3
            },
            KnownAddress {
                name: Some("Bernd".into()),
                email: "bernd@example.org".into(),
                count: 2
            },
            KnownAddress {
                name: None,
                email: "carla@example.org".into(),
                count: 1
            },
        ]
    );
    assert_eq!(s.known_addresses(1).unwrap().len(), 1);
}

#[test]
fn unseen_after_lists_new_unread_mails() {
    let s = Store::open_in_memory().unwrap();
    let a = account();
    s.sync_folder_list(&a, &[folder("INBOX")]).unwrap();
    let f = s.folder_id(&a, "INBOX").unwrap().unwrap();
    s.upsert_headers(
        f,
        &[
            header(3, &[], 30),
            header(4, &["\\Seen"], 40),
            header(5, &[], 50),
            header(6, &[], 60),
        ],
    )
    .unwrap();
    let uids = |after, limit| -> Vec<u32> {
        s.unseen_after(f, after, limit)
            .unwrap()
            .iter()
            .map(|m| m.uid)
            .collect()
    };
    assert_eq!(uids(3, 10), [5, 6], "gelesene und alte zählen nicht");
    assert_eq!(uids(0, 2), [3, 5], "aufsteigend, begrenzt");
    assert_eq!(uids(6, 10), Vec::<u32>::new());
}

#[test]
fn clearing_the_cache_keeps_queue_outbox_and_drafts() {
    let s = Store::open_in_memory().unwrap();
    let a = account();
    s.sync_folder_list(&a, &[folder("INBOX")]).unwrap();
    let f = s.folder_id(&a, "INBOX").unwrap().unwrap();
    s.upsert_headers(f, &[header(1, &[], 10)]).unwrap();
    s.enqueue(
        &a,
        &Action::SetFlags {
            folder: "INBOX".into(),
            uidvalidity: 1,
            uid: 1,
            add: vec!["\\Seen".into()],
            remove: Vec::new(),
        },
        1,
    )
    .unwrap();
    s.draft_save("d1", "{}", 1).unwrap();
    s.outbox_add(&outgoing(&a, &[], false)).unwrap();

    s.clear_cache(&a).unwrap();
    assert!(s.folders(&a).unwrap().is_empty());
    assert!(s.folder_id(&a, "INBOX").unwrap().is_none());
    assert_eq!(s.queued(&a).unwrap().len(), 1, "Warteschlange bleibt");
    assert!(s.draft("d1").unwrap().is_some(), "Entwurf bleibt");
    assert_eq!(s.outbox_list().unwrap().len(), 1, "Postausgang bleibt");
}

#[test]
fn removing_an_account_drops_its_outbox_and_queue() {
    let s = Store::open_in_memory().unwrap();
    let a = account();
    let other = AccountId::from_random([2; 8]);
    let after = Vec::new();
    s.sync_folder_list(&a, &[folder("INBOX")]).unwrap();
    s.outbox_add(&outgoing(&a, &after, false)).unwrap();
    s.outbox_add(&outgoing(&other, &after, false)).unwrap();
    s.remove_account(&a).unwrap();
    let left = s.outbox_list().unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].account, other);
    assert!(s.folders(&a).unwrap().is_empty());
}
