use super::*;

fn m(id: i64, msgid: Option<&str>, refs: &[&str], irt: Option<&str>, subject: &str) -> ThreadInput {
    ThreadInput {
        id,
        message_id: msgid.map(str::to_owned),
        in_reply_to: irt.map(str::to_owned),
        references: refs.iter().map(|r| (*r).to_owned()).collect(),
        subject: subject.to_owned(),
        // Ohne Angabe: Datum = ID (spätere IDs sind neuer).
        date: id * 100,
    }
}

/// Kurzschreibweise der Bäume: `1(2(3)) 4`, Platzhalter als `_`.
fn shape(trees: &[Node]) -> String {
    fn one(n: &Node) -> String {
        let me = n.id.map_or("_".to_owned(), |i| i.to_string());
        if n.children.is_empty() {
            me
        } else {
            let inner: Vec<String> = n.children.iter().map(one).collect();
            format!("{me}({})", inner.join(" "))
        }
    }
    trees.iter().map(one).collect::<Vec<_>>().join(" ")
}

#[test]
fn chain_by_references_and_in_reply_to() {
    let items = [
        m(1, Some("<a@x>"), &[], None, "Angebot"),
        m(2, Some("<b@x>"), &["<a@x>"], Some("<a@x>"), "Re: Angebot"),
        m(3, Some("<c@x>"), &["<a@x> <b@x>"], None, "Re: Angebot"),
        m(4, Some("<d@x>"), &[], Some("<c@x>"), "Re: Angebot"),
    ];
    assert_eq!(shape(&build(&items)), "1(2(3(4)))");
}

#[test]
fn missing_parents() {
    // Zwei Antworten auf eine Mail, die fehlt: verbunden über einen Platzhalter.
    let items = [
        m(2, Some("<b@x>"), &["<fehlt@x>"], None, "Re: Ausflug"),
        m(3, Some("<c@x>"), &["<fehlt@x>"], None, "Re: Ausflug"),
        // Eine einzelne Antwort auf eine fehlende Mail steht für sich.
        m(4, Some("<d@x>"), &["<weg@x>"], None, "Re: Anderes"),
    ];
    assert_eq!(shape(&build(&items)), "4 _(2 3)");

    // Fehlendes Mittelstück: die Antwort hängt an der Großeltern-Mail.
    let items = [
        m(1, Some("<a@x>"), &[], None, "Plan"),
        m(3, Some("<c@x>"), &["<a@x>", "<fehlt@x>"], None, "Re: Plan"),
    ];
    assert_eq!(shape(&build(&items)), "1(3)");
}

#[test]
fn cycles_do_not_hang_and_stay_together() {
    let items = [
        m(1, Some("<a@x>"), &["<b@x>"], None, "Kreis"),
        m(2, Some("<b@x>"), &["<a@x>"], None, "Re: Kreis"),
    ];
    let trees = build(&items);
    assert_eq!(trees.len(), 1, "{}", shape(&trees));
    let mut ids = trees[0].ids();
    ids.sort();
    assert_eq!(ids, [1, 2]);

    // Verweis auf sich selbst und längere Schleife.
    let items = [
        m(1, Some("<a@x>"), &["<a@x>"], None, "Selbst"),
        m(2, Some("<b@x>"), &["<d@x> <c@x>"], None, "x"),
        m(3, Some("<c@x>"), &["<b@x> <d@x>"], None, "x"),
        m(4, Some("<d@x>"), &["<c@x> <b@x>"], None, "x"),
    ];
    let trees = build(&items);
    assert_eq!(trees.len(), 2, "{}", shape(&trees));
    let total: usize = trees.iter().map(|t| t.ids().len()).sum();
    assert_eq!(total, 4, "jede Mail genau einmal");
}

#[test]
fn reply_prefixes_without_headers_use_the_subject() {
    let items = [
        m(1, Some("<a@x>"), &[], None, "Angebot Webseite"),
        m(2, Some("<b@x>"), &[], None, "AW: Angebot Webseite"),
        m(3, Some("<c@x>"), &[], None, "Re: Re[2]: angebot  webseite"),
        m(4, Some("<d@x>"), &[], None, "Fwd: Angebot Webseite"),
        m(5, Some("<e@x>"), &[], None, "[verein] WG: Angebot Webseite"),
        m(6, None, &[], None, "RE : Angebot Webseite"),
    ];
    assert_eq!(shape(&build(&items)), "1(2 3 4 5 6)");
}

#[test]
fn same_subject_without_relation_stays_apart() {
    let items = [
        m(1, Some("<a@x>"), &[], None, "Rechnung"),
        m(2, Some("<b@x>"), &[], None, "Rechnung"),
        // Antwort mit Verweis auf etwas anderes: der Verweis zählt, nicht der Betreff.
        m(3, Some("<c@x>"), &["<fremd@x>"], None, "Re: Rechnung"),
        m(4, None, &[], None, ""),
        m(5, None, &[], None, ""),
    ];
    assert_eq!(shape(&build(&items)), "5 4 3 2 1");
}

