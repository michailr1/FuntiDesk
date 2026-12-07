//! FUNTIDESK (ADR-029): connection to a known computer by its address, with
//! no rendezvous server.
//!
//! The rendezvous server signs "this ID has this key" with the private half
//! of the key every client pins. That record can be checked again later
//! without the server, so after each normal session the controller keeps it
//! and a direct connection verifies the computer against it exactly as a
//! normal session does. A computer never seen through the server, or one
//! whose key changed since, is refused.
//!
//! On the computer that is connected to, the direct listener accepts only
//! this machine, the local network and Tailscale unless the person allows
//! connections from the internet; login (password or family) is unchanged.

pub mod rules;

use hbb_common::{config::Config, log};
use std::sync::Mutex;

pub use rules::source_allowed;

/// Allows direct connections from any address, not only local ones. The
/// `allow-` prefix makes an unset value mean "no" in `option2bool`, both
/// here and in Flutter; any other name would read as "yes".
pub const OPTION_PUBLIC: &str = "allow-funti-direct-public";

/// Peer option: the last address a direct connection to this computer used.
pub const OPTION_ADDRESS: &str = "funti-direct-address";

/// Shown when a bare address is typed (no ID to check the computer against).
pub const NEED_ID: &str = "funti-direct-need-id";
/// Shown when this computer has no saved key for that ID.
pub const NO_KEY: &str = "funti-direct-no-key";

lazy_static::lazy_static! {
    static ref LOCK: Mutex<()> = Mutex::new(());
}

fn path() -> std::path::PathBuf {
    Config::path("funti_direct_keys.json")
}

/// After a verified session through the rendezvous server.
pub fn remember(id: &str, signed_id_pk: &[u8]) {
    let _guard = LOCK.lock().unwrap();
    let path = path();
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let Some(next) = rules::with_key(&text, id, &crate::encode64(signed_id_pk)) else {
        return;
    };
    let tmp = path.with_extension("json.tmp");
    let res = std::fs::write(&tmp, next).and_then(|_| std::fs::rename(&tmp, &path));
    if let Err(err) = res {
        log::warn!("FuntiDesk: could not save the key of {id}: {err}");
    }
}

/// The saved signed record of `id`, if any.
pub fn recall(id: &str) -> Option<Vec<u8>> {
    let _guard = LOCK.lock().unwrap();
    let text = std::fs::read_to_string(path()).ok()?;
    crate::decode64(rules::parse_keys(&text).get(id)?).ok()
}

/// Whether the direct listener accepts `ip` now.
pub fn accepts(ip: std::net::IpAddr) -> bool {
    source_allowed(ip, Config::get_bool_option(OPTION_PUBLIC))
}
