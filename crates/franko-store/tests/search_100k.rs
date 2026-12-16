//! Benchmark (Release): Suche über 100 000 lokal indexierte Mails < 200 ms (M09).
//! `cargo test --release -p franko-store --test search_100k -- --ignored --nocapture`
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::{Duration, Instant};

use franko_core::account::AccountId;
use franko_store::search::Query;
use franko_store::{Address, Envelope, FolderInfo, ListQuery, MessageHeader, Store};

const MAILS: u32 = 100_000;

/// Deterministische Pseudozufallszahlen (ohne Abhängigkeit).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % n
    }
}

fn vocabulary() -> Vec<String> {
    let stems = [
        "rechnung",
        "angebot",
        "termin",
        "projekt",
        "größe",
        "übergabe",
        "lieferung",
        "frage",
        "antwort",
        "bericht",
        "vertrag",
        "meeting",
        "urlaub",
        "budget",
        "kunde",
        "server",
        "release",
        "fehler",
        "planung",
        "straße",
        "café",
        "zürich",
        "köln",
        "müller",
    ];
    let mut words: Vec<String> = Vec::new();
    for s in stems {
        for n in 0..200 {
            words.push(format!("{s}{n}"));
        }
        words.push(s.to_owned());
    }
    words
}

#[test]
#[ignore = "Messung, im Release-Build"]
fn search_100k() {
    let dir = std::env::temp_dir().join(format!("franko-search-100k-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = Store::open(&dir).unwrap();
    let account = AccountId::from_random([5; 8]);
    store
        .sync_folder_list(
            &account,
            &[FolderInfo {
                name: "INBOX".into(),
                delimiter: Some('/'),
                attributes: vec![],
                special_use: None,
                subscribed: true,
                selectable: true,
            }],
        )
        .unwrap();
    let folder = store.folder_id(&account, "INBOX").unwrap().unwrap();
    let words = vocabulary();
    let people = [
        "anna", "bernd", "carla", "dieter", "eva", "frank", "gül", "hans",
    ];
    let mut rng = Lcg(42);
    let started = Instant::now();
    for chunk in (1..=MAILS).collect::<Vec<_>>().chunks(5_000) {
        let headers: Vec<MessageHeader> = chunk
            .iter()
            .map(|uid| {
                let who = people[rng.next(people.len())];
                MessageHeader {
                    uid: *uid,
                    modseq: 1,
                    flags: vec![],
                    internal_date: Some(1_700_000_000 + i64::from(*uid) * 60),
                    size: 2_000,
                    envelope: Envelope {
                        subject: Some(format!(
                            "{} {} {}",
                            words[rng.next(words.len())],
                            words[rng.next(words.len())],
                            uid
                        )),
                        from: vec![Address {
                            name: Some(who.to_uppercase()),
                            mailbox: Some(who.into()),
                            host: Some("example.org".into()),
                        }],
                        to: vec![Address {
                            name: None,
                            mailbox: Some("team".into()),
                            host: Some("beispiel.de".into()),
                        }],
                        ..Envelope::default()
                    },
                    structure: None,
                    references: vec![],
                }
            })
            .collect();
        store.upsert_headers(folder, &headers).unwrap();
        for uid in chunk {
            let body: Vec<&str> = (0..120)
                .map(|_| words[rng.next(words.len())].as_str())
                .collect();
            let raw = format!(
                "From: x@example.org\r\nSubject: x\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{}\r\n",
                body.join(" ")
            );
            store.set_body(folder, *uid, raw.as_bytes()).unwrap();
        }
    }
    println!("100 000 Mails angelegt: {:?}", started.elapsed());
    let started = Instant::now();
    while store.index_pending(2_000).unwrap() > 0 {}
    println!("indexiert: {:?}", started.elapsed());

    let queries = [
        "rechnung",            // häufig (Wortanfang vieler Wörter)
        "rechnung17",          // selten
        "re",                  // zwei Buchstaben, sehr viele Treffer
        "größe zürich",        // Umlaute, zwei Wörter
        "from:anna angebot",   // Feld und Wort
        "\"termin3 projekt\"", // Wortgruppe
        "to:team@beispiel.de is:unread",
    ];
    for text in queries {
        let q = Query::parse(text);
        let mut best = Duration::MAX;
        let mut hits = 0;
        for _ in 0..5 {
            let t = Instant::now();
            hits = store
                .search(&[folder], &q, ListQuery::default())
                .unwrap()
                .len();
            best = best.min(t.elapsed());
        }
        println!("{text:32} {hits:6} Treffer in {best:?}");
        assert!(best < Duration::from_millis(200), "{text}: {best:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
