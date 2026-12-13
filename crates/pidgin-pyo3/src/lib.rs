use pidgin_lang::parser::parse_packet;
use pidgin_lang::validator::syntax::validate_syntax;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

#[pyfunction]
fn validate_packet(pgn: &str) -> PyResult<String> {
    let packet = parse_packet(pgn).map_err(|e| PyValueError::new_err(e.to_string()))?;
    let errs = validate_syntax(&packet);
    if !errs.is_empty() {
        let msg = errs
            .into_iter()
            .map(|e| e.to_string())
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

#[pymodule]
fn _pidgin_native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(validate_packet, m)?)?;
    m.add_function(wrap_pyfunction!(canonical_sha256, m)?)?;
    Ok(())
}
