//! Minimal C ABI for embedding Pidgin from C, C++, Go (cgo), or other FFI hosts.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;

use crate::parser::parse_packet;
use crate::validator::syntax::validate_syntax;

/// Parse and syntax-validate a `.pgn` packet string.
/// Returns `0` on success, `1` on parse/syntax error, or `-1` on null pointer.
/// If `out_sha256` is non-null and parsing succeeds, writes a heap-allocated C string
/// containing the canonical SHA-256 hex digest (free with `pidgin_free_string`).
///
/// # Safety
/// `pgn_utf8` must be a valid NUL-terminated UTF-8 C string, and `out_sha256` (if non-null)
/// must point to writable memory for a `*mut c_char`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pidgin_validate_packet(
    pgn_utf8: *const c_char,
    out_sha256: *mut *mut c_char,
) -> i32 {
    if pgn_utf8.is_null() {
        return -1;
    }
    let Ok(input) = (unsafe { CStr::from_ptr(pgn_utf8) }).to_str() else {
        return 1;
    };
    let Ok(packet) = parse_packet(input) else {
        return 1;
    };
    if !validate_syntax(&packet).is_empty() {
        return 1;
    }
    if !out_sha256.is_null()
        && let Ok(cstr) = CString::new(packet.canonical_sha256())
    {
        unsafe {
            *out_sha256 = cstr.into_raw();
        }
    }
    0
}

/// Free a string allocated by Pidgin FFI functions.
///
/// # Safety
/// `ptr` must be null or a pointer previously returned by `pidgin_validate_packet`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pidgin_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            drop(CString::from_raw(ptr));
        }
    }
}
