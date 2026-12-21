//! Screenshots für Website und Hilfe (Verfahren: `docs/plan/SCREENSHOTS.md`).
//!
//! Zeichnet die echte App mit dem Iced-Simulator (tiny-skia, Faktor 2) – mit zwei erfundenen
//! Konten auf Mock-IMAP-Servern – und schreibt PNGs nach `site/src/assets/screens/`.
//! Die Sprache gilt für den ganzen Prozess, deshalb läuft je Sprache ein eigener Aufruf:
//!
//! ```text
//! tools/screenshots.sh            # beide Sprachen, hell und dunkel
//! ```
//!
//! Ohne `FRANKO_SCREENSHOTS=de|en` tut der Test nichts (er ist außerdem `#[ignore]`).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use common::{Harness, PASSWORD, write_png};
use franko_app::app::contacts::ContactsMsg;
use franko_app::app::signatures::SignatureMsg;
use franko_app::app::spell::{Shared, SpellMsg};
use franko_app::app::{BootConfig, Franko, Message, Pane, WindowKind};
use franko_app::compose::Kind;
use franko_app::sync::{CacheLocation, SyncStatus};
use franko_app::theme::Tokens;
use franko_app::ui::settings_window::Page;
use franko_core::account::{Account, AccountId, Protocol};
use franko_core::secret::Secret;
use franko_core::settings::{ColorScheme, Settings};
use franko_imap::testing::{Mailstore, MockConfig, MockServer};
use franko_secrets::{MemoryStore, SecretKey, SecretStore};
use iced::window;
use iced_test::Simulator;

/// Eine erfundene Mail für die Bilder.
struct Demo {
    folder: &'static str,
    subject: &'static str,
    from: &'static str,
    /// Minuten vor jetzt.
    ago: i64,
    flags: &'static [&'static str],
    body: &'static str,
    attachment: Option<&'static str>,
}

const DAY: i64 = 24 * 60;

