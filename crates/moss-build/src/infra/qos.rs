//! Lowering the calling thread's QoS class (macOS). Background QoS also
//! throttles the thread's disk I/O, which is what long work nobody waits for
//! (the lock folder's sweep) wants. A thread in the middle of a long call
//! cannot be raised again, so nothing a person may come to wait for is lowered.

pub(crate) fn set_background() {
    // SAFETY: changes only the calling thread's own QoS.
    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_BACKGROUND, 0) };
}
