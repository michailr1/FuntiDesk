use anyhow::{bail, Result};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

#[async_trait]
pub trait KeyRegistry: Send + Sync {
    async fn key(&self, id: &str) -> Result<Option<[u8; 32]>>;
}

pub struct UnixRegistry(pub PathBuf);

#[async_trait]
impl KeyRegistry for UnixRegistry {
    async fn key(&self, id: &str) -> Result<Option<[u8; 32]>> {
        if !crate::crypto::valid_id(id) {
            bail!("invalid ID");
        }
        #[cfg(unix)]
        {
            tokio::time::timeout(std::time::Duration::from_secs(3), async {
                #[derive(Serialize)]
                struct Request<'a> {
                    id: &'a str,
                }
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Reply {
                    pk: Option<String>,
                }
                let stream = tokio::net::UnixStream::connect(&self.0).await?;
                let mut stream = BufReader::new(stream);
                let mut message = serde_json::to_vec(&Request { id })?;
                message.push(b'\n');
                stream.get_mut().write_all(&message).await?;
                let mut response = Vec::new();
                use tokio::io::AsyncReadExt;
                stream.take(256).read_until(b'\n', &mut response).await?;
                if response.last() != Some(&b'\n') {
                    bail!("invalid registry response");
                }
                let reply: Reply = serde_json::from_slice(&response)?;
                reply
                    .pk
                    .map(|pk| crate::crypto::public_key(&pk))
                    .transpose()
            })
            .await?
        }
        #[cfg(not(unix))]
        bail!("account service requires a Unix registry socket")
    }
}

/// FUNTIDESK (ADR-028): hbbs on another host. Each answer must carry the
/// FuntiDesk server's signature over the ID, a fresh nonce and the key, so the
/// network path can neither forge nor replay it. Must match the server
/// (server/src/funti_account_identity.rs).
pub struct TcpRegistry {
    addr: String,
    server_key: String,
}

impl TcpRegistry {
    pub fn new(addr: String) -> Self {
        Self::with_server_key(addr, crate::config::SERVER_PUBLIC_KEY.to_owned())
    }

    pub fn with_server_key(addr: String, server_key: String) -> Self {
        Self { addr, server_key }
    }
}

pub fn signed_message(id: &str, nonce: &str, pk: Option<&str>) -> Vec<u8> {
    format!("funtidesk-identity-v1\n{id}\n{nonce}\n{}", pk.unwrap_or("")).into_bytes()
}

#[async_trait]
impl KeyRegistry for TcpRegistry {
    async fn key(&self, id: &str) -> Result<Option<[u8; 32]>> {
        use rand::RngCore;
        use tokio::io::AsyncReadExt;
        if !crate::crypto::valid_id(id) {
            bail!("invalid ID");
        }
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            #[derive(Serialize)]
            struct Request<'a> {
                id: &'a str,
                nonce: &'a str,
            }
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Reply {
                pk: Option<String>,
                sig: String,
            }
            let mut nonce = [0u8; 16];
            rand::rngs::OsRng.fill_bytes(&mut nonce);
            let nonce = hex::encode(nonce);
            let stream = tokio::net::TcpStream::connect(&self.addr).await?;
            let mut stream = BufReader::new(stream);
            let mut message = serde_json::to_vec(&Request { id, nonce: &nonce })?;
            message.push(b'\n');
            stream.get_mut().write_all(&message).await?;
            let mut response = Vec::new();
            stream.take(512).read_until(b'\n', &mut response).await?;
            if response.last() != Some(&b'\n') {
                bail!("invalid registry response");
            }
            let reply: Reply = serde_json::from_slice(&response)?;
            let signed = signed_message(id, &nonce, reply.pk.as_deref());
            if !crate::crypto::signature(&self.server_key, &signed, &reply.sig) {
                bail!("registry answer is not signed by the FuntiDesk server");
            }
            reply
                .pk
                .map(|pk| crate::crypto::public_key(&pk))
                .transpose()
        })
        .await?
    }
}
