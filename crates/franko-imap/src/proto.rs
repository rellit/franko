//! Datenantworten für den Abgleich: LIST, STATUS, SEARCH, FETCH, VANISHED und Response-Codes.
//! Alles, was `imap-proto` nicht versteht, liefert `None` und wird übergangen (ADR 0003).

use std::borrow::Cow;
use std::ops::RangeInclusive;

use franko_store::{Address, Envelope, FolderInfo, MessageHeader, Part};
use imap_proto::{
    AttributeValue, BodyStructure, MailboxDatum, MessageSection, NameAttribute, SectionPath,
    StatusAttribute,
};

use crate::response::{Response, Status};

/// Sonderordner-Attribute nach RFC 6154.
const SPECIAL_USE: [&str; 7] = [
    "\\All",
    "\\Archive",
    "\\Drafts",
    "\\Flagged",
    "\\Junk",
    "\\Sent",
    "\\Trash",
];

/// `* LIST` oder `* LSUB`.
pub(crate) fn list_entry(r: &Response) -> Option<FolderInfo> {
    let imap_proto::Response::MailboxData(MailboxDatum::List(data)) = r.parsed()? else {
        return None;
    };
    let mut attributes = Vec::new();
    let mut special_use = None;
    let mut subscribed = false;
    let mut selectable = true;
    for a in &data.name_attributes {
        let name: Cow<'_, str> = match a {
            NameAttribute::NoInferiors => "\\Noinferiors".into(),
            NameAttribute::NoSelect => "\\Noselect".into(),
            NameAttribute::Marked => "\\Marked".into(),
            NameAttribute::Unmarked => "\\Unmarked".into(),
            NameAttribute::All => "\\All".into(),
            NameAttribute::Archive => "\\Archive".into(),
            NameAttribute::Drafts => "\\Drafts".into(),
            NameAttribute::Flagged => "\\Flagged".into(),
            NameAttribute::Junk => "\\Junk".into(),
            NameAttribute::Sent => "\\Sent".into(),
            NameAttribute::Trash => "\\Trash".into(),
            NameAttribute::Extension(e) => e.clone(),
            _ => continue,
        };
        if let Some(su) = SPECIAL_USE.iter().find(|s| s.eq_ignore_ascii_case(&name)) {
            special_use.get_or_insert_with(|| (*su).to_owned());
        } else if name.eq_ignore_ascii_case("\\Subscribed") {
            subscribed = true;
        } else {
            if name.eq_ignore_ascii_case("\\Noselect") || name.eq_ignore_ascii_case("\\NonExistent")
            {
                selectable = false;
            }
            attributes.push(name.into_owned());
        }
    }
    Some(FolderInfo {
        name: r.mailbox_name(&data.name),
        delimiter: data.delimiter.as_deref().and_then(|d| d.chars().next()),
        attributes,
        special_use,
        subscribed,
        selectable,
    })
}

/// Werte aus `* STATUS`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StatusInfo {
    pub messages: Option<u32>,
    pub uidnext: Option<u32>,
    pub uidvalidity: Option<u32>,
    pub unseen: Option<u32>,
    pub highestmodseq: Option<u64>,
}

/// `* STATUS "Ordner" (…)` → Ordnername und Werte.
pub(crate) fn status(r: &Response) -> Option<(String, StatusInfo)> {
    let imap_proto::Response::MailboxData(MailboxDatum::Status { mailbox, status }) = r.parsed()?
    else {
        return None;
    };
    let mut info = StatusInfo::default();
    for a in status {
        match a {
            StatusAttribute::Messages(n) => info.messages = Some(n),
            StatusAttribute::UidNext(n) => info.uidnext = Some(n),
            StatusAttribute::UidValidity(n) => info.uidvalidity = Some(n),
            StatusAttribute::Unseen(n) => info.unseen = Some(n),
            StatusAttribute::HighestModSeq(n) => info.highestmodseq = Some(n),
            _ => {}
        }
    }
    Some((r.mailbox_name(&mailbox), info))
}

/// `* SEARCH …`
pub(crate) fn search(r: &Response) -> Option<Vec<u32>> {
    match r.parsed()? {
        imap_proto::Response::MailboxData(MailboxDatum::Search(ids)) => Some(ids),
        _ => None,
    }
}

