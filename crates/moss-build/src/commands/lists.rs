//! The lists a site keeps by hand: `.moss/lists/<name>.csv`.

use super::{site_root, CommandHost, NoArgs};
use crate::config::lists::manage::{self, Deleted, ListsRead};
use crate::config::lists::Report;

pub async fn read_lists(host: &dyn CommandHost, _: NoArgs) -> Result<ListsRead, String> {
    Ok(manage::read_lists(site_root(host)?))
}

#[derive(Debug, serde::Deserialize, specta::Type)]
pub struct CheckListArgs {
    /// The list as the editor holds it now, not as saved.
    pub text: String,
}

pub async fn check_list(_: &dyn CommandHost, a: CheckListArgs) -> Result<Report, String> {
    Ok(crate::config::lists::check_list(&a.text))
}

#[derive(Debug, serde::Deserialize, specta::Type)]
pub struct ListNameArgs {
    pub name: String,
}

pub async fn create_list(host: &dyn CommandHost, a: ListNameArgs) -> Result<(), String> {
    manage::create_list(site_root(host)?, &a.name)
}

#[derive(Debug, serde::Deserialize, specta::Type)]
pub struct RenameListArgs {
    pub old: String,
    pub new: String,
}

pub async fn rename_list(host: &dyn CommandHost, a: RenameListArgs) -> Result<(), String> {
    manage::rename_list(site_root(host)?, &a.old, &a.new)
}

pub async fn delete_list(host: &dyn CommandHost, a: ListNameArgs) -> Result<Deleted, String> {
    manage::delete_list(site_root(host)?, &a.name)
}
