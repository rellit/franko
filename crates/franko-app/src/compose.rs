//! Verfassen (M10) ohne Oberfläche: gesicherter Zustand eines Entwurfs, Adress-Chips,
//! Vorschläge, Prüfungen vor dem Senden, Antworten und Weiterleiten, Formatieren in Markdown.
//!
//! Das Fenster steht in `app/compose.rs` und `ui/compose_window.rs`.

use franko_core::account::{Account, AccountId, EditorMode, Identity};
use franko_core::i18n::{Lang, current, tr, trf};
use franko_core::richtext::{self, Block, Document, Role};
use franko_mime::compose::{self as mime, BodyKind, OutAttachment, Outgoing};
use franko_mime::{Mailbox, ParsedMail, fold};
use franko_store::{DraftFile, KnownAddress};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

/// Empfängerfeld.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Field {
    #[default]
    To,
    Cc,
    Bcc,
}

impl Field {
    pub const ALL: [Field; 3] = [Field::To, Field::Cc, Field::Bcc];

    pub fn index(self) -> usize {
        match self {
            Field::To => 0,
            Field::Cc => 1,
            Field::Bcc => 2,
        }
    }

    /// Beschriftung (deutsch; übersetzt wird beim Anzeigen).
    pub fn label(self) -> &'static str {
        match self {
            Field::To => "An",
            Field::Cc => "Cc",
            Field::Bcc => "Bcc",
        }
    }
}

/// Worauf sich eine Antwort oder Weiterleitung bezieht: Nach dem Versand bekommt das Original
/// `flag` (`\Answered` bzw. `$Forwarded`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    pub account: AccountId,
    pub folder: String,
    pub uidvalidity: u32,
    pub uid: u32,
    pub flag: String,
}

/// Fassung des Entwurfs auf dem Server (Rolle Entwürfe); sie wird beim nächsten Sichern oder
/// beim Senden ersetzt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerCopy {
    pub account: AccountId,
    pub folder: String,
    /// Ohne spitze Klammern.
    pub message_id: String,
}

/// Eine Datei des Entwurfs; der Inhalt liegt im Cache (`draft_files`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FileRef {
    pub file: i64,
    pub name: String,
    pub mime: String,
    pub size: u64,
    /// Bild im formatierten Text (M16): kein Anhang, geht als Teil des HTML hinaus.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inline: bool,
}

/// Der gesicherte Zustand eines Verfassen-Fensters.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Draft {
    pub id: String,
    pub account: Option<AccountId>,
    /// Index der Identität im Konto.
    pub identity: usize,
    /// Chips je Feld (An, Cc, Bcc), wie getippt („Name <a@b>“ oder „a@b“).
    pub recipients: [Vec<String>; 3],
    pub show_cc: bool,
    pub subject: String,
    /// Der Text; im Modus *Formatiert* die Textfassung von `rich` (für Prüfungen und den Wechsel
    /// zu *Nur Text*).
    pub text: String,
    pub mode: EditorMode,
    /// Formatierter Text (M16). Fehlt er im Modus *Formatiert* (Entwurf aus 0.9), ist `text`
    /// Markdown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rich: Option<Document>,
    pub files: Vec<FileRef>,
    pub next_file: i64,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
    pub origin: Option<Origin>,
    pub server: Option<ServerCopy>,
    /// Zähler der Fassungen auf dem Server (Teil ihrer Message-ID).
    pub saves: u32,
    /// Gewählte Signatur (Kennung) und der Block, wie er eingefügt wurde (M11). Steht der Block
    /// nicht mehr unverändert im Text, hat man ihn von Hand geändert.
    pub signature: Option<String>,
    pub signature_block: Option<String>,
    /// Signatur von Hand gewählt: Ein Identitätswechsel tauscht sie dann nicht mehr.
    pub signature_manual: bool,
    /// Sprache der Rechtschreibprüfung, von Hand gewählt (`None` = Vorgabe der Identität).
    pub spell_language: Option<String>,
    /// Signieren und Verschlüsseln (M12), wie im Fenster geschaltet.
    pub sign: bool,
    pub encrypt: bool,
    /// Verschlüsseln von Hand geschaltet oder Vorschlag abgelehnt: kein Vorschlag mehr.
    pub encrypt_decided: bool,
    /// Antwort auf bzw. Weiterleitung einer verschlüsselten Mail: liegt versiegelt im Cache,
    /// auch wenn „Verschlüsseln“ aus ist.
    pub confidential: bool,
    /// Versiegelte Fassung des ganzen Entwurfs (Base64), wenn er verschlüsselt im Cache liegt;
    /// die übrigen Felder sind dann leer (siehe [`draft_json`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sealed: Option<String>,
}