struct Lang {
    code: &'static str,
    accounts: [&'static str; 2],
    owner: (&'static str, &'static str),
    work: (&'static str, &'static str),
    personal: Vec<Demo>,
    office: Vec<Demo>,
    /// Betreff der Mail in der Vorschau.
    selected: &'static str,
    /// Signatur des privaten Kontos: Name und Text.
    signature: (&'static str, &'static str),
    /// Weitere Kontakte neben den Absendern (Name, Adresse).
    contacts: [(&'static str, &'static str); 3],
    /// Wörterbuch der (erfundenen) Rechtschreibprüfung.
    spell: &'static str,
    /// Neue Mail im Modus Formatiert (M16): Betreff, Anrede, Text vor dem fetten Teil, fetter
    /// Teil, Text danach, Gruß nach dem Bild.
    formatted: [&'static str; 6],
}

/// Rechtschreibprüfung fürs Bild: unabhängig davon, welche Wörterbücher der Rechner hat, eine
/// Sprache und keine Fehler.
struct ShotChecker(Vec<String>);

impl franko_spell::SpellChecker for ShotChecker {
    fn languages(&self) -> Vec<String> {
        self.0.clone()
    }
    fn check_word(&mut self, _lang: &str, _word: &str) -> bool {
        true
    }
    fn suggest(&mut self, _lang: &str, _word: &str) -> Vec<String> {
        Vec::new()
    }
}

fn german() -> Lang {
    Lang {
        code: "de",
        accounts: ["Privat", "Arbeit"],
        owner: ("Kim Berger", "kim.berger@example.org"),
        work: ("Kim Berger", "k.berger@firma.example"),
        personal: vec![
            Demo {
                folder: "INBOX",
                subject: "Wanderung am Samstag?",
                from: "Jonas Weber <jonas.weber@example.org>",
                ago: 35,
                flags: &[],
                body: "Hallo Kim,\r\n\r\nhast du Samstag Lust auf eine Runde um den Stausee? Die Wettervorhersage sieht gut aus, und Mara kommt auch mit.\r\n\r\nIch würde vorschlagen, dass wir uns um 9 Uhr am Bahnhof treffen und mit der Regionalbahn rausfahren. Für unterwegs nehme ich Kaffee mit, und hinterher können wir im Gasthaus am See einkehren.\r\n\r\nSag einfach kurz Bescheid, ob es bei dir passt.\r\n\r\nViele Grüße\r\nJonas\r\n",
                attachment: None,
            },
            Demo {
                folder: "INBOX",
                subject: "Fotos vom Geburtstag",
                from: "Mara Schulz <mara.schulz@example.org>",
                ago: 150,
                flags: &["\\Flagged"],
                body: "Hier sind die Fotos von Samstag – es war ein schöner Abend!\r\n\r\nMara\r\n",
                attachment: Some("geburtstag.jpg"),
            },
            Demo {
                folder: "INBOX",
                subject: "Ihre Bestellung ist unterwegs",
                from: "Buchladen am Markt <versand@buchladen.example>",
                ago: DAY + 120,
                flags: &["\\Seen"],
                body: "Guten Tag,\r\n\r\nIhre Bestellung wurde heute verschickt und kommt voraussichtlich morgen an.\r\n\r\nIhr Buchladen am Markt\r\n",
                attachment: None,
            },
            Demo {
                folder: "INBOX",
                subject: "Re: Nebenkostenabrechnung 2025",
                from: "Hausverwaltung Nord <service@hv-nord.example>",
                ago: 2 * DAY + 300,
                flags: &["\\Seen"],
                body: "Sehr geehrte Frau Berger,\r\n\r\nanbei die korrigierte Abrechnung.\r\n\r\nMit freundlichen Grüßen\r\nHausverwaltung Nord\r\n",
                attachment: Some("abrechnung-2025.pdf"),
            },
            Demo {
                folder: "INBOX",
                subject: "Programm im Januar",
                from: "Stadtbibliothek <info@bibliothek.example>",
                ago: 3 * DAY,
                flags: &["\\Seen"],
                body: "Lesungen, Spieleabend und eine Sprechstunde für digitale Medien – das Januarprogramm ist da.\r\n",
                attachment: None,
            },
            Demo {
                folder: "INBOX",
                subject: "Kuchenrezept, wie versprochen",
                from: "Ilse Weber <ilse.weber@example.org>",
                ago: 5 * DAY,
                flags: &["\\Seen", "\\Flagged"],
                body: "Liebe Kim,\r\n\r\nhier das Rezept für den Apfelkuchen.\r\n\r\nIlse\r\n",
                attachment: None,
            },
            Demo {
                folder: "INBOX",
                subject: "Termin bestätigt: Zahnreinigung",
                from: "Praxis Dr. Lehmann <termine@praxis.example>",
                ago: 9 * DAY,
                flags: &["\\Seen"],
                body: "Ihr Termin am 8. Januar um 10:30 Uhr ist bestätigt.\r\n",
                attachment: None,
            },
            Demo {
                folder: "INBOX",
                subject: "Einladung: Sommerfest im Kleingartenverein",
                from: "Kleingartenverein Sonnenhang <vorstand@sonnenhang.example>",
                ago: 21 * DAY,
                flags: &["\\Seen"],
                body: "Wir laden herzlich zum Sommerfest ein.\r\n",
                attachment: None,
            },
        ],
        office: vec![
            Demo {
                folder: "INBOX",
                subject: "Protokoll Teamrunde KW 50",
                from: "Lena Hoffmann <lena.hoffmann@firma.example>",
                ago: 80,
                flags: &[],
                body: "Hallo zusammen,\r\n\r\nanbei das Protokoll von heute.\r\n\r\nLena\r\n",
                attachment: Some("protokoll-kw50.pdf"),
            },
            Demo {
                folder: "INBOX",
                subject: "Release 1.2 – bitte freigeben",
                from: "Deniz Arslan <deniz.arslan@firma.example>",
                ago: DAY + 30,
                flags: &[],
                body: "Kannst du bis Donnerstag freigeben?\r\n\r\nDeniz\r\n",
                attachment: None,
            },
            Demo {
                folder: "INBOX",
                subject: "Urlaubsplanung 2027",
                from: "Personalabteilung <personal@firma.example>",
                ago: 4 * DAY,
                flags: &["\\Seen"],
                body: "Bitte tragt eure Urlaubswünsche bis Ende Januar ein.\r\n",
                attachment: None,
            },
        ],
        selected: "Wanderung am Samstag?",
        signature: ("Privat", "Kim Berger\nkim.berger@example.org"),
        contacts: [
            ("Jonas Weber", "jonas.weber@example.org"),
            ("Mara Schulz", "mara.schulz@example.org"),
            ("Lena Hoffmann", "lena.hoffmann@example.org"),
        ],
        spell: "de-DE",
        formatted: [
            "Fotos vom Stausee",
            "Hallo Jonas,",
            "hier das schönste Bild von Samstag – ",
            "der Blick vom Damm",
            ":",
            "Bis zum nächsten Mal!",
        ],
    }
}

fn english() -> Lang {
    Lang {
        code: "en",
        accounts: ["Personal", "Work"],
        owner: ("Kim Berger", "kim.berger@example.org"),
        work: ("Kim Berger", "k.berger@company.example"),
        personal: vec![
            Demo {
                folder: "INBOX",
                subject: "Hike on Saturday?",
                from: "Jonas Weber <jonas.weber@example.org>",
                ago: 35,
                flags: &[],
                body: "Hi Kim,\r\n\r\nfancy a walk around the reservoir on Saturday? The forecast looks good, and Mara is coming too.\r\n\r\nHow about we meet at the station at 9 and take the regional train out? I'll bring coffee for the way, and afterwards we can stop at the inn by the lake.\r\n\r\nJust let me know if that works for you.\r\n\r\nCheers\r\nJonas\r\n",
                attachment: None,
            },
            Demo {
                folder: "INBOX",
                subject: "Birthday photos",
                from: "Mara Schulz <mara.schulz@example.org>",
                ago: 150,
                flags: &["\\Flagged"],
                body: "Here are the photos from Saturday – what a lovely evening!\r\n\r\nMara\r\n",
                attachment: Some("birthday.jpg"),
            },
            Demo {
                folder: "INBOX",
                subject: "Your order is on its way",
                from: "Market Square Books <shipping@books.example>",
                ago: DAY + 120,
                flags: &["\\Seen"],
                body: "Hello,\r\n\r\nyour order shipped today and should arrive tomorrow.\r\n\r\nMarket Square Books\r\n",
                attachment: None,
            },
            Demo {
                folder: "INBOX",
                subject: "Re: Service charge statement 2025",
                from: "North Property Management <service@north-pm.example>",
                ago: 2 * DAY + 300,
                flags: &["\\Seen"],
                body: "Dear Ms Berger,\r\n\r\nplease find the corrected statement attached.\r\n\r\nKind regards\r\nNorth Property Management\r\n",
                attachment: Some("statement-2025.pdf"),
            },
            Demo {
                folder: "INBOX",
                subject: "What's on in January",
                from: "City Library <info@library.example>",
                ago: 3 * DAY,
                flags: &["\\Seen"],
                body: "Readings, a games night and a digital help desk – the January program is here.\r\n",
                attachment: None,
            },
            Demo {
                folder: "INBOX",
                subject: "Cake recipe, as promised",
                from: "Ilse Weber <ilse.weber@example.org>",
                ago: 5 * DAY,
                flags: &["\\Seen", "\\Flagged"],
                body: "Dear Kim,\r\n\r\nhere is the recipe for the apple cake.\r\n\r\nIlse\r\n",
                attachment: None,
            },
            Demo {
                folder: "INBOX",
                subject: "Appointment confirmed: dental cleaning",
                from: "Dr Lehmann's Practice <appointments@practice.example>",
                ago: 9 * DAY,
                flags: &["\\Seen"],
                body: "Your appointment on 8 January at 10:30 is confirmed.\r\n",
                attachment: None,
            },
            Demo {
                folder: "INBOX",
                subject: "Invitation: allotment summer party",
                from: "Sunny Slope Allotments <board@sunnyslope.example>",
                ago: 21 * DAY,
                flags: &["\\Seen"],
                body: "You are warmly invited to our summer party.\r\n",
                attachment: None,
            },
        ],
        office: vec![
            Demo {
                folder: "INBOX",
                subject: "Team meeting notes, week 50",
                from: "Lena Hoffmann <lena.hoffmann@company.example>",
                ago: 80,
                flags: &[],
                body: "Hi all,\r\n\r\nattached are today's notes.\r\n\r\nLena\r\n",
                attachment: Some("notes-week50.pdf"),
            },
            Demo {
                folder: "INBOX",
                subject: "Release 1.2 – please approve",
                from: "Deniz Arslan <deniz.arslan@company.example>",
                ago: DAY + 30,
                flags: &[],
                body: "Could you approve by Thursday?\r\n\r\nDeniz\r\n",
                attachment: None,
            },
            Demo {
                folder: "INBOX",
                subject: "Holiday planning 2027",
                from: "HR <hr@company.example>",
                ago: 4 * DAY,
                flags: &["\\Seen"],
                body: "Please enter your holiday requests by the end of January.\r\n",
                attachment: None,
            },
        ],
        selected: "Hike on Saturday?",
        signature: ("Personal", "Kim Berger\nkim.berger@example.org"),
        contacts: [
            ("Jonas Weber", "jonas.weber@example.org"),
            ("Mara Schulz", "mara.schulz@example.org"),
            ("Lena Hoffmann", "lena.hoffmann@example.org"),
        ],
        spell: "en-US",
        formatted: [
            "Photos from the lake",
            "Hi Jonas,",
            "here's the best picture from Saturday – ",
            "the view from the dam",
            ":",
            "See you next time!",
        ],
    }
}

/// Rohmail mit Datum relativ zu jetzt und optional einem kleinen Anhang.
fn raw(demo: &Demo, to: &str, n: usize) -> (Vec<u8>, i64) {
    let when = jiff::ZonedDateTime::now()
        .checked_sub(jiff::SignedDuration::from_mins(demo.ago))
        .unwrap();
    let date = when.strftime("%a, %d %b %Y %H:%M:%S %z").to_string();
    let head = format!(
        "From: {}\r\nTo: {to}\r\nSubject: {}\r\nDate: {date}\r\nMessage-ID: <demo-{n}.{}@franko.example>\r\nMIME-Version: 1.0\r\n",
        demo.from,
        demo.subject,
        // Je Konto eigene Kennungen, sonst gelten die Mails als dieselbe (gemeinsamer Posteingang).
        to.split('@').next().unwrap_or_default()
    );
    let mail = match demo.attachment {
        None => format!(
            "{head}Content-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\n{}",
            demo.body
        ),
        Some(name) => format!(
            "{head}Content-Type: multipart/mixed; boundary=\"b{n}\"\r\n\r\n--b{n}\r\nContent-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\n{}\r\n--b{n}\r\nContent-Type: application/octet-stream; name=\"{name}\"\r\nContent-Disposition: attachment; filename=\"{name}\"\r\nContent-Transfer-Encoding: base64\r\n\r\nRnJhbmtvIERlbW8=\r\n--b{n}--\r\n",
            demo.body
        ),
    };
    (mail.into_bytes(), when.timestamp().as_second())
}

fn server(rt: &tokio::runtime::Runtime, mails: &[Demo], to: &str, english: bool) -> MockServer {
    // Ordnernamen kommen vom Server: für englische Bilder ein Server mit englischen Namen.
    let store = if english {
        Mailstore::english()
    } else {
        Mailstore::default()
    };
    let server = rt.block_on(MockServer::start_with(MockConfig::default(), store));
    for (n, demo) in mails.iter().enumerate() {
        let (bytes, at) = raw(demo, to, n);
        server.append(demo.folder, &bytes, demo.flags, at);
    }
    server
}

fn account(port: u16, id: u8, name: &str, color: usize, owner: (&str, &str)) -> Account {
    let mut a = common::account(port);
    a.id = AccountId::from_random([id; 8]);
    a.display_name = name.into();
    a.color = color;
    if let Some(identity) = a.identities.first_mut() {
        identity.name = owner.0.into();
        identity.address = owner.1.into();
    }
    a
}

/// Ausgabeordner: deutsche Bilder direkt in `screens/`, englische in `screens/en/`.
fn out_dir(lang: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../site/src/assets/screens");
    if lang == "de" { root } else { root.join("en") }
}

fn file_name(lang: &str, name: &str, scheme: ColorScheme) -> String {
    let variant = match (lang, scheme) {
        ("de", ColorScheme::Dark) => "dunkel",
        ("de", _) => "hell",
        (_, ColorScheme::Dark) => "dark",
        _ => "light",
    };
    format!("franko-{name}-{variant}.png")
}

/// Erfundenes Foto für das Verfassen-Fenster: Himmel, Hügel, See (keine fremden Bilder im
/// Repository).
fn landscape(path: &Path) -> PathBuf {
    let (w, h) = (960u32, 600u32);
    let mut data = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
            let hill = 0.48 + 0.08 * (fx * 5.0).sin() + 0.04 * (fx * 13.0 + 1.0).sin();
            let far = 0.40 + 0.06 * (fx * 3.0 + 2.0).sin();
            let shore = 0.66;
            let mix = |a: [f32; 3], b: [f32; 3], t: f32| {
                [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0))
            };
            let px = if fy > shore {
                // See mit Spiegelung und leichten Wellen.
                let t = (fy - shore) / (1.0 - shore);
                let wave = 0.04 * ((fy * 90.0).sin() * (fx * 7.0).cos());
                mix([94.0, 140.0, 170.0], [40.0, 78.0, 104.0], t + wave)
            } else if fy > hill {
                mix(
                    [88.0, 130.0, 72.0],
                    [52.0, 92.0, 50.0],
                    (fy - hill) / (shore - hill),
                )
            } else if fy > far {
                mix(
                    [120.0, 150.0, 140.0],
                    [96.0, 128.0, 112.0],
                    (fy - far) / 0.2,
                )
            } else {
                // Himmel, oben kräftiger, am Horizont hell.
                mix([110.0, 160.0, 214.0], [214.0, 230.0, 240.0], fy / far)
            };
            data.extend(px.map(|v| v as u8));
        }
    }
    let file = std::fs::File::create(path).unwrap();
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&data).unwrap();
    writer.finish().unwrap();
    path.to_path_buf()
}

