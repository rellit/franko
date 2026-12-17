#![allow(clippy::unwrap_used, clippy::expect_used)]

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::*;
use crate::testing::{
    ClientAuth, acceptor, acceptor_with, cert, client_identity, common_name, fixtures_dir,
    trust_test_ca,
};

/// Startet einen TLS-Server, der eine Zeile schreibt und dann schließt.
async fn tls_server(name: &'static str) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let acc = acceptor(name);
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let acc = acc.clone();
            tokio::spawn(async move {
                if let Ok(mut tls) = acc.accept(tcp).await {
                    let _ = tls.write_all(b"hallo\r\n").await;
                    let _ = tls.shutdown().await;
                }
            });
        }
    });
    port
}

fn expect_untrusted(r: Result<Stream, NetError>) -> CertInfo {
    match r {
        Err(NetError::Untrusted(info)) => *info,
        other => panic!("erwartet Untrusted, war {other:?}"),
    }
}

#[tokio::test]
async fn trusted_ca_connects_with_tls13_and_channel_binding() {
    let port = tls_server("server-a").await;
    let mut s = Stream::connect_tls("localhost", port, &trust_test_ca(), Timeouts::default())
        .await
        .unwrap();
    assert_eq!(s.tls_version(), Some("TLS 1.3"));
    assert_eq!(s.tls_exporter().map(|e| e.len()), Some(32));
    let mut buf = String::new();
    s.read_to_string(&mut buf).await.unwrap();
    assert_eq!(buf, "hallo\r\n");
}

#[tokio::test]
async fn unknown_ca_gives_certificate_dialog_data() {
    let port = tls_server("server-a").await;
    let info = expect_untrusted(
        Stream::connect_tls("localhost", port, &Trust::default(), Timeouts::default()).await,
    );
    assert_eq!(info.problem, CertProblem::UnknownIssuer);
    assert!(info.issuer.contains("Franko Test CA"), "{}", info.issuer);
    assert_eq!(info.fingerprint, fingerprint(&cert("server-a")));
    assert_eq!(info.not_before.len(), 10);
}

#[tokio::test]
async fn pinned_certificate_is_accepted_and_other_one_asks_again() {
    let a = tls_server("server-a").await;
    let b = tls_server("server-b").await;
    let pinned = Trust {
        pinned: vec![fingerprint(&cert("server-a"))],
        extra_roots: Vec::new(),
        client: None,
    };
    Stream::connect_tls("localhost", a, &pinned, Timeouts::default())
        .await
        .unwrap();
    let info =
        expect_untrusted(Stream::connect_tls("localhost", b, &pinned, Timeouts::default()).await);
    assert_eq!(info.fingerprint, fingerprint(&cert("server-b")));
}

#[tokio::test]
async fn expired_and_wrong_host_are_named() {
    let port = tls_server("expired").await;
    let info = expect_untrusted(
        Stream::connect_tls("localhost", port, &trust_test_ca(), Timeouts::default()).await,
    );
    assert_eq!(info.problem, CertProblem::Expired);
    assert!(info.not_after.starts_with("2021"), "{}", info.not_after);

    let port = tls_server("wrong-host").await;
    let info = expect_untrusted(
        Stream::connect_tls("localhost", port, &trust_test_ca(), Timeouts::default()).await,
    );
    assert_eq!(info.problem, CertProblem::WrongHost);
}

#[tokio::test]
async fn self_signed_is_recognised() {
    let port = tls_server("self-signed").await;
    let info = expect_untrusted(
        Stream::connect_tls("localhost", port, &Trust::default(), Timeouts::default()).await,
    );
    assert_eq!(info.problem, CertProblem::SelfSigned);
}

#[tokio::test]
async fn refused_port_is_a_tcp_error() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    match Stream::connect_plain("127.0.0.1", port, Timeouts::default()).await {
        Err(NetError::Tcp { port: p, .. }) => assert_eq!(p, port),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn starttls_upgrade_switches_to_tls() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let acc = acceptor("server-a");
    tokio::spawn(async move {
        let (mut tcp, _) = listener.accept().await.unwrap();
        tcp.write_all(b"plain\r\n").await.unwrap();
        let mut tls = acc.accept(tcp).await.unwrap();
        tls.write_all(b"secret\r\n").await.unwrap();
        tls.shutdown().await.unwrap();
    });
    let mut s = Stream::connect_plain("localhost", port, Timeouts::default())
        .await
        .unwrap();
    let mut first = [0u8; 7];
    s.read_exact(&mut first).await.unwrap();
    assert!(!s.is_tls());
    let mut s = s
        .upgrade("localhost", &trust_test_ca(), Timeouts::default())
        .await
        .unwrap();
    assert!(s.is_tls());
    let mut rest = String::new();
    s.read_to_string(&mut rest).await.unwrap();
    assert_eq!(rest, "secret\r\n");
}

