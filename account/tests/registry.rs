#![cfg(unix)]
use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::Signer;
use ed25519_dalek::SigningKey;
use funtidesk_account::registry::{signed_message, KeyRegistry, TcpRegistry, UnixRegistry};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

#[tokio::test]
async fn registry_reads_only_the_registered_key_over_the_private_socket() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hbbs.sock");
    let listener = tokio::net::UnixListener::bind(&path).unwrap();
    let key = SigningKey::from_bytes(&[5; 32]).verifying_key().to_bytes();
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut stream = BufReader::new(stream);
        let mut request = String::new();
        stream.read_line(&mut request).await.unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&request).unwrap(),
            serde_json::json!({"id":"111111"})
        );
        stream
            .get_mut()
            .write_all(format!("{{\"pk\":\"{}\"}}\n", STANDARD.encode(key)).as_bytes())
            .await
            .unwrap();
    });
    assert_eq!(UnixRegistry(path).key("111111").await.unwrap(), Some(key));
    server.await.unwrap();
}

#[tokio::test]
async fn absent_or_malformed_registry_never_trusts_a_client_supplied_key() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hbbs.sock");
    assert!(UnixRegistry(path.clone()).key("111111").await.is_err());
    let listener = tokio::net::UnixListener::bind(&path).unwrap();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        stream.write_all(b"{\"pk\":\"AAAA\"}\n").await.unwrap();
    });
    assert!(UnixRegistry(path).key("111111").await.is_err());
    server.await.unwrap();
}

/// A stand-in hbbs: answers one TCP request, signing with `server` over `sign_nonce`
/// (the request's own nonce when None).
async fn tcp_hbbs(
    server: SigningKey,
    pk: Option<[u8; 32]>,
    sign_nonce: Option<&'static str>,
) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let task = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut stream = BufReader::new(stream);
        let mut request = String::new();
        stream.read_line(&mut request).await.unwrap();
        let request: serde_json::Value = serde_json::from_str(&request).unwrap();
        let id = request["id"].as_str().unwrap().to_owned();
        let nonce = request["nonce"].as_str().unwrap().to_owned();
        assert_eq!(nonce.len(), 32);
        let pk = pk.map(|pk| STANDARD.encode(pk));
        let message = signed_message(&id, sign_nonce.unwrap_or(&nonce), pk.as_deref());
        let sig = STANDARD.encode(server.sign(&message).to_bytes());
        let reply = serde_json::json!({ "pk": pk, "sig": sig });
        stream
            .get_mut()
            .write_all(format!("{reply}\n").as_bytes())
            .await
            .unwrap();
    });
    (addr, task)
}

fn server_key(server: &SigningKey) -> String {
    STANDARD.encode(server.verifying_key().to_bytes())
}

#[tokio::test]
async fn tcp_registry_accepts_an_answer_signed_by_the_server() {
    let server = SigningKey::from_bytes(&[7; 32]);
    let device = SigningKey::from_bytes(&[5; 32]).verifying_key().to_bytes();
    let (addr, task) = tcp_hbbs(server.clone(), Some(device), None).await;
    let registry = TcpRegistry::with_server_key(addr, server_key(&server));
    assert_eq!(registry.key("111111").await.unwrap(), Some(device));
    task.await.unwrap();
    let (addr, task) = tcp_hbbs(server.clone(), None, None).await;
    let registry = TcpRegistry::with_server_key(addr, server_key(&server));
    assert_eq!(registry.key("111111").await.unwrap(), None);
    task.await.unwrap();
}

#[tokio::test]
async fn tcp_registry_refuses_another_signer_or_a_replayed_answer() {
    let server = SigningKey::from_bytes(&[7; 32]);
    let device = SigningKey::from_bytes(&[5; 32]).verifying_key().to_bytes();
    let other = SigningKey::from_bytes(&[9; 32]);
    let (addr, task) = tcp_hbbs(other, Some(device), None).await;
    let registry = TcpRegistry::with_server_key(addr, server_key(&server));
    assert!(registry.key("111111").await.is_err());
    task.await.unwrap();
    let (addr, task) = tcp_hbbs(
        server.clone(),
        Some(device),
        Some("00000000000000000000000000000000"),
    )
    .await;
    let registry = TcpRegistry::with_server_key(addr, server_key(&server));
    assert!(registry.key("111111").await.is_err());
    task.await.unwrap();
}

#[tokio::test]
async fn tcp_registry_is_pinned_to_the_funtidesk_server_key() {
    let server = SigningKey::from_bytes(&[7; 32]);
    let (addr, task) = tcp_hbbs(server, None, None).await;
    assert!(TcpRegistry::new(addr).key("111111").await.is_err());
    task.await.unwrap();
}
