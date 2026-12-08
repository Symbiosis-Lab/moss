//! `moss.com`: the command-line front door to moss on Windows.
//!
//! `moss.exe` is a GUI-subsystem program, so cmd and PowerShell neither wait
//! for it nor see its exit code, and their own `>` and `|` hand it nothing to
//! write to. This console-subsystem program runs the `moss.exe` beside it with
//! the same arguments and the terminal's standard handles, waits, and exits
//! with its code. Windows tries `.com` before `.exe`, so `moss` typed in the
//! install folder, or with it on PATH, runs this.
//!
//! A command that opens a window holds the terminal until that window closes,
//! as `devenv.com` does; `moss.exe` and the Start menu open one without waiting.

use std::process::Command;

fn main() {
    let program = format!("moss{}", std::env::consts::EXE_SUFFIX);
    let moss = std::env::current_exe()
        .map(|me| me.with_file_name(&program))
        .unwrap_or_else(|_| program.into());

    // Ctrl+C reaches moss through the shared console; the shim outlives it to
    // report how moss ended. A handler routine, not the null-handler flag: that
    // flag is inherited and would start moss with Ctrl+C ignored.
    #[cfg(windows)]
    {
        unsafe extern "system" fn stay(_event: u32) -> windows_sys::Win32::Foundation::BOOL {
            1
        }
        // SAFETY: `stay` is a valid handler for the life of the process.
        unsafe {
            windows_sys::Win32::System::Console::SetConsoleCtrlHandler(Some(stay), 1);
        }
    }

    match Command::new(&moss).args(std::env::args_os().skip(1)).status() {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(e) => {
            eprintln!("moss: could not start {}: {e}", moss.display());
            std::process::exit(1);
        }
    }
}