/// TLS-Server mit Client-Zertifikaten der Test-CA: antwortet mit dem `commonName` des Clients.
async fn client_auth_server(
    auth: ClientAuth,
    version: Option<&'static rustls::SupportedProtocolVersion>,
) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let acc = acceptor_with("server-a", auth, version);
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let acc = acc.clone();
            tokio::spawn(async move {
                if let Ok(tls) = acc.accept(tcp).await {
                    let mut stream = crate::testing::TestStream::Tls(Box::new(tls));
                    let cn = stream.peer_common_name().unwrap_or_else(|| "-".into());
                    let _ = stream.write_all(format!("hallo {cn}\r\n").as_bytes()).await;
                    let _ = stream.shutdown().await;
                }
            });
        }
    });
    port
}

fn with_client(identity: Option<ClientIdentity>) -> Trust {
    Trust {
        client: identity,
        ..trust_test_ca()
    }
}

async fn greeting(port: u16, trust: &Trust) -> Result<String, NetError> {
    let mut s = Stream::connect_tls("localhost", port, trust, Timeouts::default()).await?;
    let mut buf = String::new();
    s.read_to_string(&mut buf)
        .await
        .map_err(|e| NetError::io(&e))?;
    Ok(buf)
}

#[tokio::test]
async fn client_certificate_is_presented_when_asked() {
    for version in [&rustls::version::TLS13, &rustls::version::TLS12] {
        let port = client_auth_server(ClientAuth::Required, Some(version)).await;
        let answer = greeting(port, &with_client(Some(client_identity())))
            .await
            .unwrap();
        assert_eq!(answer, "hallo franko-client\r\n", "{version:?}");
    }
    // Ein Server, der nicht fragt, bekommt nichts – und die Verbindung klappt trotzdem.
    let port = tls_server("server-a").await;
    assert_eq!(
        greeting(port, &with_client(Some(client_identity())))
            .await
            .unwrap(),
        "hallo\r\n"
    );
    // Erbeten, aber nicht Pflicht: ohne Zertifikat geht es auch.
    let port = client_auth_server(ClientAuth::Optional, None).await;
    assert_eq!(
        greeting(port, &with_client(None)).await.unwrap(),
        "hallo -\r\n"
    );
}

#[tokio::test]
async fn missing_client_certificate_is_named() {
    for version in [&rustls::version::TLS13, &rustls::version::TLS12] {
        let port = client_auth_server(ClientAuth::Required, Some(version)).await;
        let err = greeting(port, &with_client(None)).await.unwrap_err();
        assert!(
            matches!(
                err,
                NetError::ClientCertRequired | NetError::ClientCertRejected(_)
            ),
            "{version:?}: {err:?}"
        );
    }
    let port = client_auth_server(ClientAuth::Required, Some(&rustls::version::TLS13)).await;
    assert!(matches!(
        greeting(port, &with_client(None)).await,
        Err(NetError::ClientCertRequired)
    ));
}

#[tokio::test]
async fn foreign_client_certificate_is_rejected() {
    let dir = fixtures_dir();
    let foreign = ClientIdentity::from_pem(
        &std::fs::read(dir.join("client-foreign.crt")).unwrap(),
        Some(&std::fs::read(dir.join("client-foreign.key")).unwrap()),
        None,
    )
    .unwrap();
    for version in [&rustls::version::TLS13, &rustls::version::TLS12] {
        let port = client_auth_server(ClientAuth::Required, Some(version)).await;
        let err = greeting(port, &with_client(Some(foreign.clone())))
            .await
            .unwrap_err();
        assert!(
            matches!(err, NetError::ClientCertRejected(_)),
            "{version:?}: {err:?}"
        );
        assert!(err.to_string().contains("Client-Zertifikat"), "{err}");
    }
}

#[test]
fn common_names() {
    assert_eq!(
        common_name("CN=franko-client,O=Franko Tests").as_deref(),
        Some("franko-client")
    );
    assert_eq!(common_name("O=Franko Tests"), None);
}
