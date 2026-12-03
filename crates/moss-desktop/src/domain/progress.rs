//! Domain DNS anti-corruption layer. The orchestrator's private
//! phase dialect translates HERE into the unified Job model — the orchestrator
//! must not build `PanelTask`/`TaskState` inline at its scattered emit sites.
//! One seam, by design (that direct coupling is exactly how four progress
//! contracts bred).

use crate::advisory::{Action, AppOp};
use crate::tasks::TaskState;

/// The orchestrator's private progress dialect. Covers the lifecycle phases the
/// Domain Job moves through (checking → configuring DNS → configuring platform →
/// verifying), plus the email-verify 403 and the terminal outcomes. (These
/// mirror the six phases the retired `domain-dns-progress` JSON once carried.)
#[derive(Debug, Clone)]
pub enum DomainPhase {
    Checking { domain: String },
    ConfiguringDns { domain: String },
    ConfiguringPlatform { domain: String },
    Verifying {
        domain: String,
        attempt: u32,
        total: u32,
    },
    /// The email-verify 403. Was a bare warning toast; now the one genuine
    /// `Awaiting` interrupt.
    NeedsEmailVerification { domain: String },
    /// Terminal success: the custom domain is live.
    Live { domain: String, elapsed_secs: u64 },
    /// Early dismissal without success (needs deployment / config failed).
    Dismissed { domain: String },
}

/// Map a domain phase to a Job state, routed by nature. `Verifying`
/// carries a fraction; the 403 is `Awaiting` with a typed recovery `Action`;
/// `Live` is the terminal "Connected" success.
pub fn to_job_state(phase: &DomainPhase) -> TaskState {
    match phase {
        DomainPhase::Checking { domain } => TaskState::Running {
            fraction: None,
            message: Some(crate::infra::app_advisory::fmt(
                "dns_checking",
                &[("domain", domain)],
            )),
        },
        DomainPhase::ConfiguringDns { .. } => TaskState::Running {
            fraction: None,
            message: Some(crate::infra::app_advisory::t("dns_configuring")),
        },
        DomainPhase::ConfiguringPlatform { .. } => TaskState::Running {
            fraction: None,
            message: Some(crate::infra::app_advisory::t("platform_setup")),
        },
        DomainPhase::Verifying {
            domain,
            attempt,
            total,
        } => TaskState::Running {
            // orchestrator semantics: fraction = (attempt - 1) / total.
            fraction: Some(attempt.saturating_sub(1) as f32 / (*total).max(1) as f32),
            message: Some(crate::infra::app_advisory::fmt(
                "dns_waiting",
                &[
                    ("domain", domain),
                    ("attempt", &attempt.to_string()),
                    ("total", &total.to_string()),
                ],
            )),
        },
        DomainPhase::NeedsEmailVerification { domain } => TaskState::Awaiting {
            // Tell the user WHERE to act ("verify your email
            // in Settings") and WHAT failed (interpolate the domain so it reads
            // as a connection failure, not an abstract prompt). Action still
            // routes to the Deployment section via SignIn{reason:"verify_email"}.
            directive: crate::infra::app_advisory::fmt(
                "domain_connect_failed",
                &[("domain", domain)],
            ),
            action: Action::InApp {
                op: AppOp::SignIn,
                args: serde_json::json!({ "reason": "verify_email", "domain": domain }),
                label: crate::infra::app_advisory::t("open_settings"),
            },
        },
        DomainPhase::Live { elapsed_secs, .. } => {
            // "Connected" terminal success; receipt reads "N min".
            TaskState::done(
                Some(crate::infra::app_advisory::fmt(
                    "mins",
                    &[("n", &(elapsed_secs / 60).to_string())],
                )),
                vec![],
            )
        }
        DomainPhase::Dismissed { .. } => TaskState::Cancelled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checking_phase_maps_to_running() {
        let job = to_job_state(&DomainPhase::Checking {
            domain: "mira-vale.example".into(),
        });
        assert!(matches!(job, TaskState::Running { .. }));
    }

    #[test]
    fn configuring_dns_phase_maps_to_running_with_message() {
        // The orchestrator drives this state in place of the
        // retired `domain-dns-progress` "configuring_dns" emit. The Job must
        // carry the same "Configuring DNS records…" message the legacy stream did.
        let job = to_job_state(&DomainPhase::ConfiguringDns {
            domain: "mira-vale.example".into(),
        });
        match job {
            TaskState::Running { message, .. } => {
                assert_eq!(message.as_deref(), Some("Configuring DNS records…"));
            }
            other => panic!("got {other:?}"),
        }
    }

    #[test]
    fn configuring_platform_phase_maps_to_running_with_message() {
        // Replaces the retired "configuring_platform" emit.
        let job = to_job_state(&DomainPhase::ConfiguringPlatform {
            domain: "mira-vale.example".into(),
        });
        match job {
            TaskState::Running { message, .. } => {
                assert_eq!(message.as_deref(), Some("Setting up platform…"));
            }
            other => panic!("got {other:?}"),
        }
    }

    #[test]
    fn verifying_phase_carries_fraction() {
        let job = to_job_state(&DomainPhase::Verifying {
            domain: "mira-vale.example".into(),
            attempt: 6,
            total: 24,
        });
        match job {
            // orchestrator semantics: fraction = (attempt - 1) / total.
            TaskState::Running {
                fraction: Some(f), ..
            } => assert!((f - 5.0 / 24.0).abs() < 0.001),
            other => panic!("got {other:?}"),
        }
    }

    #[test]
    fn email_verification_403_is_awaiting_with_typed_action() {
        // The Awaiting case: a typed Action, not a bare toast.
        let job = to_job_state(&DomainPhase::NeedsEmailVerification {
            domain: "mira-vale.example".into(),
        });
        match job {
            TaskState::Awaiting {
                action: Action::InApp { .. },
                ..
            } => {}
            other => panic!("expected Awaiting with InApp action, got {other:?}"),
        }
    }

    #[test]
    fn email_verification_403_directive_mentions_domain_and_settings() {
        // The directive copy tells the user where to act
        // ("verify your email in Settings") and interpolates the domain so it
        // reads as a connection failure, not an abstract prompt.
        let job = to_job_state(&DomainPhase::NeedsEmailVerification {
            domain: "mira-vale.example".into(),
        });
        match job {
            TaskState::Awaiting { directive, .. } => {
                assert!(
                    directive.contains("mira-vale.example"),
                    "directive must interpolate the domain; got: {directive:?}"
                );
                assert!(
                    directive.to_lowercase().contains("settings"),
                    "directive must mention Settings; got: {directive:?}"
                );
            }
            other => panic!("expected Awaiting, got {other:?}"),
        }
    }

    #[test]
    fn live_phase_is_done_with_success() {
        let job = to_job_state(&DomainPhase::Live {
            domain: "mira-vale.example".into(),
            elapsed_secs: 240,
        });
        assert!(matches!(job, TaskState::Succeeded { .. }));
    }

    #[test]
    fn dismissed_phase_is_cancelled() {
        let job = to_job_state(&DomainPhase::Dismissed {
            domain: "mira-vale.example".into(),
        });
        assert!(matches!(job, TaskState::Cancelled));
    }
}