impl Draft {
    pub fn new(id: String, account: Option<AccountId>, identity: usize, mode: EditorMode) -> Self {
        Self {
            id,
            account,
            identity,
            mode,
            next_file: 1,
            ..Self::default()
        }
    }

    /// Nichts eingegeben (dann fragt Schließen nicht nach).
    pub fn is_empty(&self) -> bool {
        self.recipients.iter().all(Vec::is_empty)
            && self.subject.trim().is_empty()
            && self.text.trim().is_empty()
            && self.files.is_empty()
    }

    pub fn total_size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    /// Anhänge (ohne die Bilder im formatierten Text).
    pub fn attachments(&self) -> impl Iterator<Item = &FileRef> {
        self.files.iter().filter(|f| !f.inline)
    }

    /// Nimmt eine neue Datei auf und gibt ihre Nummer zurück.
    pub fn add_file(&mut self, name: String, mime: String, size: u64, inline: bool) -> i64 {
        let file = self.next_file.max(1);
        self.next_file = file + 1;
        self.files.push(FileRef {
            file,
            name,
            mime,
            size,
            inline,
        });
        file
    }
}

/// Neue zufällige ID (Entwurf, Message-ID).
pub fn unique() -> String {
    use rand::RngCore as _;
    let mut raw = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut raw);
    raw.iter().map(|b| format!("{b:02x}")).collect()
}

// ------------------------------------------------------------------------------------------------
// Adress-Chips und Vorschläge

/// Teilt Eingabe an Komma und Semikolon (außerhalb von Anführungszeichen und `<…>`): fertige
/// Chips und der Rest, der noch getippt wird.
pub fn split_input(input: &str) -> (Vec<String>, String) {
    let mut chips = Vec::new();
    let mut current = String::new();
    let (mut quoted, mut angle) = (false, false);
    for c in input.chars() {
        match c {
            '"' => quoted = !quoted,
            '<' if !quoted => angle = true,
            '>' if !quoted => angle = false,
            ',' | ';' if !quoted && !angle => {
                let chip = current.trim();
                if !chip.is_empty() {
                    chips.push(chip.to_owned());
                }
                current.clear();
                continue;
            }
            _ => {}
        }
        current.push(c);
    }
    (chips, current.trim_start().to_owned())
}

/// Ist der Chip eine gültige Adresse?
pub fn is_valid(chip: &str) -> bool {
    mime::parse_recipient(chip).is_ok()
}

/// Name (oder Adresse) und Adresse eines Chips zum Anzeigen.
pub fn chip_parts(chip: &str) -> (String, Option<String>) {
    match mime::parse_recipient(chip) {
        Ok(m) => match (m.name, m.email) {
            (Some(n), Some(e)) => (n, Some(e)),
            (None, Some(e)) => (e, None),
            (n, None) => (n.unwrap_or_default(), None),
        },
        Err(_) => (chip.to_owned(), None),
    }
}

/// Adressen aller gültigen Empfänger (An, Cc, Bcc) in Kleinbuchstaben, ohne Doppelte.
pub fn recipient_emails(d: &Draft) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for chip in d.recipients.iter().flatten() {
        if let Some(e) = chip_email(chip)
            && !out.contains(&e)
        {
            out.push(e);
        }
    }
    out
}

/// Adresse eines Chips in Kleinbuchstaben (für den Abgleich mit Schlüsseln).
pub fn chip_address(chip: &str) -> Option<String> {
    chip_email(chip)
}

/// Entwurf als JSON für den Cache. Mit `seal` (eigener Schlüssel) liegt der Inhalt nur
/// verschlüsselt dort – für Entwürfe mit „Verschlüsseln“ (M12): Zitate entschlüsselter Mails
/// gehören nicht im Klartext in den Cache.
pub fn draft_json(
    d: &Draft,
    seal: Option<(&crate::crypto::Crypto, &franko_crypto::KeyRef)>,
) -> Result<String, String> {
    use base64::Engine as _;
    let json = zeroize::Zeroizing::new(serde_json::to_vec(d).map_err(|e| e.to_string())?);
    let Some((crypto, own)) = seal else {
        return String::from_utf8(json.to_vec()).map_err(|e| e.to_string());
    };
    let sealed = crypto.seal(&json, own)?;
    let outer = Draft {
        id: d.id.clone(),
        account: d.account.clone(),
        sealed: Some(base64::engine::general_purpose::STANDARD.encode(sealed)),
        ..Draft::default()
    };
    serde_json::to_string(&outer).map_err(|e| e.to_string())
}

