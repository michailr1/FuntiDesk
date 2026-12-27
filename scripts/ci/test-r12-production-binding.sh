#!/usr/bin/env bash
set -euo pipefail
CFG="client/libs/hbb_common/src/config.rs"
COMMON="client/src/common.rs"
# ADR-028: the rendezvous servers are a fixed list, ru first.
grep -Fq 'pub const FUNTIDESK_RENDEZVOUS_SERVERS: &[&str] = &["ru.funti.cc", "desk.funti.cc"];' "$CFG"
grep -Fq 'pub const FUNTIDESK_RENDEZVOUS_SERVER: &str = FUNTIDESK_RENDEZVOUS_SERVERS[0];' "$CFG"
grep -Fq 'pub const RENDEZVOUS_SERVERS: &[&str] = FUNTIDESK_RENDEZVOUS_SERVERS;' "$CFG"
grep -Fq 'pub const FUNTIDESK_RELAY_SERVERS: &[&str] = &["ru.funti.cc", "desk.funti.cc"];' "$CFG"
grep -Fq 'pub const FUNTIDESK_SERVER_PUBLIC_KEY: &str = "2R3kWM1HR3BMoz3EB6KDmv5SjOKrDEVdrZXRcFWaDg4=";' "$CFG"
# ADR-028: the relay on ru.funti.cc checks the same server key as the client pins.
RU_RELAY="infra/funtidesk-ru/funtidesk-hbbr.service"
PINNED_KEY="$(sed -n 's/^pub const FUNTIDESK_SERVER_PUBLIC_KEY: &str = "\(.*\)";$/\1/p' "$CFG")"
grep -Fxq "ExecStart=/opt/funtidesk/bin/hbbr -k $PINNED_KEY" "$RU_RELAY" || {
  echo "ERROR: $RU_RELAY must run hbbr with the pinned server public key" >&2
  exit 1
}
RU_HBBS="infra/funtidesk-ru/funtidesk-hbbs.service"
grep -Fxq "ExecStartPre=/usr/bin/grep -Fqx $PINNED_KEY /opt/funtidesk/data/id_ed25519.pub" "$RU_HBBS" || {
  echo "ERROR: $RU_HBBS must refuse to start with any key but the pinned one" >&2
  exit 1
}
grep -Fxq 'ExecStartPre=/usr/bin/test -s /opt/funtidesk/data/id_ed25519' "$RU_HBBS"
grep -Fxq 'ExecStart=/opt/funtidesk/bin/hbbs -r ru.funti.cc:21117 -k _' "$RU_HBBS"
# ADR-028: the account service checks hbbs answers with the key the client pins.
grep -Fq 'pub const SERVER_PUBLIC_KEY: &str = "2R3kWM1HR3BMoz3EB6KDmv5SjOKrDEVdrZXRcFWaDg4=";' account/src/config.rs
grep -Fq 'format!("{FUNTIDESK_RENDEZVOUS_SERVER}:{RENDEZVOUS_PORT}")' "$CFG"
python3 - "$CFG" <<'PY2'
import re, sys
s = open(sys.argv[1], encoding="utf-8").read()
m = re.search(r"pub fn get_rendezvous_servers\(\) -> Vec<String> \{(.*?)\n    \}", s, re.S)
body = m.group(1) if m else ""
if "FUNTIDESK_RENDEZVOUS_SERVERS" not in body or "get_option" in body or "CONFIG" in body:
    raise SystemExit("ERROR: get_rendezvous_servers must return only the built-in list")
PY2
grep -Fq 'config::FUNTIDESK_SERVER_PUBLIC_KEY.to_owned()' "$COMMON"
grep -Fq 'get_rs_pk(config::FUNTIDESK_SERVER_PUBLIC_KEY)' "$COMMON"
grep -Fq 'get_rs_pk(config::FUNTIDESK_SERVER_PUBLIC_KEY)' client/src/client.rs
if grep -Fq 'let trust_key = if key.is_empty()' client/src/client.rs; then
  echo "ERROR: peer handshake still accepts caller-provided trust key override" >&2
  exit 1
fi
# ADR-028: every relay a peer or the rendezvous server names goes through the built-in list.
grep -Fq 'relay_server = crate::funti_relays::choose(' client/src/client.rs
grep -Fq 'let Some(peer_relay) = crate::funti_relays::listed(' client/src/client.rs
grep -Fq 'crate::funti_relays::try_order(&relay_server, config::FUNTIDESK_RELAY_SERVERS, RELAY_PORT)' client/src/client.rs
grep -Fq 'let Some(relay_server) = crate::funti_relays::listed(' client/src/rendezvous_mediator.rs
grep -Fq 'crate::funti_relays::choose(' client/src/rendezvous_mediator.rs
# ADR-028: online state is asked of every server (a computer may be on only some).
grep -Fq '.map(|server| query_online_states_on(server, ids, timeout))' client/src/client.rs
if grep -Fq 'relay_server_rr = rr.relay_server' client/src/client.rs; then
  echo "ERROR: WebRTC fallback relay is taken from the peer without the relay list" >&2
  exit 1
fi
if grep -Fq 'Config::get_option("relay-server")' client/src/rendezvous_mediator.rs; then
  echo "ERROR: incoming relay path still consults mutable relay-server config" >&2
  exit 1
fi
python3 - <<'PY'
from pathlib import Path
for p in [Path("client/src/rendezvous_mediator.rs"), Path("client/src/common.rs")]:
    s=p.read_text(encoding="utf-8")
    if '"rendezvous-servers".to_owned()' in s and "Config::set_option" in s:
        # Narrow to exact legacy persistence form rather than rejecting unrelated tests/constants.
        if 'Config::set_option(\n                    "rendezvous-servers".to_owned()' in s:
            raise SystemExit(f"ERROR: {p} still persists server-provided rendezvous endpoints")
print("R12_SERVER_LIST_PERSISTENCE_TEST_OK=true")
PY
if grep -Fq 'rs-ny.rustdesk.com' "$CFG"; then
  echo "ERROR: upstream rendezvous fallback remains in production config" >&2
  exit 1
fi
if grep -Fq 'OeVuKk5nlHiXp+APNn0Y3pC1Iwpwn44JGqrQCsWqmBw=' "$CFG"; then
  echo "ERROR: upstream rendezvous public key remains in production config" >&2
  exit 1
fi
echo "R12_BINDING_TEST_OK=true"
