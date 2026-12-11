//! Private adapter; deliberately not called by Mercury's startup or UI.
#![allow(dead_code)] // No product call site until capture is explicitly enabled.

use std::ffi::c_void;
use std::ptr::{self, NonNull};

#[repr(C)]
struct RawPcm {
    samples: *const f32,
    frames: usize,
    sample_rate: f64,
}

mod native {
    use super::{c_void, RawPcm};

    unsafe extern "C" {
        pub(super) fn mercury_mac_capture_permission_status() -> i32;
        pub(super) fn mercury_mac_capture_request_permission() -> i32;
        pub(super) fn mercury_mac_capture_start(out: *mut *mut c_void) -> i32;
        pub(super) fn mercury_mac_capture_stop(handle: *mut c_void) -> RawPcm;
        pub(super) fn mercury_mac_capture_cancel(handle: *mut c_void);
        pub(super) fn mercury_mac_capture_destroy(handle: *mut c_void);
    }
}

#[cfg(not(test))]
use native as sys;
#[cfg(test)]
use tests::fake as sys;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Permission {
    Authorized,
    NotDetermined,
    DeniedOrRestricted,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum CaptureError {
    PermissionRequired,
    PermissionUnavailable,
    MissingUsageDescription,
    Unavailable,
    UnknownStatus(i32),
    InvalidResponse,
}

// Keep these values in sync with macos_capture.h.
fn status(code: i32) -> Result<(), CaptureError> {
    match code {
        0 => Ok(()),
        1 => Err(CaptureError::PermissionRequired),
        2 => Err(CaptureError::PermissionUnavailable),
        3 => Err(CaptureError::MissingUsageDescription),
        4 => Err(CaptureError::Unavailable),
        other => Err(CaptureError::UnknownStatus(other)),
    }
}

/// Non-prompting status query; does not open the input.
pub(super) fn permission_status() -> Result<Permission, CaptureError> {
    // SAFETY: no arguments or caller-owned resources.
    match status(unsafe { sys::mercury_mac_capture_permission_status() }) {
        Ok(()) => Ok(Permission::Authorized),
        Err(CaptureError::PermissionRequired) => Ok(Permission::NotDetermined),
        Err(CaptureError::PermissionUnavailable) => Ok(Permission::DeniedOrRestricted),
        Err(other) => Err(other),
    }
}

/// Only for an explicit user gesture. Success does not imply authorization.
pub(super) fn request_permission() -> Result<(), CaptureError> {
    // SAFETY: no arguments or caller-owned resources.
    status(unsafe { sys::mercury_mac_capture_request_permission() })
}

#[derive(Debug, PartialEq)]
pub(super) struct Pcm {
    pub(super) samples: Vec<f32>,
    pub(super) sample_rate: f64,
}

/// Unique owner of the native session; not Send or Sync.
#[derive(Debug)]
pub(super) struct Session(NonNull<c_void>);

impl Session {
    /// Requires prior authorization; never requests permission.
    pub(super) fn start() -> Result<Self, CaptureError> {
        let mut handle = ptr::null_mut();
        // SAFETY: `handle` is a writable out parameter; ownership transfers on success.
        status(unsafe { sys::mercury_mac_capture_start(&mut handle) })?;
        NonNull::new(handle)
            .map(Self)
            .ok_or(CaptureError::InvalidResponse)
    }

    pub(super) fn stop(self) -> Result<Option<Pcm>, CaptureError> {
        // SAFETY: we own the live handle and serialize all operations by consuming self.
        let raw = unsafe { sys::mercury_mac_capture_stop(self.0.as_ptr()) };
        if raw.frames == 0 && raw.samples.is_null() {
            return Ok(None);
        }
        // Enforce the native adapter's sample-rate and 30 s frame bounds before reading.
        if !(1.0..=192_000.0).contains(&raw.sample_rate)
            || raw.frames == 0
            || raw.frames > (30.0 * raw.sample_rate) as usize
            || raw.samples.is_null()
            || !raw.samples.is_aligned()
        {
            return Err(CaptureError::InvalidResponse);
        }
        // SAFETY: the C ABI promises initialized float samples valid until destruction.
        // Copy while self still owns the handle; Drop then invalidates the native buffer.
        let samples = unsafe { std::slice::from_raw_parts(raw.samples, raw.frames) }.to_vec();
        Ok(Some(Pcm {
            samples,
            sample_rate: raw.sample_rate,
        }))
    }

    pub(super) fn cancel(self) {
        // SAFETY: the unique handle remains valid for Drop after native cancellation.
        unsafe { sys::mercury_mac_capture_cancel(self.0.as_ptr()) };
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: this is the sole owner; destruction also stops and discards a live session.
        unsafe { sys::mercury_mac_capture_destroy(self.0.as_ptr()) };
    }
}

#[cfg(test)]
#[path = "macos_capture_rust_tests.rs"]
mod tests;
