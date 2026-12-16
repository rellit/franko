//! Versand einer fertigen Mail (M10): `MAIL FROM`, `RCPT TO`, `DATA`.
//!
//! Ins Log kommen nur Befehlsnamen, Antwortcodes und Anzahlen – keine Adressen, kein Inhalt.

use franko_core::secret::Secret;

use crate::{SmtpConfig, SmtpError, SmtpSession};

/// Größe der Stücke beim Schreiben von `DATA` (jedes mit eigener Zeitgrenze).
const CHUNK: usize = 64 * 1024;

impl SmtpSession {
    /// Größtes Mail laut `SIZE`, falls der Server es nennt.
    pub fn size_limit(&self) -> Option<u64> {
        self.ext.size_limit()
    }

    /// Verschickt eine fertige Mail (Zeilenenden CRLF) an `rcpts`. Lehnt der Server einen
    /// Empfänger ab, wird nichts verschickt (`RSET`), damit niemand die Mail halb bekommt.
    pub async fn send(
        &mut self,
        from: &str,
        rcpts: &[String],
        data: &[u8],
    ) -> Result<(), SmtpError> {
        let utf8 = !from.is_ascii() || rcpts.iter().any(|r| !r.is_ascii());
        if utf8 && !self.ext.has("SMTPUTF8") {
            return Err(SmtpError::Utf8Unsupported);
        }
        let body = dot_stuffed(data);
        let size = data.len() as u64;
        if let Some(limit) = self.size_limit()
            && size > limit
        {
            return Err(SmtpError::TooLarge { size, limit });
        }
        let mut mail = format!("MAIL FROM:<{from}>");
        if self.ext.has("SIZE") {
            mail.push_str(&format!(" SIZE={size}"));
        }
        if !data.is_ascii() && self.ext.has("8BITMIME") {
            mail.push_str(" BODY=8BITMIME");
        }
        if utf8 {
            mail.push_str(" SMTPUTF8");
        }
        mail.push_str("\r\n");
        let r = self.command("MAIL FROM", mail.as_bytes()).await?;
        if r.code != 250 {
            return Err(rejected("MAIL FROM", &r));
        }
        for rcpt in rcpts {
            let line = format!("RCPT TO:<{rcpt}>\r\n");
            let r = self.command("RCPT TO", line.as_bytes()).await?;
            if r.code != 250 && r.code != 251 {
                tracing::warn!(code = r.code, "Empfänger abgelehnt");
                let _ = self.command("RSET", b"RSET\r\n").await;
                return Err(rejected("RCPT TO", &r));
            }
        }
        let r = self.command("DATA", b"DATA\r\n").await?;
        if r.code != 354 {
            return Err(rejected("DATA", &r));
        }
        // Bis zum abschließenden Punkt verwirft der Server bei einem Abbruch alles.
        let (content, end) = body.split_at(body.len() - 3);
        for chunk in content.chunks(CHUNK) {
            self.write(chunk).await?;
        }
        tracing::debug!(bytes = body.len(), "Inhalt übertragen");
        if let Err(e) = self.write(end).await {
            tracing::warn!(error = %e, "Abschluss nicht bestätigt");
            return Err(SmtpError::Unconfirmed);
        }
        let r = match self.read_reply().await {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!(error = %e, "Abschluss nicht bestätigt");
                return Err(SmtpError::Unconfirmed);
            }
        };
        if r.code != 250 {
            return Err(rejected("DATA", &r));
        }
        tracing::info!(recipients = rcpts.len(), "Mail angenommen");
        Ok(())
    }
}

fn rejected(stage: &'static str, r: &crate::Reply) -> SmtpError {
    SmtpError::Rejected {
        stage,
        code: r.code,
        text: r.text(),
    }
}

/// Inhalt für `DATA`: Zeilenenden CRLF, Zeilen mit „.“ am Anfang verdoppelt (RFC 5321, 4.5.2),
/// abgeschlossen mit `.` auf eigener Zeile.
pub fn dot_stuffed(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + data.len() / 50 + 8);
    let mut lines = data.split(|&b| b == b'\n').peekable();
    while let Some(line) = lines.next() {
        let last = lines.peek().is_none();
        if last && line.is_empty() {
            break;
        }
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.first() == Some(&b'.') {
            out.push(b'.');
        }
        out.extend_from_slice(line);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b".\r\n");
    out
}

/// Verbindet, meldet an, verschickt und beendet die Sitzung.
pub async fn submit(
    cfg: &SmtpConfig,
    password: &Secret,
    from: &str,
    rcpts: &[String],
    data: &[u8],
) -> Result<(), SmtpError> {
    let mut s = SmtpSession::connect(cfg).await?;
    s.login(&cfg.username, password, cfg.auth, cfg.plaintext_confirmed)
        .await?;
    let result = s.send(from, rcpts, data).await;
    if !matches!(result, Err(SmtpError::Unconfirmed | SmtpError::Closed)) {
        s.quit().await;
    }
    result
}

/// Fragt nur das Größenlimit ab (ohne Anmeldung): verbinden, `EHLO`, `QUIT`.
pub async fn probe_size(cfg: &SmtpConfig) -> Result<Option<u64>, SmtpError> {
    let s = SmtpSession::connect(cfg).await?;
    let limit = s.size_limit();
    s.quit().await;
    Ok(limit)
}
