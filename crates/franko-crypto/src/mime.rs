//! MIME auf Byte-Ebene – genau so viel, wie Signaturen und Verschlüsselung brauchen.
//!
//! Signaturen gelten für die Bytes eines MIME-Teils, wie er übertragen wurde (RFC 1847, 3156,
//! 8551). Ein allgemeiner Parser (wie `mail-parser` in `franko-mime`) dekodiert und verliert diese
//! Bytes; deshalb schneidet dieses Modul Teile byte-genau aus. Zeilenenden werden vorher auf CRLF
//! gebracht (die kanonische Form, über die signiert wird).

use std::ops::Range;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rand::Rng as _;

/// LF → CRLF; vorhandene CRLF bleiben, ein einzelnes CR auch.
pub fn normalize_crlf(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + data.len() / 32);
    let mut prev = 0u8;
    for &b in data {
        if b == b'\n' && prev != b'\r' {
            out.push(b'\r');
        }
        out.push(b);
        prev = b;
    }
    out
}

/// Kopfbereich (inklusive des CRLF der letzten Kopfzeile) und Inhalt. Ohne Leerzeile ist alles
/// Kopf; beginnt die Entität mit einer Leerzeile, ist der Kopf leer.
pub(crate) fn split_head(data: &[u8]) -> (&[u8], &[u8]) {
    if data.starts_with(b"\r\n") {
        return (&[], &data[2..]);
    }
    match find(data, b"\r\n\r\n") {
        Some(i) => (&data[..i + 2], &data[i + 4..]),
        None => (data, &[]),
    }
}

pub(crate) fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Eine Kopfzeile, roh (mit Folgezeilen und CRLF) und entfaltet.
#[derive(Debug, Clone)]
pub(crate) struct Field<'a> {
    pub raw: &'a [u8],
    pub name: String,
    pub value: String,
}

/// Kopfzeilen eines Kopfbereichs.
pub(crate) fn fields(head: &[u8]) -> Vec<Field<'_>> {
    let mut out: Vec<Field<'_>> = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < head.len() {
        let end = match find(&head[i..], b"\r\n") {
            Some(n) => i + n + 2,
            None => head.len(),
        };
        let continuation = matches!(head.get(end), Some(b' ' | b'\t'));
        if !continuation {
            let raw = &head[start..end];
            let text = String::from_utf8_lossy(raw);
            if let Some((name, value)) = text.split_once(':') {
                let value = value
                    .split("\r\n")
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
                out.push(Field {
                    raw,
                    name: name.trim().to_owned(),
                    value,
                });
            }
            start = end;
        }
        i = end;
    }
    out
}

pub(crate) fn field<'a>(fields: &'a [Field<'_>], name: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|f| f.name.eq_ignore_ascii_case(name))
        .map(|f| f.value.as_str())
}

/// `Content-Type` mit Parametern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentType {
    /// `typ/subtyp` in Kleinbuchstaben.
    pub mime: String,
    params: Vec<(String, String)>,
}

impl ContentType {
    pub fn parse(value: &str) -> Self {
        let mut parts = split_params(value).into_iter();
        let mime = parts
            .next()
            .map(|m| m.trim().to_ascii_lowercase())
            .filter(|m| m.contains('/'))
            .unwrap_or_else(|| "text/plain".to_owned());
        let mut params: Vec<(String, String)> = Vec::new();
        for p in parts {
            let Some((k, v)) = p.split_once('=') else {
                continue;
            };
            let key = k.trim().to_ascii_lowercase();
            let value = unquote(v.trim());
            // RFC 2231: `name*=utf-8''…`, `name*0=…`, `name*1*=…` – zusammensetzen.
            if let Some((base, rest)) = key.split_once('*') {
                let encoded = rest.ends_with('*') || rest.is_empty();
                let mut value = value;
                if encoded {
                    if rest.is_empty() || rest == "0*" {
                        value = value.splitn(3, '\'').nth(2).unwrap_or(&value).to_owned();
                    }
                    value = percent_decode(&value);
                }
                match params.iter_mut().find(|(k, _)| k == base) {
                    Some((_, existing)) => existing.push_str(&value),
                    None => params.push((base.to_owned(), value)),
                }
            } else if !params.iter().any(|(k, _)| *k == key) {
                params.push((key, value));
            }
        }
        Self { mime, params }
    }