/// `* ESEARCH (TAG "…") UID ALL 1:3,7` (RFC 4731); ohne Treffer fehlt `ALL`.
pub(crate) fn esearch(r: &Response) -> Option<Vec<u32>> {
    let line = String::from_utf8_lossy(r.bytes());
    let rest = line.trim_end().strip_prefix("* ESEARCH")?;
    let mut words = rest.split_whitespace();
    let mut out = Vec::new();
    while let Some(w) = words.next() {
        if w.eq_ignore_ascii_case("ALL")
            && let Some(set) = words.next()
        {
            for range in parse_set(set, u32::MAX) {
                out.extend(range);
            }
        }
    }
    Some(out)
}

/// `* n EXISTS`
pub(crate) fn exists(r: &Response) -> Option<u32> {
    match r.parsed()? {
        imap_proto::Response::MailboxData(MailboxDatum::Exists(n)) => Some(n),
        _ => None,
    }
}

/// `* VANISHED [(EARLIER)] …`
pub(crate) fn vanished(r: &Response) -> Option<Vec<RangeInclusive<u32>>> {
    match r.parsed()? {
        imap_proto::Response::Vanished { uids, .. } => Some(uids),
        _ => None,
    }
}

/// Art einer ungetaggten Antwort, soweit sie für Push wichtig ist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Change {
    /// Der gewählte Ordner hat sich geändert (EXISTS, EXPUNGE, FETCH, VANISHED).
    Selected,
    /// Ein anderer Ordner hat sich geändert (NOTIFY sendet STATUS).
    Folder(String),
    /// Die Ordnerliste hat sich geändert (NOTIFY sendet LIST).
    FolderList,
}

/// Ordnet eine ungetaggte Antwort im IDLE ein.
pub(crate) fn change(r: &Response) -> Option<Change> {
    let line = r.bytes();
    let upper = |s: &[u8]| s.to_ascii_uppercase();
    let head = upper(&line[..line.len().min(48)]);
    let word = |w: &[u8]| head.windows(w.len()).any(|x| x == w);
    if head.starts_with(b"* STATUS ") {
        return status(r).map(|(name, _)| Change::Folder(name));
    }
    if head.starts_with(b"* LIST ") {
        return Some(Change::FolderList);
    }
    if head.starts_with(b"* VANISHED") || word(b" EXISTS") || word(b" EXPUNGE") || word(b" FETCH ")
    {
        return Some(Change::Selected);
    }
    None
}

/// Werte aus den Response-Codes nach SELECT/EXAMINE.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SelectInfo {
    pub exists: u32,
    pub uidvalidity: Option<u32>,
    pub uidnext: Option<u32>,
    pub highestmodseq: Option<u64>,
    /// `[NOMODSEQ]`: der Ordner kennt keine Mod-Sequenzen.
    pub nomodseq: bool,
    pub read_only: bool,
}

impl SelectInfo {
    /// Wertet eine ungetaggte Antwort aus; liefert `true`, wenn sie dazugehörte.
    pub fn note(&mut self, r: &Response) -> bool {
        if let Some(n) = exists(r) {
            self.exists = n;
            return true;
        }
        let Some(status) = r.status() else {
            return false;
        };
        if status.status != Status::Ok {
            return false;
        }
        let Some(code) = status.code else {
            return false;
        };
        let arg = code.args.trim();
        match code.name.as_str() {
            "UIDVALIDITY" => self.uidvalidity = arg.parse().ok(),
            "UIDNEXT" => self.uidnext = arg.parse().ok(),
            "HIGHESTMODSEQ" => self.highestmodseq = arg.parse().ok(),
            "NOMODSEQ" => self.nomodseq = true,
            _ => return false,
        }
        true
    }
}

/// Was ein FETCH geliefert hat.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Fetched {
    pub uid: Option<u32>,
    pub flags: Option<Vec<String>>,
    pub modseq: Option<u64>,
    pub internal_date: Option<i64>,
    pub size: Option<u32>,
    pub envelope: Option<Envelope>,
    pub structure: Option<Part>,
    pub body: Option<Vec<u8>>,
    /// Message-IDs aus `References` (`BODY[HEADER.FIELDS (REFERENCES)]`).
    pub references: Option<Vec<String>>,
}

impl Fetched {
    /// Kopfdaten, falls UID da ist.
    pub fn into_header(self) -> Option<MessageHeader> {
        Some(MessageHeader {
            uid: self.uid?,
            modseq: self.modseq.unwrap_or(0),
            flags: self.flags.unwrap_or_default(),
            internal_date: self.internal_date,
            size: self.size.unwrap_or(0),
            envelope: self.envelope.unwrap_or_default(),
            structure: self.structure,
            references: self.references.unwrap_or_default(),
        })
    }
}

