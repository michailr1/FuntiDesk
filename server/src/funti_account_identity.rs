// FUNTIDESK (ADR-010, ADR-028): optional, read-only device-key resolver for account.
// A Unix socket for an account service on this host (ADR-010), or TCP for one
// on another host (ADR-028). Over TCP only allowlisted addresses are served and
// each answer is signed with the server key and bound to the caller's nonce, so
// the network path cannot forge or replay it. Nothing here is secret: the same
// keys go to any controller in PunchHoleResponse. Its failure disables account
// binding, never the rendezvous service.

use crate::peer::PeerMap;
use hbb_common::{log, sodiumoxide::crypto::sign, tokio, ResultType};

const MAX_REQUEST: u64 = 256;
const PARALLEL: usize = 16;

pub(crate) async fn start(pm: PeerMap, sk: Option<sign::SecretKey>) {
    if let Ok(path) = std::env::var("FUNTI_ACCOUNT_IDENTITY_SOCKET") {
        #[cfg(unix)]
        if !matches!(
            tokio::time::timeout(
                std::time::Duration::from_secs(3),
                listen_unix(pm.clone(), path)
            )
            .await,
            Ok(Ok(()))
        ) {
            log::warn!("FUNTIDESK: account identity resolver unavailable");
        }
        #[cfg(not(unix))]
        {
            let _ = path;
            log::warn!("FUNTIDESK: account identity resolver requires Unix");
        }
    }
    if let Ok(addr) = std::env::var("FUNTI_ACCOUNT_IDENTITY_TCP") {
        if let Err(err) = listen_tcp(pm, sk, &addr).await {
            log::warn!("FUNTIDESK: account identity resolver over TCP unavailable: {err}");
        }
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// 16 random bytes from the caller, as 32 lowercase hex digits.
fn valid_nonce(nonce: &str) -> bool {
    nonce.len() == 32
        && nonce
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// What a TCP answer signs. Must match the account service (account/src/registry.rs).
pub fn signed_message(id: &str, nonce: &str, pk: Option<&str>) -> Vec<u8> {
    format!("funtidesk-identity-v1\n{id}\n{nonce}\n{}", pk.unwrap_or("")).into_bytes()
}

async fn registered_key(pm: &PeerMap, id: &str) -> Option<String> {
    let peer = pm.get(id).await?;
    let peer = peer.read().await;
    (peer.pk.len() == 32).then(|| base64::encode(&peer.pk))
}

/// One request line in, one answer line out; anything malformed gets no answer.
async fn serve<S>(stream: S, pm: PeerMap, sk: Option<sign::SecretKey>) -> ResultType<()>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Request {
        id: String,
        nonce: Option<String>,
    }
    let mut reader = BufReader::new(stream).take(MAX_REQUEST);
    let mut bytes = Vec::new();
    reader.read_until(b'\n', &mut bytes).await?;
    if bytes.last() != Some(&b'\n') {
        return Ok(());
    }
    let request: Request = serde_json::from_slice(&bytes)?;
    if !valid_id(&request.id) {
        return Ok(());
    }
    let pk = registered_key(&pm, &request.id).await;
    let reply = match (&sk, request.nonce) {
        // Unix socket: the reply format of ADR-010.
        (None, None) => serde_json::json!({ "pk": pk }),
        (Some(sk), Some(nonce)) if valid_nonce(&nonce) => {
            let message = signed_message(&request.id, &nonce, pk.as_deref());
            let sig = sign::sign_detached(&message, sk);
            serde_json::json!({ "pk": pk, "sig": base64::encode(sig.to_bytes()) })
        }
        _ => return Ok(()),
    };
    let mut response = serde_json::to_vec(&reply)?;
    response.push(b'\n');
    reader.into_inner().get_mut().write_all(&response).await?;
    Ok(())
}

#[cfg(unix)]
async fn listen_unix(pm: PeerMap, path: String) -> ResultType<()> {
    use std::{
        io::ErrorKind,
        os::unix::fs::{chown, FileTypeExt, PermissionsExt},
        path::Path,
    };
    use tokio::{
        net::{UnixListener, UnixStream},
        sync::Semaphore,
        time::{timeout, Duration},
    };
    let path = Path::new(&path);
    if !path.is_absolute() {
        hbb_common::bail!("socket path must be absolute");
    }
    let gid: u32 = std::env::var("FUNTI_ACCOUNT_IDENTITY_GID")
        .unwrap_or_else(|_| "10001".into())
        .parse()?;
    if let Ok(metadata) = std::fs::symlink_metadata(path) {
        if !metadata.file_type().is_socket() {
            hbb_common::bail!("unexpected socket path entry");
        }
        match UnixStream::connect(path).await {
            Ok(_) => hbb_common::bail!("socket already in use"),
            Err(error)
                if matches!(
                    error.kind(),
                    ErrorKind::ConnectionRefused | ErrorKind::NotFound
                ) =>
            {
                std::fs::remove_file(path)?
            }
            Err(error) => return Err(error.into()),
        }
    }
    let listener = UnixListener::bind(path)?;
    chown(path, None, Some(gid))?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o660))?;
    let permits = std::sync::Arc::new(Semaphore::new(PARALLEL));
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                log::warn!("FUNTIDESK: account identity resolver stopped");
                break;
            };
            let Ok(permit) = permits.clone().try_acquire_owned() else {
                continue;
            };
            let pm = pm.clone();
            tokio::spawn(async move {
                let _permit = permit;
                let _ = timeout(Duration::from_secs(3), serve(stream, pm, None)).await;
            });
        }
    });
    Ok(())
}