    pub fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn is(&self, mime: &str) -> bool {
        self.mime == mime
    }

    pub fn is_multipart(&self) -> bool {
        self.mime.starts_with("multipart/")
    }
}

impl Default for ContentType {
    fn default() -> Self {
        Self {
            mime: "text/plain".to_owned(),
            params: vec![("charset".to_owned(), "us-ascii".to_owned())],
        }
    }
}

/// Trennt an `;` außerhalb von Anführungszeichen.
fn split_params(value: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut escaped = false;
    for c in value.chars() {
        if escaped {
            cur.push(c);
            escaped = false;
            continue;
        }
        match c {
            '\\' if quoted => {
                cur.push(c);
                escaped = true;
            }
            '"' => {
                quoted = !quoted;
                cur.push(c);
            }
            ';' if !quoted => out.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out
}

fn unquote(v: &str) -> String {
    let Some(inner) = v.strip_prefix('"') else {
        return v.to_owned();
    };
    let inner = inner.strip_suffix('"').unwrap_or(inner);
    let mut out = String::with_capacity(inner.len());
    let mut escaped = false;
    for c in inner.chars() {
        if escaped || c != '\\' {
            out.push(c);
            escaped = false;
        } else {
            escaped = true;
        }
    }
    out
}

fn percent_decode(v: &str) -> String {
    let bytes = v.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let (Some(h), Some(l)) = (
                bytes.get(i + 1).and_then(|c| hex_val(*c)),
                bytes.get(i + 2).and_then(|c| hex_val(*c)),
            )
        {
            out.push(h << 4 | l);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(c: u8) -> Option<u8> {
    (c as char).to_digit(16).map(|d| d as u8)
}

/// Eine MIME-Entität (Kopf + Inhalt), byte-genau.
#[derive(Debug, Clone)]
pub(crate) struct Entity<'a> {
    pub body: &'a [u8],
    pub fields: Vec<Field<'a>>,
    pub ctype: ContentType,
    /// `Content-Transfer-Encoding` in Kleinbuchstaben (leer = 7bit).
    pub cte: String,
}

/// Zerlegt Kopf und Inhalt. Erwartet CRLF (siehe [`normalize_crlf`]).
pub(crate) fn entity(data: &[u8]) -> Entity<'_> {
    let (head, body) = split_head(data);
    let fields = fields(head);
    let ctype = field(&fields, "content-type")
        .map(ContentType::parse)
        .unwrap_or_default();
    let cte = field(&fields, "content-transfer-encoding")
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    Entity {
        body,
        fields,
        ctype,
        cte,
    }
}

/// Teile eines Multiparts: Bytebereiche im Inhalt, ohne das CRLF vor dem nächsten Begrenzer
/// (RFC 2046, 5.1.1 – es gehört zum Begrenzer).
#[derive(Debug, Clone)]
pub(crate) struct Multipart {
    pub parts: Vec<Range<usize>>,
}

pub(crate) fn multipart(body: &[u8], boundary: &str) -> Option<Multipart> {
    if boundary.is_empty() {
        return None;
    }
    let dash: Vec<u8> = [b"--".as_slice(), boundary.as_bytes()].concat();
    let mut parts = Vec::new();
    let mut open: Option<usize> = None;
    let mut line_start = 0usize;
    while line_start <= body.len() {
        let line_end = find(&body[line_start..], b"\r\n")
            .map(|n| line_start + n)
            .unwrap_or(body.len());
        let line = &body[line_start..line_end];
        if let Some(rest) = line.strip_prefix(dash.as_slice()) {
            let (close, tail) = match rest.strip_prefix(b"--") {
                Some(t) => (true, t),
                None => (false, rest),
            };
            if tail.iter().all(|b| *b == b' ' || *b == b'\t') {
                if let Some(start) = open.take() {
                    // Das CRLF vor dem Begrenzer gehört zum Begrenzer.
                    let end = line_start.saturating_sub(2).max(start);
                    parts.push(start..end);
                }
                if close {
                    return Some(Multipart { parts });
                }
                open = Some((line_end + 2).min(body.len()));
            }
        }
        if line_end >= body.len() {
            break;
        }
        line_start = line_end + 2;
    }
    // Ohne schließenden Begrenzer: der letzte Teil reicht bis zum Ende.
    if let Some(start) = open {
        parts.push(start..body.len());
    }
    (!parts.is_empty()).then_some(Multipart { parts })
}

/// Dekodiert base64 (tolerant gegenüber Zeilenumbrüchen) und quoted-printable; alles andere bleibt.
pub(crate) fn decode_transfer(body: &[u8], cte: &str) -> Vec<u8> {
    match cte {
        "base64" => decode_base64(body).unwrap_or_default(),
        "quoted-printable" => decode_qp(body),
        _ => body.to_vec(),
    }
}

pub(crate) fn decode_base64(data: &[u8]) -> Option<Vec<u8>> {
    let clean: Vec<u8> = data
        .iter()
        .copied()
        .filter(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/'))
        .collect();
    // Fehlendes Padding ergänzen; manche Programme lassen es weg.
    let mut padded = clean;
    while !padded.len().is_multiple_of(4) {
        padded.push(b'=');
    }
    STANDARD.decode(&padded).ok()
}

fn decode_qp(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        if b == b'=' {
            if data[i + 1..].starts_with(b"\r\n") {
                i += 3;
                continue;
            }
            if data[i + 1..].starts_with(b"\n") {
                i += 2;
                continue;
            }
            if let (Some(h), Some(l)) = (
                data.get(i + 1).and_then(|c| hex_val(*c)),
                data.get(i + 2).and_then(|c| hex_val(*c)),
            ) {
                out.push(h << 4 | l);
                i += 3;
                continue;
            }
        }
        out.push(b);
        i += 1;
    }
    out
}

/// base64 mit Zeilen zu 76 Zeichen und CRLF.
pub(crate) fn base64_lines(data: &[u8]) -> Vec<u8> {
    let encoded = STANDARD.encode(data);
    let mut out = Vec::with_capacity(encoded.len() + encoded.len() / 38 + 2);
    for chunk in encoded.as_bytes().chunks(76) {
        out.extend_from_slice(chunk);
        out.extend_from_slice(b"\r\n");
    }
    out
}

/// Zufälliger MIME-Begrenzer, der im Inhalt nicht vorkommt.
pub(crate) fn boundary(content: &[u8]) -> String {
    let mut rng = rand::thread_rng();
    loop {
        let b = format!(
            "franko-{:016x}{:016x}",
            rng.r#gen::<u64>(),
            rng.r#gen::<u64>()
        );
        if find(content, b.as_bytes()).is_none() {
            return b;
        }
    }
}

/// Teilt eine Mail (RFC 5322) in die äußeren Kopfzeilen und die MIME-Entität: `Content-*` gehören
/// zur Entität, `MIME-Version` fällt weg, alles andere bleibt außen. Die Entität ist das, was
/// signiert oder verschlüsselt wird.
pub fn split_message(raw: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let data = normalize_crlf(raw);
    let (head, body) = split_head(&data);
    let mut outer = Vec::with_capacity(head.len());
    let mut inner = Vec::new();
    for f in fields(head) {
        let lower = f.name.to_ascii_lowercase();
        if lower.starts_with("content-") {
            inner.extend_from_slice(f.raw);
        } else if lower != "mime-version" {
            outer.extend_from_slice(f.raw);
        }
    }
    if !outer.is_empty() && !outer.ends_with(b"\r\n") {
        outer.extend_from_slice(b"\r\n");
    }
    if !inner.is_empty() && !inner.ends_with(b"\r\n") {
        inner.extend_from_slice(b"\r\n");
    }
    inner.extend_from_slice(b"\r\n");
    inner.extend_from_slice(body);
    (outer, inner)
}

/// Kopfzeilen, die eine innere Entität mit `protected-headers` (RFC 9788) nach außen ersetzt.
const PROTECTED: [&str; 9] = [
    "subject",
    "from",
    "to",
    "cc",
    "date",
    "message-id",
    "reply-to",
    "in-reply-to",
    "references",
];

/// Setzt äußere Kopfzeilen und eine Entität zu einer Mail zusammen (mit `MIME-Version: 1.0`).
/// Andere Kopfzeilen als `Content-*` in der Entität fallen weg – außer bei geschützten Kopfzeilen
/// (`protected-headers` am Content-Type, RFC 9788): dann ersetzen Betreff, Absender usw. aus der
/// Entität die äußeren.
pub fn join_message(outer: &[u8], entity: &[u8]) -> Vec<u8> {
    let outer = normalize_crlf(outer);
    let entity_data = normalize_crlf(entity);
    let e = self::entity(&entity_data);
    let protected = e.ctype.param("protected-headers").is_some();
    let inner_protected: Vec<&Field<'_>> = if protected {
        e.fields
            .iter()
            .filter(|f| PROTECTED.contains(&f.name.to_ascii_lowercase().as_str()))
            .collect()
    } else {
        Vec::new()
    };
    let mut out = Vec::with_capacity(outer.len() + entity_data.len() + 32);
    let (outer_head, _) = split_head(&outer);
    for f in fields(outer_head) {
        let lower = f.name.to_ascii_lowercase();
        if lower == "mime-version" || lower.starts_with("content-") {
            continue;
        }
        if inner_protected
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(&f.name))
        {
            continue;
        }
        out.extend_from_slice(f.raw);
        if !f.raw.ends_with(b"\r\n") {
            out.extend_from_slice(b"\r\n");
        }
    }
    for f in &inner_protected {
        out.extend_from_slice(f.raw);
    }
    out.extend_from_slice(b"MIME-Version: 1.0\r\n");
    for f in &e.fields {
        if f.name.to_ascii_lowercase().starts_with("content-") {
            out.extend_from_slice(f.raw);
            if !f.raw.ends_with(b"\r\n") {
                out.extend_from_slice(b"\r\n");
            }
        }
    }
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(e.body);
    out
}

