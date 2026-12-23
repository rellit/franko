//! M10 in der Oberfläche: Antworten mit Zitat und Kopfzeilen, Kopie in Gesendet und
//! `\Answered`, Postausgang ohne Netz (genau ein Versand nach der Wiederverbindung), Senden
//! verzögern mit Rückgängig, Entwürfe auf dem Server und nach einem Absturz, Adress-Chips,
//! Hinweise vor dem Senden und Tastatur. Gegen Mock-IMAP und Mock-SMTP.
//!
//! STAND: noch nie kompiliert oder ausgeführt (Laufwerk wurde vorher schreibgeschützt).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{Harness, PASSWORD, account, now, save_snapshot, secrets_with};
use franko_app::app::compose_rich::RichMsg;
use franko_app::app::{CloseChoice, ComposeMsg, Franko, Message, OutboxMsg, Pane, WindowKind};
use franko_app::compose::{Field, Kind, Warning};
use franko_app::folders::Role;
use franko_app::reader::Source;
use franko_app::sync::{CacheLocation, SyncStatus, SyncUpdate};
use franko_app::theme::Tokens;
use franko_app::ui::rich_editor::Action as RichAction;
use franko_app::ui::{compose_window, main_window};
use franko_core::account::{AccountId, EditorMode, Protocol, Security, ServerConfig};
use franko_core::richtext::{Mark, Pos};
use franko_core::secret::Secret;
use franko_core::signature::Signature;
use franko_imap::sync::{Event, PushMode};
use franko_imap::testing::{MockConfig as ImapConfig, MockServer as Imap};
use franko_net::fingerprint;
use franko_net::testing::cert;
use franko_secrets::{SecretKey, SecretStore};
use franko_smtp::testing::{MockConfig as SmtpConfig, MockServer as Smtp};
use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::widget::text_editor::{Action, Edit, Motion};
use iced::window;
use iced_test::{Simulator, selector};

const PARENT: &str = "From: Anna Groß <anna@example.org>\r\nTo: Tim <tim@example.org>\r\n\
Cc: Bernd <bernd@example.org>\r\nSubject: Angebot\r\n\
Date: Tue, 15 Dec 2026 09:00:00 +0100\r\nMessage-ID: <angebot-1@example.org>\r\n\
References: <frage@example.org>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n\
Hallo Tim,\r\n\r\nwie besprochen.\r\n";

const DRAFTS: &str = "Entw&APw-rfe";

struct Setup {
    h: Harness,
    imap: Imap,
    smtp: Smtp,
    id: AccountId,
}

fn setup(cache: CacheLocation, servers: Option<(&Imap, &Smtp)>) -> Setup {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (imap, smtp) = match servers {
        Some((i, s)) => (i.clone(), s.clone()),
        None => {
            let imap = rt.block_on(Imap::start(ImapConfig::default()));
            imap.append("INBOX", PARENT.as_bytes(), &[], now() - 60);
            let smtp = rt.block_on(Smtp::start(SmtpConfig::default()));
            (imap, smtp)
        }
    };
    let mut account = account(imap.port);
    let mut out = ServerConfig::new(Protocol::Smtp);
    out.host = "localhost".into();
    out.port = smtp.port;
    out.security = Security::Tls;
    out.username = "tim@example.org".into();
    out.trusted_certs = vec![fingerprint(&cert("server-a"))];
    account.smtp = out;
    let secrets = secrets_with(&account, PASSWORD);
    secrets
        .set(
            &SecretKey::new(account.id.clone(), Protocol::Smtp),
            "Privat",
            &Secret::new(PASSWORD),
        )
        .unwrap();
    let id = account.id.clone();
    let mut h = Harness::boot(common::app(&account, &secrets, cache), rt);
    h.send(Message::WindowOpened(
        window::Id::unique(),
        WindowKind::Main,
    ));
    // Erst wenn das Konto „online“ gemeldet hat: Das Ereignis weckt den Postausgang.
    h.until("Liste, Rollen und online", |app| {
        !subjects(app).is_empty()
            && app
                .roles
                .values()
                .any(|r| r.target(Role::Sent).is_some() && r.target(Role::Drafts).is_some())
            && matches!(app.sync_status.get(&id), Some(SyncStatus::Online(_)))
    });
    Setup { h, imap, smtp, id }
}

