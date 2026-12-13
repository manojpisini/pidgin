//! C ABI for embedding Pidgin from C, C++, Go (cgo), or other FFI hosts.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::path::Path;

use crate::cbor::encode_packet_cbor;
use crate::expander::expand_to_run_packet;
use crate::parser::parse_packet;
use crate::registry::{
    compute_policy_hash, load_action_registry, load_safety_rules, load_workflow_registry,
};
use crate::resolver::{ResolutionStatus, ResolverContext, load_aliases, resolve_all};
use crate::router::route;
use crate::safety::{check_resolved_refs_safety, check_safety};
use crate::validator::schema::validate_schema;
use crate::validator::syntax::validate_syntax;

static VERSION_CSTR: &[u8] = concat!(env!("CARGO_PKG_VERSION"), "\0").as_bytes();

fn write_out_string(out: *mut *mut c_char, value: String) {
    if !out.is_null()
        && let Ok(cstr) = CString::new(value)
    {
        unsafe {
            *out = cstr.into_raw();
        }
    }
}

fn cstr_to_str<'a>(ptr: *const c_char) -> Result<&'a str, i32> {
    if ptr.is_null() {
        return Err(-1);
    }
    unsafe { CStr::from_ptr(ptr) }.to_str().map_err(|_| 1)
}

/// Return the static NUL-terminated core version string (do not free).
#[unsafe(no_mangle)]
pub extern "C" fn pidgin_version() -> *const c_char {
    VERSION_CSTR.as_ptr().cast::<c_char>()
}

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
    let Ok(input) = cstr_to_str(pgn_utf8) else {
        return if pgn_utf8.is_null() { -1 } else { 1 };
    };
    let Ok(packet) = parse_packet(input) else {
        return 1;
    };
    if !validate_syntax(&packet).is_empty() {
        return 1;
    }
    write_out_string(out_sha256, packet.canonical_sha256());
    0
}

/// Return the deterministic canonical `.pgn` text for a valid packet.
/// Returns `0` on success, `1` on parse error, or `-1` on null pointer.
///
/// # Safety
/// `pgn_utf8` must be a valid NUL-terminated UTF-8 C string, and `out_canonical` (if non-null)
/// must point to writable memory for a `*mut c_char`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pidgin_canonical_pgn(
    pgn_utf8: *const c_char,
    out_canonical: *mut *mut c_char,
) -> i32 {
    let Ok(input) = cstr_to_str(pgn_utf8) else {
        return if pgn_utf8.is_null() { -1 } else { 1 };
    };
    let Ok(packet) = parse_packet(input) else {
        return 1;
    };
    write_out_string(out_canonical, packet.canonicalize());
    0
}

/// Parse a `.pgn` packet and serialize its AST as JSON.
/// Returns `0` on success, `1` on parse error, or `-1` on null pointer.
///
/// # Safety
/// `pgn_utf8` must be a valid NUL-terminated UTF-8 C string, and `out_json` (if non-null)
/// must point to writable memory for a `*mut c_char`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pidgin_parse_json(
    pgn_utf8: *const c_char,
    out_json: *mut *mut c_char,
) -> i32 {
    let Ok(input) = cstr_to_str(pgn_utf8) else {
        return if pgn_utf8.is_null() { -1 } else { 1 };
    };
    let packet = match parse_packet(input) {
        Ok(p) => p,
        Err(e) => {
            let err_json = serde_json::json!({
                "schema": 1,
                "ok": false,
                "exit": 1,
                "stage": "parse",
                "errors": [e.to_string()],
            });
            write_out_string(out_json, err_json.to_string());
            return 1;
        }
    };
    let json = serde_json::json!({
        "schema": 1,
        "ok": true,
        "exit": 0,
        "canonical_sha256": packet.canonical_sha256(),
        "packet": packet,
    });
    write_out_string(out_json, json.to_string());
    0
}