/// `* n FETCH (…)`
pub(crate) fn fetch(r: &Response) -> Option<Fetched> {
    let imap_proto::Response::Fetch(_, attrs) = r.parsed()? else {
        return None;
    };
    let mut out = Fetched::default();
    for a in attrs {
        match a {
            AttributeValue::Uid(u) => out.uid = Some(u),
            AttributeValue::Flags(f) => {
                out.flags = Some(f.into_iter().map(Cow::into_owned).collect());
            }
            AttributeValue::ModSeq(m) => out.modseq = Some(m),
            AttributeValue::InternalDate(d) => out.internal_date = parse_internal_date(&d),
            AttributeValue::Rfc822Size(n) => out.size = Some(n),
            AttributeValue::Envelope(e) => out.envelope = Some(envelope(&e)),
            AttributeValue::BodyStructure(b) => out.structure = Some(part(&b)),
            AttributeValue::BodySection {
                section: None,
                data: Some(d),
                ..
            }
            | AttributeValue::Rfc822(Some(d)) => out.body = Some(d.into_owned()),
            AttributeValue::BodySection {
                section: Some(SectionPath::Full(MessageSection::Header)),
                data,
                ..
            } => out.references = Some(references(data.as_deref().unwrap_or_default())),
            _ => {}
        }
    }
    Some(out)
}

/// Message-IDs aus der (gefalteten) Kopfzeile `References`.
fn references(head: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(head);
    let mut value = String::new();
    let mut inside = false;
    for line in text.split("\r\n").flat_map(|l| l.split('\n')) {
        if line.starts_with([' ', '\t']) {
            if inside {
                value.push(' ');
                value.push_str(line.trim());
            }
            continue;
        }
        inside = false;
        if let Some((name, v)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("references")
        {
            inside = true;
            value.push(' ');
            value.push_str(v.trim());
        }
    }
    franko_core::thread::message_ids(&value)
}

fn text(b: &Option<Cow<'_, [u8]>>) -> Option<String> {
    b.as_ref().map(|b| String::from_utf8_lossy(b).into_owned())
}

fn addresses(list: &Option<Vec<imap_proto::Address<'_>>>) -> Vec<Address> {
    list.iter()
        .flatten()
        // Gruppen-Marker (RFC 3501: Host NIL) tragen keine Adresse.
        .filter(|a| a.host.is_some() || a.name.is_some())
        .map(|a| Address {
            name: text(&a.name),
            mailbox: text(&a.mailbox),
            host: text(&a.host),
        })
        .collect()
}

fn envelope(e: &imap_proto::Envelope<'_>) -> Envelope {
    Envelope {
        date: text(&e.date),
        subject: text(&e.subject),
        from: addresses(&e.from),
        sender: addresses(&e.sender),
        reply_to: addresses(&e.reply_to),
        to: addresses(&e.to),
        cc: addresses(&e.cc),
        bcc: addresses(&e.bcc),
        in_reply_to: text(&e.in_reply_to),
        message_id: text(&e.message_id),
    }
}

fn params(p: &imap_proto::BodyParams<'_>) -> Vec<(String, String)> {
    p.iter()
        .flatten()
        .map(|(k, v)| (k.to_ascii_lowercase(), v.to_string()))
        .collect()
}

fn param(p: &[(String, String)], name: &str) -> Option<String> {
    p.iter()
        .find(|(k, _)| k == name || k.starts_with(&format!("{name}*")))
        .map(|(_, v)| v.clone())
}

fn part(b: &BodyStructure<'_>) -> Part {
    use imap_proto::{BodyContentCommon, BodyContentSinglePart, ContentEncoding};
    let common: &BodyContentCommon<'_>;
    let mut single: Option<&BodyContentSinglePart<'_>> = None;
    let mut children = Vec::new();
    match b {
        BodyStructure::Basic {
            common: c, other, ..
        }
        | BodyStructure::Text {
            common: c, other, ..
        } => {
            common = c;
            single = Some(other);
        }
        BodyStructure::Message {
            common: c,
            other,
            body,
            ..
        } => {
            common = c;
            single = Some(other);
            children.push(part(body));
        }
        BodyStructure::Multipart {
            common: c, bodies, ..
        } => {
            common = c;
            children = bodies.iter().map(part).collect();
        }
    }
    let type_params = params(&common.ty.params);
    let disposition_params = common
        .disposition
        .as_ref()
        .map(|d| params(&d.params))
        .unwrap_or_default();
    let filename = param(&disposition_params, "filename").or_else(|| param(&type_params, "name"));
    Part {
        mime: format!("{}/{}", common.ty.ty, common.ty.subtype).to_ascii_lowercase(),
        params: type_params,
        id: single.and_then(|s| s.id.as_ref().map(|v| v.to_string())),
        encoding: single.map(|s| {
            match &s.transfer_encoding {
                ContentEncoding::SevenBit => "7bit",
                ContentEncoding::EightBit => "8bit",
                ContentEncoding::Binary => "binary",
                ContentEncoding::Base64 => "base64",
                ContentEncoding::QuotedPrintable => "quoted-printable",
                ContentEncoding::Other(o) => o,
            }
            .to_ascii_lowercase()
        }),
        size: single.map(|s| s.octets).unwrap_or(0),
        disposition: common
            .disposition
            .as_ref()
            .map(|d| d.ty.to_ascii_lowercase()),
        filename,
        children,
    }
}

// ------------------------------------------------------------------------------------------------
// Zeit

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Tage seit 1970-01-01 für ein Datum (Algorithmus von Howard Hinnant).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(any(test, feature = "testing"))]
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// INTERNALDATE (`17-Jul-1996 02:44:25 -0700`) als Unix-Sekunden.
pub(crate) fn parse_internal_date(s: &str) -> Option<i64> {
    let s = s.trim();
    let (date, rest) = s.split_once(' ')?;
    let (time, zone) = rest.trim().split_once(' ')?;
    let mut d = date.trim().split('-');
    let day: i64 = d.next()?.trim().parse().ok()?;
    let month_name = d.next()?;
    let month = MONTHS
        .iter()
        .position(|m| m.eq_ignore_ascii_case(month_name))? as i64
        + 1;
    let year: i64 = d.next()?.parse().ok()?;
    let mut t = time.split(':');
    let (h, mi, se): (i64, i64, i64) = (
        t.next()?.parse().ok()?,
        t.next()?.parse().ok()?,
        t.next()?.parse().ok()?,
    );
    let sign = match zone.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let zh: i64 = zone.get(1..3)?.parse().ok()?;
    let zm: i64 = zone.get(3..5)?.parse().ok()?;
    let local = days_from_civil(year, month, day) * 86_400 + h * 3600 + mi * 60 + se;
    Some(local - sign * (zh * 3600 + zm * 60))
}