/// Ersetzt die Entität einer Mail, behält deren äußere Kopfzeilen. Für die Kopie in „Gesendet“:
/// äußere Kopfzeilen aus der Kopie (mit `Bcc`), Entität aus der geschützten Versandfassung.
pub fn with_entity_of(headers_from: &[u8], entity_from: &[u8]) -> Vec<u8> {
    let (outer, _) = split_message(headers_from);
    let (_, entity) = split_message(entity_from);
    join_message(&outer, &entity)
}

/// Bringt eine ausgehende Entität in eine Form, die den Transport unverändert übersteht
/// (RFC 3156, Kap. 3; RFC 8551, 3.1.1): Blätter mit 7bit/8bit, die Leerzeichen am Zeilenende,
/// Zeilen mit „From “ am Anfang, 8-Bit-Zeichen oder überlange Zeilen enthalten, werden
/// quoted-printable kodiert. Multiparts werden rekursiv behandelt, Begrenzer bleiben.
pub fn prepare_for_signing(entity: &[u8]) -> Vec<u8> {
    let data = normalize_crlf(entity);
    transform(&data, 0)
}

fn transform(data: &[u8], depth: usize) -> Vec<u8> {
    let e = entity(data);
    if e.ctype.is_multipart()
        && depth < 32
        && let Some(boundary) = e.ctype.param("boundary")
        && let Some(mp) = multipart(e.body, boundary)
    {
        let body_start = data.len() - e.body.len();
        let mut out = data[..body_start].to_vec();
        let mut pos = 0;
        for r in &mp.parts {
            out.extend_from_slice(&e.body[pos..r.start]);
            out.extend_from_slice(&transform(&e.body[r.clone()], depth + 1));
            pos = r.end;
        }
        out.extend_from_slice(&e.body[pos..]);
        return out;
    }
    if e.ctype.mime.starts_with("message/") || e.ctype.is_multipart() {
        return data.to_vec();
    }
    if matches!(e.cte.as_str(), "base64" | "quoted-printable") || !needs_qp(e.body) {
        return data.to_vec();
    }
    let mut out = Vec::with_capacity(data.len() + data.len() / 8);
    for f in &e.fields {
        if !f.name.eq_ignore_ascii_case("content-transfer-encoding") {
            out.extend_from_slice(f.raw);
        }
    }
    out.extend_from_slice(b"Content-Transfer-Encoding: quoted-printable\r\n\r\n");
    out.extend_from_slice(&qp_encode(e.body));
    out
}

