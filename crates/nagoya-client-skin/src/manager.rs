//! Generation-based skin switching.
//!
//! Specification: `docs/research/client/skinning.md` §10.2 (switching
//! and reload) and the contract's `manager` module; fixtures F11
//! (skin-compatibility.md §5.4).
//!
//! Rules implemented here ([PROPOSED] skinning.md §10.2):
//!
//! - Selecting a new package increments the generation; new lookups
//!   use the new generation.
//! - Existing `Arc<SkinPackage>` handles stay valid for old sessions:
//!   the manager never mutates a published package, and packages are
//!   immutable by construction.
//! - Reload during active gameplay is **deferred**: the caller decides
//!   the pause boundary (the stable `Ctrl+Alt+Shift+S` reload is
//!   deferred until song select when pressed during gameplay
//!   [OBSERVED-PUB] wiki `Client/Keyboard_shortcuts`). The manager
//!   itself performs no I/O and no half-published states: [`select`]
//!   is a single atomic swap of the current `Arc`.
//! - All lookups are keyed by package hash and generation, so stale
//!   cache entries are unreachable even before eviction (skinning.md
//!   §10.3).

use std::sync::Arc;

use crate::package::SkinPackage;

/// A generation-based skin manager.
///
/// Holds the currently selected immutable package and a monotonically
/// increasing generation counter.
#[derive(Debug, Clone)]
pub struct SkinManager {
    current: Arc<SkinPackage>,
    generation: u64,
}

impl SkinManager {
    /// Creates a manager with `initial` selected at generation 0.
    pub fn new(initial: SkinPackage) -> Self {
        Self {
            current: Arc::new(initial),
            generation: 0,
        }
    }

    /// Selects a new package, increments the generation and returns
    /// the new generation. The previously published package remains
    /// valid through any existing `Arc` handles (fixture F11a).
    pub fn select(&mut self, package: SkinPackage) -> u64 {
        self.generation += 1;
        self.current = Arc::new(package);
        self.generation
    }

    /// Returns the current package handle and its generation.
    pub fn current(&self) -> (Arc<SkinPackage>, u64) {
        (Arc::clone(&self.current), self.generation)
    }

    /// The current generation.
    pub fn generation(&self) -> u64 {
        self.generation
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;

    #[test]
    fn select_increments_generation_and_keeps_old_handles_valid() {
        // F11a: package A selected, then B with identical filenames.
        let a = fixtures::f11_package_a();
        let b = fixtures::f11_package_b();
        assert_ne!(a.hash, b.hash);

        let mut manager = SkinManager::new(a);
        assert_eq!(manager.generation(), 0);
        let (old_handle, old_gen) = manager.current();
        assert_eq!(old_gen, 0);

        let new_gen = manager.select(b);
        assert_eq!(new_gen, 1);
        assert_eq!(manager.generation(), 1);

        let (current, gen) = manager.current();
        assert_eq!(gen, 1);
        assert_eq!(
            current.get("marker.png"),
            Some(fixtures::marker_alt_png().as_slice())
        );

        // The old session's handle is untouched and still resolves
        // the old content.
        assert_eq!(
            old_handle.get("marker.png"),
            Some(fixtures::marker_sd_png().as_slice())
        );
        assert_ne!(old_handle.hash, current.hash);

        // Switching back works and keeps incrementing.
        let back = manager.select(fixtures::f11_package_a());
        assert_eq!(back, 2);
        let (current, _) = manager.current();
        assert_eq!(
            current.get("marker.png"),
            Some(fixtures::marker_sd_png().as_slice())
        );
    }

    #[test]
    fn published_packages_are_never_mutated() {
        let mut manager = SkinManager::new(fixtures::f11_package_a());
        let (handle, _) = manager.current();
        let hash_before = handle.hash;
        let entries_before: Vec<(String, Vec<u8>)> = handle
            .entries()
            .map(|(n, d)| (n.to_string(), d.to_vec()))
            .collect();
        manager.select(fixtures::f11_package_b());
        manager.select(fixtures::f11_package_a());
        assert_eq!(handle.hash, hash_before);
        let entries_after: Vec<(String, Vec<u8>)> = handle
            .entries()
            .map(|(n, d)| (n.to_string(), d.to_vec()))
            .collect();
        assert_eq!(entries_before, entries_after);
    }
}
