//! Which address a client is counted under (review #68 round 2, M1):
//! `X-Forwarded-For` only from a proxy on a private network, and an IPv6
//! client by its /64.

use axum::http::HeaderMap;
use orcnotes_sync_server::{client_ip, rate_key};
use std::net::{IpAddr, SocketAddr};

const CLAIMED: &str = "198.51.100.9";

fn forwarded(value: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert("x-forwarded-for", value.parse().expect("a header value"));
    headers
}

fn peer(ip: &str) -> SocketAddr {
    SocketAddr::new(ip.parse().expect("an IP"), 40000)
}

mod given_a_trusted_proxy_setting {
    use super::*;

    #[test]
    fn when_a_public_client_sends_x_forwarded_for_then_its_own_address_counts() {
        let ip = client_ip(true, &forwarded(CLAIMED), peer("203.0.113.5"));

        assert_eq!(ip, "203.0.113.5".parse::<IpAddr>().expect("an IP"));
    }

    #[test]
    fn when_a_proxy_on_dockers_network_forwards_then_the_address_it_added_counts() {
        let ip = client_ip(
            true,
            &forwarded(&format!("192.0.2.1, {CLAIMED}")),
            peer("172.18.0.2"),
        );

        assert_eq!(ip, CLAIMED.parse::<IpAddr>().expect("an IP"));
    }

    #[test]
    fn when_a_proxy_on_ipv6_unique_local_forwards_then_the_address_it_added_counts() {
        let ip = client_ip(true, &forwarded(CLAIMED), peer("fd00::2"));

        assert_eq!(ip, CLAIMED.parse::<IpAddr>().expect("an IP"));
    }
}

mod given_no_trusted_proxy {
    use super::*;

    #[test]
    fn when_a_private_peer_sends_x_forwarded_for_then_the_peer_counts() {
        let ip = client_ip(false, &forwarded(CLAIMED), peer("172.18.0.2"));

        assert_eq!(ip, "172.18.0.2".parse::<IpAddr>().expect("an IP"));
    }
}

mod given_client_addresses {
    use super::*;

    #[test]
    fn when_two_ipv6_addresses_share_a_64_then_they_share_a_rate_key() {
        let a = rate_key("2001:db8:1:2::1".parse().expect("an IP"));
        let b = rate_key("2001:db8:1:2:ffff:ffff:ffff:ffff".parse().expect("an IP"));

        assert_eq!(a, b);
    }

    #[test]
    fn when_two_ipv6_addresses_are_in_different_64s_then_their_rate_keys_differ() {
        let a = rate_key("2001:db8:1:2::1".parse().expect("an IP"));
        let b = rate_key("2001:db8:1:3::1".parse().expect("an IP"));

        assert_ne!(a, b);
    }

    #[test]
    fn when_the_address_is_ipv4_then_it_is_its_own_rate_key() {
        assert_eq!(rate_key(CLAIMED.parse().expect("an IP")), CLAIMED);
    }
}

mod given_a_limiter_that_remembers_three_keys {
    use orcnotes_sync_server::limits::{Limiter, SIGN_INS};
    use time::OffsetDateTime;

    #[test]
    fn when_five_addresses_spend_then_it_still_remembers_at_most_three() {
        let limiter = Limiter::with_max_keys(SIGN_INS, 3);
        let now = OffsetDateTime::now_utc();

        for n in 1..=5 {
            let _ = limiter.check(&format!("192.0.2.{n}"), now);
        }

        assert!(limiter.keys() <= 3);
    }
}

mod given_a_limiter_at_its_cap_holding_one_spent_address {
    use orcnotes_sync_server::limits::{Limiter, SIGN_INS};
    use time::OffsetDateTime;

    const SPENT: &str = "192.0.2.1";

    fn setup() -> (Limiter, OffsetDateTime) {
        let limiter = Limiter::with_max_keys(SIGN_INS, 4);
        let now = OffsetDateTime::now_utc();
        while limiter.check(SPENT, now).is_ok() {}
        for n in 2..=4 {
            let _ = limiter.check(&format!("192.0.2.{n}"), now);
        }
        (limiter, now)
    }

    #[test]
    fn when_a_new_address_makes_it_evict_then_the_spent_address_stays_spent() {
        let (limiter, now) = setup();
        let _ = limiter.check("192.0.2.5", now);

        assert!(limiter.check(SPENT, now).is_err());
    }
}
