#![cfg(unix)]
// FUNTIDESK ADR-010: hbbs stays usable with account disabled or broken.
use hbb_common::{
    protobuf::Message as _,
    rendezvous_proto::*,
    sodiumoxide::crypto::{box_, secretbox, sign},
    tcp::FramedStream,
    tokio::{
        self,
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
        net::UnixStream,
    },
};
use std::{
    os::unix::fs::MetadataExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};

struct Hbbs {
    child: Child,
    port: u16,
    pk: sign::PublicKey,
    dir: PathBuf,
    socket: PathBuf,
}
impl Drop for Hbbs {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
        if !std::thread::panicking() {
            std::fs::remove_dir_all(&self.dir).ok();
        }
    }
}

fn start(port: u16, valid_socket: bool) -> Hbbs {
    start_with(port, valid_socket, None)
}

/// `tcp`: the resolver's TCP port and its allowlist (ADR-028).
fn start_with(port: u16, valid_socket: bool, tcp: Option<(u16, &str)>) -> Hbbs {
    let dir = std::env::temp_dir().join(format!(
        "funtidesk-account-registry-{}-{port}",
        std::process::id()
    ));
    std::fs::create_dir(&dir).unwrap();
    let socket = if valid_socket {
        dir.join("hbbs.sock")
    } else {
        dir.join("missing/hbbs.sock")
    };
    let (pk, sk) = sign::gen_keypair();
    std::fs::write(dir.join("id_ed25519"), base64::encode(sk.0)).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_hbbs"));
    if let Some((tcp_port, allow)) = tcp {
        command
            .env(
                "FUNTI_ACCOUNT_IDENTITY_TCP",
                format!("127.0.0.1:{tcp_port}"),
            )
            .env("FUNTI_ACCOUNT_IDENTITY_ALLOW", allow);
    }
    let child = command
        .args(["-p", &port.to_string(), "-k", "-"])
        .env("TEST_HBBS", "no")
        .env("FUNTI_ACCOUNT_IDENTITY_SOCKET", &socket)
        .env(
            "FUNTI_ACCOUNT_IDENTITY_GID",
            std::fs::metadata(&dir).unwrap().gid().to_string(),
        )
        .current_dir(&dir)
        .stdout(std::fs::File::create(dir.join("hbbs.log")).unwrap())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    Hbbs {
        child,
        port,
        pk,
        dir,
        socket,
    }
}

async fn register(h: &Hbbs, id: &str, key: &sign::PublicKey) -> FramedStream {
    let mut stream = FramedStream::new(format!("127.0.0.1:{}", h.port), None, 3000)
        .await
        .unwrap();
    let bytes = stream.next_timeout(3000).await.unwrap().unwrap();
    let message = RendezvousMessage::parse_from_bytes(&bytes).unwrap();
    let Some(rendezvous_message::Union::KeyExchange(exchange)) = message.union else {
        panic!("missing key exchange")
    };
    let server_box_pk = sign::verify(&exchange.keys[0], &h.pk).unwrap();
    let server_box_pk = box_::PublicKey::from_slice(&server_box_pk).unwrap();
    let (pk, sk) = box_::gen_keypair();
    let encryption_key = secretbox::gen_key();
    let sealed = box_::seal(
        &encryption_key.0,
        &box_::Nonce([0; box_::NONCEBYTES]),
        &server_box_pk,
        &sk,
    );
    let mut request = RendezvousMessage::new();
    request.set_key_exchange(KeyExchange {
        keys: vec![pk.0.to_vec().into(), sealed.into()],
        ..Default::default()
    });
    stream.send(&request).await.unwrap();
    stream.set_key(encryption_key);
    let mut request = RendezvousMessage::new();
    request.set_register_pk(RegisterPk {
        id: id.into(),
        uuid: format!("test-{id}").into_bytes().into(),
        pk: key.0.to_vec().into(),
        ..Default::default()
    });
    stream.send(&request).await.unwrap();
    let bytes = stream.next_timeout(3000).await.unwrap().unwrap();
    let reply = RendezvousMessage::parse_from_bytes(&bytes).unwrap();
    let Some(rendezvous_message::Union::RegisterPkResponse(reply)) = reply.union else {
        panic!("missing registration response")
    };
    assert_eq!(
        reply.result.enum_value(),
        Ok(register_pk_response::Result::OK)
    );
    stream
}