fn needs_qp(body: &[u8]) -> bool {
    body.split(|b| *b == b'\n').any(|line| {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        line.ends_with(b" ")
            || line.ends_with(b"\t")
            || line.starts_with(b"From ")
            || line.len() > 76
            || line.iter().any(|b| *b >= 0x80 || *b == b'\r' || *b == 0)
    })
}

/// quoted-printable für Text mit CRLF-Zeilen (Zeilenumbrüche bleiben hart).
pub(crate) fn qp_encode(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + body.len() / 4);
    let lines: Vec<&[u8]> = split_lines(body);
    let last = lines.len().saturating_sub(1);
    for (n, line) in lines.iter().enumerate() {
        let mut col = 0usize;
        for (i, &b) in line.iter().enumerate() {
            let at_end = i + 1 == line.len();
            let from = i == 0 && line.starts_with(b"From ");
            let literal = (b == b' ' || b == b'\t') && !at_end
                || (33..=126).contains(&b) && b != b'=' && !from;
            let piece: Vec<u8> = if literal {
                vec![b]
            } else {
                format!("={b:02X}").into_bytes()
            };
            if col + piece.len() > 75 {
                out.extend_from_slice(b"=\r\n");
                col = 0;
            }
            out.extend_from_slice(&piece);
            col += piece.len();
        }
        if n < last {
            out.extend_from_slice(b"\r\n");
        }
    }
    out
}

