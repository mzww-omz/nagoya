//! SignalR negotiate flow: connection-token issuance.
//!
//! `POST /signalr/{hub}/negotiate?negotiateVersion=1` returns a JSON
//! document naming the available transports and a connection token;
//! the client then opens the transport with `?id=<token>`. Tokens are
//! single-use, short-lived and bounded in number (project
//! requirements §17): the store evicts the oldest entry at capacity
//! and expires entries after a TTL.
//!
//! Unlike ASP.NET Core (which puts the connection id in a distributed
//! cache), Nagoya is single-instance: an in-memory store is
//! sufficient and keeps the flow dependency-free.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rand::Rng;

/// A negotiated connection token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionToken {
    /// The opaque token the client passes as `?id=`.
    pub id: String,
    /// The hub path this token was negotiated for (e.g. `/metadata`).
    pub hub: String,
    /// The authenticated user id resolved at negotiate time, if the
    /// gateway authenticated the request (opaque to this crate).
    pub principal: Option<String>,
}

#[derive(Debug)]
struct Entry {
    token: ConnectionToken,
    created: Instant,
}

#[derive(Debug)]
struct Inner {
    entries: HashMap<String, Entry>,
    order: std::collections::VecDeque<String>,
}

/// A bounded, expiring, single-use connection-token store.
#[derive(Debug)]
pub struct NegotiateStore {
    inner: Mutex<Inner>,
    ttl: Duration,
    capacity: usize,
}

impl NegotiateStore {
    /// Create a store with the given token TTL and capacity bound.
    pub fn new(ttl: Duration, capacity: usize) -> Self {
        Self {
            inner: Mutex::new(Inner {
                entries: HashMap::new(),
                order: std::collections::VecDeque::new(),
            }),
            ttl,
            capacity: capacity.max(1),
        }
    }

    fn prune_expired(inner: &mut Inner, ttl: Duration) {
        let now = Instant::now();
        inner
            .entries
            .retain(|_, entry| now.duration_since(entry.created) < ttl);
        inner.order.retain(|id| inner.entries.contains_key(id));
    }

    /// Issue a token for a hub path. Evicts the oldest entry at
    /// capacity.
    pub fn issue(&self, hub: &str, principal: Option<String>) -> ConnectionToken {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Self::prune_expired(&mut inner, self.ttl);
        while inner.entries.len() >= self.capacity {
            match inner.order.pop_front() {
                Some(oldest) => {
                    inner.entries.remove(&oldest);
                }
                None => break,
            }
        }
        // 128-bit random token, hex-encoded (no ambient randomness
        // requirements beyond rand's thread rng).
        let id: u128 = rand::thread_rng().gen();
        let id = format!("{id:032x}");
        let token = ConnectionToken {
            id: id.clone(),
            hub: hub.to_owned(),
            principal,
        };
        inner.entries.insert(
            id.clone(),
            Entry {
                token: token.clone(),
                created: Instant::now(),
            },
        );
        inner.order.push_back(id);
        token
    }

    /// Consume a token: returns it once, then removes it. Expired,
    /// unknown and wrong-hub tokens return `None` (a wrong-hub
    /// presentation does not burn the token).
    pub fn consume(&self, id: &str, hub: &str) -> Option<ConnectionToken> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Self::prune_expired(&mut inner, self.ttl);
        if inner.entries.get(id)?.token.hub != hub {
            return None;
        }
        let entry = inner.entries.remove(id)?;
        inner.order.retain(|existing| existing != id);
        Some(entry.token)
    }

    /// Number of live tokens (diagnostics/tests).
    pub fn len(&self) -> usize {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Self::prune_expired(&mut inner, self.ttl);
        inner.entries.len()
    }

    /// True when no tokens are stored.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Default for NegotiateStore {
    fn default() -> Self {
        Self::new(Duration::from_secs(90), 1024)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_single_use_and_hub_scoped() {
        let store = NegotiateStore::new(Duration::from_secs(60), 8);
        let token = store.issue("/metadata", Some("42".to_owned()));
        assert_eq!(store.len(), 1);

        // Wrong hub does not consume.
        assert!(store.consume(&token.id, "/spectator").is_none());
        assert_eq!(store.len(), 1);

        let consumed = store.consume(&token.id, "/metadata").unwrap();
        assert_eq!(consumed.principal.as_deref(), Some("42"));
        assert!(store.consume(&token.id, "/metadata").is_none());
        assert!(store.is_empty());
    }

    #[test]
    fn store_is_bounded_and_expiring() {
        let store = NegotiateStore::new(Duration::from_secs(3600), 2);
        let a = store.issue("/metadata", None);
        let _b = store.issue("/metadata", None);
        let _c = store.issue("/metadata", None);
        assert_eq!(store.len(), 2, "capacity bound evicts the oldest");
        assert!(store.consume(&a.id, "/metadata").is_none());

        let expiring = NegotiateStore::new(Duration::ZERO, 8);
        let token = expiring.issue("/metadata", None);
        assert!(expiring.consume(&token.id, "/metadata").is_none());
    }
}
