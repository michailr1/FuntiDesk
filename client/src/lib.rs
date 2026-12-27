#[cfg(any(test, not(target_os = "linux")))]
mod audio_resampler;
mod keyboard;
/// cbindgen:ignore
pub mod platform;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use platform::{
    clip_cursor, get_cursor, get_cursor_data, get_cursor_pos, get_focused_display,
    set_cursor_pos, start_os_service,
};
#[cfg(not(any(target_os = "ios")))]
/// cbindgen:ignore
mod server;
#[cfg(not(any(target_os = "ios")))]
pub use self::server::*;
mod client;
mod lan;
#[cfg(not(any(target_os = "ios")))]
mod rendezvous_mediator;
#[cfg(not(any(target_os = "ios")))]
pub use self::rendezvous_mediator::*;
/// cbindgen:ignore
pub mod common;
/// cbindgen:ignore
/// FUNTIDESK (ADR-006): family access.
pub mod funti_family;
// FUNTIDESK (ADR-028): which of our relays a connection uses.
pub mod funti_relays;
// FUNTIDESK (ADR-029): direct connection to a known computer by address.
pub mod funti_direct;
/// cbindgen:ignore
/// FUNTIDESK (ADR-009/010): own account, independent of the upstream API.
pub mod funti_account;
#[cfg(windows)]
mod funti_account_protocol;
/// cbindgen:ignore
/// FUNTIDESK (ADR-005): incoming call ring.
pub mod funti_ring;
/// cbindgen:ignore
/// FUNTIDESK (ADR-007): update from the FuntiDesk release.
#[cfg(windows)]
pub mod funti_update;
// FUNTIDESK: re-test the NAT after a network change (former MIK-16).
#[cfg(windows)]
mod funti_network;
// FUNTIDESK: one-time separation from a RustDesk on the same machine.
#[cfg(any(windows, target_os = "linux"))]
mod funti_separation;
// FUNTIDESK (ADR-018): the owner's signature on a release.
#[cfg_attr(not(windows), allow(dead_code))]
mod funti_release_sig;
// FUNTIDESK: paste files from the clipboard in the file transfer window.
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod funti_clipboard_files;
// FUNTIDESK (ADR-017): picture previews in the file transfer window.
#[cfg(not(target_os = "ios"))]
mod funti_thumbnail;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod funti_zip;
// FUNTIDESK (ADR-024): service connections of the administrator's workplace.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod funti_service;
// FUNTIDESK (ADR-023): state and processes of this computer for a session.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod funti_admin;
// FUNTIDESK (ADR-021): wake a device in this computer's local network.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod funti_wake;
// FUNTIDESK: the program's log as one archive, here or from the workplace.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod funti_logs;
// FUNTIDESK (ADR-020): local journal of incoming connections.
#[cfg(not(target_os = "ios"))]
pub mod funti_journal;
#[cfg(not(any(target_os = "ios")))]
pub mod ipc;
#[cfg(not(any(
    target_os = "android",
    target_os = "ios",
    feature = "flutter"
)))]
pub mod ui;
pub(crate) mod update_metadata;
pub(crate) mod update_hash;
#[cfg(target_os = "macos")]
mod manual_update;
mod version;
pub use version::*;
#[cfg(any(target_os = "android", target_os = "ios", feature = "flutter"))]
mod bridge_generated;
#[cfg(any(target_os = "android", target_os = "ios", feature = "flutter"))]
pub mod flutter;
#[cfg(any(target_os = "android", target_os = "ios", feature = "flutter"))]
pub mod flutter_ffi;
use common::*;
mod auth_2fa;
mod trusted_devices;
#[cfg(not(target_os = "ios"))]
mod clipboard;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod core_main;
mod custom_server;
mod lang;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod port_forward;
mod port_forward_mux;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod tray;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod whiteboard;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod updater;

mod ui_cm_interface;
mod ui_interface;
mod ui_session_interface;

mod hbbs_http;

#[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
pub mod clipboard_file;

pub mod privacy_mode;

#[cfg(windows)]
pub mod virtual_display_manager;

mod kcp_stream;
