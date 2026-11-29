// FUNTIDESK (ADR-028): which of our relays a connection uses.
//
// The relays are built into the client (`config::FUNTIDESK_RELAY_SERVERS`).
// A relay named by the rendezvous server or by the peer is used only if it is
// one of them; nothing from settings or the network adds a relay (R-12).
// std only, so its tests run on a plain CI runner (scripts/ci/test-funti-rust.sh).

/// The listed relay `named` refers to: `host` or `host:port`, case-insensitive,
/// with `port` as the only port allowed.
pub fn listed(named: &str, relays: &[&str], port: i32) -> Option<String> {
    let named = named.trim();
    let (host, named_port) = match named.rsplit_once(':') {
        Some((host, p)) => (host, p.parse::<i32>().ok()?),
        None => (named, port),
    };
    if host.is_empty() || named_port != port {
        return None;
    }
    relays
        .iter()
        .find(|relay| relay.eq_ignore_ascii_case(host))
        .map(|relay| (*relay).to_owned())
}

/// The relay to use when `named` is a suggestion: itself if listed, otherwise
/// the first listed relay.
pub fn choose(named: &str, relays: &[&str], port: i32) -> String {
    listed(named, relays, port).unwrap_or_else(|| relays.first().copied().unwrap_or("").to_owned())
}

/// The order in which a controller tries relays: `first`, then the other
/// listed relays in their order, each once.
pub fn try_order(first: &str, relays: &[&str], port: i32) -> Vec<String> {
    let mut order = vec![choose(first, relays, port)];
    for relay in relays {
        if !order.iter().any(|r| r == relay) {
            order.push((*relay).to_owned());
        }
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELAYS: &[&str] = &["ru.funti.cc", "desk.funti.cc"];
    const PORT: i32 = 21117;

    #[test]
    fn only_listed_relays_on_the_relay_port() {
        assert_eq!(listed("desk.funti.cc", RELAYS, PORT).as_deref(), Some("desk.funti.cc"));
        assert_eq!(listed("desk.funti.cc:21117", RELAYS, PORT).as_deref(), Some("desk.funti.cc"));
        assert_eq!(listed(" RU.funti.cc:21117 ", RELAYS, PORT).as_deref(), Some("ru.funti.cc"));
        assert_eq!(listed("desk.funti.cc:21118", RELAYS, PORT), None);
        assert_eq!(listed("desk.funti.cc:x", RELAYS, PORT), None);
        assert_eq!(listed("evil.example:21117", RELAYS, PORT), None);
        assert_eq!(listed("funti.cc", RELAYS, PORT), None);
        assert_eq!(listed("10.0.0.5", RELAYS, PORT), None);
        assert_eq!(listed("", RELAYS, PORT), None);
        assert_eq!(listed(":21117", RELAYS, PORT), None);
    }

    #[test]
    fn unknown_suggestion_falls_back_to_the_first_relay() {
        assert_eq!(choose("desk.funti.cc:21117", RELAYS, PORT), "desk.funti.cc");
        assert_eq!(choose("", RELAYS, PORT), "ru.funti.cc");
        assert_eq!(choose("evil.example:21117", RELAYS, PORT), "ru.funti.cc");
        assert_eq!(choose("anything", &[], PORT), "");
    }

    #[test]
    fn suggested_relay_first_then_the_rest_once() {
        assert_eq!(try_order("desk.funti.cc:21117", RELAYS, PORT), ["desk.funti.cc", "ru.funti.cc"]);
        assert_eq!(try_order("ru.funti.cc", RELAYS, PORT), ["ru.funti.cc", "desk.funti.cc"]);
        assert_eq!(try_order("evil.example", RELAYS, PORT), ["ru.funti.cc", "desk.funti.cc"]);
    }
}
