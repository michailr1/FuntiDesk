#!/usr/bin/env bash
set -euo pipefail
CLIENT="client/src/client.rs"
SERVER="client/src/server.rs"

if grep -Fq 'fall back to non-secure' "$CLIENT"; then
  echo "ERROR: client plaintext fallback remains" >&2
  exit 1
fi
if grep -Fq 'return Ok(option_pk);' "$CLIENT"; then
  echo "ERROR: client still returns success from failed secure handshake" >&2
  exit 1
fi

grep -Fq 'rendezvous server did not provide a signed peer key' "$CLIENT"
grep -Fq 'signed peer id mismatch' "$CLIENT"
grep -Fq 'empty encryption material' "$CLIENT"
grep -Fq 'insecure relay session rejected by FuntiDesk policy' "$CLIENT"
if grep -Fq '!signed_id_pk.is_empty()' "$CLIENT"; then
  echo "ERROR: relay secure flag still depends on presence of signed peer key" >&2
  exit 1
fi
grep -Fq 'insecure session rejected by FuntiDesk policy' "$SERVER"
grep -Fq 'empty or invalid peer asymmetric key' "$SERVER"
grep -Fq 'empty peer symmetric key' "$SERVER"

# ADR-029: a direct connection by address takes the same signed, encrypted
# handshake: the controller verifies the computer by its saved server-signed
# key, a bare address is refused, and the listener never asks for plaintext.
grep -Fq 'bail!(crate::funti_direct::NEED_ID);' "$CLIENT"
grep -Fq 'let Some(signed_id_pk) = crate::funti_direct::recall(peer) else {' "$CLIENT"
grep -Fq 'let pk = Self::secure_connection(peer, signed_id_pk, key, &mut conn).await?;' "$CLIENT"
python3 - client/src/rendezvous_mediator.rs <<'PY'
import re, sys
s = open(sys.argv[1], encoding="utf-8").read()
m = re.search(r"async fn direct_server\(.*?\n}\n", s, re.S)
body = m.group(0) if m else ""
call = re.search(r"create_tcp_connection\((.*?)\.await", body, re.S)
lines = [l.split("//")[0].strip() for l in call.group(1).splitlines()] if call else []
if "true," not in lines or "false," in lines:
    raise SystemExit("ERROR: direct listener must request the secure handshake")
if "crate::funti_direct::accepts(addr.ip())" not in body:
    raise SystemExit("ERROR: direct listener must filter source addresses (ADR-029)")
d = open("client/src/funti_direct.rs", encoding="utf-8").read()
# option2bool reads an unset option as "yes" unless its name starts with allow-.
if 'pub const OPTION_PUBLIC: &str = "allow-' not in d:
    raise SystemExit("ERROR: the public direct access option must default to off (allow- prefix)")
PY

echo "R10_FAIL_CLOSED_TEST_OK=true"
