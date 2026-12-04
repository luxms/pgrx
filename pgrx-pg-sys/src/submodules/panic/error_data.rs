//LICENSE Portions Copyright 2026 PgCentral Foundation, Inc. <contact@pgcentral.org>
//LICENSE
//LICENSE Use of this source code is governed by the MIT license that can be found in the LICENSE file.

//! Rust-owned error fields that survive resets of PostgreSQL memory contexts.

use core::ffi::{CStr, c_char, c_int};
use std::ffi::CString;
use std::ptr::{self, NonNull};

/// Declares `ErrorDataCopy` with the fields of `ErrorData`, which its conversions name without
/// `..`, so a field that Postgres adds is a compile error rather than a field pgrx doesn't copy.
macro_rules! error_data_copy {
    ($($scalar:ident: $ty:ty),* ; $($string:ident),* $(,)?) => {
        /// A Rust-owned copy of every field of a caught ERROR's `ErrorData`, which outlives any
        /// memory context reset.  Its strings are byte for byte, in the server's encoding.
        #[derive(Debug)]
        pub(super) struct ErrorDataCopy {
            $(pub(super) $scalar: $ty,)*
            $(pub(super) $string: Option<CString>,)*
            #[cfg(pgrx_error_data_pgac_context)]
            pgac_context: Option<CString>,
        }

        impl ErrorDataCopy {
            /// # Safety
            ///
            /// Each of `edata`'s strings is null or NUL-terminated.
            pub(super) unsafe fn new(edata: &crate::ErrorData) -> Self {
                let crate::ErrorData { $($scalar,)* $($string,)* #[cfg(pgrx_error_data_pgac_context)] pgac_context, assoc_context: _ } = *edata;
                // SAFETY: the caller vouches for the strings
                unsafe { Self { $($scalar,)* $($string: owned_c_str($string),)*
                    #[cfg(pgrx_error_data_pgac_context)]
                    pgac_context: owned_c_str(pgac_context),
                } }
            }

            /// The bytes the standard strings take with their NULs
            fn strings_len(&self) -> usize {
                [$(&self.$string),*].into_iter().flatten().map(|s| s.as_bytes_with_nul().len()).sum()
            }

            /// This copy as an `ErrorData`, with its strings written from `buf` on.
            ///
            /// # Safety
            ///
            /// `buf` is valid for writes of `self.strings_len()` bytes. When present,
            /// `pgac_context` is null or a separately allocated error-context string.
            unsafe fn error_data(&self, mut buf: *mut c_char,
                #[cfg(pgrx_error_data_pgac_context)] pgac_context: *mut c_char,
            ) -> crate::ErrorData {
                // SAFETY: the caller vouches for `buf`
                unsafe {
                    crate::ErrorData {
                        $($scalar: self.$scalar,)*
                        $($string: write_c_str(&self.$string, &mut buf),)*
                        #[cfg(pgrx_error_data_pgac_context)]
                        pgac_context,
                        // ReThrowError() sets this to ErrorContext anyway
                        assoc_context: crate::ErrorContext,
                    }
                }
            }
        }
    };
}

error_data_copy!(
    elevel: c_int,
    output_to_server: bool,
    output_to_client: bool,
    hide_stmt: bool,
    hide_ctx: bool,
    lineno: c_int,
    sqlerrcode: c_int,
    cursorpos: c_int,
    internalpos: c_int,
    saved_errno: c_int;
    filename,
    funcname,
    domain,
    context_domain,
    message,
    detail,
    detail_log,
    hint,
    context,
    backtrace,
    message_id,
    schema_name,
    table_name,
    column_name,
    datatype_name,
    constraint_name,
    internalquery,
);

impl ErrorDataCopy {
    /// Lays the standard fields out in one `ErrorContext` allocation for `ReThrowError()`.
    /// That copies the strings Postgres frees with an error, but keeps others, such as `filename`, as they
    /// are, so they need memory that lasts until Postgres discards the error, which it does by
    /// resetting `ErrorContext`. Astra audit details use a separate allocation because
    /// the server retains and individually frees that pointer. Returns `None` when
    /// either allocation fails, releasing any partial allocation.
    ///
    /// # Safety
    ///
    /// Call only on the backend thread.
    pub(super) unsafe fn in_error_context(&self) -> Option<NonNull<crate::ErrorData>> {
        let size = size_of::<crate::ErrorData>() + self.strings_len();
        // SAFETY: ErrorContext exists once Postgres can raise an ERROR.  The allocation is
        // MAXALIGNed, which suits ErrorData, and has room for it and then for the strings.  It
        // can't raise, which a guard that has already caught its panic relies on: NO_OOM returns
        // null instead, and HUGE accepts any size these strings can add up to.
        unsafe {
            let edata = NonNull::new(
                crate::MemoryContextAllocExtended(
                    crate::ErrorContext,
                    size,
                    (crate::MCXT_ALLOC_HUGE | crate::MCXT_ALLOC_NO_OOM) as _,
                )
                .cast::<crate::ErrorData>(),
            )?;
            // Astra 15.18 copies pgac_context by pointer in CopyErrorData/ReThrowError,
            // but errfinish frees it individually. It cannot point inside edata's buffer.
            #[cfg(pgrx_error_data_pgac_context)]
            let pgac_context = if let Some(value) = &self.pgac_context {
                let bytes = value.as_bytes_with_nul();
                let audit = crate::MemoryContextAllocExtended(
                    crate::ErrorContext,
                    bytes.len(),
                    (crate::MCXT_ALLOC_HUGE | crate::MCXT_ALLOC_NO_OOM) as _,
                )
                .cast::<c_char>();
                if audit.is_null() {
                    // edata is this function's live allocation, not an interior pointer.
                    crate::pfree(edata.as_ptr().cast());
                    return None;
                }
                ptr::copy_nonoverlapping(bytes.as_ptr().cast::<c_char>(), audit, bytes.len());
                audit
            } else {
                ptr::null_mut()
            };
            edata.write(self.error_data(
                edata.as_ptr().add(1).cast(),
                #[cfg(pgrx_error_data_pgac_context)]
                pgac_context,
            ));
            Some(edata)
        }
    }
}

/// # Safety
///
/// `s` is null or NUL-terminated.
unsafe fn owned_c_str(s: *const c_char) -> Option<CString> {
    // SAFETY: the caller vouches for `s`
    (!s.is_null()).then(|| unsafe { CStr::from_ptr(s) }.to_owned())
}

/// Writes `s` and its NUL at `*buf` and moves `*buf` past them.  Returns where `s` was written,
/// or null for `None`.
///
/// # Safety
///
/// `*buf` is valid for writes of `s` and its NUL.
unsafe fn write_c_str(s: &Option<CString>, buf: &mut *mut c_char) -> *mut c_char {
    let Some(s) = s else { return ptr::null_mut() };
    let bytes = s.as_bytes_with_nul();
    let start = *buf;
    // SAFETY: the caller vouches for the room, and Rust's copy can't overlap Postgres' memory
    unsafe {
        ptr::copy_nonoverlapping(bytes.as_ptr().cast::<c_char>(), start, bytes.len());
        *buf = start.add(bytes.len());
    }
    start
}
