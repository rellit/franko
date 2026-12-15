//! Spike M01 / ADR 0003: imap-next (imap-codec) vs. async-imap (imap-proto).
//!
//! Wegwerf-Code. Ein geskripteter IMAP-Server im selben Prozess spielt eine Sitzung mit typischen
//! Stolperstellen ab; beide Bibliotheken werden dagegen geprüft. Ausgabe: Tabelle für das ADR.

use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

/// Antworten, die ein echter Server liefern kann – mit Macken.
const SERVER_LINES: &[&str] = &[
    "* OK [CAPABILITY IMAP4rev1 IMAP4rev2 SASL-IR AUTH=PLAIN AUTH=SCRAM-SHA-256 IDLE CONDSTORE QRESYNC NOTIFY ENABLE MOVE SPECIAL-USE LIST-STATUS UIDPLUS ] Ready.\r\n",
    "* CAPABILITY IMAP4rev1 IDLE CONDSTORE QRESYNC NOTIFY \r\n",
    "* LIST (\\HasNoChildren \\Sent) \"/\" \"Gesendet\"\r\n",
    "* LIST (\\HasNoChildren) \"/\" {7}\r\nArchiv \r\n",
    "* STATUS \"INBOX\" (MESSAGES 12 UNSEEN 3 UIDNEXT 40 UIDVALIDITY 7 HIGHESTMODSEQ 99)\r\n",
    "* OK [HIGHESTMODSEQ 99] Highest\r\n",
    "* 3 FETCH (UID 33 MODSEQ (97) FLAGS (\\Seen $Junk) RFC822.SIZE 1234 BODY[HEADER.FIELDS (SUBJECT)] {20}\r\nSubject: Grüße\r\n\r\n)\r\n",
    "* VANISHED (EARLIER) 1:5,9\r\n",
    "* XUNKNOWN some vendor extension\r\n",
    "* 1 FETCH (FLAGS (\\Seen) UID 1 ENVELOPE (\"Mon, 1 Jan 2024 10:00:00 +0100\" \"=?utf-8?q?Gr=C3=BC=C3=9Fe?=\" ((\"A\" NIL \"a\" \"example.org\")) NIL NIL ((NIL NIL \"b\" \"example.org\")) NIL NIL NIL \"<x@y>\"))\r\n",
];

fn check_imap_codec() -> Vec<(String, bool)> {
    use imap_next::imap_types::response::{Data, Greeting};
    let _ = std::marker::PhantomData::<(Data<'static>, Greeting<'static>)>;
    use imap_codec::decode::Decoder;
    use imap_codec::{GreetingCodec, ResponseCodec};

    let mut out = Vec::new();
    let greeting = GreetingCodec::default().decode(SERVER_LINES[0].as_bytes());
    out.push(("Greeting mit Leerzeichen am Ende".into(), greeting.is_ok()));
    for line in &SERVER_LINES[1..] {
        let ok = ResponseCodec::default().decode(line.as_bytes()).is_ok();
        out.push((
            line.lines().next().unwrap_or_default().chars().take(60).collect(),
            ok,
        ));
    }
    out
}

fn check_imap_proto() -> Vec<(String, bool)> {
    let mut out = Vec::new();
    for line in SERVER_LINES {
        let ok = imap_proto::Response::parse(line.as_bytes()).is_ok();
        out.push((
            line.lines().next().unwrap_or_default().chars().take(60).collect(),
            ok,
        ));
    }
    out
}

/// Geskripteter Server: antwortet je nach Befehl.
async fn scripted_server(listener: TcpListener) {
    let (socket, _) = listener.accept().await.unwrap();
    let (r, mut w) = socket.into_split();
    let mut r = BufReader::new(r);
    w.write_all(b"* OK [CAPABILITY IMAP4rev1 AUTH=PLAIN IDLE CONDSTORE QRESYNC NOTIFY ENABLE] ready \r\n")
        .await
        .unwrap();
    let mut line = String::new();
    loop {
        line.clear();
        if r.read_line(&mut line).await.unwrap() == 0 {
            return;
        }
        let mut parts = line.trim_end().splitn(3, ' ');
        let tag = parts.next().unwrap_or("").to_owned();
        let cmd = parts.next().unwrap_or("").to_ascii_uppercase();
        let rest = parts.next().unwrap_or("").to_owned();
        let reply = match cmd.as_str() {
            "AUTHENTICATE" => {
                w.write_all(b"+ \r\n").await.unwrap();
                let mut resp = String::new();
                r.read_line(&mut resp).await.unwrap();
                format!("{tag} OK [CAPABILITY IMAP4rev1 IDLE CONDSTORE QRESYNC NOTIFY ENABLE] Logged in\r\n")
            }
            "ENABLE" => format!("* ENABLED QRESYNC\r\n{tag} OK Enabled\r\n"),
            "SELECT" => format!(
                "* FLAGS (\\Answered \\Flagged \\Deleted \\Seen \\Draft $Junk)\r\n* 3 EXISTS\r\n* OK [UIDVALIDITY 7] UIDs valid\r\n* OK [UIDNEXT 40] Predicted\r\n* OK [HIGHESTMODSEQ 99] Highest\r\n* VANISHED (EARLIER) 1:5,9\r\n* 3 FETCH (UID 33 MODSEQ (97) FLAGS (\\Seen))\r\n{tag} OK [READ-WRITE] Select completed\r\n"
            ),
            "NOTIFY" => format!("{tag} OK NOTIFY completed ({rest})\r\n"),
            "UID" => format!(
                "* 3 FETCH (UID 33 MODSEQ (97) FLAGS (\\Seen $Junk) RFC822.SIZE 1234 BODY[HEADER.FIELDS (SUBJECT)] {{20}}\r\nSubject: Grüße\r\n\r\n)\r\n{tag} OK Fetch completed\r\n"
            ),
            "IDLE" => {
                w.write_all(b"+ idling\r\n").await.unwrap();
                tokio::time::sleep(Duration::from_millis(50)).await;
                w.write_all(b"* 4 EXISTS\r\n").await.unwrap();
                let mut done = String::new();
                r.read_line(&mut done).await.unwrap();
                format!("{tag} OK Idle completed\r\n")
            }
            "NOOP" => format!("* XUNKNOWN vendor\r\n{tag} OK Noop\r\n"),
            "LOGOUT" => format!("* BYE\r\n{tag} OK bye\r\n"),
            _ => format!("{tag} BAD unknown\r\n"),
        };
        w.write_all(reply.as_bytes()).await.unwrap();
    }
}

