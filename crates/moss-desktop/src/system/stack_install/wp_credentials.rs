//! The WordPress admin password moss mints for the OnionPress stack: where it
//! lives (a SIBLING of the stack dir, so uninstall cannot destroy it), how it is
//! minted, persisted (0600 from the first byte) and migrated off the legacy
//! in-stack path — plus the provisioning record of what `onionpress setup`
//! actually did with the password it was handed.
//!
//! A WRITER, and only a writer — there is deliberately no read side or
//! click-to-reveal row in Settings:
//!
//! **The user never needs this password.** OnionPress ships
//! `onionpress-auto-login.php`, and its menu bar app mints one-time login tokens
//! (`menubar.py:_generate_login_url`, used by "Open Local Site" and three other
//! paths), so the user reaches wp-admin ALREADY AUTHENTICATED, without typing
//! anything. Showing them a password was moving a secret onto a screen to solve
//! a problem the vendor app had already solved.
//!
//! **moss still has to mint one.** `onionpress setup` wraps
//! `wp core install --admin_password=…`, which refuses to run unattended without
//! one, and prompts interactively if it is omitted — under moss that is a hang.
//! So a password is generated, handed over, and written down.
//!
//! What the record is FOR, therefore, is break-glass recovery: a human reading
//! `onionpress-wp-admin.txt` in the stack's credentials folder when the menu bar's
//! auto-login is unavailable (the app is gone, the site was moved, the token
//! path broke). It is never a user-facing surface, and nothing in the UI reads
//! it. Everything below is about not LOSING it — the failure mode is a password
//! that was applied to a live site and then dropped, which locks the owner out
//! of their own WordPress permanently.

use std::path::{Path, PathBuf};

use moss_build::system::stack_exec::layout::stacks_root;

/// Where the generated WordPress admin credentials live (0600), given the
/// stacks root. Kept so a re-provision reuses the same login instead of minting
/// a new one the user has never seen.
///
/// A SIBLING of the stack dir, never a file inside it. `onionpress_uninstall`
/// does `remove_dir_all(stack_dir)` while deliberately PRESERVING
/// `~/.onionpress` — the WordPress database, the uploads, the Tor keys. A
/// credentials file inside the stack dir is therefore destroyed by an uninstall
/// that keeps the very site it unlocks, and the lockout that follows is
/// permanent: on reinstall `setup` early-exits because WordPress still exists,
/// so it never applies a new password, and the recorded admin address
/// (`admin@onionpress.local`) is unroutable, so WordPress's own reset mail is a
/// dead end too. Keeping the file one level up costs nothing and is the
/// difference between "reinstall" and "your site is gone".
pub fn wp_credentials_path_in(stacks_root: &Path) -> PathBuf {
    stacks_root
        .join(".credentials")
        .join("onionpress-wp-admin.txt")
}

/// Where the credentials lived before migration: inside the stack dir, i.e. inside the
/// directory uninstall removes. Only ever read, and only to migrate away from.
pub fn legacy_wp_credentials_path(stack_dir: &Path) -> PathBuf {
    stack_dir.join("wp-admin.txt")
}

/// Move a pre-existing in-stack credentials file to the uninstall-safe
/// location, once, silently.
///
/// Installs that provisioned before the move still hold the ONLY copy of their
/// WordPress password at the legacy path, so the migration has to happen before
/// anything reads or writes credentials — otherwise the first uninstall after
/// upgrading destroys exactly what the new path exists to protect. A rename
/// (not a copy) so no second copy of a secret is left behind, followed by an
/// explicit 0600 in case the legacy file was written by the umask-dependent
/// writer this fix also replaced.
///
/// Does nothing when there is no legacy file, or when the new location is
/// already populated — the new file is the live one and must never be clobbered
/// by a stale leftover.
fn migrate_legacy_wp_credentials(stack_dir: &Path, target: &Path) -> Result<(), String> {
    let legacy = legacy_wp_credentials_path(stack_dir);
    if !legacy.is_file() || target.exists() {
        return Ok(());
    }
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    }
    match std::fs::rename(&legacy, target) {
        Ok(()) => {
            restrict_to_owner(target);
            log::info!(
                "[stack-install] moved WordPress admin credentials out of the stack dir, so an \
                 uninstall can no longer destroy them"
            );
            Ok(())
        }
        // The read path and the provision path both migrate, and both can see
        // legacy-present / target-absent at the same instant. The loser's
        // rename fails with ENOENT on a file the winner has already moved —
        // which the provision path would report as `CredentialsLost`, a false
        // alarm about a password sitting exactly where it belongs. The END
        // STATE is what was asked for, so it is checked before concluding.
        Err(_) if target.exists() => Ok(()),
        Err(e) => Err(format!(
            "move admin credentials {} -> {}: {e}",
            legacy.display(),
            target.display()
        )),
    }
}