/// Gegenstück zu [`draft_json`]: versiegelte Entwürfe werden im Speicher entschlüsselt.
pub fn parse_draft(json: &str, opener: Option<&crate::crypto::Opener>) -> Result<Draft, String> {
    use base64::Engine as _;
    let draft: Draft = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let Some(sealed) = &draft.sealed else {
        return Ok(draft);
    };
    let Some(o) = opener else {
        return Err(tr("Die Schlüsselablage ist nicht verfügbar.").to_owned());
    };
    let data = base64::engine::general_purpose::STANDARD
        .decode(sealed)
        .map_err(|e| e.to_string())?;
    let plain = o.crypto.unseal(&data, o.secrets.as_deref())?;
    serde_json::from_slice(&plain).map_err(|e| e.to_string())
}

fn chip_email(chip: &str) -> Option<String> {
    mime::parse_recipient(chip)
        .ok()
        .and_then(|m| m.email)
        .map(|e| e.to_lowercase())
}

/// Chip-Text für eine bekannte Adresse.
pub fn known_chip(k: &KnownAddress) -> String {
    match &k.name {
        Some(n) if n.contains([',', ';', '<', '>', '"']) => {
            format!("\"{}\" <{}>", n.replace('"', ""), k.email)
        }
        Some(n) => format!("{n} <{}>", k.email),
        None => k.email.clone(),
    }
}

/// Vorschläge zur Eingabe: Adresse oder ein Wort des Namens beginnt mit dem Getippten (ohne
/// Groß/klein und Akzente); danach Treffer mitten in der Adresse. Schon gewählte fehlen.
pub fn suggest(
    known: &[KnownAddress],
    query: &str,
    taken: &[String],
    limit: usize,
) -> Vec<KnownAddress> {
    let q = fold(query.trim());
    if q.chars().count() < 2 {
        return Vec::new();
    }
    let taken: Vec<String> = taken.iter().filter_map(|c| chip_email(c)).collect();
    let mut first = Vec::new();
    let mut later = Vec::new();
    for k in known.iter().filter(|k| !taken.contains(&k.email)) {
        let email = fold(&k.email);
        let name = k.name.as_deref().map(fold).unwrap_or_default();
        if email.starts_with(&q)
            || name.starts_with(&q)
            || name.split(' ').any(|w| w.starts_with(&q))
        {
            first.push(k.clone());
        } else if email.contains(&q) {
            later.push(k.clone());
        }
    }
    first.extend(later);
    first.truncate(limit);
    first
}

// ------------------------------------------------------------------------------------------------
// Prüfen und Bauen

/// Hinweise vor dem Senden; man kann trotzdem senden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Warning {
    EmptySubject,
    MissingAttachment,
    TooLarge { size: u64, limit: u64 },
}

impl Warning {
    pub fn text(&self) -> String {
        match self {
            Warning::EmptySubject => tr("Der Betreff ist leer.").to_owned(),
            Warning::MissingAttachment => {
                tr("Im Text ist von einem Anhang die Rede, aber es ist keine Datei angehängt.")
                    .to_owned()
            }
            Warning::TooLarge { size, limit } => trf(
                "Die Mail ist mit {size} größer, als der Server annimmt ({limit}).",
                &[("size", &human_size(*size)), ("limit", &human_size(*limit))],
            ),
        }
    }
}

/// Prüft vor dem Senden. `limit` ist das `SIZE`-Limit des Servers, falls bekannt.
pub fn warnings(draft: &Draft, limit: Option<u64>) -> Vec<Warning> {
    let mut out = Vec::new();
    if draft.subject.trim().is_empty() {
        out.push(Warning::EmptySubject);
    }
    if draft.attachments().next().is_none() && mime::mentions_attachment(&draft.text) {
        out.push(Warning::MissingAttachment);
    }
    // Anhänge wachsen beim Versand um gut ein Drittel (Base64).
    let size = draft.total_size() * 4 / 3 + draft.text.len() as u64 * 2;
    if let Some(limit) = limit
        && size > limit
    {
        out.push(Warning::TooLarge { size, limit });
    }
    out
}

/// Größe lesbar: „312 KB“, „4,2 MB“ (englisch „4.2 MB“).
pub fn human_size(bytes: u64) -> String {
    human_size_in(current(), bytes)
}

/// Wie [`human_size`], in einer bestimmten Sprache.
pub fn human_size_in(lang: Lang, bytes: u64) -> String {
    if bytes < 1_000 {
        format!("{bytes} B")
    } else if bytes < 1_000_000 {
        format!("{} KB", bytes.div_ceil(1_000))
    } else {
        let mb = format!("{:.1} MB", bytes as f64 / 1_000_000.0);
        match lang {
            Lang::De => mb.replace('.', ","),
            Lang::En => mb,
        }
    }
}

