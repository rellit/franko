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