/// Mock-Server, die zwei „Programmstarts“ überleben (eigene Laufzeit).
fn servers(rt: &tokio::runtime::Runtime) -> (Imap, Smtp) {
    let imap = rt.block_on(Imap::start(ImapConfig::default()));
    imap.append("INBOX", PARENT.as_bytes(), &[], now() - 60);
    let smtp = rt.block_on(Smtp::start(SmtpConfig::default()));
    (imap, smtp)
}

fn subjects(app: &Franko) -> Vec<String> {
    app.list
        .ids
        .iter()
        .filter_map(|id| app.list.rows.get(id))
        .map(|r| r.subject_text.clone())
        .collect()
}

fn id_of(app: &Franko, subject: &str) -> i64 {
    app.list
        .ids
        .iter()
        .copied()
        .find(|id| {
            app.list
                .rows
                .get(id)
                .is_some_and(|r| r.subject_text == subject)
        })
        .unwrap_or_else(|| panic!("{subject} nicht in der Liste"))
}

fn composer(app: &Franko) -> window::Id {
    *app.composers
        .keys()
        .next()
        .expect("Verfassen-Fenster offen")
}

/// Aktion im Editor des Modus *Formatiert*.
fn rich(h: &mut Harness, w: window::Id, action: RichAction) {
    h.send(Message::Compose(w, ComposeMsg::Rich(RichMsg::Edit(action))));
}

/// Text an den Anfang (beide Modi).
fn paste(h: &mut Harness, w: window::Id, text: &str) {
    if h.app.composers[&w].draft.mode == EditorMode::Formatted {
        rich(h, w, RichAction::Move(Pos::new(0, 0), false));
        rich(h, w, RichAction::Type(text.to_owned()));
        return;
    }
    h.send(Message::Compose(
        w,
        ComposeMsg::Edit(Action::Move(Motion::DocumentStart)),
    ));
    h.send(Message::Compose(
        w,
        ComposeMsg::Edit(Action::Edit(Edit::Paste(Arc::new(text.to_owned())))),
    ));
}

/// Arbeitet Nachrichten ab, ohne auf etwas zu warten.
fn settle(h: &mut Harness, ms: u64) {
    let start = Instant::now();
    h.eventually("warten", |_| start.elapsed() > Duration::from_millis(ms));
}

fn compose_ui(app: &Franko, w: window::Id) -> Simulator<'_, Message> {
    let tokens = Tokens::bundled().unwrap();
    Simulator::with_size(
        franko_app::iced_settings(&tokens),
        (920.0, 860.0),
        app.view(w),
    )
}

/// Neue Mail an `to` mit Betreff und Text, fertig zum Senden.
fn new_mail(h: &mut Harness, to: &str, subject: &str, text: &str) -> window::Id {
    h.send(Message::NewMail);
    h.until("Fenster offen", |app| app.composers.len() == 1);
    let w = composer(&h.app);
    h.send(Message::Compose(
        w,
        ComposeMsg::Input(Field::To, format!("{to},")),
    ));
    h.send(Message::Compose(w, ComposeMsg::Subject(subject.into())));
    paste(h, w, text);
    w
}

