use std::ffi::{CStr, CString};

use pidgin_protocol::ffi::{
    pidgin_canonical_pgn, pidgin_cbor_encode, pidgin_check_json, pidgin_expand_json,
    pidgin_free_bytes, pidgin_free_string, pidgin_parse_json, pidgin_version,
};
use pidgin_protocol::parser::parse_packet;
use pidgin_protocol::validator::syntax::validate_syntax;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

fn take_c_string(ptr: *mut std::os::raw::c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let s = unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned();
    unsafe { pidgin_free_string(ptr) };
    s
}

#[pyfunction]
fn version() -> String {
    unsafe { CStr::from_ptr(pidgin_version()) }
        .to_string_lossy()
        .into_owned()
}

#[pyfunction]
fn validate_packet(pgn: &str) -> PyResult<String> {
    let packet = parse_packet(pgn).map_err(|e| PyValueError::new_err(e.to_string()))?;
    let errs = validate_syntax(&packet);
    if !errs.is_empty() {
        let msg = errs
            .into_iter()
            .map(|e| format!("[{}] {}", e.code, e.message))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(PyValueError::new_err(msg));
    }
    Ok(packet.canonical_sha256())
}

#[pyfunction]
fn canonical_sha256(pgn: &str) -> PyResult<String> {
    let packet = parse_packet(pgn).map_err(|e| PyValueError::new_err(e.to_string()))?;
    Ok(packet.canonical_sha256())
}

#[pyfunction]
fn canonical_pgn(pgn: &str) -> PyResult<String> {
    let c_pgn = CString::new(pgn).map_err(|e| PyValueError::new_err(e.to_string()))?;
    let mut out_ptr: *mut std::os::raw::c_char = std::ptr::null_mut();
    let rc = unsafe { pidgin_canonical_pgn(c_pgn.as_ptr(), &mut out_ptr) };
    if rc != 0 {
        return Err(PyValueError::new_err("failed to canonicalize packet"));
    }
    Ok(take_c_string(out_ptr))
}

#[pyfunction]
fn parse_json(pgn: &str) -> PyResult<(i32, String)> {
    let c_pgn = CString::new(pgn).map_err(|e| PyValueError::new_err(e.to_string()))?;
    let mut out_ptr: *mut std::os::raw::c_char = std::ptr::null_mut();
    let rc = unsafe { pidgin_parse_json(c_pgn.as_ptr(), &mut out_ptr) };
    Ok((rc, take_c_string(out_ptr)))
}

#[pyfunction]
#[pyo3(signature = (pgn, host=".".to_string()))]
fn check_json(pgn: &str, host: String) -> PyResult<(i32, String)> {
    let c_pgn = CString::new(pgn).map_err(|e| PyValueError::new_err(e.to_string()))?;
    let c_host = CString::new(host).map_err(|e| PyValueError::new_err(e.to_string()))?;
    let mut out_ptr: *mut std::os::raw::c_char = std::ptr::null_mut();
    let rc = unsafe { pidgin_check_json(c_pgn.as_ptr(), c_host.as_ptr(), &mut out_ptr) };
    Ok((rc, take_c_string(out_ptr)))
}

#[pyfunction]
#[pyo3(signature = (pgn, host=".".to_string()))]
fn expand_json(pgn: &str, host: String) -> PyResult<(i32, String)> {
    let c_pgn = CString::new(pgn).map_err(|e| PyValueError::new_err(e.to_string()))?;
    let c_host = CString::new(host).map_err(|e| PyValueError::new_err(e.to_string()))?;
    let mut out_ptr: *mut std::os::raw::c_char = std::ptr::null_mut();
    let rc = unsafe { pidgin_expand_json(c_pgn.as_ptr(), c_host.as_ptr(), &mut out_ptr) };
    Ok((rc, take_c_string(out_ptr)))
}

#[pyfunction]
fn cbor_encode(pgn: &str) -> PyResult<Vec<u8>> {
    let c_pgn = CString::new(pgn).map_err(|e| PyValueError::new_err(e.to_string()))?;
    let mut ptr: *mut u8 = std::ptr::null_mut();
    let mut len: usize = 0;
    let rc = unsafe { pidgin_cbor_encode(c_pgn.as_ptr(), &mut ptr, &mut len) };
    if rc != 0 {
        return Err(PyValueError::new_err("failed to encode packet to CBOR"));
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
    let vec = slice.to_vec();
    unsafe { pidgin_free_bytes(ptr, len) };
    Ok(vec)
}

#[pymodule]
fn _pidgin_native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(version, m)?)?;
    m.add_function(wrap_pyfunction!(validate_packet, m)?)?;
    m.add_function(wrap_pyfunction!(canonical_sha256, m)?)?;
    m.add_function(wrap_pyfunction!(canonical_pgn, m)?)?;
    m.add_function(wrap_pyfunction!(parse_json, m)?)?;
    m.add_function(wrap_pyfunction!(check_json, m)?)?;
    m.add_function(wrap_pyfunction!(expand_json, m)?)?;
    m.add_function(wrap_pyfunction!(cbor_encode, m)?)?;
    Ok(())
}