async fn lookup(h: &Hbbs, id: &str) -> serde_json::Value {
    let stream = UnixStream::connect(&h.socket).await.unwrap();
    let mut stream = BufReader::new(stream);
    stream
        .get_mut()
        .write_all(format!("{{\"id\":\"{id}\"}}\n").as_bytes())
        .await
        .unwrap();
    let mut response = String::new();
    stream.read_line(&mut response).await.unwrap();
    serde_json::from_str(&response).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn private_socket_returns_the_key_registered_over_the_secure_channel() {
    let h = start(43116, true);
    assert_eq!(
        lookup(&h, "unknown01").await,
        serde_json::json!({"pk":null})
    );
    let (pk, _) = sign::gen_keypair();
    let _device = register(&h, "account01", &pk).await;
    assert_eq!(
        lookup(&h, "account01").await,
        serde_json::json!({"pk":base64::encode(pk.0)})
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn broken_account_socket_does_not_stop_rendezvous_registration() {
    let h = start(43126, false);
    let (pk, _) = sign::gen_keypair();
    let _device = register(&h, "account02", &pk).await;
    assert!(!h.socket.exists());
}

async fn lookup_tcp(port: u16, line: &str) -> Option<serde_json::Value> {
    let stream = hbb_common::tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .ok()?;
    let mut stream = BufReader::new(stream);
    stream.get_mut().write_all(line.as_bytes()).await.ok()?;
    let mut response = String::new();
    hbb_common::tokio::time::timeout(Duration::from_secs(5), stream.read_line(&mut response))
        .await
        .ok()?
        .ok()?;
    serde_json::from_str(&response).ok()
}

fn signed(id: &str, nonce: &str, pk: Option<&str>) -> Vec<u8> {
    format!("funtidesk-identity-v1\n{id}\n{nonce}\n{}", pk.unwrap_or("")).into_bytes()
}

fn verify(h: &Hbbs, id: &str, nonce: &str, reply: &serde_json::Value) -> bool {
    let pk = reply["pk"].as_str();
    let sig = base64::decode(reply["sig"].as_str().unwrap()).unwrap();
    let sig = sign::Signature::try_from(&sig[..]).unwrap();
    sign::verify_detached(&sig, &signed(id, nonce, pk), &h.pk)
}

#[tokio::test(flavor = "multi_thread")]
async fn tcp_resolver_signs_the_registered_key_with_the_server_key() {
    let h = start_with(43136, true, Some((43139, "127.0.0.1")));
    let nonce = "00112233445566778899aabbccddeeff";
    let unknown = lookup_tcp(
        43139,
        &format!("{{\"id\":\"unknown03\",\"nonce\":\"{nonce}\"}}\n"),
    )
    .await
    .unwrap();
    assert!(unknown["pk"].is_null());
    assert!(verify(&h, "unknown03", nonce, &unknown));
    let (pk, _) = sign::gen_keypair();
    let _device = register(&h, "account03", &pk).await;
    let known = lookup_tcp(
        43139,
        &format!("{{\"id\":\"account03\",\"nonce\":\"{nonce}\"}}\n"),
    )
    .await
    .unwrap();
    assert_eq!(known["pk"], serde_json::json!(base64::encode(pk.0)));
    assert!(verify(&h, "account03", nonce, &known));
    // The signature covers the nonce: a replay for another nonce does not verify.
    assert!(!verify(
        &h,
        "account03",
        "ffeeddccbbaa99887766554433221100",
        &known
    ));
    // Without a nonce there is no answer; the Unix socket keeps its own format.
    assert!(lookup_tcp(43139, "{\"id\":\"account03\"}\n")
        .await
        .is_none());
    assert_eq!(
        lookup(&h, "account03").await,
        serde_json::json!({"pk":base64::encode(pk.0)})
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn tcp_resolver_answers_only_allowlisted_addresses() {
    let _h = start_with(43146, true, Some((43149, "127.0.0.2")));
    let nonce = "00112233445566778899aabbccddeeff";
    assert!(lookup_tcp(
        43149,
        &format!("{{\"id\":\"account04\",\"nonce\":\"{nonce}\"}}\n")
    )
    .await
    .is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn tcp_resolver_needs_an_allowlist() {
    let h = start_with(43156, true, Some((43159, "")));
    assert!(
        hbb_common::tokio::net::TcpStream::connect(("127.0.0.1", 43159))
            .await
            .is_err()
    );
    // Rendezvous still works.
    let (pk, _) = sign::gen_keypair();
    let _device = register(&h, "account05", &pk).await;
}