#[test]
fn reply_goes_out_once_with_headers_sent_copy_and_answered_flag() {
    let Setup {
        mut h, imap, smtp, ..
    } = setup(CacheLocation::Memory, None);
    let mail = id_of(&h.app, "Angebot");
    h.send(Message::SelectMessage(mail));
    h.until("Vorschau geladen", |app| {
        app.preview.as_ref().is_some_and(|r| r.loaded().is_some())
    });
    h.send(Message::Respond(Kind::Reply, Pane::Preview));
    h.until("Fenster offen", |app| app.composers.len() == 1);
    let w = composer(&h.app);
    {
        let d = &h.app.composers[&w].draft;
        assert_eq!(d.recipients[0], ["Anna Groß <anna@example.org>"]);
        assert!(d.recipients[1].is_empty(), "nur Antworten, nicht an alle");
        assert_eq!(d.subject, "Re: Angebot");
        assert_eq!(d.in_reply_to.as_deref(), Some("angebot-1@example.org"));
        assert_eq!(d.mode, EditorMode::Formatted);
        assert!(
            d.text.contains(
                "schrieb Anna Groß <anna@example.org>:\n> Hallo Tim,\n>\n> wie besprochen."
            ),
            "{}",
            d.text
        );
    }
    // Fett per Strg+B (im Widget: Toggle) mitten im Satz.
    rich(&mut h, w, RichAction::Move(Pos::new(0, 0), false));
    rich(&mut h, w, RichAction::Type("Danke, ".into()));
    rich(&mut h, w, RichAction::Toggle(Mark::Bold));
    rich(&mut h, w, RichAction::Type("passt".into()));
    rich(&mut h, w, RichAction::Toggle(Mark::Bold));
    rich(&mut h, w, RichAction::Type(" so.".into()));
    h.send(Message::Compose(w, ComposeMsg::Send));
    h.until("Fenster zu", |app| app.composers.is_empty());
    h.eventually("beim Server", |_| smtp.messages().len() == 1);

    let sent = &smtp.messages()[0];
    assert_eq!(sent.rcpts, ["anna@example.org"]);
    assert!(sent.from.starts_with("<tim@example.org>"), "{}", sent.from);
    let raw = String::from_utf8_lossy(&sent.data).into_owned();
    for header in [
        "Message-ID: <",
        "Date: ",
        "In-Reply-To: <angebot-1@example.org>",
    ] {
        assert!(raw.contains(header), "{header} fehlt:\n{raw}");
    }
    let parsed = franko_mime::parse(&sent.data);
    assert_eq!(parsed.in_reply_to, ["angebot-1@example.org"]);
    assert_eq!(
        parsed.references,
        ["frage@example.org", "angebot-1@example.org"]
    );
    assert!(raw.contains("multipart/alternative"));
    let html = parsed.html.as_deref().expect("HTML-Teil");
    assert!(html.contains("<b>passt</b>"), "{html}");
    assert!(parsed.text.iter().any(|l| l.text == "Danke, passt so."));

    // Kopie in Gesendet, `\Answered` am Original, Postausgang leer.
    let uid = imap.uids("INBOX")[0];
    h.eventually("Kopie und Markierung", |_| {
        imap.subjects("Gesendet")
            .contains(&"Re: Angebot".to_owned())
            && imap
                .flags("INBOX", uid)
                .is_some_and(|f| f.iter().any(|x| x == "\\Answered"))
    });
    h.until("Postausgang leer", |app| app.outbox.is_empty());
    settle(&mut h, 300);
    assert_eq!(smtp.messages().len(), 1, "genau einmal");
}

#[test]
fn without_network_the_mail_waits_and_goes_out_exactly_once_after_reconnecting() {
    let Setup {
        mut h, smtp, id, ..
    } = setup(CacheLocation::Memory, None);
    smtp.set_offline(true);
    let w = new_mail(&mut h, "bernd@example.org", "Termin", "Passt Freitag?");
    h.send(Message::Compose(w, ComposeMsg::Send));
    h.until("im Postausgang mit Fehler", |app| {
        app.outbox.len() == 1 && app.outbox[0].error.is_some() && !app.outbox[0].sending
    });
    assert!(!h.app.outbox[0].permanent, "vorübergehend: wird wiederholt");
    assert_eq!(h.app.outbox[0].attempts, 1);
    assert!(smtp.messages().is_empty());
    assert!(
        h.main_ui().find(main_window::OUTBOX).is_ok(),
        "Postausgang erscheint im Ordnerbaum"
    );

    // Server wieder da, aber die Frist läuft noch: ein Anstoß sendet nichts.
    smtp.set_offline(false);
    h.send(Message::Outbox(OutboxMsg::Kick));
    settle(&mut h, 300);
    assert!(smtp.messages().is_empty());

    // Verbindung des Kontos wieder da: sofort, genau einmal.
    h.send(Message::Sync(
        id.clone(),
        SyncUpdate::Event(Event::Online(PushMode::Idle)),
    ));
    h.eventually("gesendet", |_| smtp.messages().len() == 1);
    h.until("Postausgang leer", |app| app.outbox.is_empty());
    h.send(Message::Sync(
        id,
        SyncUpdate::Event(Event::Online(PushMode::Idle)),
    ));
    h.send(Message::Outbox(OutboxMsg::Kick));
    settle(&mut h, 500);
    assert_eq!(smtp.messages().len(), 1, "genau einmal");
    assert!(
        h.main_ui().find(main_window::OUTBOX).is_err(),
        "leerer Postausgang verschwindet"
    );
}

