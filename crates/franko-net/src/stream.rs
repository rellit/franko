//! Ein Strom, der unverschlüsselt beginnt und per STARTTLS umgeschaltet werden kann.

use std::pin::Pin;
use std::task::{Context, Poll};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;

use crate::{NetError, Timeouts, Trust, connect_tcp, tls_handshake};

/// TCP- oder TLS-Strom.
#[derive(Debug)]
pub enum Stream {
    Plain(TcpStream),
    Tls(Box<TlsStream<TcpStream>>),
}

impl Stream {
    /// Verbindet unverschlüsselt (für STARTTLS oder ausdrücklich unverschlüsselte Konten).
    pub async fn connect_plain(
        host: &str,
        port: u16,
        timeouts: Timeouts,
    ) -> Result<Self, NetError> {
        Ok(Stream::Plain(connect_tcp(host, port, timeouts).await?))
    }

    /// Verbindet mit implizitem TLS.
    pub async fn connect_tls(
        host: &str,
        port: u16,
        trust: &Trust,
        timeouts: Timeouts,
    ) -> Result<Self, NetError> {
        let tcp = connect_tcp(host, port, timeouts).await?;
        Ok(Stream::Tls(Box::new(
            tls_handshake(tcp, host, trust, timeouts).await?,
        )))
    }

    /// Schaltet einen unverschlüsselten Strom auf TLS um (nach erfolgreichem `STARTTLS`).
    /// Gepufferte Daten des Protokolls müssen vorher verworfen sein (Schutz vor Einschleusung).
    pub async fn upgrade(
        self,
        host: &str,
        trust: &Trust,
        timeouts: Timeouts,
    ) -> Result<Self, NetError> {
        match self {
            Stream::Plain(tcp) => Ok(Stream::Tls(Box::new(
                tls_handshake(tcp, host, trust, timeouts).await?,
            ))),
            tls @ Stream::Tls(_) => Ok(tls),
        }
    }

    pub fn is_tls(&self) -> bool {
        matches!(self, Stream::Tls(_))
    }

    /// Channel-Binding-Daten `tls-exporter` (RFC 9266), nur bei TLS 1.3.
    pub fn tls_exporter(&self) -> Option<Vec<u8>> {
        let Stream::Tls(tls) = self else { return None };
        let conn = tls.get_ref().1;
        if conn.protocol_version() != Some(rustls::ProtocolVersion::TLSv1_3) {
            return None;
        }
        let mut out = vec![0u8; 32];
        conn.export_keying_material(&mut out, b"EXPORTER-Channel-Binding", None)
            .ok()?;
        Some(out)
    }

    /// Ausgehandelte TLS-Version für Logs und Verbindungstest, z. B. „TLS 1.3“.
    pub fn tls_version(&self) -> Option<&'static str> {
        let Stream::Tls(tls) = self else { return None };
        match tls.get_ref().1.protocol_version() {
            Some(rustls::ProtocolVersion::TLSv1_3) => Some("TLS 1.3"),
            Some(rustls::ProtocolVersion::TLSv1_2) => Some("TLS 1.2"),
            _ => Some("TLS"),
        }
    }
}

impl AsyncRead for Stream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Stream::Plain(s) => Pin::new(s).poll_read(cx, buf),
            Stream::Tls(s) => Pin::new(s.as_mut()).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for Stream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            Stream::Plain(s) => Pin::new(s).poll_write(cx, buf),
            Stream::Tls(s) => Pin::new(s.as_mut()).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Stream::Plain(s) => Pin::new(s).poll_flush(cx),
            Stream::Tls(s) => Pin::new(s.as_mut()).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Stream::Plain(s) => Pin::new(s).poll_shutdown(cx),
            Stream::Tls(s) => Pin::new(s.as_mut()).poll_shutdown(cx),
        }
    }
}
