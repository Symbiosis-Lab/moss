//! Every command's future stays small enough to cross the UI thread.
//!
//! Tauri moves an async command's future by value through the generated
//! handler, `respond_async_serialized` and `async_runtime::spawn`, each frame
//! holding copies of it, on the thread that received the invoke. On Windows
//! that thread has a 1 MB stack: a 68 KB future, copied that many times,
//! overflowed it before the command ran. A large future is almost always an
//! unboxed await of the build pipeline; box it (`crate::build::run_pipeline`
//! does). The bound is calibrated on debug builds.

/// The size of what `f` returns, read from its type, so no `AppHandle` or
/// `State` has to be built. A future's layout is one size in every state,
/// so this equals `size_of_val` on the unawaited future.
trait ReturnSize<Args> {
    fn return_size(&self) -> usize;
}

macro_rules! impl_return_size {
    ($($a:ident),*) => {
        impl<F, R, $($a),*> ReturnSize<($($a,)*)> for F
        where
            F: Fn($($a),*) -> R,
        {
            fn return_size(&self) -> usize {
                std::mem::size_of::<R>()
            }
        }
    };
}
impl_return_size!();
impl_return_size!(A1);
impl_return_size!(A1, A2);
impl_return_size!(A1, A2, A3);
impl_return_size!(A1, A2, A3, A4);
impl_return_size!(A1, A2, A3, A4, A5);
impl_return_size!(A1, A2, A3, A4, A5, A6);
impl_return_size!(A1, A2, A3, A4, A5, A6, A7);
impl_return_size!(A1, A2, A3, A4, A5, A6, A7, A8);
impl_return_size!(A1, A2, A3, A4, A5, A6, A7, A8, A9);
impl_return_size!(A1, A2, A3, A4, A5, A6, A7, A8, A9, A10);

/// Stands in for tauri-specta's macro inside `command_list!`, so the test
/// walks the same table the app routes.
macro_rules! collect_commands {
    ($($cmd:path),* $(,)?) => {
        vec![$((stringify!($cmd), ReturnSize::return_size(&$cmd))),*]
    };
}

fn sizes() -> Vec<(&'static str, usize)> {
    use super::*;
    command_list!(tasks_dev::dev_simulate_panel_task,)
}

/// Well above every command today and below any command that awaits the
/// build pipeline inline.
const MAX_COMMAND_FUTURE: usize = 20 * 1024;

#[test]
fn every_command_future_is_small() {
    let mut sizes = sizes();
    sizes.sort_by(|a, b| b.1.cmp(&a.1));
    let large: Vec<_> = sizes.iter().filter(|(_, s)| *s > MAX_COMMAND_FUTURE).collect();
    assert!(
        large.is_empty(),
        "command futures over {MAX_COMMAND_FUTURE} bytes (box the large await inside): {large:?}"
    );
}