/// Fehler, die das Senden verhindern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    NoRecipient,
    Invalid(String),
    NoIdentity,
    /// Ein Bild ließ sich nicht einbetten (M16).
    Image(String),
}

impl Problem {
    pub fn text(&self) -> String {
        match self {
            Problem::NoRecipient => tr("Bitte gib mindestens einen Empfänger an.").to_owned(),
            Problem::Invalid(a) => trf("„{address}“ ist keine gültige Adresse.", &[("address", a)]),
            Problem::NoIdentity => {
                tr("Es gibt keine Absenderadresse – lege erst ein Konto an.").to_owned()
            }
            Problem::Image(e) => trf(
                "Ein Bild ließ sich nicht einbetten: {error}",
                &[("error", e)],
            ),
        }
    }
}

/// Empfänger eines Felds als Postfächer.
pub fn mailboxes(chips: &[String]) -> Result<Vec<Mailbox>, Problem> {
    chips
        .iter()
        .map(|c| mime::parse_recipient(c).map_err(|_| Problem::Invalid(c.clone())))
        .collect()
}

/// Baut die ausgehende Mail. Für Entwürfe (`draft`) dürfen Empfänger fehlen oder ungültig sein
/// (sie werden dann weggelassen).
pub fn outgoing(
    d: &Draft,
    identity: &Identity,
    files: Vec<DraftFile>,
    now: i64,
    unique: &str,
    draft: bool,
) -> Result<Outgoing, Problem> {
    if identity.address.trim().is_empty() {
        return Err(Problem::NoIdentity);
    }
    let field = |i: usize| -> Result<Vec<Mailbox>, Problem> {
        if draft {
            Ok(d.recipients[i]
                .iter()
                .filter_map(|c| mime::parse_recipient(c).ok())
                .collect())
        } else {
            mailboxes(&d.recipients[i])
        }
    };
    let (to, cc, bcc) = (field(0)?, field(1)?, field(2)?);
    if !draft && to.is_empty() && cc.is_empty() && bcc.is_empty() {
        return Err(Problem::NoRecipient);
    }
    // Formatiert: HTML mit eingebetteten Bildern und Textfassung aus dem Dokument (M16).
    let rich = match (d.mode, &d.rich) {
        (EditorMode::Formatted, Some(doc)) => {
            let data = |id: i64| files.iter().find(|f| f.file == id).map(|f| f.data.clone());
            Some(mime::rich_body(doc, &data, unique).map_err(|e| Problem::Image(e.to_string()))?)
        }
        _ => None,
    };
    let inline: Vec<i64> = d
        .files
        .iter()
        .filter(|f| f.inline)
        .map(|f| f.file)
        .collect();
    let (text, kind, html, related) = match rich {
        Some(body) => (body.text, BodyKind::Html, body.html, body.related),
        None => (
            d.text.clone(),
            match d.mode {
                EditorMode::Plain => BodyKind::Plain,
                EditorMode::Formatted => BodyKind::Markdown,
            },
            String::new(),
            Vec::new(),
        ),
    };
    Ok(Outgoing {
        from: Mailbox::new(Some(&identity.name), Some(&identity.address)),
        reply_to: identity.reply_to.clone(),
        to,
        cc,
        bcc,
        subject: d.subject.trim().to_owned(),
        text,
        kind,
        html,
        related,
        attachments: files
            .into_iter()
            .filter(|f| !inline.contains(&f.file))
            .map(|f| OutAttachment {
                name: f.name,
                mime: f.mime,
                data: f.data,
            })
            .collect(),
        message_id: mime::message_id(&identity.address, unique),
        date: now,
        in_reply_to: d.in_reply_to.clone(),
        references: d.references.clone(),
    })
}

/// Empfänger zum Anzeigen im Postausgang.
pub fn recipients_text(d: &Draft) -> String {
    d.recipients
        .iter()
        .flatten()
        .map(|c| chip_parts(c).0)
        .collect::<Vec<_>>()
        .join(", ")
}

// ------------------------------------------------------------------------------------------------
// Antworten und Weiterleiten

/// Alle Identitäten aller Konten: (Konto-Index, Identitäts-Index).
pub fn identities(accounts: &[Account]) -> Vec<(usize, usize)> {
    accounts
        .iter()
        .enumerate()
        .flat_map(|(a, acc)| (0..acc.identities.len()).map(move |i| (a, i)))
        .collect()
}

