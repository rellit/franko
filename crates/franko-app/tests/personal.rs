//! Persönliches in der Oberfläche (M11, ADR 0014/0015): Signaturen beim Schreiben (Identität,
//! Antwort, Wechsel, von Hand geändert), Identitäten bearbeiten mit Rückgängig, Kontofarbe,
//! Kontakte als erste Vorschläge, eigene Fensterleiste ein- und ausschalten, ohne Wörterbuch
//! keine Prüfung, aber ein Hinweis; Benutzerwörterbuch in den Einstellungen; Fensterrahmen.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{Harness, PASSWORD, account, now, secrets_with};
use franko_app::app::compose_rich::RichMsg;
use franko_app::app::contacts::ContactsMsg;
use franko_app::app::identities::IdentityMsg;
use franko_app::app::spell::{self, Shared, SpellMsg};
use franko_app::app::{ComposeMsg, Franko, Message, Pane, WindowKind};
use franko_app::compose::{Field, Kind};
use franko_app::folders::Role;
use franko_app::sync::CacheLocation;
use franko_app::theme::Tokens;
use franko_app::ui::rich_editor::Action as RichAction;
use franko_app::ui::settings_window::{self, Page};
use franko_app::ui::{dictionary_page, identities};
use franko_core::account::{AccountId, EditorMode, Identity};
use franko_core::richtext::{Pos, Role as BlockRole};
use franko_core::signature::Signature;
use franko_imap::testing::{MockConfig, MockServer};
use iced::widget::text_editor::{Action, Edit, Motion};
use iced::window;
use iced_test::Simulator;
use std::sync::{Arc, Mutex};

const PARENT: &str = "From: Anna Groß <anna@example.org>\r\nTo: Tim <tim@example.org>\r\n\
Subject: Angebot\r\nDate: Tue, 15 Dec 2026 09:00:00 +0100\r\n\
Message-ID: <angebot-1@example.org>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n\
Hallo Tim,\r\n\r\nwie besprochen.\r\n";

struct Setup {
    h: Harness,
    id: AccountId,
    _imap: MockServer,
}

/// Ein Konto mit zwei Identitäten und drei Signaturen.
fn setup() -> Setup {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let imap = rt.block_on(MockServer::start(MockConfig::default()));
    imap.append("INBOX", PARENT.as_bytes(), &[], now() - 60);
    let mut account = account(imap.port);
    account.identities[0].signature_new = Some("privat".into());
    account.identities[0].signature_reply = Some("kurz".into());
    // Die Signaturen im Text (M11) prüfen die Tests im Modus „Nur Text“, die im formatierten
    // Text (M16) schalten ihn um.
    account.identities[0].editor = EditorMode::Plain;
    account.identities.push(Identity {
        name: "Tim Haller".into(),
        address: "tim@work.example".into(),
        signature_new: Some("buero".into()),
        editor: EditorMode::Plain,
        ..Identity::default()
    });
    let secrets = secrets_with(&account, PASSWORD);
    let id = account.id.clone();
    let mut app = common::app(&account, &secrets, CacheLocation::Memory);
    app.settings.signatures.list = vec![
        signature("privat", "Privat", "Tim\nPrivat"),
        signature("buero", "Büro", "Tim Haller\nBeispiel GmbH"),
        signature("kurz", "Kurz", "Gruß, Tim"),
    ];
    let mut h = Harness::boot(app, rt);
    h.send(Message::WindowOpened(
        window::Id::unique(),
        WindowKind::Main,
    ));
    h.until("Liste und Rollen", |app| {
        !app.list.ids.is_empty() && app.roles.values().any(|r| r.target(Role::Drafts).is_some())
    });
    Setup { h, id, _imap: imap }
}

fn signature(id: &str, name: &str, text: &str) -> Signature {
    Signature {
        id: id.into(),
        name: name.into(),
        text: text.into(),
        formatted: false,
        html: String::new(),
    }
}

fn composer(app: &Franko) -> window::Id {
    *app.composers
        .keys()
        .next()
        .expect("Verfassen-Fenster offen")
}

fn text(app: &Franko, w: window::Id) -> String {
    let c = &app.composers[&w];
    assert_eq!(c.editor.text(), c.draft.text, "Editor und Entwurf gleich");
    c.draft.text.clone()
}

