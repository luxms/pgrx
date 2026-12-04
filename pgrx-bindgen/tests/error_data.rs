//LICENSE Portions Copyright 2026 PgCentral Foundation, Inc. <contact@pgcentral.org>
//LICENSE
//LICENSE Use of this source code is governed by the MIT license that can be found in the LICENSE file.

//! Compile and execute the production error copy against upstream and Astra header layouts.

#[path = "../src/build/error_data.rs"]
mod detection;
#[path = "../../pgrx-c-macros/tests/support/rust_oracle.rs"]
mod rust_oracle;

use std::path::PathBuf;

fn consumer(defines: &[&str]) -> (String, Vec<String>) {
    let mut builder = bindgen::Builder::default()
        .header_contents("error_data.h", include_str!("fixtures/error_data.h"))
        .derive_default(true)
        .layout_tests(false);
    for define in defines {
        builder = builder.clang_arg(format!("-D{define}"));
    }
    let bindings =
        builder.generate().expect("bind the original ErrorData field layout").to_string();
    let syntax = syn::parse_file(&bindings).unwrap();
    let cfg = if detection::has_pgac_context(&syntax) {
        vec!["pgrx_error_data_pgac_context".into()]
    } else {
        Vec::new()
    };
    let implementation = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../pgrx-pg-sys/src/submodules/panic/error_data.rs");
    (format!("{bindings}\n{ALLOCATOR}\n#[path = {implementation:?}] mod error_data;\n"), cfg)
}

// Match the backend allocation contract, rejecting interior/double frees and injecting OOM.
const ALLOCATOR: &str = r#"
#[allow(non_upper_case_globals)]
pub static mut ErrorContext: *mut MemoryContextData = std::ptr::null_mut();
pub const MCXT_ALLOC_HUGE: i32 = 1;
pub const MCXT_ALLOC_NO_OOM: i32 = 2;
thread_local! {
    static ALLOCATIONS: std::cell::RefCell<std::collections::BTreeMap<usize, std::alloc::Layout>> = Default::default();
    static ALLOCATION_BUDGET: std::cell::Cell<usize> = const { std::cell::Cell::new(usize::MAX) };
}
#[allow(non_snake_case)]
pub unsafe fn MemoryContextAllocExtended(context: *mut MemoryContextData, size: usize, flags: i32) -> *mut std::ffi::c_void {
    // This test is single-threaded, and all production allocations must use ErrorContext.
    assert_eq!(context, unsafe { ErrorContext });
    assert_eq!(flags, MCXT_ALLOC_HUGE | MCXT_ALLOC_NO_OOM);
    if ALLOCATION_BUDGET.with(|budget| {
        if budget.get() == 0 { true } else { budget.set(budget.get() - 1); false }
    }) { return std::ptr::null_mut(); }
    let layout = std::alloc::Layout::from_size_align(size, 16).unwrap();
    // The checked layout is nonzero for every error/string allocation.
    let ptr = unsafe { std::alloc::alloc(layout) };
    assert!(!ptr.is_null());
    ALLOCATIONS.with(|allocations| { assert!(allocations.borrow_mut().insert(ptr as usize, layout).is_none()); });
    ptr.cast()
}
pub unsafe fn pfree(ptr: *mut std::ffi::c_void) {
    let layout = ALLOCATIONS.with(|allocations| allocations.borrow_mut().remove(&(ptr as usize)))
        .expect("pfree must receive an allocation base, never an interior or freed pointer");
    // The registry proves the matching allocation and layout and removes it exactly once.
    unsafe { std::alloc::dealloc(ptr.cast(), layout); }
}
"#;

#[test]
fn vendor_detection_uses_only_the_selected_error_data_field() {
    for (source, expected) in [
        ("pub struct ErrorData { pub message: *mut u8 }", false),
        ("pub struct Other { pub pgac_context: *mut u8 }", false),
        ("pub fn pgac_context() {} pub struct ErrorData {}", false),
        ("pub struct ErrorData { pub pgac_context: *mut u8 }", true),
    ] {
        assert_eq!(detection::has_pgac_context(&syn::parse_file(source).unwrap()), expected);
    }
}

