//! Channel surfaces the app exposes: the `#[tauri::command]` layer for
//! comments, email and syndication.
//!
//! What the channels do is in moss-build. Here is what that crate cannot hold:
//! the commands the interface calls, and everything that reads the app's
//! keyring through `crate::identity`.

pub mod comments;
