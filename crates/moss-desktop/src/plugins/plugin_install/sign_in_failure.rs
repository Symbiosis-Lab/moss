//! How a failed sign-in reads: what the person is shown, and what only the log keeps.

/// Why a sign-in ended without an account, as the person is shown it: the
/// plugin's own sentence, or nothing to say beyond the channel's name.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum SignInFailure {
    Said { message: String },
    Unsaid,
}

#[derive(Debug)]
pub(super) enum SignInError {
    /// The host or engine failed: its text is for the log only.
    Host(String),
    /// The plugin's `login` answered `failed` with this message.
    Failed(String),
}

impl From<String> for SignInError {
    fn from(e: String) -> Self { Self::Host(e) }
}

impl SignInError {
    pub(super) fn shown(self) -> SignInFailure {
        match self {
            Self::Failed(message) if !carries_host_text(&message) => SignInFailure::Said { message },
            _ => SignInFailure::Unsaid,
        }
    }
}

/// A plugin that catches a host call's error and answers `failed` with it
/// forwards the host's words: a quoted snake_case call name, a backtick or a
/// `::` path never appears in a sentence a plugin wrote for a person.
fn carries_host_text(message: &str) -> bool {
    message.contains('`') || message.contains("::")
        || message.split('\'').skip(1).step_by(2).any(|quoted| quoted.contains('_') && quoted.chars().all(|c| c.is_ascii_lowercase() || c == '_'))
}