#[test]
fn error_copy_owns_strings_before_and_after_reconstruction() {
    for defines in [&[][..], &["PGRX_TEST_PGAC_CONTEXT"][..]] {
        let (mut source, cfg) = consumer(defines);
        assert_eq!(!cfg.is_empty(), !defines.is_empty());
        source.push_str(
            r#"
fn main() {
    use std::ffi::{CStr, CString};
    let mut context = MemoryContextData { marker: 123 };
    // This standalone consumer has no backend and never dereferences ErrorContext.
    unsafe { ErrorContext = &mut context; }
    for bytes in [None, Some(&b""[..]), Some(&b"audit\xffdetail"[..])] {
        let message = CString::new("original error").unwrap();
        let audit = bytes.map(|value| CString::new(value).unwrap());
        let mut original = ErrorData::default();
        original.elevel = 20;
        original.sqlerrcode = 12345;
        original.saved_errno = 7;
        original.message = message.as_ptr().cast_mut();
        #[cfg(pgrx_error_data_pgac_context)]
        { original.pgac_context = audit.as_ref().map_or(std::ptr::null_mut(), |s| s.as_ptr().cast_mut()); }
        // All fields are null or point to live, NUL-terminated allocations.
        let copy = unsafe { error_data::ErrorDataCopy::new(&original) };
        drop(message);
        drop(audit);
        // The test's ErrorContext and allocator remain valid through reconstruction and cleanup.
        let allocated = unsafe { copy.in_error_context() }.unwrap();
        // Production reconstruction initialized this live allocation as an ErrorData.
        let restored = unsafe { allocated.as_ref() };
        drop(copy);
        assert_eq!(restored.elevel, 20);
        assert_eq!(restored.sqlerrcode, 12345);
        assert_eq!(restored.saved_errno, 7);
        assert_eq!(restored.assoc_context, &mut context as *mut _);
        let start = allocated.as_ptr() as usize;
        let end = start + std::mem::size_of::<ErrorData>() + b"original error\0".len();
        assert!((start..end).contains(&(restored.message as usize)));
        // Reconstruction wrote a terminated string into the still-live destination.
        assert_eq!(unsafe { CStr::from_ptr(restored.message) }.to_bytes(), b"original error");
        #[cfg(pgrx_error_data_pgac_context)]
        match bytes {
            None => assert!(restored.pgac_context.is_null()),
            Some(expected) => {
                assert!(!(start..end).contains(&(restored.pgac_context as usize)));
                assert!(ALLOCATIONS.with(|a| a.borrow().contains_key(&(restored.pgac_context as usize))));
                // The audit allocation remains live after the original and Rust copy are freed.
                assert_eq!(unsafe { CStr::from_ptr(restored.pgac_context) }.to_bytes(), expected);
            }
        }
        #[cfg(pgrx_error_data_pgac_context)]
        if !restored.pgac_context.is_null() {
            // Model Astra errfinish freeing the audit pointer individually.
            unsafe { pfree(restored.pgac_context.cast()); }
        }
        // Model ErrorContext releasing the remaining error-data allocation.
        unsafe { pfree(allocated.as_ptr().cast()); }
        assert!(ALLOCATIONS.with(|a| a.borrow().is_empty()));
    }
    let message = CString::new("allocation failure").unwrap();
    let mut original = ErrorData::default();
    original.message = message.as_ptr().cast_mut();
    #[cfg(pgrx_error_data_pgac_context)]
    { original.pgac_context = message.as_ptr().cast_mut(); }
    // Both fields point to a live terminated string, and new makes independent copies.
    let copy = unsafe { error_data::ErrorDataCopy::new(&original) };
    for budget in 0..if cfg!(pgrx_error_data_pgac_context) { 2 } else { 1 } {
        ALLOCATION_BUDGET.with(|b| b.set(budget));
        // Allocation failure must return None and release any partial allocation.
        assert!(unsafe { copy.in_error_context() }.is_none());
        assert!(ALLOCATIONS.with(|a| a.borrow().is_empty()));
    }
}
"#,
        );
        rust_oracle::run_rust_with_cfg(&source, &cfg);
    }
}

#[test]
fn unhandled_fields_and_changed_audit_types_remain_compile_errors() {
    for defines in [
        vec!["PGRX_TEST_UNKNOWN_FIELD"],
        vec!["PGRX_TEST_PGAC_CONTEXT", "PGRX_TEST_UNKNOWN_FIELD"],
        vec!["PGRX_TEST_PGAC_CONTEXT", "PGRX_TEST_WRONG_TYPE"],
    ] {
        let (mut source, cfg) = consumer(&defines);
        source.push_str("fn main() {}\n");
        let error = rust_oracle::reject_rust_with_cfg(&source, &cfg);
        assert!(error.contains("missing field") || error.contains("mismatched types"), "{error}");
    }
}
