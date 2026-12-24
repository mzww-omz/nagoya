//! Trusted reverse-proxy configuration for client IP extraction.
//!
//! Behind a reverse proxy (Caddy, nginx, Cloudflare), the direct peer
//! address is the proxy's — not the client's. Forwarding headers
//! (`X-Forwarded-For`, `X-Real-IP`) are only honored when the direct peer
//! is a configured trusted proxy; otherwise they are ignored entirely so
//! clients cannot spoof their IP to evade rate limits or bans (v0.9.0
//! hardening).
//!
//! The operator declares trusted proxy ranges with `NAGOYA_TRUSTED_PROXIES`
//! (comma-separated IPs or CIDR ranges, e.g. `127.0.0.1,10.0.0.0/8`).
//! When unset, no proxy is trusted and the direct peer address is always
//! authoritative.

use std::net::IpAddr;

/// A set of trusted reverse-proxy addresses/ranges.
///
/// When the direct peer address falls inside one of these ranges,
/// forwarding headers are honored (walking `X-Forwarded-For` from the
/// right, skipping trusted hops, returning the first untrusted address).
/// When the peer is not trusted, forwarding headers are ignored.
#[derive(Debug, Clone, Default)]
pub struct TrustedProxies {
    ranges: Vec<IpRange>,
}

/// A single IP or CIDR range.
#[derive(Debug, Clone, Copy)]
enum IpRange {
    V4 { network: u32, prefix: u8 },
    V6 { network: u128, prefix: u8 },
}

impl IpRange {
    fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        if s.is_empty() {
            return None;
        }
        if let Some((addr, prefix)) = s.split_once('/') {
            let ip: IpAddr = addr.trim().parse().ok()?;
            let prefix: u8 = prefix.trim().parse().ok()?;
            match ip {
                IpAddr::V4(v4) => {
                    if prefix > 32 {
                        return None;
                    }
                    let bits = u32::from(v4);
                    let mask = if prefix == 0 {
                        0
                    } else {
                        u32::MAX << (32 - prefix)
                    };
                    Some(Self::V4 {
                        network: bits & mask,
                        prefix,
                    })
                }
                IpAddr::V6(v6) => {
                    if prefix > 128 {
                        return None;
                    }
                    let bits = u128::from(v6);
                    let mask = if prefix == 0 {
                        0
                    } else {
                        u128::MAX << (128 - prefix)
                    };
                    Some(Self::V6 {
                        network: bits & mask,
                        prefix,
                    })
                }
            }
        } else {
            let ip: IpAddr = s.parse().ok()?;
            match ip {
                IpAddr::V4(v4) => Some(Self::V4 {
                    network: u32::from(v4),
                    prefix: 32,
                }),
                IpAddr::V6(v6) => Some(Self::V6 {
                    network: u128::from(v6),
                    prefix: 128,
                }),
            }
        }
    }

    fn contains(&self, ip: IpAddr) -> bool {
        match (self, ip) {
            (Self::V4 { network, prefix }, IpAddr::V4(v4)) => {
                let bits = u32::from(v4);
                let mask = if *prefix == 0 {
                    0
                } else {
                    u32::MAX << (32 - prefix)
                };
                bits & mask == *network
            }
            (Self::V6 { network, prefix }, IpAddr::V6(v6)) => {
                let bits = u128::from(v6);
                let mask = if *prefix == 0 {
                    0
                } else {
                    u128::MAX << (128 - prefix)
                };
                bits & mask == *network
            }
            _ => false,
        }
    }
}

impl TrustedProxies {
    /// Parse a comma-separated list of IPs/CIDR ranges.
    ///
    /// Returns `Err` with the offending entry when any entry is malformed,
    /// so operators get a fail-fast startup error instead of a silently
    /// wrong trust configuration.
    pub fn parse(list: &str) -> Result<Self, TrustedProxyConfigError> {
        let mut ranges = Vec::new();
        for entry in list.split(',') {
            let entry = entry.trim();
            if entry.is_empty() {
                continue;
            }
            match IpRange::parse(entry) {
                Some(range) => ranges.push(range),
                None => {
                    return Err(TrustedProxyConfigError {
                        entry: entry.to_owned(),
                    })
                }
            }
        }
        Ok(Self { ranges })
    }

    /// True when no proxies are trusted (forwarding headers always ignored).
    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// Whether the given peer address is a trusted proxy.
    pub fn is_trusted(&self, peer: IpAddr) -> bool {
        self.ranges.iter().any(|r| r.contains(peer))
    }

    /// Resolve the real client IP given the direct peer address and the
    /// `X-Forwarded-For` header value (if any).
    ///
    /// - Peer not trusted → peer address (forwarding headers ignored).
    /// - Peer trusted, no header → peer address.
    /// - Peer trusted, header present → walk the chain from the right,
    ///   skipping trusted hops; the first untrusted address is the client.
    ///   If every hop is trusted, the leftmost entry is returned.
    pub fn resolve_client_ip(&self, peer: IpAddr, x_forwarded_for: Option<&str>) -> IpAddr {
        if !self.is_trusted(peer) {
            return peer;
        }
        let Some(header) = x_forwarded_for else {
            return peer;
        };
        // Parse the chain; any malformed entry invalidates the whole
        // header (fail closed: fall back to the peer rather than
        // trusting a partially-parsed chain — v0.9.1 hardening; the
        // previous filter_map silently dropped malformed entries and
        // kept walking, contradicting this contract).
        let mut chain: Vec<IpAddr> = Vec::new();
        for part in header.split(',') {
            match part.trim().parse() {
                Ok(addr) => chain.push(addr),
                Err(_) => return peer,
            }
        }
        if chain.is_empty() {
            return peer;
        }
        // Walk from rightmost (closest to us) to leftmost (original client).
        for addr in chain.iter().rev() {
            if !self.is_trusted(*addr) {
                return *addr;
            }
        }
        // All hops trusted — return the leftmost (original client claim).
        chain[0]
    }
}