/// Wie eine Antwort oder Weiterleitung beginnt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Reply,
    ReplyAll,
    Forward,
    /// Weiterleiten als Anhang (Original unverändert).
    ForwardAttached,
}

/// Datum für Zitat und Weiterleitung: „Di, 15.12.2026 um 09:00“ bzw.
/// „Tue, 15 Dec 2026 at 09:00“.
pub fn quote_date(ts: i64, tz: &TimeZone) -> String {
    quote_date_in(current(), ts, tz)
}

/// Wie [`quote_date`], in einer bestimmten Sprache.
pub fn quote_date_in(lang: Lang, ts: i64, tz: &TimeZone) -> String {
    let Ok(t) = Timestamp::from_second(ts) else {
        return String::new();
    };
    let at = t.to_zoned_datetime(tz.clone());
    let at_word = match lang {
        Lang::De => "um",
        Lang::En => "at",
    };
    format!(
        "{}, {} {at_word} {:02}:{:02}",
        crate::dates::weekday(lang, at.weekday()),
        crate::dates::day_month_year(lang, &at),
        at.hour(),
        at.minute()
    )
}

/// Kopfzeile über dem Zitat: „Am Di, 15.12.2026 um 09:00 schrieb Anna <anna@example.org>:“.
/// Sie steht in der Mail selbst und folgt der Sprache der Oberfläche.
pub fn quote_header(parent: &ParsedMail, tz: &TimeZone) -> String {
    quote_header_in(current(), parent, tz)
}

/// Wie [`quote_header`], in einer bestimmten Sprache
/// („On Tue, 15 Dec 2026 at 09:00, Anna <anna@example.org> wrote:“).
pub fn quote_header_in(lang: Lang, parent: &ParsedMail, tz: &TimeZone) -> String {
    let who = franko_mime::join_full(&parent.from);
    let who = if who.is_empty() {
        match lang {
            Lang::De => "jemand".to_owned(),
            Lang::En => "someone".to_owned(),
        }
    } else {
        who
    };
    match (lang, parent.date) {
        (Lang::De, Some(d)) => format!("Am {} schrieb {who}:", quote_date_in(lang, d, tz)),
        (Lang::De, None) => format!("{who} schrieb:"),
        (Lang::En, Some(d)) => format!("On {}, {who} wrote:", quote_date_in(lang, d, tz)),
        (Lang::En, None) => format!("{who} wrote:"),
    }
}

/// Erste Zeile einer im Text weitergeleiteten Mail.
pub const FORWARD_MARK: &str = "-------- Weitergeleitete Nachricht --------";
/// Dasselbe auf Englisch.
pub const FORWARD_MARK_EN: &str = "-------- Forwarded message --------";

/// Erste Zeile einer im Text weitergeleiteten Mail in einer Sprache.
pub fn forward_mark(lang: Lang) -> &'static str {
    match lang {
        Lang::De => FORWARD_MARK,
        Lang::En => FORWARD_MARK_EN,
    }
}

/// Der eigene Text vor einer im Text weitergeleiteten Mail (Markierung in beiden Sprachen,
/// falls die Sprache seit dem Weiterleiten gewechselt hat).
pub fn before_forward(text: &str) -> &str {
    let at = [FORWARD_MARK, FORWARD_MARK_EN]
        .iter()
        .filter_map(|mark| text.find(mark))
        .min()
        .unwrap_or(text.len());
    &text[..at]
}

/// Block über einer im Text weitergeleiteten Mail.
pub fn forward_block(parent: &ParsedMail, tz: &TimeZone) -> String {
    forward_block_in(current(), parent, tz)
}

/// Wie [`forward_block`], in einer bestimmten Sprache.
pub fn forward_block_in(lang: Lang, parent: &ParsedMail, tz: &TimeZone) -> String {
    let mut out = forward_header_in(lang, parent, tz);
    out.push('\n');
    out.push_str(&mime::plain_lines(&parent.text));
    out
}

/// Kopf einer im Text weitergeleiteten Mail: Markierung, Betreff, Datum, Von, An, Cc.
fn forward_header_in(lang: Lang, parent: &ParsedMail, tz: &TimeZone) -> String {
    let [subject, date, from, to] = match lang {
        Lang::De => ["Betreff", "Datum", "Von", "An"],
        Lang::En => ["Subject", "Date", "From", "To"],
    };
    let mut out = format!("{}\n", forward_mark(lang));
    out.push_str(&format!(
        "{subject}: {}\n",
        parent.subject.as_deref().unwrap_or("")
    ));
    if let Some(d) = parent.date {
        out.push_str(&format!("{date}: {}\n", quote_date_in(lang, d, tz)));
    }
    out.push_str(&format!(
        "{from}: {}\n",
        franko_mime::join_full(&parent.from)
    ));
    if !parent.to.is_empty() {
        out.push_str(&format!("{to}: {}\n", franko_mime::join_full(&parent.to)));
    }
    if !parent.cc.is_empty() {
        out.push_str(&format!("Cc: {}\n", franko_mime::join_full(&parent.cc)));
    }
    out
}