#[test]
fn undo_during_the_send_delay_brings_the_mail_back() {
    let Setup { mut h, smtp, .. } = setup(CacheLocation::Memory, None);
    h.send(Message::SendDelaySelected(5));
    let w = new_mail(&mut h, "anna@example.org", "Später", "Doch nicht.");
    h.send(Message::Compose(w, ComposeMsg::Send));
    h.until("Hinweis mit Rückgängig", |app| {
        app.composers.is_empty()
            && app.outbox.len() == 1
            && app.toast.as_ref().is_some_and(|t| t.outbox.is_some())
    });
    h.send(Message::Outbox(OutboxMsg::Kick));
    settle(&mut h, 300);
    assert!(smtp.messages().is_empty(), "verzögert");

    // „Rückgängig“ im Hinweis.
    let messages: Vec<Message> = {
        let mut ui = h.main_ui();
        ui.click(franko_app::app::UNDO).unwrap();
        ui.into_messages().collect()
    };
    for m in messages {
        h.send(m);
    }
    h.until("zurück im Verfassen-Fenster", |app| {
        app.composers.len() == 1 && app.outbox.is_empty()
    });
    let w = composer(&h.app);
    let d = &h.app.composers[&w].draft;
    assert_eq!(d.subject, "Später");
    assert_eq!(d.recipients[0], ["anna@example.org"]);
    assert!(d.text.starts_with("Doch nicht."));
    // Auch nach Ablauf der Frist geht nichts hinaus.
    settle(&mut h, 5_500);
    assert!(smtp.messages().is_empty());
}

#[test]
fn draft_is_kept_on_the_server_and_continued_by_double_click() {
    let Setup {
        mut h, imap, smtp, ..
    } = setup(CacheLocation::Memory, None);
    let w = new_mail(&mut h, "anna@example.org", "Halb fertig", "Erster Teil");
    h.send(Message::Compose(w, ComposeMsg::CloseRequested));
    assert!(h.app.composers[&w].closing, "Rückfrage beim Schließen");
    let messages: Vec<Message> = {
        let mut ui = compose_ui(&h.app, w);
        ui.find(compose_window::DISCARD).unwrap();
        ui.click(compose_window::KEEP).unwrap();
        ui.into_messages().collect()
    };
    for m in messages {
        h.send(m);
    }
    assert!(h.app.composers.is_empty());
    h.eventually("Entwurf auf dem Server", |_| {
        imap.subjects(DRAFTS) == ["Halb fertig"]
    });
    let uid = imap.uids(DRAFTS)[0];
    assert!(
        imap.flags(DRAFTS, uid)
            .unwrap()
            .contains(&"\\Draft".to_owned())
    );

    // Rolle Entwürfe: Doppelklick öffnet ihn wieder zum Schreiben.
    h.send(Message::SelectSource(Source::Role(0, Role::Drafts)));
    h.until("Entwurf in der Liste", |app| {
        subjects(app) == ["Halb fertig"]
    });
    let draft = id_of(&h.app, "Halb fertig");
    h.send(Message::OpenWindow(draft));
    h.until("wieder im Verfassen-Fenster", |app| {
        app.composers.len() == 1
    });
    let w = composer(&h.app);
    {
        let d = &h.app.composers[&w].draft;
        assert_eq!(d.subject, "Halb fertig");
        assert_eq!(d.recipients[0], ["anna@example.org"]);
        assert_eq!(d.text, "Erster Teil");
    }
    assert_eq!(
        h.app.composers[&w].draft.mode,
        EditorMode::Formatted,
        "formatiert zurück"
    );
    rich(
        &mut h,
        w,
        RichAction::Move(Pos::new(0, "Erster Teil".len()), false),
    );
    rich(&mut h, w, RichAction::Type(" und zweiter Teil".into()));
    h.send(Message::Compose(w, ComposeMsg::Send));
    h.eventually("gesendet", |_| smtp.messages().len() == 1);
    assert!(
        String::from_utf8_lossy(&smtp.messages()[0].data).contains("Erster Teil und zweiter Teil")
    );
    h.eventually("Entwurf am Server weg", |_| {
        imap.subjects(DRAFTS).is_empty()
    });
}