#[test]
fn replies_only_join_the_oldest() {
    let items = [
        ThreadInput {
            date: 500,
            ..m(1, Some("<a@x>"), &[], None, "Re: Treffen")
        },
        ThreadInput {
            date: 300,
            ..m(2, Some("<b@x>"), &[], None, "AW: Treffen")
        },
    ];
    assert_eq!(shape(&build(&items)), "2(1)");
}

#[test]
fn duplicate_message_ids_share_a_thread() {
    let items = [
        m(1, Some("<a@x>"), &[], None, "Kopie"),
        m(2, Some("<a@x>"), &[], None, "Kopie"),
        m(3, Some("<b@x>"), &["<a@x>"], None, "Re: Kopie"),
    ];
    assert_eq!(shape(&build(&items)), "1(2 3)");
}

#[test]
fn order_newest_thread_first_replies_by_date() {
    let items = [
        ThreadInput {
            date: 10,
            ..m(1, Some("<a@x>"), &[], None, "Alt")
        },
        ThreadInput {
            date: 50,
            ..m(2, Some("<b@x>"), &["<a@x>"], None, "Re: Alt")
        },
        ThreadInput {
            date: 30,
            ..m(3, Some("<c@x>"), &["<a@x>"], None, "Re: Alt")
        },
        ThreadInput {
            date: 40,
            ..m(4, Some("<d@x>"), &[], None, "Mitte")
        },
    ];
    // Thread „Alt“ ist durch Mail 2 (50) der neueste; Antworten nach Datum.
    assert_eq!(shape(&build(&items)), "1(3 2) 4");
}

#[test]
fn subjects_and_ids() {
    assert_eq!(
        base_subject("Re: AW: Hallo  Welt"),
        ("hallo welt".into(), true)
    );
    assert_eq!(base_subject("Re[3]: x"), ("x".into(), true));
    assert_eq!(base_subject("Fw: x"), ("x".into(), true));
    assert_eq!(
        base_subject("Reise nach Rom"),
        ("reise nach rom".into(), false)
    );
    assert_eq!(
        base_subject("Rechnung: März"),
        ("rechnung: märz".into(), false)
    );
    assert_eq!(base_subject("[liste] Neu"), ("[liste] neu".into(), false));
    assert_eq!(
        message_ids(" <a@x>\r\n\t<b@y> <> "),
        ["a@x".to_owned(), "b@y".to_owned()]
    );
    assert_eq!(message_ids("a@x b@y"), ["a@x".to_owned(), "b@y".to_owned()]);
    assert!(message_ids("kaputt").is_empty());
}

/// Fehlt die Ausgangsmail, sucht eine lose Antwort zuerst eine Konversation mit Verweisen – auch
/// wenn sie selbst älter ist. Für den Cache gilt dieselbe Regel.
#[test]
fn a_loose_reply_joins_linked_replies_without_their_root() {
    let reply = |id: i64, refs: &[&str]| ThreadInput {
        id,
        message_id: Some(format!("<{id}@x>")),
        references: refs.iter().map(|r| (*r).to_owned()).collect(),
        subject: "Re: Thema".into(),
        date: id,
        ..ThreadInput::default()
    };
    let trees = build(&[
        reply(1, &[]),
        reply(2, &["fehlt@x"]),
        reply(3, &["fehlt@x"]),
    ]);
    assert_eq!(trees.len(), 1);
    let trees = build(&[reply(1, &[]), reply(2, &["fehlt@x"])]);
    assert_eq!(trees.len(), 1, "auch bei nur einer Antwort");
    let mail = |id: i64, thread: i64, kind: ReplyKind| Mail {
        id,
        date: id,
        thread: Some(thread),
        subject: 7,
        kind,
    };
    let of = group(&[
        mail(1, 10, ReplyKind::Loose),
        mail(2, 20, ReplyKind::Linked),
        mail(3, 20, ReplyKind::Linked),
    ]);
    assert!(of.iter().all(|n| *n == of[0]));
}

/// Benchmark (Release): 100 000 Mails in Konversationen < 1 s.
/// `cargo test --release -p franko-core -- --ignored --nocapture threading_100k`
#[test]
#[ignore = "Messung, im Release-Build"]
fn threading_100k() {
    let mut items = Vec::with_capacity(100_000);
    for i in 0..100_000i64 {
        let thread = i / 5;
        let pos = i % 5;
        let refs: Vec<String> = (0..pos)
            .map(|p| format!("<{}@bench>", thread * 5 + p))
            .collect();
        let subject = if pos == 0 {
            format!("Thema {thread}")
        } else {
            format!("Re: Thema {thread}")
        };
        items.push(ThreadInput {
            id: i,
            // Jede 50. Antwort ohne Verweise (Betreff-Fallback).
            message_id: Some(format!("<{i}@bench>")),
            references: if pos > 0 && i % 50 == 1 {
                Vec::new()
            } else {
                vec![refs.join(" ")]
            },
            in_reply_to: None,
            subject,
            date: i,
        });
    }
    let start = std::time::Instant::now();
    let trees = build(&items);
    let took = start.elapsed();
    println!("Threading 100 000 Mails: {took:?}");
    assert_eq!(trees.len(), 20_000);
    assert!(took.as_millis() < 1000, "{took:?}");
}