/// A malformed trusted-proxy configuration entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustedProxyConfigError {
    /// The entry that failed to parse.
    pub entry: String,
}

impl std::fmt::Display for TrustedProxyConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "invalid trusted proxy entry {:?}: expected an IP address or CIDR range (e.g. 127.0.0.1, 10.0.0.0/8, ::1)",
            self.entry
        )
    }
}

impl std::error::Error for TrustedProxyConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn empty_config_trusts_nothing() {
        let tp = TrustedProxies::default();
        assert!(tp.is_empty());
        assert!(!tp.is_trusted(ip("127.0.0.1")));
        // Forwarding headers ignored when peer is not trusted.
        assert_eq!(
            tp.resolve_client_ip(ip("203.0.113.5"), Some("1.2.3.4")),
            ip("203.0.113.5")
        );
    }

    #[test]
    fn parse_single_ip_and_cidr() {
        let tp = TrustedProxies::parse("127.0.0.1, 10.0.0.0/8, ::1").unwrap();
        assert!(tp.is_trusted(ip("127.0.0.1")));
        assert!(tp.is_trusted(ip("10.1.2.3")));
        assert!(tp.is_trusted(ip("::1")));
        assert!(!tp.is_trusted(ip("11.0.0.1")));
        assert!(!tp.is_trusted(ip("192.168.1.1")));
    }

    #[test]
    fn parse_rejects_malformed() {
        assert!(TrustedProxies::parse("not-an-ip").is_err());
        assert!(TrustedProxies::parse("10.0.0.0/33").is_err());
        assert!(TrustedProxies::parse("10.0.0.0/-1").is_err());
    }

    #[test]
    fn untrusted_peer_ignores_forwarding_header() {
        let tp = TrustedProxies::parse("10.0.0.0/8").unwrap();
        // Peer is not in 10.0.0.0/8 → header ignored even if present.
        assert_eq!(
            tp.resolve_client_ip(ip("203.0.113.5"), Some("1.2.3.4")),
            ip("203.0.113.5")
        );
    }

    #[test]
    fn trusted_peer_honors_forwarding_header() {
        let tp = TrustedProxies::parse("10.0.0.0/8").unwrap();
        // Peer is trusted; the leftmost entry is the original client.
        assert_eq!(
            tp.resolve_client_ip(ip("10.0.0.1"), Some("203.0.113.5")),
            ip("203.0.113.5")
        );
        // Chain: client, proxy1 (trusted), us (trusted peer).
        assert_eq!(
            tp.resolve_client_ip(ip("10.0.0.1"), Some("203.0.113.5, 10.0.0.2")),
            ip("203.0.113.5")
        );
    }

    #[test]
    fn trusted_chain_skips_trusted_hops() {
        let tp = TrustedProxies::parse("10.0.0.0/8, 172.16.0.0/12").unwrap();
        // client=203.0.113.5, cloudflare=172.16.0.1 (trusted), proxy=10.0.0.1 (trusted peer)
        assert_eq!(
            tp.resolve_client_ip(ip("10.0.0.1"), Some("203.0.113.5, 172.16.0.1")),
            ip("203.0.113.5")
        );
    }

    #[test]
    fn all_trusted_chain_returns_leftmost() {
        let tp = TrustedProxies::parse("10.0.0.0/8").unwrap();
        assert_eq!(
            tp.resolve_client_ip(ip("10.0.0.1"), Some("10.0.0.2, 10.0.0.3")),
            ip("10.0.0.2")
        );
    }

    #[test]
    fn malformed_header_falls_back_to_peer() {
        let tp = TrustedProxies::parse("10.0.0.0/8").unwrap();
        assert_eq!(
            tp.resolve_client_ip(ip("10.0.0.1"), Some("garbage,,,,")),
            ip("10.0.0.1")
        );
        assert_eq!(tp.resolve_client_ip(ip("10.0.0.1"), None), ip("10.0.0.1"));
        assert_eq!(
            tp.resolve_client_ip(ip("10.0.0.1"), Some("")),
            ip("10.0.0.1")
        );
    }

    #[test]
    fn mixed_valid_and_malformed_chain_falls_back_to_peer() {
        // v0.9.1 regression test: a chain containing both parseable and
        // malformed entries must be rejected wholesale (fail closed),
        // not partially walked — otherwise a spoofed leftmost entry
        // could be attributed as the client.
        let tp = TrustedProxies::parse("10.0.0.0/8").unwrap();
        assert_eq!(
            tp.resolve_client_ip(ip("10.0.0.1"), Some("203.0.113.5, garbage, 10.0.0.2")),
            ip("10.0.0.1")
        );
        assert_eq!(
            tp.resolve_client_ip(ip("10.0.0.1"), Some("203.0.113.5, 10.0.0.2, not-an-ip")),
            ip("10.0.0.1")
        );
        // A fully valid chain still resolves normally.
        assert_eq!(
            tp.resolve_client_ip(ip("10.0.0.1"), Some("203.0.113.5, 10.0.0.2")),
            ip("203.0.113.5")
        );
    }

    #[test]
    fn ipv6_support() {
        let tp = TrustedProxies::parse("::1, fd00::/8").unwrap();
        assert!(tp.is_trusted(ip("::1")));
        assert!(tp.is_trusted(ip("fd00::1")));
        assert!(!tp.is_trusted(ip("2001:db8::1")));
        assert_eq!(
            tp.resolve_client_ip(ip("::1"), Some("2001:db8::1")),
            ip("2001:db8::1")
        );
    }
}