#[test]
fn draft_survives_a_crash_and_reopens_on_start() {
    let root = std::env::temp_dir().join(format!("franko-app-draft-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let cache = CacheLocation::Disk {
        data: root.join("data"),
        cache: root.join("cache"),
    };
    let file = root.join("Übersicht März.txt");
    std::fs::write(&file, "Zahlen").unwrap();
    let server_rt = tokio::runtime::Runtime::new().unwrap();
    let (imap, smtp) = servers(&server_rt);
    {
        let Setup { mut h, .. } = setup(cache.clone(), Some((&imap, &smtp)));
        let w = new_mail(&mut h, "anna@example.org", "Nach dem Absturz", "Noch da?");
        h.send(Message::Compose(w, ComposeMsg::Files(vec![file.clone()])));
        h.until("Datei angehängt", |app| {
            app.composers[&w].draft.files.len() == 1
        });
        h.until("lokal gesichert", |app| {
            app.composers[&w].saved_at.is_some()
        });
        // Kein Schließen: das Programm endet hier wie bei einem Absturz.
    }
    let Setup { mut h, .. } = setup(cache, Some((&imap, &smtp)));
    h.until("Entwurf wieder offen", |app| app.composers.len() == 1);
    let w = composer(&h.app);
    let draft = h.app.composers[&w].draft.clone();
    assert_eq!(draft.subject, "Nach dem Absturz");
    assert_eq!(draft.recipients[0], ["anna@example.org"]);
    assert!(draft.text.starts_with("Noch da?"));
    assert_eq!(draft.files.len(), 1);
    assert_eq!(draft.files[0].name, "Übersicht März.txt");
    let files = h.app.store().unwrap().draft_files(&draft.id).unwrap();
    assert_eq!(files[0].data, b"Zahlen");
    assert_eq!(files[0].mime, "text/plain");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn address_chips_suggestions_checks_and_keys() {
    let Setup { mut h, smtp, .. } = setup(CacheLocation::Memory, None);
    h.send(Message::NewMail);
    h.until("Fenster und bekannte Adressen", |app| {
        app.composers.len() == 1 && !app.known.is_empty()
    });
    let w = composer(&h.app);
    let input = |h: &mut Harness, text: &str| {
        h.send(Message::Compose(
            w,
            ComposeMsg::Input(Field::To, text.into()),
        ));
    };
    let chips = |h: &Harness| h.app.composers[&w].draft.recipients[0].clone();

    // Vorschlag aus dem Cache (ohne Umlaut getippt), mit Enter übernommen.
    input(&mut h, "gross");
    let c = &h.app.composers[&w];
    assert_eq!(c.suggestions[0].email, "anna@example.org");
    assert!(compose_ui(&h.app, w).find("anna@example.org").is_ok());
    h.send(Message::Compose(w, ComposeMsg::Submit(Field::To)));
    assert_eq!(chips(&h), ["Anna Groß <anna@example.org>"]);

    // Komma macht einen Chip, Tab übernimmt den Rest.
    input(&mut h, "bernd@example.org, carla@ex");
    assert_eq!(chips(&h).len(), 2);
    assert_eq!(h.app.composers[&w].inputs[0], "carla@ex");
    h.send(Message::Compose(
        w,
        ComposeMsg::Key(Key::Named(Named::Tab), Modifiers::empty()),
    ));
    assert_eq!(chips(&h)[2], "carla@ex");

    // Rücktaste: die erste leert nur das Feld, die nächste löscht den letzten Chip.
    input(&mut h, "x");
    input(&mut h, "");
    h.send(Message::Compose(w, ComposeMsg::Backspace(Field::To, true)));
    assert_eq!(chips(&h).len(), 3);
    h.send(Message::Compose(w, ComposeMsg::Backspace(Field::Cc, false)));
    h.send(Message::Compose(w, ComposeMsg::Backspace(Field::To, true)));
    assert_eq!(chips(&h).len(), 2, "letzter Chip weg");

    // Ungültige Adresse verhindert das Senden.
    input(&mut h, "kaputt,");
    h.send(Message::Compose(w, ComposeMsg::Send));
    assert!(
        h.app.composers[&w]
            .problem
            .as_deref()
            .is_some_and(|p| p.contains("kaputt"))
    );
    h.send(Message::Compose(w, ComposeMsg::RemoveChip(Field::To, 2)));

    // Hinweise: leerer Betreff, Anhang erwähnt, aber keiner da; „Trotzdem senden“.
    paste(&mut h, w, "Im Anhang die Zahlen.");
    h.send(Message::Compose(w, ComposeMsg::Send));
    assert_eq!(
        h.app.composers[&w].warnings,
        [Warning::EmptySubject, Warning::MissingAttachment]
    );
    settle(&mut h, 200);
    assert!(smtp.messages().is_empty());

    // Tastatur im Editor: Strg+B formatiert, Strg+Enter sendet (beides meldet das Widget).
    let key = |c: Key| {
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: c.clone(),
            modified_key: c,
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: Modifiers::COMMAND,
            text: None,
            repeat: false,
        })
    };
    let messages: Vec<Message> = {
        let mut ui = compose_ui(&h.app, w);
        save_snapshot(&h.app, &mut ui, "m10-verfassen");
        ui.click(selector::id(franko_app::app::compose_ids::EDITOR))
            .unwrap();
        ui.simulate([key(Key::Character("b".into()))]);
        ui.simulate([key(Key::Named(Named::Enter))]);
        ui.into_messages().collect()
    };
    let action = |m: &Message| match m {
        Message::Compose(_, ComposeMsg::Rich(RichMsg::Edit(a))) => Some(a.clone()),
        _ => None,
    };
    assert!(
        messages
            .iter()
            .any(|m| action(m) == Some(RichAction::Toggle(Mark::Bold))),
        "Strg+B"
    );
    assert!(
        messages.iter().any(|m| action(m) == Some(RichAction::Send)),
        "Strg+Enter"
    );
    for m in messages {
        h.send(m);
    }
    // Strg+B war eine Änderung: die Hinweise kommen erneut; „Trotzdem senden“ sendet.
    let c = &h.app.composers[&w];
    assert!(
        c.rich.marks().bold,
        "fett ohne Auswahl gilt fürs Weitertippen"
    );
    assert_eq!(c.warnings.len(), 2);
    assert!(smtp.messages().is_empty());
    let messages: Vec<Message> = {
        let mut ui = compose_ui(&h.app, w);
        ui.click(compose_window::SEND_ANYWAY).unwrap();
        ui.into_messages().collect()
    };
    for m in messages {
        h.send(m);
    }
    h.eventually("gesendet", |_| smtp.messages().len() == 1);
    assert_eq!(
        smtp.messages()[0].rcpts,
        ["anna@example.org", "bernd@example.org"]
    );
}

