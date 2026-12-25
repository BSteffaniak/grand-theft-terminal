//! Best-effort Darwin QoS for the host, independent of client rendering.
use std::{io, thread};

const USER_INITIATED: u32 = 0x19;
const DEFAULT: u32 = 0x15;

fn request(class: u32) {
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(class: u32, relative_priority: i32) -> i32;
    }
    // SAFETY: Darwin pthread/qos.h takes two scalars; zero is a valid
    // relative priority for both classes. Denial is not a host failure.
    unsafe {
        let _ = pthread_set_qos_class_self_np(class, 0);
    }
}

pub(super) fn connection_worker() {
    // Restore the normal pthread class before doing any TLS or socket work.
    request(DEFAULT);
}

pub(super) fn run(body: impl FnOnce() -> io::Result<()> + Send) -> io::Result<()> {
    // Never reclassify the caller, even when serving from a test thread.
    thread::scope(|scope| {
        thread::Builder::new()
            .name("gtt-authority".into())
            .spawn_scoped(scope, move || {
                request(USER_INITIATED);
                body()
            })?
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class() -> u32 {
        unsafe extern "C" {
            fn qos_class_self() -> u32;
        }
        // SAFETY: sys/qos.h queries the current thread without arguments.
        unsafe { qos_class_self() }
    }

    #[test]
    fn joined_authority_preserves_caller_and_error() {
        let caller = (thread::current().id(), class());
        let mut finished = false;
        let result = run(|| {
            assert_ne!(thread::current().id(), caller.0);
            thread::spawn(|| {
                connection_worker();
                assert_ne!(class(), USER_INITIATED);
            })
            .join()
            .unwrap();
            finished = true;
            Err(io::ErrorKind::InvalidData.into())
        });
        assert!(finished);
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert_eq!(class(), caller.1);
    }
}