// ------------------------------------------------------------------------------------------------
// Formatierter Text (M16)

/// Zitierter Inhalt einer Mail im formatierten Text: das Original einer HTML-Mail (bereinigt,
/// unveränderbar) oder – bei Text-Mails – die Zeilen als bearbeitbares Zitat.
pub fn cited_body(parent: &ParsedMail, quote: bool) -> Vec<Block> {
    match &parent.html {
        Some(html) => vec![franko_mime::rich::original_block(
            franko_html::sanitize::clean_fragment(html),
        )],
        None => {
            let text = mime::plain_lines(&parent.text);
            let kind = if quote {
                richtext::Kind::Quote
            } else {
                richtext::Kind::Paragraph
            };
            text.trim_end_matches('\n')
                .split('\n')
                .map(|l| {
                    Block::text(
                        kind,
                        vec![richtext::Run::new(l, richtext::Style::default())],
                    )
                    .cited()
                })
                .collect()
        }
    }
}

/// Blöcke einer im Text weitergeleiteten Mail.
pub fn forward_blocks(parent: &ParsedMail, tz: &TimeZone) -> Vec<Block> {
    forward_blocks_in(current(), parent, tz)
}

/// Wie [`forward_blocks`], in einer bestimmten Sprache.
pub fn forward_blocks_in(lang: Lang, parent: &ParsedMail, tz: &TimeZone) -> Vec<Block> {
    let mut out: Vec<Block> = forward_header_in(lang, parent, tz)
        .lines()
        .map(|l| Block::paragraph(l).cited())
        .collect();
    out.push(Block::paragraph("").cited());
    out.extend(cited_body(parent, false));
    out
}

/// Der eigene Text vor einer im Text weitergeleiteten Mail, ohne Leerzeilen am Ende.
pub fn before_forward_rich(doc: &Document) -> Vec<Block> {
    let end = doc
        .blocks
        .iter()
        .position(|b| {
            let t = b.plain();
            t == FORWARD_MARK || t == FORWARD_MARK_EN
        })
        .unwrap_or(doc.blocks.len());
    let mut own: Vec<Block> = doc.blocks[..end].to_vec();
    while own
        .last()
        .is_some_and(|b| b.runs().is_some() && b.plain().trim().is_empty())
    {
        own.pop();
    }
    own
}

/// Signatur als Blöcke (Rolle Signatur); formatierte Signaturen sind Markdown.
pub fn signature_blocks(block: &str, formatted: bool) -> Vec<Block> {
    let doc = if formatted {
        franko_mime::rich::from_markdown(block)
    } else {
        Document::from_plain(block)
    };
    doc.blocks.into_iter().map(Block::signed).collect()
}

/// Blöcke einer Signatur aus den Einstellungen: formatiert aus ihrem HTML (Bilder löst `images`
/// auf, `cid:<Datei>`), aus Markdown (0.9) oder aus reinem Text.
pub fn signature_rich(
    sig: &franko_core::signature::Signature,
    images: &mut dyn FnMut(&str) -> Option<franko_mime::rich::ImageRef>,
) -> Vec<Block> {
    if sig.formatted && !sig.html.trim().is_empty() {
        franko_mime::rich::from_html(&sig.html, images)
            .blocks
            .into_iter()
            .map(Block::signed)
            .collect()
    } else {
        signature_blocks(&sig.text, sig.formatted)
    }
}

/// Formatierter Text aus Text: aus Markdown (Entwurf aus 0.9) oder aus reinem Text (Wechsel von
/// *Nur Text*). Ein eingefügter Signaturblock bekommt die Rolle Signatur.
pub fn rich_from_text(text: &str, signature: Option<&str>, markdown: bool) -> Document {
    let read = |t: &str| {
        if markdown {
            franko_mime::rich::from_markdown(t)
        } else {
            Document::from_plain(t)
        }
    };
    if let Some(block) = signature.filter(|b| !b.is_empty())
        && let Some(at) = text.find(block)
    {
        let before = text[..at].trim_end_matches('\n');
        let after = text[at + block.len()..].trim_start_matches('\n');
        let mut blocks = Vec::new();
        if !before.is_empty() || at > 0 {
            blocks.extend(read(before).blocks);
            blocks.push(Block::paragraph(""));
        }
        blocks.extend(signature_blocks(block, false));
        if !after.is_empty() {
            blocks.push(Block::paragraph(""));
            blocks.extend(read(after).blocks);
        }
        return Document::new(blocks);
    }
    read(text)
}