/// `FUNTI_ACCOUNT_IDENTITY_ALLOW`: the addresses of the account service, comma-separated.
fn allowlist() -> ResultType<Vec<std::net::IpAddr>> {
    let allow = std::env::var("FUNTI_ACCOUNT_IDENTITY_ALLOW").unwrap_or_default();
    let allow = allow
        .split(',')
        .map(str::trim)
        .filter(|ip| !ip.is_empty())
        .map(|ip| ip.parse::<std::net::IpAddr>().map(|ip| ip.to_canonical()))
        .collect::<Result<Vec<_>, _>>()?;
    if allow.is_empty() {
        hbb_common::bail!("FUNTI_ACCOUNT_IDENTITY_ALLOW is empty");
    }
    Ok(allow)
}

async fn listen_tcp(pm: PeerMap, sk: Option<sign::SecretKey>, addr: &str) -> ResultType<()> {
    use tokio::{
        net::TcpListener,
        sync::Semaphore,
        time::{timeout, Duration},
    };
    let Some(sk) = sk else {
        hbb_common::bail!("no server key to sign with");
    };
    let allow = allowlist()?;
    let listener = TcpListener::bind(addr).await?;
    log::info!("FUNTIDESK: account identity resolver on tcp {addr} for {allow:?}");
    let permits = std::sync::Arc::new(Semaphore::new(PARALLEL));
    tokio::spawn(async move {
        loop {
            let Ok((stream, peer)) = listener.accept().await else {
                log::warn!("FUNTIDESK: account identity resolver over TCP stopped");
                break;
            };
            if !allow.contains(&peer.ip().to_canonical()) {
                continue;
            }
            let Ok(permit) = permits.clone().try_acquire_owned() else {
                continue;
            };
            let pm = pm.clone();
            let sk = sk.clone();
            tokio::spawn(async move {
                let _permit = permit;
                let _ = timeout(Duration::from_secs(3), serve(stream, pm, Some(sk))).await;
            });
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonce_is_32_lowercase_hex_digits() {
        assert!(valid_nonce("0123456789abcdef0123456789abcdef"));
        assert!(!valid_nonce("0123456789ABCDEF0123456789abcdef"));
        assert!(!valid_nonce("0123456789abcdef"));
        assert!(!valid_nonce("0123456789abcdef0123456789abcdeg"));
    }

    #[test]
    fn signed_message_binds_id_nonce_and_key() {
        let n = "0123456789abcdef0123456789abcdef";
        assert_eq!(
            signed_message("id1", n, Some("pk")),
            b"funtidesk-identity-v1\nid1\n0123456789abcdef0123456789abcdef\npk".to_vec()
        );
    }
}
