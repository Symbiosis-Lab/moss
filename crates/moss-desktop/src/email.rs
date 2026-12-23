// Email channel — subscriber management + send orchestration.
// The legacy-path migration is a data-layout upgrade rather than email logic,
// and runs beside the config migration in `infra::email_paths_migration`.

pub mod types;
pub mod storage;
pub mod drafts;
pub mod client;
pub mod audience;
pub mod sync;
pub mod commands;
pub mod site_name;
pub mod page_loader;
pub mod from_address;
pub mod newsletter;

pub use types::*;