/// Run full syntax, schema, and safety checks against a host `.pidgin/` directory.
/// Returns `0` if allowed, `1` on parse/validation error, `2` if safety blocked,
/// `4` on host config error, or `-1` on null pointer.
///
/// # Safety
/// `pgn_utf8` and `host_root_utf8` must be valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pidgin_check_json(
    pgn_utf8: *const c_char,
    host_root_utf8: *const c_char,
    out_json: *mut *mut c_char,
) -> i32 {
    let Ok(input) = cstr_to_str(pgn_utf8) else {
        return if pgn_utf8.is_null() { -1 } else { 1 };
    };
    let Ok(host_str) = cstr_to_str(host_root_utf8) else {
        return if host_root_utf8.is_null() { -1 } else { 4 };
    };
    let host_root = Path::new(host_str);
    let config_dir = host_root.join(".pidgin");
    let Ok(workflows) = load_workflow_registry(&config_dir.join("WORKFLOW_REGISTRY.yaml")) else {
        write_out_string(
            out_json,
            serde_json::json!({"schema": 1, "ok": false, "exit": 4, "stage": "config", "errors": ["failed to load WORKFLOW_REGISTRY.yaml"]}).to_string(),
        );
        return 4;
    };
    let Ok(actions) = load_action_registry(&config_dir.join("ACTION_REGISTRY.yaml")) else {
        write_out_string(
            out_json,
            serde_json::json!({"schema": 1, "ok": false, "exit": 4, "stage": "config", "errors": ["failed to load ACTION_REGISTRY.yaml"]}).to_string(),
        );
        return 4;
    };
    let Ok(safety_rules) = load_safety_rules(&config_dir.join("SAFETY_RULES.yaml")) else {
        write_out_string(
            out_json,
            serde_json::json!({"schema": 1, "ok": false, "exit": 4, "stage": "config", "errors": ["failed to load SAFETY_RULES.yaml"]}).to_string(),
        );
        return 4;
    };

    let packet = match parse_packet(input) {
        Ok(p) => p,
        Err(e) => {
            write_out_string(
                out_json,
                serde_json::json!({"schema": 1, "ok": false, "exit": 1, "stage": "parse", "errors": [e.to_string()]}).to_string(),
            );
            return 1;
        }
    };

    let mut errors: Vec<String> = validate_syntax(&packet)
        .into_iter()
        .map(|e| format!("[{}] {}", e.code, e.message))
        .collect();
    errors.extend(
        validate_schema(&packet, &workflows)
            .into_iter()
            .map(|e| format!("[{}] {}", e.code, e.message)),
    );
    let valid = errors.is_empty();
    let safety = check_safety(&packet, &actions, &safety_rules, &workflows);
    let exit_code = if !valid {
        1
    } else if safety.blocked {
        2
    } else {
        0
    };
    let rule = safety.fired_rules.first().map(|r| r.to_string());
    let stage = if !valid {
        "validate"
    } else if safety.blocked {
        "safety"
    } else {
        "ok"
    };
    let json = serde_json::json!({
        "schema": 1,
        "ok": exit_code == 0,
        "exit": exit_code,
        "stage": stage,
        "rule": rule,
        "valid": valid,
        "errors": errors,
        "safety": safety,
        "policy_sha256": compute_policy_hash(host_root),
    });
    write_out_string(out_json, json.to_string());
    exit_code
}