/// Zeilen ohne CRLF; endet der Text mit CRLF, ist die letzte Zeile leer.
fn split_lines(body: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut start = 0;
    while let Some(n) = find(&body[start..], b"\r\n") {
        out.push(&body[start..start + n]);
        start += n + 2;
    }
    out.push(&body[start..]);
    out
}

/// Adresse aus einer `From`-Kopfzeile (`Name <a@b>` oder `a@b`), in Kleinbuchstaben.
pub(crate) fn address_of(value: &str) -> Option<String> {
    let addr = match (value.rfind('<'), value.rfind('>')) {
        (Some(a), Some(b)) if a < b => &value[a + 1..b],
        _ => value.split(',').next().unwrap_or(value),
    };
    let addr = addr.trim().trim_matches('"').to_ascii_lowercase();
    (addr.contains('@') && !addr.contains(' ')).then_some(addr)
}

/// Absenderadresse einer Mail.
pub fn sender_address(raw: &[u8]) -> Option<String> {
    let data = normalize_crlf(raw);
    let (head, _) = split_head(&data);
    let fields = fields(head);
    field(&fields, "from").and_then(address_of)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crlf_normalization() {
        assert_eq!(normalize_crlf(b"a\nb\r\nc\n"), b"a\r\nb\r\nc\r\n");
        assert_eq!(normalize_crlf(b"a\r\n"), b"a\r\n");
    }

    #[test]
    fn content_type_params() {
        let ct = ContentType::parse(
            "multipart/signed; micalg=pgp-sha256;\r\n protocol=\"application/pgp-signature\"; boundary=\"a;b\\\"c\"",
        );
        assert_eq!(ct.mime, "multipart/signed");
        assert_eq!(ct.param("micalg"), Some("pgp-sha256"));
        assert_eq!(ct.param("protocol"), Some("application/pgp-signature"));
        assert_eq!(ct.param("boundary"), Some("a;b\"c"));
        let ct = ContentType::parse("application/pdf; name*0*=utf-8''Gr%C3%BC; name*1=\"sse.pdf\"");
        assert_eq!(ct.param("name"), Some("Grüsse.pdf"));
        assert_eq!(ContentType::parse("").mime, "text/plain");
    }

    #[test]
    fn multipart_parts_are_byte_exact() {
        let body =
            b"preamble\r\n--b\r\nA: 1\r\n\r\nx\r\n\r\n--b \r\nB: 2\r\n\r\ny\r\n--b--\r\nepilog";
        let mp = multipart(body, "b").unwrap();
        assert_eq!(mp.parts.len(), 2);
        assert_eq!(&body[mp.parts[0].clone()], b"A: 1\r\n\r\nx\r\n");
        assert_eq!(&body[mp.parts[1].clone()], b"B: 2\r\n\r\ny");
        // Ein längerer Begrenzer mit gleichem Anfang trennt nicht.
        let body = b"--b\r\nx\r\n--bb\r\ny\r\n--b--\r\n";
        let mp = multipart(body, "b").unwrap();
        assert_eq!(mp.parts.len(), 1);
        assert_eq!(&body[mp.parts[0].clone()], b"x\r\n--bb\r\ny");
    }

    #[test]
    fn split_and_join() {
        let raw = b"From: A <a@x.org>\r\nSubject: Hallo\r\nMIME-Version: 1.0\r\nContent-Type: text/plain;\r\n charset=utf-8\r\n\r\nText\r\n";
        let (outer, entity) = split_message(raw);
        assert_eq!(outer, b"From: A <a@x.org>\r\nSubject: Hallo\r\n");
        assert_eq!(
            entity,
            b"Content-Type: text/plain;\r\n charset=utf-8\r\n\r\nText\r\n"
        );
        let joined = join_message(&outer, &entity);
        assert_eq!(
            joined,
            b"From: A <a@x.org>\r\nSubject: Hallo\r\nMIME-Version: 1.0\r\nContent-Type: text/plain;\r\n charset=utf-8\r\n\r\nText\r\n"
        );
        assert_eq!(sender_address(raw).as_deref(), Some("a@x.org"));
    }

    #[test]
    fn protected_headers_replace_outer() {
        let outer = b"From: A <a@x.org>\r\nSubject: ...\r\n";
        let entity =
            b"Content-Type: text/plain; protected-headers=\"v1\"\r\nSubject: Geheim\r\n\r\nText";
        let joined = String::from_utf8(join_message(outer, entity)).unwrap();
        assert!(joined.contains("Subject: Geheim\r\n"));
        assert!(!joined.contains("Subject: ...\r\n"));
        // Ohne den Parameter bleibt der äußere Betreff.
        let entity = b"Content-Type: text/plain\r\nSubject: Geheim\r\n\r\nText";
        let joined = String::from_utf8(join_message(outer, entity)).unwrap();
        assert!(joined.contains("Subject: ...\r\n"));
        assert!(!joined.contains("Geheim"));
    }

    #[test]
    fn qp_roundtrip_and_signing_form() {
        let text = b"Hallo \r\nFrom here\r\nGr\xc3\xbc\xc3\x9fe\r\n";
        let enc = qp_encode(text);
        assert_eq!(enc, b"Hallo=20\r\n=46rom here\r\nGr=C3=BC=C3=9Fe\r\n");
        assert_eq!(decode_qp(&enc), text);
        let long = vec![b'a'; 200];
        let enc = qp_encode(&long);
        assert!(enc.split(|b| *b == b'\n').all(|l| l.len() <= 77));
        assert_eq!(decode_qp(&enc), long);

        let entity = b"Content-Type: multipart/alternative; boundary=\"x\"\r\n\r\n--x\r\nContent-Type: text/plain; format=flowed\r\nContent-Transfer-Encoding: 7bit\r\n\r\nflie\xc3\x9fend \r\nweiter\r\n--x\r\nContent-Type: text/html\r\n\r\n<p>ok</p>\r\n--x--\r\n";
        let prepared = String::from_utf8(prepare_for_signing(entity)).unwrap();
        assert!(prepared.contains(
            "Content-Type: text/plain; format=flowed\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nflie=C3=9Fend=20\r\nweiter\r\n--x\r\n"
        ));
        assert!(prepared.contains("Content-Type: text/html\r\n\r\n<p>ok</p>\r\n--x--"));
        // Nichts zu tun → unverändert.
        let plain = b"Content-Type: text/plain\r\n\r\nok\r\n";
        assert_eq!(prepare_for_signing(plain), plain);
    }

    #[test]
    fn base64_tolerant() {
        assert_eq!(decode_base64(b"SGFs\r\nbG8").unwrap(), b"Hallo");
        let lines = base64_lines(&[0u8; 100]);
        assert!(lines.split(|b| *b == b'\n').all(|l| l.len() <= 77));
        assert_eq!(decode_base64(&lines).unwrap(), vec![0u8; 100]);
    }
}