/// Setzt die Signatur in den formatierten Text eines neuen Entwurfs (wie [`signature::insert`]
/// im Text).
///
/// [`signature::insert`]: franko_core::signature::insert
pub fn sign_rich(doc: Option<Document>, blocks: Vec<Block>) -> Document {
    let mut e = richtext::Editor::new(doc.unwrap_or_default());
    e.replace_signature(blocks);
    e.doc().clone()
}

/// Bilder, auf die die Originale im formatierten Text verweisen (`cid:`), werden Dateien des
/// Entwurfs; die Originale verweisen danach mit Platzhaltern auf sie.
pub fn adopt_images(d: &mut Draft, attachments: &[franko_mime::Attachment]) -> Vec<DraftFile> {
    let Some(mut doc) = d.rich.take() else {
        return Vec::new();
    };
    let mut files = Vec::new();
    let mut taken: Vec<(String, i64)> = Vec::new();
    franko_mime::rich::adopt_original_images(&mut doc, &mut |cid| {
        if let Some((_, id)) = taken.iter().find(|(c, _)| c == cid) {
            return Some(*id);
        }
        let a = attachments
            .iter()
            .find(|a| a.content_id.as_deref().map(|c| c.trim_matches(['<', '>'])) == Some(cid))?;
        let name = if a.name.trim().is_empty() {
            tr("Bild").to_owned()
        } else {
            a.name.clone()
        };
        let id = d.add_file(name.clone(), a.mime.clone(), a.data.len() as u64, true);
        files.push(DraftFile {
            file: id,
            name,
            mime: a.mime.clone(),
            data: a.data.clone(),
        });
        taken.push((cid.to_owned(), id));
        Some(id)
    });
    d.rich = Some(doc);
    files
}

/// Bringt `text` auf den Stand von `rich` (vor dem Sichern und Senden).
pub fn sync_text(d: &mut Draft) {
    if d.mode == EditorMode::Formatted
        && let Some(doc) = &d.rich
    {
        d.text = doc.to_plain();
    }
}

/// Rollen, die ein Block im formatierten Text hat (für Tests und Prüfungen).
pub fn roles(doc: &Document) -> Vec<Role> {
    doc.blocks.iter().map(|b| b.role).collect()
}

fn chip_of(m: &Mailbox) -> Option<String> {
    let email = m.email.as_deref()?.trim();
    if email.is_empty() {
        return None;
    }
    Some(
        match m.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
            Some(n) if n.contains([',', ';', '<', '>', '"']) => {
                format!("\"{}\" <{email}>", n.replace('"', ""))
            }
            Some(n) => format!("{n} <{email}>"),
            None => email.to_owned(),
        },
    )
}

/// Antwort oder Weiterleitung auf `parent`. `own` sind alle eigenen Adressen, `account` und
/// `identity` die gewählte Identität, `origin` die Fundstelle des Originals.
pub struct Start<'a> {
    pub parent: &'a ParsedMail,
    pub kind: Kind,
    pub own: &'a [String],
    pub account: AccountId,
    pub identity: &'a Identity,
    pub identity_index: usize,
    pub origin: Option<Origin>,
    pub tz: &'a TimeZone,
}