/// Run the full pipeline (parse, validate, safety, resolve, expand, route) and return JSON.
/// Returns `0` on success, `1` on validation error, `2` on safety block, `3` on unresolved
/// required input, `4` on config error, or `-1` on null pointer.
///
/// # Safety
/// `pgn_utf8` and `host_root_utf8` must be valid NUL-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pidgin_expand_json(
    pgn_utf8: *const c_char,
    host_root_utf8: *const c_char,
    out_json: *mut *mut c_char,
) -> i32 {
    let Ok(input) = cstr_to_str(pgn_utf8) else {
        return if pgn_utf8.is_null() { -1 } else { 1 };
    };
    let Ok(host_str) = cstr_to_str(host_root_utf8) else {
        return if host_root_utf8.is_null() { -1 } else { 4 };
    };
    let host_root = Path::new(host_str);
    let config_dir = host_root.join(".pidgin");
    let (Ok(workflows), Ok(actions), Ok(safety_rules), Ok(aliases)) = (
        load_workflow_registry(&config_dir.join("WORKFLOW_REGISTRY.yaml")),
        load_action_registry(&config_dir.join("ACTION_REGISTRY.yaml")),
        load_safety_rules(&config_dir.join("SAFETY_RULES.yaml")),
        load_aliases(&config_dir.join("REFERENCE_ALIASES.yaml")),
    ) else {
        write_out_string(
            out_json,
            serde_json::json!({"schema": 1, "ok": false, "exit": 4, "stage": "config", "errors": ["failed to load host .pidgin/ registries"]}).to_string(),
        );
        return 4;
    };

    let packet = match parse_packet(input) {
        Ok(p) => p,
        Err(e) => {
            write_out_string(
                out_json,
                serde_json::json!({"schema": 1, "ok": false, "exit": 1, "stage": "parse", "errors": [e.to_string()]}).to_string(),
            );
            return 1;
        }
    };

    let mut errors: Vec<String> = validate_syntax(&packet)
        .into_iter()
        .map(|e| format!("[{}] {}", e.code, e.message))
        .collect();
    errors.extend(
        validate_schema(&packet, &workflows)
            .into_iter()
            .map(|e| format!("[{}] {}", e.code, e.message)),
    );
    if !errors.is_empty() {
        write_out_string(
            out_json,
            serde_json::json!({"schema": 1, "ok": false, "exit": 1, "stage": "validate", "errors": errors}).to_string(),
        );
        return 1;
    }

    let safety = check_safety(&packet, &actions, &safety_rules, &workflows);
    if safety.blocked {
        let rule = safety.fired_rules.first().map(|r| r.to_string());
        write_out_string(
            out_json,
            serde_json::json!({"schema": 1, "ok": false, "exit": 2, "stage": "safety", "rule": rule, "safety": safety}).to_string(),
        );
        return 2;
    }

    let required_inputs = packet
        .fields
        .get("wf")
        .and_then(|v| match v {
            crate::ast::FieldValue::Scalar(s) => workflows.workflows.get(s),
            _ => None,
        })
        .map(|w| w.required_inputs.clone())
        .unwrap_or_default();
    let canonical_host = host_root.canonicalize().unwrap_or_else(|_| host_root.to_path_buf());
    let ctx = ResolverContext {
        host_root: canonical_host,
        aliases,
        required_inputs,
    };
    let resolved = resolve_all(&packet, &ctx);
    let post_safety = check_resolved_refs_safety(&resolved, &safety_rules.private_paths);
    if !post_safety.is_empty() {
        write_out_string(
            out_json,
            serde_json::json!({"schema": 1, "ok": false, "exit": 2, "stage": "safety", "rule": "SG-4", "errors": ["resolved reference violates private path rule"]}).to_string(),
        );
        return 2;
    }
    if resolved
        .iter()
        .any(|r| r.required && r.status != ResolutionStatus::Resolved)
    {
        write_out_string(
            out_json,
            serde_json::json!({"schema": 1, "ok": false, "exit": 3, "stage": "resolve", "rule": "SG-8", "resolved": resolved}).to_string(),
        );
        return 3;
    }

    let decision = route(&packet, &workflows, &safety);
    let expanded = expand_to_run_packet(&packet, &resolved, &safety, &workflows);
    let json = serde_json::json!({
        "schema": 1,
        "ok": true,
        "exit": 0,
        "expanded": expanded,
        "resolved": resolved,
        "route": decision,
    });
    write_out_string(out_json, json.to_string());
    0
}

/// Encode a `.pgn` packet into deterministic RFC 8949 CBOR bytes.
/// Returns `0` on success, `1` on parse error, or `-1` on null pointer.
/// Free the output buffer with `pidgin_free_bytes`.
///
/// # Safety
/// `pgn_utf8` must be a valid NUL-terminated UTF-8 C string; `out_ptr` and `out_len` must be non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pidgin_cbor_encode(
    pgn_utf8: *const c_char,
    out_ptr: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    if pgn_utf8.is_null() || out_ptr.is_null() || out_len.is_null() {
        return -1;
    }
    let Ok(input) = cstr_to_str(pgn_utf8) else {
        return 1;
    };
    let Ok(packet) = parse_packet(input) else {
        return 1;
    };
    let mut bytes = encode_packet_cbor(&packet).into_boxed_slice();
    let len = bytes.len();
    let ptr = bytes.as_mut_ptr();
    std::mem::forget(bytes);
    unsafe {
        *out_ptr = ptr;
        *out_len = len;
    }
    0
}

/// Free a byte buffer allocated by `pidgin_cbor_encode`.
///
/// # Safety
/// `ptr` and `len` must match a buffer returned by `pidgin_cbor_encode`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pidgin_free_bytes(ptr: *mut u8, len: usize) {
    if !ptr.is_null() && len > 0 {
        unsafe {
            let slice = std::ptr::slice_from_raw_parts_mut(ptr, len);
            drop(Box::from_raw(slice));
        }
    }
}

/// Free a string allocated by Pidgin FFI functions.
///
/// # Safety
/// `ptr` must be null or a pointer previously returned by a Pidgin FFI function.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pidgin_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            drop(CString::from_raw(ptr));
        }
    }
}
