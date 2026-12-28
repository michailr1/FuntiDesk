//! FUNTIDESK (ADR-029): pure rules of direct connection by address; std and
//! serde_json only, so `scripts/ci/test-funti-rust.sh` tests them alone.

use std::collections::BTreeMap;
use std::net::IpAddr;

/// Addresses a direct connection may come from without the "from the
/// internet" option: this machine, the local network and Tailscale.
pub fn source_allowed(ip: IpAddr, public: bool) -> bool {
    if public {
        return true;
    }
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                // 100.64.0.0/10: Tailscale (and carrier-grade NAT).
                || (o[0] == 100 && (o[1] & 0xc0) == 64)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return source_allowed(IpAddr::V4(v4), false);
            }
            let s = v6.segments();
            v6.is_loopback()
                // fc00::/7 unique local (Tailscale uses fd7a:115c:a1e0::/48).
                || (s[0] & 0xfe00) == 0xfc00
                // fe80::/10 link local.
                || (s[0] & 0xffc0) == 0xfe80
        }
    }
}

/// FUNTIDESK: only retry a previously verified numeric LAN or Tailscale
/// address. Explicit ID@address still supports DNS and public addresses.
pub fn saved_endpoint(address: &str, default_port: u16) -> Option<std::net::SocketAddr> {
    use std::net::SocketAddr;
    let endpoint = address.parse::<SocketAddr>().ok().or_else(|| {
        address.parse::<IpAddr>().ok().map(|ip| SocketAddr::new(ip, default_port))
    })?;
    let ip = match endpoint.ip() {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(endpoint.ip()),
        v4 => v4,
    };
    (endpoint.port() != 0 && !ip.is_loopback() && source_allowed(ip, false))
        .then_some(endpoint)
}

/// The saved keys: peer ID -> the rendezvous server's signed record of that
/// peer's key (base64). Kept as JSON; anything unreadable counts as empty.
pub fn parse_keys(text: &str) -> BTreeMap<String, String> {
    serde_json::from_str::<BTreeMap<String, String>>(text).unwrap_or_default()
}

/// The text to save after `id` got `record`, or `None` when nothing changes.
pub fn with_key(text: &str, id: &str, record: &str) -> Option<String> {
    let mut keys = parse_keys(text);
    if keys.get(id).map(String::as_str) == Some(record) {
        return None;
    }
    keys.insert(id.to_owned(), record.to_owned());
    serde_json::to_string(&keys).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn local_and_tailscale_sources_only_by_default() {
        for allowed in [
            "127.0.0.1",
            "192.168.0.218",
            "10.1.2.3",
            "172.16.0.1",
            "172.31.255.255",
            "169.254.1.1",
            "100.64.0.1",
            "100.71.185.105",
            "100.127.255.255",
            "::1",
            "fd7a:115c:a1e0::e131:b96a",
            "fe80::1",
            "::ffff:192.168.1.5",
        ] {
            assert!(source_allowed(ip(allowed), false), "{allowed}");
        }
        for refused in [
            "8.8.8.8",
            "173.249.194.12",
            "172.32.0.1",
            "100.63.255.255",
            "100.128.0.1",
            "2a00:1450::1",
            "::ffff:8.8.8.8",
        ] {
            assert!(!source_allowed(ip(refused), false), "{refused}");
            assert!(source_allowed(ip(refused), true), "{refused}");
        }
    }

    #[test]
    fn cached_routes_are_local_numeric_and_preserve_explicit_ports() {
        for (addr, expected) in [
            ("192.168.1.4", "192.168.1.4:21118"),
            ("100.65.1.1:23456", "100.65.1.1:23456"),
            ("fd7a::10", "[fd7a::10]:21118"),
            ("[fd7a::10]:22111", "[fd7a::10]:22111"),
        ] {
            assert_eq!(saved_endpoint(addr, 21118).unwrap().to_string(), expected);
        }
        for addr in ["", "pc.local", "example.org:21118", "127.0.0.1", "::1",
                     "::ffff:127.0.0.1", "10.1.2.3:0", "100.128.0.1", "8.8.8.8:21118"] {
            assert!(saved_endpoint(addr, 21118).is_none(), "{addr}");
        }
    }

    #[test]
    fn keys_are_replaced_and_unchanged_keys_not_rewritten() {
        let first = with_key("", "123", "AAA").unwrap();
        assert_eq!(parse_keys(&first).get("123").unwrap(), "AAA");
        assert_eq!(with_key(&first, "123", "AAA"), None);
        let second = with_key(&first, "123", "BBB").unwrap();
        assert_eq!(parse_keys(&second).get("123").unwrap(), "BBB");
        let third = with_key(&second, "456", "CCC").unwrap();
        assert_eq!(parse_keys(&third).len(), 2);
        assert!(parse_keys("not json").is_empty());
    }
}
