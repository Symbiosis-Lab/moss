//! The unified advisory value objects — the recovery vocabulary shared by
//! every Job producer (Build, Domain, Deploy, plugins).
//!
//! The types live in [`moss_build::advisory`]: the build pipeline is their
//! chief producer. They are pure
//! values with no `crate::` reference.
//!
//! Re-exported here so the producers outside the build tree — domain, deploy,
//! plugins — keep their existing `crate::advisory::` paths.

pub use moss_build::advisory::{Action, Advisory, AppOp, Scope, Severity};