/// `mailto:`-Link (vom System übergeben oder in einer Mail angeklickt): füllt die sichtbaren
/// Felder, die Signatur steht darunter, und nichts geht von selbst hinaus.
#[test]
fn mailto_links_open_a_filled_compose_window() {
    let Setup {
        mut h, smtp, id, ..
    } = setup(CacheLocation::Memory, None);
    h.app.settings.signatures.list.push(Signature {
        id: "privat".into(),
        name: "Privat".into(),
        text: "Tim".into(),
        formatted: false,
        html: String::new(),
    });
    for (mode, scheme) in [
        (EditorMode::Formatted, "mailto"),
        (EditorMode::Plain, "MAILTO"),
    ] {
        let account = h.app.settings.account_mut(&id).unwrap();
        account.identities[0].editor = mode;
        account.identities[0].signature_new = Some("privat".into());
        // Die Harness fängt Links für den Browser ab; hier zählt die App.
        let task = h.app.update(Message::OpenLink(format!(
            "{scheme}:anna@example.org?cc=bernd@example.org&bcc=chef@example.org\
             &subject=Gr%C3%BC%C3%9Fe&body=Hallo%0D%0AZeile%202&attach=/etc/passwd"
        )));
        h.spawn(task);
        h.until("Fenster offen", |app| app.composers.len() == 1);
        let w = composer(&h.app);
        let d = &h.app.composers[&w].draft;
        assert_eq!(d.recipients[0], ["anna@example.org"]);
        assert_eq!(d.recipients[1], ["bernd@example.org"]);
        assert_eq!(d.recipients[2], ["chef@example.org"]);
        assert!(d.show_cc, "Cc und Bcc sind zu sehen");
        assert_eq!(d.subject, "Grüße");
        assert!(d.files.is_empty(), "kein Anhang aus einem Link");
        assert_eq!(d.mode, mode);
        let text = &d.text;
        assert!(text.starts_with("Hallo\nZeile 2\n"), "{text:?}");
        assert!(
            text.trim_end().ends_with("Tim"),
            "Signatur darunter: {text:?}"
        );
        let task = h
            .app
            .update(Message::Compose(w, ComposeMsg::Close(CloseChoice::Discard)));
        h.spawn(task);
        h.until("Fenster zu", |app| app.composers.is_empty());
    }
    settle(&mut h, 200);
    assert!(smtp.messages().is_empty());
    assert!(h.opened.is_empty(), "kein Browser");
}