#[test]
fn signature_follows_the_identity_until_edited_by_hand() {
    let Setup { mut h, .. } = setup();
    h.send(Message::NewMail);
    h.until("Fenster offen", |app| app.composers.len() == 1);
    let w = composer(&h.app);
    assert_eq!(text(&h.app, w), "\n\n-- \nTim\nPrivat");

    // Andere Identität: Ihre Signatur ersetzt die alte, der eigene Text bleibt.
    h.send(Message::Compose(
        w,
        ComposeMsg::Edit(Action::Move(Motion::DocumentStart)),
    ));
    h.send(Message::Compose(
        w,
        ComposeMsg::Edit(Action::Edit(Edit::Paste("Hallo Bernd,".to_owned().into()))),
    ));
    h.send(Message::Compose(w, ComposeMsg::From(1)));
    assert_eq!(
        text(&h.app, w),
        "Hallo Bernd,\n\n-- \nTim Haller\nBeispiel GmbH"
    );
    assert_eq!(
        h.app.composers[&w].draft.signature.as_deref(),
        Some("buero")
    );

    // Signatur von Hand geändert: Ein Wechsel lässt sie stehen.
    h.send(Message::Compose(
        w,
        ComposeMsg::Edit(Action::Move(Motion::DocumentEnd)),
    ));
    h.send(Message::Compose(
        w,
        ComposeMsg::Edit(Action::Edit(Edit::Paste(" · Raum 4".to_owned().into()))),
    ));
    h.send(Message::Compose(w, ComposeMsg::From(0)));
    assert_eq!(
        text(&h.app, w),
        "Hallo Bernd,\n\n-- \nTim Haller\nBeispiel GmbH · Raum 4"
    );

    // Von Hand „Keine“ geht nicht, solange der Block geändert ist; „Kurz“ auch nicht.
    h.send(Message::Compose(
        w,
        ComposeMsg::Signature(Some("kurz".into())),
    ));
    assert!(text(&h.app, w).ends_with("Raum 4"));
}

#[test]
fn reply_gets_the_reply_signature_above_the_quote_and_a_later_pick_too() {
    let Setup { mut h, .. } = setup();
    let mail = h.app.list.ids[0];
    h.send(Message::SelectMessage(mail));
    h.until("Vorschau geladen", |app| {
        app.preview.as_ref().is_some_and(|r| r.loaded().is_some())
    });
    h.send(Message::Respond(Kind::Reply, Pane::Preview));
    h.until("Fenster offen", |app| app.composers.len() == 1);
    let w = composer(&h.app);
    let t = text(&h.app, w);
    assert!(t.starts_with("\n\n-- \nGruß, Tim\n\n"), "{t:?}");
    assert!(t.contains("> Hallo Tim,"), "{t:?}");

    // Von Hand entfernen und eine andere wählen: wieder über dem Zitat.
    h.send(Message::Compose(w, ComposeMsg::Signature(None)));
    let t = text(&h.app, w);
    assert!(!t.contains("Gruß, Tim"), "{t:?}");
    h.send(Message::Compose(
        w,
        ComposeMsg::Signature(Some("privat".into())),
    ));
    let t = text(&h.app, w);
    let sig = t.find("-- \nTim\nPrivat").expect("Signatur eingesetzt");
    let quote = t.find("> Hallo Tim,").unwrap();
    assert!(sig < quote, "Signatur über dem Zitat: {t:?}");
    // Von Hand gewählt: Ein Identitätswechsel tauscht sie nicht mehr.
    h.send(Message::Compose(w, ComposeMsg::From(1)));
    assert!(text(&h.app, w).contains("-- \nTim\nPrivat"));
}

/// Zeilen und Rollen des formatierten Texts.
fn rich_lines(app: &Franko, w: window::Id) -> Vec<(String, BlockRole)> {
    let c = &app.composers[&w];
    assert_eq!(
        c.rich.doc().to_plain(),
        c.draft.text,
        "Editor und Entwurf gleich"
    );
    c.rich
        .doc()
        .blocks
        .iter()
        .map(|b| (b.plain(), b.role))
        .collect()
}

