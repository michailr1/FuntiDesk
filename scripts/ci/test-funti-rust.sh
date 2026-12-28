#!/usr/bin/env bash
# FuntiDesk client modules that need only std and serde_json (the connection
# journal store, ADR-020; the wake device list, ADR-021): built and tested on
# their own — the whole client does not build on a plain CI runner.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/src"
cat > "$work/Cargo.toml" <<TOML
[package]
name = "funti-client-parts"
version = "0.0.0"
edition = "2021"
[dependencies]
serde_json = "1.0"
sha2 = "=0.10.8"
zip = { version = "=0.6.6", default-features = false, features = ["deflate"] }
TOML
cat > "$work/src/lib.rs" <<RS
#[path = "$root/client/src/platform/windows/monitor_package.rs"] pub mod monitor_package;
#[path = "$root/client/src/funti_zip/index.rs"] pub mod zip_index;
#[path = "$root/client/src/funti_journal/store.rs"] pub mod journal_store;
#[path = "$root/client/src/funti_wake/devices.rs"] pub mod wake_devices;
#[path = "$root/client/src/funti_admin/rules.rs"] pub mod admin_rules;
#[path = "$root/client/src/funti_admin/autostart_rules.rs"] pub mod autostart_rules;
#[path = "$root/client/src/funti_admin/folders.rs"] pub mod folders;
#[path = "$root/client/src/funti_logs/select.rs"] pub mod logs_select;
#[path = "$root/client/src/funti_admin/history_rules.rs"] pub mod history_rules;
#[path = "$root/client/src/funti_admin/eventlog_rules.rs"] pub mod eventlog_rules;
#[path = "$root/client/src/funti_admin/screen_rules.rs"] pub mod screen_rules;
#[path = "$root/client/src/funti_admin/attention_rules.rs"] pub mod attention_rules;
#[path = "$root/client/src/funti_admin/run_rules.rs"] pub mod run_rules;
#[path = "$root/client/src/funti_admin/programs_rules.rs"] pub mod programs_rules;
#[path = "$root/client/src/funti_admin/storage_rules.rs"] pub mod storage_rules;
#[path = "$root/client/src/funti_relays.rs"] pub mod relays;
#[path = "$root/client/src/funti_direct/rules.rs"] pub mod direct_rules;
#[cfg(test)]
#[path = "$root/client/src/server/connection/funti_video.rs"] pub mod funti_video;
#[cfg(test)]
#[path = "$root/client/src/server/video_service/funti_gpu.rs"] pub mod funti_gpu;
RS
cargo test --manifest-path "$work/Cargo.toml"