struct Plain;
impl async_imap::Authenticator for Plain {
    type Response = Vec<u8>;
    fn process(&mut self, _challenge: &[u8]) -> Vec<u8> {
        b"\0user\0pass".to_vec()
    }
}

async fn check_async_imap() -> Vec<(String, bool)> {
    use futures::TryStreamExt;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(scripted_server(listener));

    let mut out = Vec::new();
    let tcp = TcpStream::connect(addr).await.unwrap();
    let mut client = async_imap::Client::new(tcp);
    let greeting = client.read_response().await;
    out.push(("Greeting lesen".into(), matches!(greeting, Ok(Some(_)))));

    let session = client.authenticate("PLAIN", Plain).await;
    out.push(("AUTHENTICATE PLAIN mit Fortsetzung".into(), session.is_ok()));
    let Ok(mut session) = session else { return out };

    out.push((
        "ENABLE QRESYNC (roh)".into(),
        session.run_command_and_check_ok("ENABLE QRESYNC").await.is_ok(),
    ));
    let mailbox = session.select_condstore("INBOX").await;
    out.push((
        "SELECT mit HIGHESTMODSEQ + VANISHED".into(),
        mailbox
            .as_ref()
            .map(|m| m.highest_modseq == Some(99) && m.uid_validity == Some(7))
            .unwrap_or(false),
    ));
    let mut vanished = false;
    while let Ok(u) = session.unsolicited_responses.try_recv() {
        if format!("{u:?}").contains("Vanished") {
            vanished = true;
        }
    }
    out.push(("VANISHED als unsolicited response".into(), vanished));

    out.push((
        "NOTIFY SET (roher Befehl)".into(),
        session
            .run_command_and_check_ok("NOTIFY SET (selected (MessageNew MessageExpunge FlagChange)) (subscribed (MessageNew MessageExpunge))")
            .await
            .is_ok(),
    ));

    let fetched: Result<Vec<_>, _> = match session
        .uid_fetch("33", "(UID MODSEQ FLAGS RFC822.SIZE BODY.PEEK[HEADER.FIELDS (SUBJECT)])")
        .await
    {
        Ok(stream) => stream.try_collect().await,
        Err(e) => Err(e),
    };
    out.push((
        "UID FETCH mit Literal (8-bit)".into(),
        fetched
            .as_ref()
            .map(|f| f.len() == 1 && f[0].header().is_some_and(|h| h.len() == 20))
            .unwrap_or(false),
    ));

    let mut idle = session.idle();
    let init = idle.init().await;
    if let Err(e) = &init {
        println!("     IDLE-init-Fehler: {e}");
    }
    let init = init.is_ok();
    let (wait, _stop) = idle.wait_with_timeout(Duration::from_secs(2));
    let started = Instant::now();
    let got = matches!(wait.await, Ok(async_imap::extensions::idle::IdleResponse::NewData(_)));
    out.push((
        format!("IDLE: EXISTS nach {} ms", started.elapsed().as_millis()),
        init && got,
    ));
    let done = idle.done().await;
    out.push(("IDLE DONE".into(), done.is_ok()));
    let Ok(mut session) = done else { return out };
    let noop = session.noop().await;
    out.push(("unbekannte Antwort * XUNKNOWN bei NOOP".into(), noop.is_ok()));
    if let Err(e) = &noop {
        println!("     NOOP-Fehler: {e}");
    }
    let after = session.noop().await;
    out.push(("Sitzung danach noch nutzbar (2. NOOP)".into(), after.is_ok()));

    let _ = session.logout().await;
    out
}

#[tokio::main]
async fn main() {
    println!("== imap-codec 2.0.0-alpha.10 (Basis von imap-next): Decoder-Toleranz");
    for (name, ok) in check_imap_codec() {
        println!("{} {name}", if ok { "ok  " } else { "FAIL" });
    }
    println!("\n== imap-proto 0.17 (Basis von async-imap): Parser-Toleranz");
    for (name, ok) in check_imap_proto() {
        println!("{} {name}", if ok { "ok  " } else { "FAIL" });
    }
    println!("\n== async-imap 0.12: Sitzung gegen geskripteten Server");
    for (name, ok) in check_async_imap().await {
        println!("{} {name}", if ok { "ok  " } else { "FAIL" });
    }
}