/// Zeichnet ein Fenster und legt das Bild unter seinem endgültigen Namen ab.
fn shoot(app: &Franko, window: window::Id, size: (f32, f32), lang: &str, name: &str) {
    let tokens = Tokens::bundled().unwrap();
    let mut ui = Simulator::with_size(franko_app::iced_settings(&tokens), size, app.view(window));
    let snapshot = ui.snapshot(&app.ui().p.iced_theme()).unwrap();
    let dir = out_dir(lang);
    std::fs::create_dir_all(&dir).unwrap();
    // Eigener Ordner je Aufnahme: `write_png` räumt nach Präfix auf, und „verfassen“ ist eines
    // von „verfassen-formatiert“.
    let tmp = std::env::temp_dir()
        .join(format!("franko-screens-{}", std::process::id()))
        .join(name);
    std::fs::create_dir_all(&tmp).unwrap();
    let written = write_png(&snapshot, &tmp, name);
    let target = dir.join(file_name(lang, name, app.settings.appearance.color_scheme));
    std::fs::copy(&written, &target).unwrap();
    println!("{}", target.display());
}

#[test]
#[ignore = "schreibt Bilder für die Website: tools/screenshots.sh"]
fn website_screenshots() {
    let Ok(code) = std::env::var("FRANKO_SCREENSHOTS") else {
        return;
    };
    let lang = if code == "en" { english() } else { german() };
    for scheme in [ColorScheme::Light, ColorScheme::Dark] {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let personal = server(&rt, &lang.personal, lang.owner.1, lang.code == "en");
        let office = server(&rt, &lang.office, lang.work.1, lang.code == "en");
        let accounts = [
            {
                let mut a = account(personal.port, 1, lang.accounts[0], 0, lang.owner);
                a.identities[0].signature_new = Some("sig-1".into());
                a.identities[0].signature_reply = Some("sig-1".into());
                a
            },
            account(office.port, 2, lang.accounts[1], 2, lang.work),
        ];
        let secrets = Arc::new(MemoryStore::default());
        let mut settings = Settings::default();
        settings.appearance.color_scheme = scheme;
        settings.signatures.list = vec![franko_core::signature::Signature {
            id: "sig-1".into(),
            name: lang.signature.0.into(),
            text: lang.signature.1.into(),
            formatted: false,
            html: String::new(),
        }];
        for a in &accounts {
            secrets
                .set(
                    &SecretKey::new(a.id.clone(), Protocol::Imap),
                    &a.display_name,
                    &Secret::new(PASSWORD),
                )
                .unwrap();
            settings.upsert_account(a.clone());
        }
        let app = Franko::new(BootConfig {
            tokens: Tokens::bundled().unwrap(),
            settings,
            settings_path: None,
            started: Instant::now(),
            startup_probe: false,
            locale: Some(if lang.code == "de" { "de-DE" } else { "en-GB" }.into()),
            secrets: Some(secrets.clone() as Arc<dyn SecretStore>),
            cache: CacheLocation::Memory,
        })
        .unwrap();
        let mut h = Harness::boot(app, rt);
        let main = window::Id::unique();
        h.send(Message::WindowOpened(main, WindowKind::Main));
        // Antworten stehen als Konversation in einer Zeile: auf beide Konten warten, nicht auf
        // eine Zeilenzahl.
        let ids: Vec<_> = accounts.iter().map(|a| a.id.clone()).collect();
        let rows: usize = [&lang.personal, &lang.office]
            .iter()
            .map(|mails| {
                mails
                    .iter()
                    .map(|m| franko_mime::base_subject(m.subject))
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
            })
            .sum();
        h.until("beide Konten abgeglichen", move |app| {
            app.list.ids.len() == rows
                && app.status_entries().is_empty()
                && ids
                    .iter()
                    .all(|id| matches!(app.sync_status.get(id), Some(SyncStatus::Online(_))))
        });
        let selected = lang.selected;
        let id = h
            .app
            .list
            .ids
            .iter()
            .copied()
            .find(|id| {
                h.app
                    .list
                    .rows
                    .get(id)
                    .is_some_and(|r| r.subject_text == selected)
            })
            .expect("Mail für die Vorschau");
        h.send(Message::SelectMessage(id));
        h.until("Vorschau geladen", |app| {
            app.reader(Pane::Preview)
                .is_some_and(|r| r.loaded().is_some())
        });
        shoot(&h.app, main, (1440.0, 900.0), lang.code, "hauptfenster");

        // Layout-Variante (M14): Ordnerleiste rechts, Liste über der Vorschau, einzeilig mit
        // Spalten (Ordner eingeblendet).
        {
            use franko_app::app::LayoutMsg;
            use franko_core::layout::{Column, FolderPane, ReadingPane};
            h.send(Message::Layout(LayoutMsg::FolderPane(FolderPane::Right)));
            h.send(Message::Layout(LayoutMsg::ReadingPane(ReadingPane::Below)));
            h.send(Message::Layout(LayoutMsg::ToggleColumn(Column::Folder)));
            h.until("Zeilen geladen", |app| {
                app.list.missing(app.row_height()).is_empty()
            });
            shoot(&h.app, main, (1440.0, 900.0), lang.code, "untereinander");
            h.send(Message::Layout(LayoutMsg::FolderPane(FolderPane::Left)));
            h.send(Message::Layout(LayoutMsg::ReadingPane(ReadingPane::Beside)));
            h.send(Message::Layout(LayoutMsg::ToggleColumn(Column::Folder)));
        }

        // Verfassen: Antwort auf die Mail in der Vorschau, mit einer erfundenen Prüfung.
        h.until("Prüfung geladen", |app| app.spell.ready);
        let languages = vec![lang.spell.to_owned()];
        let checker: Box<dyn franko_spell::SpellChecker> = Box::new(ShotChecker(languages.clone()));
        h.send(Message::Spell(SpellMsg::Ready(
            Shared(Arc::new(std::sync::Mutex::new(checker))),
            languages,
            None,
        )));
        h.send(Message::Respond(Kind::Reply, Pane::Preview));
        let compose = *h.app.composers.keys().next().expect("Verfassen-Fenster");
        h.send(Message::WindowOpened(compose, WindowKind::Compose));
        shoot(&h.app, compose, (1040.0, 880.0), lang.code, "verfassen");

        // Modus Formatiert (M16): neue Mail mit fettem Text und einem gewählten Bild.
        {
            use franko_app::app::ComposeMsg;
            use franko_app::app::compose_rich::RichMsg;
            use franko_app::ui::rich_editor::Action;
            use franko_core::richtext::{Mark, Pos};
            h.send(Message::NewMail);
            h.until("zweites Fenster", |app| app.composers.len() == 2);
            let new = *h
                .app
                .composers
                .keys()
                .find(|w| **w != compose)
                .expect("neues Fenster");
            h.send(Message::WindowOpened(new, WindowKind::Compose));
            let [subject, hello, before, bold, after, bye] = lang.formatted;
            let edit = |h: &mut Harness, a: Action| {
                h.send(Message::Compose(new, ComposeMsg::Rich(RichMsg::Edit(a))));
            };
            h.send(Message::Compose(
                new,
                ComposeMsg::Input(
                    franko_app::compose::Field::To,
                    "Jonas Weber <jonas.weber@example.org>,".into(),
                ),
            ));
            h.send(Message::Compose(new, ComposeMsg::Subject(subject.into())));
            edit(&mut h, Action::Move(Pos::new(0, 0), false));
            for a in [
                Action::Type(hello.into()),
                Action::Enter,
                Action::Enter,
                Action::Type(before.into()),
                Action::Toggle(Mark::Bold),
                Action::Type(bold.into()),
                Action::Toggle(Mark::Bold),
                Action::Type(after.into()),
                Action::Enter,
            ] {
                edit(&mut h, a);
            }
            let picture = landscape(
                &std::env::temp_dir()
                    .join(format!("franko-screens-stausee-{}.png", std::process::id())),
            );
            h.send(Message::Compose(
                new,
                ComposeMsg::Rich(RichMsg::Images(vec![picture.clone()])),
            ));
            h.until("Bild im Text", |app| !app.composers[&new].images.is_empty());
            // Gruß unter das Bild, dann das Bild wieder wählen (Rahmen, Griff, Größen).
            let image_block = (0..h.app.composers[&new].rich.doc().blocks.len())
                .find(|&i| h.app.composers[&new].rich.doc().is_image(i))
                .expect("Bildblock");
            edit(&mut h, Action::Move(Pos::new(image_block + 1, 0), false));
            edit(&mut h, Action::Enter);
            edit(&mut h, Action::Type(bye.into()));
            edit(
                &mut h,
                Action::Select(Pos::new(image_block, 0), Pos::new(image_block, 1)),
            );
            shoot(
                &h.app,
                new,
                (1040.0, 880.0),
                lang.code,
                "verfassen-formatiert",
            );
            h.send(Message::Compose(
                new,
                ComposeMsg::Close(franko_app::app::CloseChoice::Discard),
            ));
            let _ = std::fs::remove_file(picture);
        }

        // Einstellungen: Sonderordner des ersten Kontos.
        let settings = window::Id::unique();
        h.send(Message::WindowOpened(settings, WindowKind::Settings));
        h.send(Message::SettingsPage(Page::Folders(0)));
        shoot(&h.app, settings, (1120.0, 800.0), lang.code, "sonderordner");

        // Kontakte und Signaturen (M11).
        for (name, email) in lang.contacts {
            h.send(Message::Contacts(ContactsMsg::AddSender {
                name: name.into(),
                email: email.into(),
            }));
        }
        // Erfundenes Adressbuch des Systems (das echte des Rechners bleibt im Test unberührt).
        h.send(Message::Contacts(ContactsMsg::SystemLoaded(
            franko_app::system_contacts::SystemContacts {
                contacts: (1..=42)
                    .map(|n| {
                        franko_core::contacts::Contact::new(
                            &format!("Person {n}"),
                            &format!("person{n}@example.org"),
                        )
                    })
                    .collect(),
                sources: vec!["GNOME"],
            },
        )));
        h.send(Message::SettingsPage(Page::Contacts));
        shoot(&h.app, settings, (1120.0, 800.0), lang.code, "kontakte");
        h.send(Message::SettingsPage(Page::Signatures));
        h.send(Message::Signatures(SignatureMsg::Edit(Some(
            "sig-1".into(),
        ))));
        shoot(&h.app, settings, (1120.0, 800.0), lang.code, "signaturen");

        // Über Franko mit der Lizenzliste und dem Text von Iced (wie das Mockup).
        {
            use franko_app::app::{AboutMsg, AboutTab};
            let about = window::Id::unique();
            h.send(Message::WindowOpened(about, WindowKind::About));
            h.send(Message::About(AboutMsg::Info("Vulkan".into(), None)));
            h.send(Message::About(AboutMsg::Tab(AboutTab::Licenses)));
            let list = franko_app::about::Licenses::embedded();
            let iced = list
                .components
                .iter()
                .position(|c| c.name == "iced")
                .unwrap();
            h.send(Message::About(AboutMsg::Select(iced)));
            shoot(&h.app, about, (1000.0, 760.0), lang.code, "about");
        }
        drop((personal, office));
    }
}