#[test]
fn formatted_mails_get_signature_blocks_that_follow_the_identity() {
    let Setup { mut h, .. } = setup();
    for i in &mut h.app.settings.accounts[0].identities {
        i.editor = EditorMode::Formatted;
    }
    h.send(Message::NewMail);
    h.until("Fenster offen", |app| app.composers.len() == 1);
    let w = composer(&h.app);
    let own = BlockRole::Own;
    let sig = BlockRole::Signature;
    assert_eq!(
        rich_lines(&h.app, w),
        [
            ("".into(), own),
            ("-- ".into(), sig),
            ("Tim".into(), sig),
            ("Privat".into(), sig)
        ]
    );
    let rich = |h: &mut Harness, a: RichAction| {
        h.send(Message::Compose(w, ComposeMsg::Rich(RichMsg::Edit(a))));
    };
    rich(&mut h, RichAction::Move(Pos::new(0, 0), false));
    rich(&mut h, RichAction::Type("Hallo Bernd,".into()));
    h.send(Message::Compose(w, ComposeMsg::From(1)));
    assert_eq!(
        rich_lines(&h.app, w),
        [
            ("Hallo Bernd,".into(), own),
            ("-- ".into(), sig),
            ("Tim Haller".into(), sig),
            ("Beispiel GmbH".into(), sig)
        ]
    );

    // Von Hand geändert: Ein Wechsel lässt sie stehen.
    rich(&mut h, RichAction::Move(Pos::new(3, 13), false));
    rich(&mut h, RichAction::Type(" · Raum 4".into()));
    h.send(Message::Compose(w, ComposeMsg::From(0)));
    assert_eq!(
        rich_lines(&h.app, w).last().unwrap().0,
        "Beispiel GmbH · Raum 4"
    );

    // Gesendet wird die Signatur mit: Textfassung und HTML mit Klasse.
    let d = &h.app.composers[&w].draft;
    assert!(d.text.ends_with("-- \nTim Haller\nBeispiel GmbH · Raum 4"));
}

#[test]
fn identities_account_color_and_titlebar_in_settings() {
    let Setup { mut h, id, .. } = setup();
    let settings = window::Id::unique();
    h.send(Message::WindowOpened(settings, WindowKind::Settings));
    h.send(Message::SettingsPage(Page::Account(0)));

    h.send(Message::AccountColor(id.clone(), 3));
    assert_eq!(h.app.settings.accounts[0].color, 3);

    h.send(Message::Identity(IdentityMsg::Add(id.clone())));
    assert_eq!(h.app.settings.accounts[0].identities.len(), 3);
    h.send(Message::Identity(IdentityMsg::Address(
        id.clone(),
        2,
        " tim@alias.example ".into(),
    )));
    assert_eq!(
        h.app.settings.accounts[0].identities[2].address,
        "tim@alias.example"
    );

    // Entfernen ohne Rückfrage, Rückgängig auf der Seite.
    h.send(Message::Identity(IdentityMsg::Remove(id.clone(), 1)));
    assert_eq!(h.app.settings.accounts[0].identities.len(), 2);
    {
        let tokens = Tokens::bundled().unwrap();
        let mut ui = Simulator::with_size(
            franko_app::iced_settings(&tokens),
            (900.0, 1400.0),
            h.app.view(settings),
        );
        ui.find("„tim@work.example“ entfernt").unwrap();
        ui.find("KONTOFARBE").unwrap();
        ui.click("Rückgängig").unwrap();
        for m in ui.into_messages().collect::<Vec<_>>() {
            h.send(m);
        }
    }
    let addresses: Vec<_> = h.app.settings.accounts[0]
        .identities
        .iter()
        .map(|i| i.address.as_str())
        .collect();
    assert_eq!(
        addresses,
        ["tim@example.org", "tim@work.example", "tim@alias.example"]
    );

    // Fensterleiste des Systems: Schalter auf der Seite Darstellung.
    assert!(!h.app.settings.appearance.system_titlebar);
    h.send(Message::SettingsPage(Page::Appearance));
    {
        let tokens = Tokens::bundled().unwrap();
        let mut ui = Simulator::with_size(
            franko_app::iced_settings(&tokens),
            (900.0, 900.0),
            settings_window::view(
                h.app.ui(),
                &h.app.settings,
                Page::Appearance,
                Default::default(),
            ),
        );
        ui.click(settings_window::SYSTEM_TITLEBAR).unwrap();
        for m in ui.into_messages().collect::<Vec<_>>() {
            h.send(m);
        }
    }
    assert!(h.app.settings.appearance.system_titlebar);
}

#[test]
fn contacts_come_first_in_suggestions() {
    let Setup { mut h, .. } = setup();
    // Bekannt aus Mails ist nur Anna; Zoe kommt aus den Kontakten.
    h.send(Message::Contacts(ContactsMsg::AddSender {
        name: "Zoe Beispiel".into(),
        email: "zoe@example.net".into(),
    }));
    assert!(h.app.is_contact("ZOE@example.net"));
    h.send(Message::NewMail);
    h.until("Fenster offen", |app| app.composers.len() == 1);
    let w = composer(&h.app);
    h.send(Message::Compose(
        w,
        ComposeMsg::Input(Field::To, "zo".into()),
    ));
    let suggestions: Vec<_> = h.app.composers[&w]
        .suggestions
        .iter()
        .map(|s| s.email.as_str())
        .collect();
    assert_eq!(suggestions.first(), Some(&"zoe@example.net"));
}