/// The credentials path for this machine, with any legacy in-stack file moved
/// into it first. Every read and every write goes through here.
pub(super) fn wp_credentials_path_migrated(stack_dir: &Path) -> Result<PathBuf, String> {
    let path = wp_credentials_path_in(&stacks_root()?);
    migrate_legacy_wp_credentials(stack_dir, &path)?;
    Ok(path)
}

/// The password moss is about to hand `onionpress setup`, and where it came
/// from.
///
/// Minting and PERSISTING are deliberately two steps rather than one. A freshly
/// minted password is a PROPOSAL, not a fact: it becomes the site's password
/// only if `setup` actually applies it, which it does not always do. Writing at
/// mint time — the old shape — is exactly how moss came to store a login
/// WordPress had never heard of. See [`record_wp_password`].
///
/// `Debug` is hand-written to REDACT. The derived one prints the secret, and a
/// single `{:?}` in a log line or a panic message is all it takes to write a
/// password moss is careful never to log into a file that outlives it.
pub(super) enum WpPassword {
    /// Already on file: moss applied it on the run that installed WordPress, so
    /// it is reused rather than replaced by a login the user has never seen.
    Stored(String),
    /// Minted for this run and written nowhere yet.
    Minted(String),
}

impl WpPassword {
    /// The secret itself. NEVER logged — it crosses process boundaries only as
    /// an argument to `setup`.
    pub(super) fn as_str(&self) -> &str {
        match self {
            WpPassword::Stored(p) | WpPassword::Minted(p) => p,
        }
    }
}

impl std::fmt::Debug for WpPassword {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let origin = match self {
            WpPassword::Stored(_) => "Stored",
            WpPassword::Minted(_) => "Minted",
        };
        write!(f, "WpPassword::{origin}(<redacted>)")
    }
}

