//! Attaching a domain the user already owns.
//!
//! Everything here answers one of two questions the purchased-domain flow
//! never had to ask, because moss wrote those records itself:
//!
//! * **Is the world configured the way moss said it should be?** — `resolver`
//!   (what the world sees) and `probe` (that, compared against the deploy
//!   target's own records, plus one HTTPS GET).
//! * **Where does the user go to configure it?** — `provider`, which finds out
//!   who hosts the zone rather than guessing at the registrar.
//!
//! `commands` is the Tauri seam over the three. They live together because
//! they share one premise — that the desktop, not the server, is the honest
//! observer of a third-party domain — and separating them would scatter that
//! decision across `domain/`.
//!
//! The comparator itself is deliberately NOT here: it lives in
//! `domain::dns`, where it already served the purchased flow. There is one
//! comparator with two observers, not one per flow.

pub mod commands;
pub mod contradiction;
pub mod probe;
pub mod provider;
pub mod resolver;
pub mod server_name;