#[test]
fn without_a_dictionary_nothing_is_marked_and_a_hint_says_why() {
    let Setup { mut h, .. } = setup();
    // Erst die echte Prüfung fertig laden lassen, dann ein System ohne Wörterbuch vorgeben.
    h.until("Prüfung geladen", |app| app.spell.ready);
    let none: Box<dyn franko_spell::SpellChecker> = Box::new(franko_spell::NoChecker);
    h.send(Message::Spell(SpellMsg::Ready(
        Shared(Arc::new(Mutex::new(none))),
        Vec::new(),
        None,
    )));
    h.send(Message::NewMail);
    h.until("Fenster offen", |app| app.composers.len() == 1);
    let w = composer(&h.app);
    h.send(Message::Compose(
        w,
        ComposeMsg::Edit(Action::Edit(Edit::Paste("Ein Feher".to_owned().into()))),
    ));
    assert!(h.app.composers[&w].spell.lang.is_none(), "keine Sprache");
    assert!(
        h.app.composers[&w].spell.misspelled.is_empty(),
        "nichts markiert"
    );

    let tokens = Tokens::bundled().unwrap();
    let mut ui = Simulator::with_size(
        franko_app::iced_settings(&tokens),
        (1000.0, 800.0),
        h.app.view(w),
    );
    ui.find(spell::NO_DICTIONARY).unwrap();
    drop(ui);

    let settings = window::Id::unique();
    h.send(Message::WindowOpened(settings, WindowKind::Settings));
    h.send(Message::SettingsPage(Page::Account(0)));
    let mut ui = Simulator::with_size(
        franko_app::iced_settings(&tokens),
        (900.0, 1400.0),
        h.app.view(settings),
    );
    ui.find(identities::NO_DICTIONARY).unwrap();
}

/// Fehlen Wörterbücher (oder `libhunspell`), führt der Hinweis im Verfassen-Fenster zu
/// „Einstellungen → Schreiben“. Dort steht der Befehl für dieses System zum Kopieren, und
/// „Erneut suchen“ lädt die Prüfung ohne Neustart neu.
#[test]
fn missing_dictionaries_show_the_install_command_and_rescan() {
    let Setup { mut h, .. } = setup();
    h.until("Prüfung geladen", |app| app.spell.ready);
    let arch = franko_spell::setup::system("NAME=\"Arch Linux\"\nID=arch\n").unwrap();
    let hint = franko_spell::setup::hint(
        &arch,
        franko_spell::setup::Missing {
            library: false,
            dictionaries: true,
        },
    );
    let none: Box<dyn franko_spell::SpellChecker> = Box::new(franko_spell::NoChecker);
    h.send(Message::Spell(SpellMsg::Ready(
        Shared(Arc::new(Mutex::new(none))),
        Vec::new(),
        hint,
    )));
    let tokens = Tokens::bundled().unwrap();

    // Verfassen-Fenster: „Einrichten“ öffnet die Einstellungen auf der Seite „Schreiben“.
    h.send(Message::NewMail);
    h.until("Fenster offen", |app| app.composers.len() == 1);
    let w = composer(&h.app);
    let setup_msg = {
        let mut ui = Simulator::with_size(
            franko_app::iced_settings(&tokens),
            (1000.0, 800.0),
            h.app.view(w),
        );
        ui.find(spell::NO_DICTIONARY).unwrap();
        common::save_snapshot(&h.app, &mut ui, "rechtschreibung-verfassen");
        ui.click(dictionary_page::SET_UP).unwrap();
        ui.into_messages()
            .find(|m| matches!(m, Message::Spell(SpellMsg::SetUp)))
            .expect("Link zu den Einstellungen")
    };
    h.send(setup_msg);
    assert_eq!(h.app.settings_page, Page::Writing);
    assert!(
        h.app.opening_window(WindowKind::Settings).is_some(),
        "Einstellungen offen"
    );

    // Seite „Schreiben“: System, Befehl, Kopieren und Erneut suchen.
    let settings = window::Id::unique();
    h.send(Message::WindowOpened(settings, WindowKind::Settings));
    h.send(Message::SettingsPage(Page::Writing));
    let command = "sudo pacman -S --needed hunspell-de hunspell-en_us";
    let messages: Vec<Message> = {
        let mut ui = Simulator::with_size(
            franko_app::iced_settings(&tokens),
            (900.0, 1400.0),
            h.app.view(settings),
        );
        ui.find(dictionary_page::MISSING).unwrap();
        ui.find(dictionary_page::install_text("Arch Linux").as_str())
            .unwrap();
        ui.find(command).unwrap();
        common::save_snapshot(&h.app, &mut ui, "rechtschreibung-einrichten");
        ui.click(dictionary_page::COPY).unwrap();
        ui.click(dictionary_page::RESCAN).unwrap();
        ui.into_messages().collect()
    };
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, Message::Spell(SpellMsg::CopyCommand)))
    );
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, Message::Spell(SpellMsg::Rescan)))
    );
    h.send(Message::Spell(SpellMsg::CopyCommand));
    {
        let mut ui = Simulator::with_size(
            franko_app::iced_settings(&tokens),
            (900.0, 1400.0),
            h.app.view(settings),
        );
        ui.find(dictionary_page::COPIED).unwrap();
    }
    h.send(Message::Spell(SpellMsg::Rescan));
    assert!(h.app.spell.searching);
    h.until("neu geladen", |app| !app.spell.searching);
    assert!(
        !h.app.spell.copied,
        "nach dem Suchen wieder „Befehl kopieren“"
    );

    // Unbekanntes System: Verweis auf die Hilfe statt Befehl.
    let none: Box<dyn franko_spell::SpellChecker> = Box::new(franko_spell::NoChecker);
    h.send(Message::Spell(SpellMsg::Ready(
        Shared(Arc::new(Mutex::new(none))),
        Vec::new(),
        None,
    )));
    let mut ui = Simulator::with_size(
        franko_app::iced_settings(&tokens),
        (900.0, 1400.0),
        h.app.view(settings),
    );
    ui.find(dictionary_page::SEE_HELP).unwrap();
    assert!(ui.find(command).is_err());
}

