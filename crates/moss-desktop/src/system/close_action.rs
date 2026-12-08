//! Dock-icon visibility decision for the window-close handler.
//!
//! When the user closes the main window, moss always hides it rather than
//! destroying it — the tray's "Show Window" entry needs the window object
//! to remain so it can re-show without re-launching the process. The one
//! degree of freedom left is the macOS dock icon: keep it visible while
//! detached work (e.g. a deploy upload) is still running so the user has
//! a surface, or flip to Accessory (tray-only) when nothing is in flight.
//!
//! This module is the testable seam for that one bit.

/// Should the dock icon stay visible after the user closes the main
/// window? `true` when detached work survives the close and needs a
/// surface; `false` for the tray-only / Accessory path.
///
/// The caller is responsible for calling `api.prevent_close()` and
/// `window.hide()` regardless — those are the same on both arms.
pub fn should_keep_dock_visible(has_detached: bool) -> bool {
    has_detached
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_detached_means_hide_dock() {
        assert!(!should_keep_dock_visible(false));
    }

    #[test]
    fn detached_means_keep_dock() {
        assert!(should_keep_dock_visible(true));
    }

    /// Integration with the registry: a Detached registration flips the
    /// answer to keep-dock-visible; deregistration flips it back.
    #[test]
    fn registry_drives_decision() {
        use crate::system::detached_registry::{DetachedKind, DetachedOwner, DetachedRegistry};

        let registry = DetachedRegistry::default();
        assert!(!should_keep_dock_visible(registry.has_detached()));

        let id = registry.register_detached(DetachedKind::Deploy, DetachedOwner::Project, "Deploying");
        assert!(should_keep_dock_visible(registry.has_detached()));

        registry.deregister_detached(id);
        assert!(!should_keep_dock_visible(registry.has_detached()));
    }

    /// `DetachedScope` correctly drives the decision via Drop semantics.
    /// This is the canonical pattern used by deploy.rs and preview/commands.rs:
    /// the scope is held for the duration of the operation and Drop
    /// ensures deregistration even on panic.
    #[test]
    fn detached_scope_drives_decision() {
        use crate::system::detached_registry::{DetachedKind, DetachedOwner, DetachedRegistry, DetachedScope};

        let registry = DetachedRegistry::new();
        assert!(!should_keep_dock_visible(registry.has_detached()));

        {
            let _scope = DetachedScope::new(
                registry.clone(),
                DetachedKind::Deploy,
                DetachedOwner::Project,
                "Deploying",
            );
            assert!(should_keep_dock_visible(registry.has_detached()));
        }
        // Scope dropped — registry empty again
        assert!(!should_keep_dock_visible(registry.has_detached()));
    }
}