/// INTERNALDATE für APPEND (Mock-Server).
#[cfg(feature = "testing")]
pub(crate) fn format_internal_date(unix: i64) -> String {
    let (y, m, d) = civil_from_days(unix.div_euclid(86_400));
    let secs = unix.rem_euclid(86_400);
    format!(
        "{d:02}-{}-{y} {:02}:{:02}:{:02} +0000",
        MONTHS[(m - 1) as usize],
        secs / 3600,
        secs % 3600 / 60,
        secs % 60
    )
}

// ------------------------------------------------------------------------------------------------
// UID-Mengen

/// Schreibt UIDs als kompakte Menge (`1:5,7,9:12`). Erwartet aufsteigend sortierte UIDs.
pub(crate) fn uid_set(uids: &[u32]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < uids.len() {
        let start = uids[i];
        let mut end = start;
        while i + 1 < uids.len() && uids[i + 1] == end + 1 {
            i += 1;
            end = uids[i];
        }
        if !out.is_empty() {
            out.push(',');
        }
        if start == end {
            out.push_str(&start.to_string());
        } else {
            out.push_str(&format!("{start}:{end}"));
        }
        i += 1;
    }
    out
}

/// Liest eine Menge (`1:5,7,9:*`); `*` steht für `max`.
pub(crate) fn parse_set(set: &str, max: u32) -> Vec<RangeInclusive<u32>> {
    set.split(',')
        .filter_map(|part| {
            let num = |s: &str| {
                if s == "*" {
                    Some(max)
                } else {
                    s.parse::<u32>().ok()
                }
            };
            let (a, b) = match part.split_once(':') {
                Some((a, b)) => (num(a)?, num(b)?),
                None => {
                    let n = num(part)?;
                    (n, n)
                }
            };
            Some(a.min(b)..=a.max(b))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn r(s: &str) -> Response {
        Response::new(s.as_bytes().to_vec())
    }

    #[test]
    fn list_with_special_use_and_subscription() {
        let f = list_entry(&r(
            "* LIST (\\HasNoChildren \\Sent \\Subscribed) \"/\" \"Gesendet\"\r\n",
        ))
        .unwrap();
        assert_eq!(f.name, "Gesendet");
        assert_eq!(f.delimiter, Some('/'));
        assert_eq!(f.special_use.as_deref(), Some("\\Sent"));
        assert!(f.subscribed && f.selectable);
        assert_eq!(f.attributes, vec!["\\HasNoChildren"]);
        let f = list_entry(&r("* LIST (\\Noselect) \".\" {7}\r\nPrivat.\r\n")).unwrap();
        assert!(!f.selectable);
        assert_eq!(f.name, "Privat.");
        let f = list_entry(&r("* LSUB () NIL INBOX\r\n")).unwrap();
        assert_eq!((f.name.as_str(), f.delimiter), ("INBOX", None));
    }

    #[test]
    fn status_search_exists_vanished() {
        let (name, s) = status(&r(
            "* STATUS \"Archiv\" (MESSAGES 3 UIDNEXT 9 UNSEEN 1 HIGHESTMODSEQ 77)\r\n",
        ))
        .unwrap();
        assert_eq!(name, "Archiv");
        assert_eq!(
            (s.messages, s.uidnext, s.unseen, s.highestmodseq),
            (Some(3), Some(9), Some(1), Some(77))
        );
        assert_eq!(search(&r("* SEARCH 2 4 9\r\n")).unwrap(), vec![2, 4, 9]);
        assert_eq!(search(&r("* SEARCH\r\n")).unwrap(), Vec::<u32>::new());
        assert_eq!(
            esearch(&r("* ESEARCH (TAG \"A5\") UID ALL 2:4,9\r\n")).unwrap(),
            vec![2, 3, 4, 9]
        );
        assert_eq!(
            esearch(&r("* ESEARCH (TAG \"A5\") UID\r\n")).unwrap(),
            Vec::<u32>::new()
        );
        assert!(esearch(&r("* SEARCH 1\r\n")).is_none());
        assert_eq!(exists(&r("* 23 EXISTS\r\n")), Some(23));
        assert_eq!(
            vanished(&r("* VANISHED (EARLIER) 1:3,7\r\n")).unwrap(),
            vec![1..=3, 7..=7]
        );
    }

    #[test]
    fn push_changes() {
        assert_eq!(change(&r("* 4 EXISTS\r\n")), Some(Change::Selected));
        assert_eq!(change(&r("* 2 EXPUNGE\r\n")), Some(Change::Selected));
        assert_eq!(
            change(&r("* 2 FETCH (FLAGS (\\Seen))\r\n")),
            Some(Change::Selected)
        );
        assert_eq!(change(&r("* VANISHED 5\r\n")), Some(Change::Selected));
        assert_eq!(
            change(&r("* STATUS Archiv (MESSAGES 3)\r\n")),
            Some(Change::Folder("Archiv".into()))
        );
        assert_eq!(change(&r("* OK Still here\r\n")), None);
    }

    #[test]
    fn select_codes() {
        let mut s = SelectInfo::default();
        for line in [
            "* 172 EXISTS\r\n",
            "* OK [UIDVALIDITY 3857529045] UIDs valid\r\n",
            "* OK [UIDNEXT 4392] Predicted next UID\r\n",
            "* OK [HIGHESTMODSEQ 715194045007] Highest\r\n",
            "* FLAGS (\\Answered \\Flagged)\r\n",
        ] {
            s.note(&r(line));
        }
        assert_eq!(s.exists, 172);
        assert_eq!(s.uidvalidity, Some(3_857_529_045));
        assert_eq!(s.uidnext, Some(4392));
        assert_eq!(s.highestmodseq, Some(715_194_045_007));
        assert!(!s.nomodseq);
        s.note(&r("* OK [NOMODSEQ] Sorry\r\n"));
        assert!(s.nomodseq);
    }

    #[test]
    fn fetch_references_section() {
        let section = "References: <a@x>\r\n <b@x>\r\n\t<c@x>\r\n\r\n";
        let line = format!(
            "* 3 FETCH (UID 7 BODY[HEADER.FIELDS (REFERENCES)] {{{}}}\r\n{section})\r\n",
            section.len()
        );
        let h = fetch(&r(&line)).unwrap().into_header().unwrap();
        assert_eq!(h.uid, 7);
        assert_eq!(h.references, ["a@x", "b@x", "c@x"]);
        let line = "* 3 FETCH (UID 8 BODY[HEADER.FIELDS (REFERENCES)] {2}\r\n\r\n)\r\n";
        let h = fetch(&r(line)).unwrap().into_header().unwrap();
        assert!(h.references.is_empty());
    }

    #[test]
    fn fetch_headers() {
        let line = "* 12 FETCH (UID 4827313 FLAGS (\\Seen $Work) MODSEQ (12121231000) \
            INTERNALDATE \"17-Jul-1996 02:44:25 -0700\" RFC822.SIZE 4286 \
            ENVELOPE (\"Wed, 17 Jul 1996 02:23:25 -0700 (PDT)\" \"=?UTF-8?Q?Gr=C3=BC=C3=9Fe?=\" \
            ((\"Terry Gray\" NIL \"gray\" \"cac.washington.edu\")) \
            ((\"Terry Gray\" NIL \"gray\" \"cac.washington.edu\")) \
            ((\"Terry Gray\" NIL \"gray\" \"cac.washington.edu\")) \
            ((NIL NIL \"imap\" \"cac.washington.edu\")) NIL NIL NIL \"<B27397-0100000@cac.washington.edu>\") \
            BODYSTRUCTURE ((\"TEXT\" \"PLAIN\" (\"CHARSET\" \"UTF-8\") NIL NIL \"7BIT\" 1152 23)\
            (\"APPLICATION\" \"PDF\" (\"NAME\" \"a.pdf\") NIL NIL \"BASE64\" 4554 NIL (\"ATTACHMENT\" (\"FILENAME\" \"a.pdf\")) NIL) \"MIXED\"))\r\n";
        let f = fetch(&r(line)).unwrap();
        assert_eq!(f.uid, Some(4_827_313));
        assert_eq!(f.modseq, Some(12_121_231_000));
        assert_eq!(f.internal_date, Some(837_596_665));
        let h = f.into_header().unwrap();
        assert_eq!(h.flags, vec!["\\Seen", "$Work"]);
        assert_eq!(h.size, 4286);
        assert_eq!(
            h.envelope.subject.as_deref(),
            Some("=?UTF-8?Q?Gr=C3=BC=C3=9Fe?=")
        );
        assert_eq!(
            h.envelope.from[0].email().as_deref(),
            Some("gray@cac.washington.edu")
        );
        assert_eq!(h.envelope.to[0].name, None);
        let s = h.structure.unwrap();
        assert_eq!(s.mime, "multipart/mixed");
        assert_eq!(s.children[1].filename.as_deref(), Some("a.pdf"));
        assert_eq!(s.children[1].encoding.as_deref(), Some("base64"));
        assert!(s.has_attachments());

        let f = fetch(&r("* 1 FETCH (UID 5 BODY[] {5}\r\nHallo)\r\n")).unwrap();
        assert_eq!(f.body.as_deref(), Some(&b"Hallo"[..]));
    }

    #[test]
    fn dates() {
        assert_eq!(
            parse_internal_date("17-Jul-1996 02:44:25 -0700"),
            Some(837_596_665)
        );
        assert_eq!(parse_internal_date(" 1-Jan-1970 00:00:00 +0000"), Some(0));
        assert_eq!(parse_internal_date("kaputt"), None);
        assert_eq!(civil_from_days(837_596_665 / 86_400), (1996, 7, 17));
        assert_eq!(civil_from_days(1_796_947_200 / 86_400), (2026, 12, 11));
        #[cfg(feature = "testing")]
        assert_eq!(
            parse_internal_date(&format_internal_date(1_796_947_201)),
            Some(1_796_947_201)
        );
    }

    #[test]
    fn sets() {
        assert_eq!(uid_set(&[1, 2, 3, 5, 7, 8]), "1:3,5,7:8");
        assert_eq!(uid_set(&[]), "");
        assert_eq!(parse_set("1:3,5,7:*", 9), vec![1..=3, 5..=5, 7..=9]);
        assert_eq!(parse_set("5:2", 9), vec![2..=5]);
    }
}