/// Neuer Entwurf für Antworten/Weiterleiten (ohne Dateien; die legt der Aufrufer ab:
/// Anhänge des Originals beim Weiterleiten im Text, die Rohmail beim Weiterleiten als Anhang).
pub fn start(s: &Start<'_>, id: String) -> Draft {
    let mut d = Draft::new(
        id,
        Some(s.account.clone()),
        s.identity_index,
        s.identity.editor,
    );
    let p = s.parent;
    let formatted = s.identity.editor == EditorMode::Formatted;
    let own = || Block::paragraph("");
    match s.kind {
        Kind::Reply | Kind::ReplyAll => {
            let (to, cc) = mime::reply_recipients(p, s.own, s.kind == Kind::ReplyAll);
            d.recipients[0] = to.iter().filter_map(chip_of).collect();
            d.recipients[1] = cc.iter().filter_map(chip_of).collect();
            d.show_cc = !d.recipients[1].is_empty();
            d.subject = mime::reply_subject(p.subject.as_deref());
            let (in_reply_to, refs) = mime::reply_ids(p);
            d.in_reply_to = in_reply_to;
            d.references = refs;
            let quoted = format!("{}\n{}", quote_header(p, s.tz), mime::quote(&p.text));
            d.text = if s.identity.reply_below {
                format!("{quoted}\n")
            } else {
                format!("\n\n{quoted}")
            };
            if formatted {
                let mut quote = vec![Block::paragraph(&quote_header(p, s.tz)).cited()];
                quote.extend(cited_body(p, true));
                let blocks = if s.identity.reply_below {
                    quote.push(own());
                    quote
                } else {
                    [own(), own()].into_iter().chain(quote).collect()
                };
                d.rich = Some(Document::new(blocks));
            }
            d.origin = s.origin.clone().map(|o| Origin {
                flag: "\\Answered".to_owned(),
                ..o
            });
        }
        Kind::Forward | Kind::ForwardAttached => {
            d.subject = mime::forward_subject(p.subject.as_deref());
            if s.kind == Kind::Forward {
                d.text = format!("\n\n{}", forward_block(p, s.tz));
            }
            if formatted {
                let mut blocks = vec![own()];
                if s.kind == Kind::Forward {
                    blocks.push(own());
                    blocks.extend(forward_blocks(p, s.tz));
                }
                d.rich = Some(Document::new(blocks));
            }
            d.origin = s.origin.clone().map(|o| Origin {
                flag: "$Forwarded".to_owned(),
                ..o
            });
        }
    }
    d
}

/// Entwurf aus einer Mail der Rolle Entwürfe (wieder öffnen), mit seinen Dateien. Bcc steht
/// dort in den Kopfzeilen. Eigene HTML-Entwürfe (ab M16) kommen verlustfrei zurück, solche aus
/// 0.9 aus ihrem Markdown.
pub fn reopen(
    mail: &ParsedMail,
    account: AccountId,
    identity: usize,
    folder: String,
    id: String,
) -> (Draft, Vec<DraftFile>) {
    let mut d = Draft::new(id, Some(account.clone()), identity, EditorMode::Plain);
    d.recipients[0] = mail.to.iter().filter_map(chip_of).collect();
    d.recipients[1] = mail.cc.iter().filter_map(chip_of).collect();
    d.recipients[2] = mail
        .headers
        .iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case("Bcc"))
        .flat_map(|(_, v)| split_input(&format!("{v},")).0)
        .collect();
    d.show_cc = !d.recipients[1].is_empty() || !d.recipients[2].is_empty();
    d.subject = mail.subject.clone().unwrap_or_default();
    d.text = mime::plain_lines(&mail.text).trim_end().to_owned();
    let mut files = Vec::new();
    if let Some(html) = &mail.html {
        d.mode = EditorMode::Formatted;
        let doc = if franko_mime::rich::is_own_html(html) {
            franko_mime::rich::from_html(html, &mut |src| {
                let cid = src.strip_prefix("cid:")?.trim_matches(['<', '>']);
                let a = mail.attachments.iter().find(|a| {
                    a.content_id.as_deref().map(|c| c.trim_matches(['<', '>'])) == Some(cid)
                })?;
                let (_, natural) = franko_mime::pictures::probe(&a.data)?;
                let file = d.add_file(a.name.clone(), a.mime.clone(), a.data.len() as u64, true);
                files.push(DraftFile {
                    file,
                    name: a.name.clone(),
                    mime: a.mime.clone(),
                    data: a.data.clone(),
                });
                Some(franko_mime::rich::ImageRef {
                    image: file,
                    natural,
                })
            })
        } else {
            // 0.9: Der Textteil ist das Markdown.
            franko_mime::rich::from_markdown(&d.text)
        };
        d.rich = Some(doc);
        files.extend(adopt_images(&mut d, &mail.attachments));
    }
    for a in mail.attachments.iter().filter(|a| !a.inline) {
        let file = d.add_file(a.name.clone(), a.mime.clone(), a.data.len() as u64, false);
        files.push(DraftFile {
            file,
            name: a.name.clone(),
            mime: a.mime.clone(),
            data: a.data.clone(),
        });
    }
    d.in_reply_to = mail.in_reply_to.first().cloned();
    d.references = mail.references.clone();
    d.server = mail.message_id.clone().map(|message_id| ServerCopy {
        account,
        folder,
        message_id,
    });
    (d, files)
}

// ------------------------------------------------------------------------------------------------
// Formatleiste (M16)

/// Knopf der Formatleiste bzw. Kürzel im Modus *Formatiert*.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Bold,
    Italic,
    Underline,
    Link,
    Heading,
    Bullets,
    Numbers,
    Quote,
    Image,
}

#[cfg(test)]
mod tests;
