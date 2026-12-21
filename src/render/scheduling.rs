//! Darwin scheduling hints for dedicated threads only. Never change the
//! caller's class, spin for deadlines or require real-time privileges.
fn request(class: u32) {
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(class: u32, relative_priority: i32) -> i32;
    }
    // SAFETY: Darwin pthread/qos.h takes two scalars. Zero is valid for
    // either class. A rejected hint leaves ordinary scheduling in force.
    unsafe {
        let _ = pthread_set_qos_class_self_np(class, 0);
    }
}

pub(crate) fn interactive() {
    const USER_INTERACTIVE: u32 = 0x21;
    request(USER_INTERACTIVE);
}

pub(crate) fn worker() {
    const UTILITY: u32 = 0x11;
    request(UTILITY);
}
