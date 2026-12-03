//! A process-unique number for each spawned moss child's MCP socket path, so
//! parallel tests never collide on "Address already in use".

use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

pub fn next() -> u32 {
    COUNTER.fetch_add(1, Ordering::Relaxed)
}