#[test]
fn user_dictionary_on_the_writing_page() {
    let Setup { mut h, .. } = setup();
    let settings = window::Id::unique();
    h.send(Message::WindowOpened(settings, WindowKind::Settings));
    h.send(Message::SettingsPage(Page::Writing));
    h.send(Message::Spell(SpellMsg::WordInput(" Franko ".into())));
    h.send(Message::Spell(SpellMsg::WordAdd));
    assert_eq!(h.app.spell.words, ["Franko"]);
    assert!(h.app.spell.word_input.is_empty());
    // Zwei Wörter auf einmal nimmt Franko nicht; die Eingabe bleibt zum Korrigieren stehen.
    h.send(Message::Spell(SpellMsg::WordInput("zwei Wörter".into())));
    h.send(Message::Spell(SpellMsg::WordAdd));
    assert_eq!(h.app.spell.words, ["Franko"]);
    assert_eq!(h.app.spell.word_input, "zwei Wörter");

    let tokens = Tokens::bundled().unwrap();
    fn render<'a>(app: &'a Franko, tokens: &Tokens, w: window::Id) -> Simulator<'a, Message> {
        Simulator::with_size(
            franko_app::iced_settings(tokens),
            (900.0, 1000.0),
            app.view(w),
        )
    }
    let mut ui = render(&h.app, &tokens, settings);
    ui.find(dictionary_page::TITLE).unwrap();
    ui.find("Franko").unwrap();
    ui.click(dictionary_page::REMOVE).unwrap();
    for m in ui.into_messages().collect::<Vec<_>>() {
        h.send(m);
    }
    assert!(h.app.spell.words.is_empty());
    assert!(!h.app.spell.user.lock().unwrap().contains("Franko"));

    let mut ui = render(&h.app, &tokens, settings);
    ui.find("„Franko“ entfernt").unwrap();
    ui.click(dictionary_page::UNDO).unwrap();
    for m in ui.into_messages().collect::<Vec<_>>() {
        h.send(m);
    }
    assert_eq!(h.app.spell.words, ["Franko"]);
    assert!(h.app.spell.user.lock().unwrap().contains("Franko"));
}

#[test]
fn window_frame_only_with_own_bar_and_not_when_maximized() {
    let Setup { mut h, .. } = setup();
    let w = window::Id::unique();
    h.send(Message::WindowOpened(w, WindowKind::Settings));
    let frame = h.app.window_frame(w);
    if franko_app::ui::window_bar::SYSTEM_BUTTONS {
        assert_eq!(frame, None, "unter macOS zeichnet das System den Rahmen");
        return;
    }
    assert_eq!(frame, Some(h.app.ui().p.window_frame));
    h.send(Message::WindowMaximized(w, true));
    assert_eq!(h.app.window_frame(w), None, "maximiert ohne Rahmen");
    h.send(Message::WindowMaximized(w, false));
    assert!(h.app.window_frame(w).is_some());
    h.send(Message::SystemTitlebar(true));
    assert_eq!(
        h.app.window_frame(w),
        None,
        "Leiste des Systems: Rahmen vom System"
    );
}