/// Reuse the stored password if there is one, else mint a candidate.
///
/// A read error is NOT "no password". Everything downstream of a `Minted`
/// answer rewrites this very file, so conflating "no file yet" with "moss
/// cannot read this file" — a permission change, an unmounted volume, a chmod
/// that failed earlier — truncates an irreplaceable secret and replaces it with
/// one WordPress has never heard of. Only `NotFound` means nothing is here.
pub(super) fn wp_password_for_setup(creds_path: &Path) -> Result<WpPassword, String> {
    match std::fs::read_to_string(creds_path) {
        Ok(contents) => Ok(parse_stored_password(&contents)
            .map(WpPassword::Stored)
            .unwrap_or_else(|| WpPassword::Minted(generate_password()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok(WpPassword::Minted(generate_password()))
        }
        Err(e) => Err(format!(
            "read the stored admin credentials {} ({e}) — refusing to overwrite a password moss \
             cannot read",
            creds_path.display()
        )),
    }
}

/// What `onionpress setup` has told moss about the password it was handed.
/// Three states, not two, because "handed over, answer pending" is itself a
/// fact worth writing down — see [`record_wp_password`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum SetupOutcome {
    /// Handed to `setup`, which has not come back yet.
    Pending,
    /// `setup` installed WordPress with it.
    Installed,
    /// `setup` early-exited on a WordPress it did not install, so nothing moss
    /// generated was ever applied to anything.
    AlreadyInstalled,
}

/// Persist what is known about the password moss handed `setup`, at each point
/// it becomes known.
///
/// Called BEFORE `setup` runs and again after it returns, because the window
/// between those two calls is where the only copy of a LIVE password could be
/// dropped. The launcher applies it in `setup_wordpress_cli` and only then runs
/// `docker compose up -d tor`, which under `set -e` exits the whole script
/// non-zero on a restricted network — the exact case [`bring_up`] exists for. So:
/// password applied, script exits 1, the in-memory copy goes with the error,
/// and the next bring-up mints a new one that `setup` declines to apply
/// ("WordPress is already installed."). The owner is then locked out for good —
/// `admin@onionpress.local` cannot receive a reset mail and the staged CLI
/// exposes no password-set subcommand. A stored password that may be wrong
/// costs one failed login; a discarded one that was applied costs the site.
///
/// WHY the gap is recorded instead of closed: making the stored password
/// authoritative would mean resetting the `moss` user through wp-cli after
/// `setup` returns, and the staged app offers no subcommand that does that
/// (its dispatch rejects anything it does not name, and its password commands
/// are unreachable from the launcher script and only READ a password). Reaching
/// into the bundle's private Python would couple moss to OnionPress's internal
/// layout. If the fork ever grows a "set admin password" subcommand, call it
/// here and `AlreadyInstalled` disappears.
pub(super) fn record_wp_password(
    creds_path: &Path,
    password: &WpPassword,
    outcome: SetupOutcome,
) -> Result<(), String> {
    match password {
        // The file already holds the password moss applied on the run that
        // installed WordPress; nothing `setup` does now tells us more about it.
        // Left untouched, so a hand-edited `user:`/`email:` survives too — and
        // so does a caveat an earlier run wrote, which is the conservative
        // direction: it understates certainty rather than inventing it.
        WpPassword::Stored(_) => Ok(()),
        // `setup` bailed out on a WordPress moss did not install: this password
        // was never applied to anything. Record the gap instead of the guess.
        WpPassword::Minted(_) if outcome == SetupOutcome::AlreadyInstalled => {
            log::warn!(
                "[stack-install] WordPress was already installed, so `setup` applied no \
                 credentials — moss does not know this site's admin login and will not guess one"
            );
            write_wp_credentials(creds_path, None, outcome)
        }
        WpPassword::Minted(pass) => write_wp_credentials(creds_path, Some(pass), outcome),
    }
}

/// Restrict a file to its owner (0600), reporting a failure loudly and
/// propagating it nowhere.
///
/// Not discardable: a chmod that fails leaves the file at whatever mode it
/// already had — commonly the 0644 the umask-dependent writer this replaced
/// produced — and saying nothing means moss believes it wrote a private file
/// while every account on the machine can read the site's admin password.
///
/// Not propagated either, which is the sharper half. Every caller has just
/// finished WRITING that password successfully, and their only error channel,
/// [`ProvisionError::CredentialsLost`], aborts the bring-up with "moss could
/// not save the WordPress admin password" — false, and it costs a working
/// install over a permission bit on a file that already holds the login. A file
/// created by [`write_wp_credentials`] is 0600 from its first byte
/// (`OpenOptions::mode`); this only ever repairs an older one.
fn restrict_to_owner(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Err(e) = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)) {
            log::error!(
                "[stack-install] could not restrict {} to owner-only ({e}) — the admin password IS \
                 saved, but other accounts on this machine may be able to read it",
                path.display()
            );
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Write the 0600 credentials file. `password: None` records that moss does NOT
/// know the login: the ABSENCE of a `pass:` line IS the record, and the comment
/// header written alongside it says so in prose for the human who opens the
/// file. The password is NEVER logged.
///
/// The comment header carries the `outcome`, because the file is read by a
/// human as often as by moss and "this is the login" and "this is what moss
/// handed over, unconfirmed" are different claims. Comment lines are skipped by
/// [`parse_stored_field`], so saying so costs the parser nothing.
///
/// Created 0600 by `OpenOptions::mode`, not created-then-chmod'd. The old shape
/// left a window — however short — in which the password sat on disk at the
/// process umask (0644 by default), readable by anyone; a window a reader only
/// has to be unlucky to hit, and a chmod only has to fail once to leave open
/// forever.
fn write_wp_credentials(
    path: &Path,
    password: Option<&str>,
    outcome: SetupOutcome,
) -> Result<(), String> {
    let mut body = "# OnionPress WordPress admin, recorded by moss. Keep this file private.\n"
        .to_string();
    body.push_str(match outcome {
        SetupOutcome::Installed => "",
        SetupOutcome::Pending => {
            "# moss handed this password to `onionpress setup` and has not seen it confirm\n\
             # the install — setup can still fail for a LATER reason (Tor blocked on a\n\
             # restricted network) with the password already applied. It is written down\n\
             # here because a password moss applied and threw away cannot be recovered.\n"
        }
        SetupOutcome::AlreadyInstalled => {
            "# WordPress was ALREADY INSTALLED when moss provisioned this stack, so its\n\
             # admin account was created outside moss and moss never applied a password.\n\
             # The missing `pass:` line is deliberate — moss does not know this login.\n\
             # Reset it from WordPress itself, or from the OnionPress menubar app.\n"
        }
    });
    if let Some(pass) = password {
        body.push_str(&format!(
            "user: {WP_ADMIN_USER}\npass: {pass}\nemail: {WP_ADMIN_EMAIL}\n"
        ));
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    }
    // Written to a sibling temp file and renamed over the target, NEVER by
    // truncating the target in place. The post-setup rewrite lands on a file
    // that already holds the only copy of a password now live on the site
    // (the Pending record): truncate-then-write destroys it first and restores
    // it second, so ENOSPC, a SIGKILL, or a power cut in that window leaves an
    // empty file — and the next bring-up mints a fresh password, setup answers
    // "already installed", and the user is locked out. With the rename, every
    // failure before the atomic swap leaves the previous record untouched.
    let tmp = path.with_extension("tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&tmp)
        .map_err(|e| format!("write {}: {e}", tmp.display()))?;
    use std::io::Write as _;
    file.write_all(body.as_bytes())
        .map_err(|e| format!("write {}: {e}", tmp.display()))?;
    drop(file);
    std::fs::rename(&tmp, path).map_err(|e| {
        // A temp file that failed to swap must not linger holding a secret.
        let _ = std::fs::remove_file(&tmp);
        format!("replace {}: {e}", path.display())
    })?;
    // `mode` applies at CREATION only; the rename carries the temp file's 0600
    // with it, but an inherited 0644 from the old in-place code path can
    // persist on other files this touches. The password is on disk either
    // way, so this reports rather than fails.
    restrict_to_owner(path);
    Ok(())
}

/// Pull one `key: value` line out of the stored credentials file. The file is
/// moss's own format (`user:` / `pass:` / `email:`) plus leading `#` comments.
/// Comment lines are SKIPPED, so prose in them may name a key — the
/// unknown-password record explains itself by writing `pass:` — without being
/// read as one.
pub(super) fn parse_stored_field(contents: &str, key: &str) -> Option<String> {
    contents
        .lines()
        .map(str::trim_start)
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once(':'))
        .find(|(k, _)| k.trim() == key)
        .map(|(_, v)| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// Pull `pass:` out of the stored credentials file.
pub(super) fn parse_stored_password(contents: &str) -> Option<String> {
    parse_stored_field(contents, "pass")
}

/// URL-safe random password.
fn generate_password() -> String {
    use rand::Rng;
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::thread_rng();
    (0..32)
        .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char)
        .collect()
}

pub(super) const WP_ADMIN_USER: &str = "moss";
pub(super) const WP_ADMIN_EMAIL: &str = "admin@onionpress.local";

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    /// The credentials path a test writes to, inside a scratch dir.
    fn test_creds_path(tmp: &TempDir) -> PathBuf {
        wp_credentials_path_in(tmp.path())
    }

    #[test]
    #[cfg(unix)]
    fn a_failed_rewrite_never_destroys_the_stored_password() {
        // The post-setup rewrite lands on the file holding the ONLY copy of a
        // password that is already live on the site. Truncate-in-place
        // destroys it first and restores it second — so a failure in the
        // window (ENOSPC, SIGKILL, power) leaves an empty file and a
        // permanent lockout. The temp-and-rename shape must fail CLOSED: any
        // error before the atomic swap leaves the previous record untouched.
        //
        // A read-only parent dir separates the two shapes: it blocks creating
        // the temp file, but does NOT block opening + truncating the existing
        // 0600 target (permission to write a file lives on the file). Under
        // truncate-in-place this rewrite would succeed and replace the record.
        use std::os::unix::fs::PermissionsExt;
        let tmp = TempDir::new().unwrap();
        let path = test_creds_path(&tmp);
        write_wp_credentials(&path, Some("only-live-copy"), SetupOutcome::Pending).unwrap();
        let before = std::fs::read_to_string(&path).unwrap();

        let dir = path.parent().unwrap();
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let res = write_wp_credentials(&path, Some("only-live-copy"), SetupOutcome::Installed);
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755)).unwrap();

        res.expect_err("a rewrite that cannot stage its replacement must fail");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            before,
            "the failed rewrite must leave the previous record byte-identical"
        );
        assert_eq!(parse_stored_password(&before).as_deref(), Some("only-live-copy"));
    }

    #[test]
    fn stored_credentials_round_trip_through_the_writer() {
        // Parse exactly what an APPLIED password writes, comment line and all.
        let tmp = TempDir::new().unwrap();
        let creds_path = test_creds_path(&tmp);
        let minted = wp_password_for_setup(&creds_path).expect("no file is not an error");
        assert!(matches!(minted, WpPassword::Minted(_)), "nothing on file yet");
        let pass = minted.as_str().to_string();
        record_wp_password(&creds_path, &minted, SetupOutcome::Installed)
            .expect("persists an applied password");
        let contents = std::fs::read_to_string(&creds_path).unwrap();

        assert_eq!(parse_stored_field(&contents, "user").as_deref(), Some(WP_ADMIN_USER));
        assert_eq!(parse_stored_password(&contents).as_deref(), Some(pass.as_str()));

        // A second provision reuses the SAME login rather than minting one the
        // user has never seen.
        let again = wp_password_for_setup(&creds_path).unwrap();
        assert!(matches!(again, WpPassword::Stored(_)));
        assert_eq!(again.as_str(), pass);
    }

    #[test]
    #[cfg(unix)]
    fn an_unreadable_credentials_file_is_refused_rather_than_overwritten() {
        // Everything downstream of a `Minted` answer REWRITES this file, so
        // "cannot read it" must never be answered like "there is nothing here":
        // the password inside is the only copy and nothing can mint it back.
        use std::os::unix::fs::PermissionsExt;
        let tmp = TempDir::new().unwrap();
        let creds_path = test_creds_path(&tmp);
        write_wp_credentials(&creds_path, Some("only-copy"), SetupOutcome::Installed).unwrap();
        std::fs::set_permissions(&creds_path, std::fs::Permissions::from_mode(0o000)).unwrap();

        let refused = wp_password_for_setup(&creds_path);

        // Running as root defeats the permission bits entirely; then the file
        // is readable and the stored password is what comes back.
        match refused {
            Err(e) => assert!(e.contains("refusing to overwrite"), "says why: {e}"),
            Ok(p) => assert_eq!(p.as_str(), "only-copy", "root can read it; still not clobbered"),
        }
        std::fs::set_permissions(&creds_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    #[test]
    fn credentials_live_outside_the_directory_uninstall_removes() {
        // The lockout bug: uninstall does `remove_dir_all(stack_dir)` while
        // preserving ~/.onionpress, so anything inside stack_dir is destroyed
        // alongside a site that survives — and the password is unrecoverable.
        let root = Path::new("/home/u/.moss/stacks");
        let stack_dir = root.join("onionpress");
        let creds = wp_credentials_path_in(root);

        assert!(
            !creds.starts_with(&stack_dir),
            "credentials must not sit inside the dir uninstall deletes: {}",
            creds.display()
        );
        assert!(creds.starts_with(root), "but they stay moss-owned");
        assert!(
            legacy_wp_credentials_path(&stack_dir).starts_with(&stack_dir),
            "the legacy path is the one this moved away from"
        );
    }

    #[test]
    fn a_legacy_in_stack_credentials_file_is_migrated_before_it_can_be_destroyed() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        let stack_dir = root.join("onionpress");
        std::fs::create_dir_all(&stack_dir).unwrap();
        let legacy = legacy_wp_credentials_path(&stack_dir);
        std::fs::write(&legacy, "user: moss\npass: only-copy\n").unwrap();
        let target = wp_credentials_path_in(root);

        migrate_legacy_wp_credentials(&stack_dir, &target).expect("migrates");

        assert!(!legacy.exists(), "no second copy of a secret is left behind");
        assert_eq!(
            parse_stored_password(&std::fs::read_to_string(&target).unwrap()).as_deref(),
            Some("only-copy"),
            "the password survives the move"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&target).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "and lands owner-only");
        }

        // Idempotent: nothing left to move, and no error.
        migrate_legacy_wp_credentials(&stack_dir, &target).expect("second run is a no-op");
    }

    #[test]
    fn migration_never_clobbers_the_live_credentials_file() {
        // A stale legacy file (an old install's) must not overwrite the
        // password moss is actually using now.
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        let stack_dir = root.join("onionpress");
        std::fs::create_dir_all(&stack_dir).unwrap();
        std::fs::write(
            legacy_wp_credentials_path(&stack_dir),
            "pass: stale-leftover\n",
        )
        .unwrap();
        let target = wp_credentials_path_in(root);
        write_wp_credentials(&target, Some("live-password"), SetupOutcome::Installed).unwrap();

        migrate_legacy_wp_credentials(&stack_dir, &target).expect("declines quietly");

        assert_eq!(
            parse_stored_password(&std::fs::read_to_string(&target).unwrap()).as_deref(),
            Some("live-password")
        );
    }

    #[test]
    fn the_credentials_file_is_owner_only_from_the_moment_it_exists() {
        // Created with mode 0600 rather than created-then-chmod'd: the old
        // shape left a window at the process umask (0644) in which any account
        // on the machine could read the site's admin password.
        let tmp = TempDir::new().unwrap();
        let path = test_creds_path(&tmp);
        write_wp_credentials(&path, Some("s3cret"), SetupOutcome::Installed)
            .expect("writes through a fresh parent dir");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "never world- or group-readable");
        }

        // Rewriting an existing (possibly 0644) file re-asserts the mode.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
            write_wp_credentials(&path, Some("s3cret2"), SetupOutcome::Installed).unwrap();
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "a stale 0644 is repaired, not kept");
        }
    }

    #[test]
    fn debugging_a_password_never_prints_it() {
        // One `{:?}` in a log line or a panic message is all it takes to write
        // the secret into a file that outlives the process.
        let minted = WpPassword::Minted("hunter2-hunter2-hunter2".to_string());
        let rendered = format!("{minted:?}");
        assert!(!rendered.contains("hunter2"), "redacted: {rendered}");
        assert!(rendered.contains("Minted"), "origin still readable");
        assert!(format!("{:?}", WpPassword::Stored("s3cret".into())).contains("Stored"));
        assert!(!format!("{:?}", WpPassword::Stored("s3cret".into())).contains("s3cret"));
    }

    #[test]
    fn a_password_setup_never_applied_is_not_stored_as_the_login() {
        // The confirmed live bug: WordPress already existed, so `setup` exited
        // before touching credentials — moss must not claim the password it
        // generated for that call.
        let tmp = TempDir::new().unwrap();
        let creds_path = test_creds_path(&tmp);
        let minted = wp_password_for_setup(&creds_path).unwrap();
        let pass = minted.as_str().to_string();
        // The password was handed over first, so the downgrade must REMOVE it.
        record_wp_password(&creds_path, &minted, SetupOutcome::Pending).unwrap();
        record_wp_password(&creds_path, &minted, SetupOutcome::AlreadyInstalled)
            .expect("records the gap");

        let contents = std::fs::read_to_string(&creds_path).unwrap();
        assert!(!contents.contains(&pass), "an unapplied password is never written");
        assert_eq!(parse_stored_password(&contents), None, "no `pass:` line");
        // The file is read by a human when auto-login is unavailable, so the
        // gap has to be explained in it rather than merely left blank.
        assert!(
            contents.contains("moss never applied a password"),
            "the record admits the gap: {contents}"
        );
    }

    #[test]
    fn the_unknown_record_explains_itself_without_parsing_as_a_password() {
        // The record's prose names `pass:` to explain what is missing; comment
        // lines must not be read as fields or that explanation would parse as
        // the very password it says moss does not have.
        let tmp = TempDir::new().unwrap();
        let creds_path = test_creds_path(&tmp);
        write_wp_credentials(&creds_path, None, SetupOutcome::AlreadyInstalled).unwrap();
        let contents = std::fs::read_to_string(&creds_path).unwrap();
        assert!(contents.contains("pass:"), "the prose does mention the key");
        assert_eq!(parse_stored_password(&contents), None);
        assert_eq!(parse_stored_field(&contents, "user"), None);
    }

    #[test]
    fn an_existing_login_survives_a_setup_that_no_ops() {
        // `setup` no-ops on every re-provision of a healthy stack. The password
        // moss applied when it installed WordPress must not be disturbed.
        let tmp = TempDir::new().unwrap();
        let creds_path = test_creds_path(&tmp);
        write_wp_credentials(&creds_path, Some("known-good"), SetupOutcome::Installed).unwrap();
        let before = std::fs::read_to_string(&creds_path).unwrap();

        let stored = wp_password_for_setup(&creds_path).unwrap();
        assert!(matches!(stored, WpPassword::Stored(_)));
        assert_eq!(stored.as_str(), "known-good");
        // Untouched by EVERY outcome, including the pre-setup write: a stored
        // password is already the site's, and nothing this run does is news
        // about it.
        for outcome in [
            SetupOutcome::Pending,
            SetupOutcome::Installed,
            SetupOutcome::AlreadyInstalled,
        ] {
            record_wp_password(&creds_path, &stored, outcome).expect("leaves it alone");
            assert_eq!(
                before,
                std::fs::read_to_string(&creds_path).unwrap(),
                "byte-for-byte untouched after {outcome:?}"
            );
        }
    }

    #[test]
    fn the_stored_password_parses_through_hand_editing() {
        // The file is meant to be opened by a human in a recovery situation, so
        // the parser has to survive one being edited: odd spacing, a tab, a
        // reordered or missing line. Whatever it yields is what a re-provision
        // REUSES instead of minting a login the site has never seen.
        assert_eq!(
            parse_stored_password("user:  alice \npass:\ts3cret\nemail: a@b.c\n").as_deref(),
            Some("s3cret")
        );
        assert_eq!(parse_stored_field("pass: s3cret\n", "user"), None);

        // "No password on file" and "a blank one" are the same answer, and it
        // is the answer that makes `wp_password_for_setup` mint a fresh one.
        assert_eq!(parse_stored_password("user: moss\nemail: a@b.c\n"), None);
        assert_eq!(parse_stored_password("pass:   \n"), None, "blank is not a password");
        assert_eq!(parse_stored_password(""), None);
    }
}
