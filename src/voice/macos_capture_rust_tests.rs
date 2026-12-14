use super::*;

pub(super) mod fake {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    pub(super) struct Fixture {
        pub(super) permission: i32,
        pub(super) request: i32,
        pub(super) start: i32,
        pub(super) null_handle: bool,
        pub(super) samples: Vec<f32>,
        pub(super) frames: Option<usize>,
        pub(super) sample_rate: f64,
        pub(super) calls: Vec<&'static str>,
    }

    thread_local! {
        pub(super) static ABI: RefCell<Fixture> = RefCell::new(Fixture::default());
    }

    pub(in super::super) unsafe extern "C" fn mercury_mac_capture_permission_status() -> i32 {
        ABI.with_borrow_mut(|abi| {
            abi.calls.push("status");
            abi.permission
        })
    }

    pub(in super::super) unsafe extern "C" fn mercury_mac_capture_request_permission() -> i32 {
        ABI.with_borrow_mut(|abi| {
            abi.calls.push("request");
            abi.request
        })
    }

    pub(in super::super) unsafe extern "C" fn mercury_mac_capture_start(
        out: *mut *mut c_void,
    ) -> i32 {
        ABI.with_borrow_mut(|abi| {
            abi.calls.push("start");
            if abi.start == 0 && !abi.null_handle {
                // SAFETY: the wrapper passes a writable out parameter.
                unsafe { *out = Box::into_raw(Box::new(std::mem::take(&mut abi.samples))).cast() };
            }
            abi.start
        })
    }

    pub(in super::super) unsafe extern "C" fn mercury_mac_capture_stop(
        handle: *mut c_void,
    ) -> RawPcm {
        ABI.with_borrow_mut(|abi| {
            abi.calls.push("stop");
            // SAFETY: the handle is a live Vec allocated by fake start.
            let samples = unsafe { &*handle.cast::<Vec<f32>>() };
            RawPcm {
                samples: if samples.is_empty() {
                    ptr::null()
                } else {
                    samples.as_ptr()
                },
                frames: abi.frames.unwrap_or(samples.len()),
                sample_rate: abi.sample_rate,
            }
        })
    }

    pub(in super::super) unsafe extern "C" fn mercury_mac_capture_cancel(_handle: *mut c_void) {
        ABI.with_borrow_mut(|abi| abi.calls.push("cancel"));
    }

    pub(in super::super) unsafe extern "C" fn mercury_mac_capture_destroy(handle: *mut c_void) {
        ABI.with_borrow_mut(|abi| abi.calls.push("destroy"));
        // SAFETY: the wrapper owns the allocation from fake start and destroys it once.
        drop(unsafe { Box::from_raw(handle.cast::<Vec<f32>>()) });
    }
}

use fake::{Fixture, ABI};

fn assert_calls(expected: &[&str]) {
    ABI.with_borrow(|abi| assert_eq!(abi.calls, expected));
}

#[test]
fn stop_returns_owned_samples() {
    ABI.with_borrow_mut(|abi| {
        abi.samples = vec![0.25, -0.5];
        abi.sample_rate = 48_000.0;
    });
    let pcm = Session::start().unwrap().stop().unwrap().unwrap();
    assert_calls(&["start", "stop", "destroy"]);
    assert_eq!(pcm.samples, [0.25, -0.5]);
    assert_eq!(pcm.sample_rate, 48_000.0);
}

#[test]
fn empty_pcm_is_not_an_error() {
    assert_eq!(Session::start().unwrap().stop(), Ok(None));
    assert_calls(&["start", "stop", "destroy"]);
}

#[test]
fn invalid_pcm_is_rejected_and_handle_destroyed() {
    for (samples, frames, rate) in [
        (vec![], 1, 48_000.0),
        (vec![0.25], 0, 48_000.0),
        (vec![0.25], 31, 1.0),
        (vec![0.25], 1, f64::NAN),
    ] {
        ABI.with_borrow_mut(|abi| {
            *abi = Fixture {
                samples,
                frames: Some(frames),
                sample_rate: rate,
                ..Fixture::default()
            }
        });
        assert_eq!(
            Session::start().unwrap().stop(),
            Err(CaptureError::InvalidResponse)
        );
        assert_calls(&["start", "stop", "destroy"]);
    }
}

#[test]
fn cancel_never_reads_pcm() {
    Session::start().unwrap().cancel();
    assert_calls(&["start", "cancel", "destroy"]);
}

#[test]
fn dropping_active_session_destroys_it_without_reading_pcm() {
    drop(Session::start().unwrap());
    assert_calls(&["start", "destroy"]);
}

#[test]
fn failed_start_does_not_request_permission_or_destroy() {
    for (code, expected) in [
        (1, CaptureError::PermissionRequired),
        (2, CaptureError::PermissionUnavailable),
        (3, CaptureError::MissingUsageDescription),
        (4, CaptureError::Unavailable),
        (-1, CaptureError::UnknownStatus(-1)),
    ] {
        ABI.with_borrow_mut(|abi| {
            *abi = Fixture {
                start: code,
                ..Fixture::default()
            }
        });
        assert_eq!(Session::start().unwrap_err(), expected);
        assert_calls(&["start"]);
    }
}

#[test]
fn successful_start_requires_a_handle() {
    ABI.with_borrow_mut(|abi| abi.null_handle = true);
    assert_eq!(Session::start().unwrap_err(), CaptureError::InvalidResponse);
    assert_calls(&["start"]);
}

#[test]
fn permission_request_does_not_imply_authorization() {
    ABI.with_borrow_mut(|abi| abi.permission = 1);
    assert_eq!(permission_status(), Ok(Permission::NotDetermined));
    assert_eq!(request_permission(), Ok(()));
    assert_eq!(permission_status(), Ok(Permission::NotDetermined));
    ABI.with_borrow_mut(|abi| abi.permission = 2);
    assert_eq!(permission_status(), Ok(Permission::DeniedOrRestricted));
    ABI.with_borrow_mut(|abi| abi.permission = 0);
    assert_eq!(permission_status(), Ok(Permission::Authorized));
    ABI.with_borrow_mut(|abi| abi.request = 3);
    assert_eq!(
        request_permission(),
        Err(CaptureError::MissingUsageDescription)
    );
    assert_calls(&["status", "request", "status", "status", "status", "request"]);
}

#[test]
fn native_symbols_link_without_calling_them() {
    // Coerce function items (zero-sized) to real addresses to force symbol resolution.
    std::hint::black_box([
        native::mercury_mac_capture_permission_status as *const (),
        native::mercury_mac_capture_request_permission as *const (),
        native::mercury_mac_capture_start as *const (),
        native::mercury_mac_capture_stop as *const (),
        native::mercury_mac_capture_cancel as *const (),
        native::mercury_mac_capture_destroy as *const (),
    ]);
}
