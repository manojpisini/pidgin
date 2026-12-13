//! Reporting: terminal summary, coverage matrix, JUnit XML, JSON, and HTML.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::scenario::ScenarioResult;

pub fn print_terminal_report(results: &[ScenarioResult]) {
    let total = results.len();
    let passed = results.iter().filter(|r| r.passed).count();
    let failed = total - passed;

    println!("\n=== Pidgin Testbed (pgn-sim) Report ===");
    for r in results {
        let tag = if r.passed { "PASS" } else { "FAIL" };
        println!("  [{}] {} ({} ms)", tag, r.id, r.elapsed_ms);
        for d in &r.details {
            println!("         -> {}", d);
        }
    }
    println!("\nSummary: {}/{} passed, {} failed", passed, total, failed);

    // Coverage matrix
    let mut cov: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for r in results {
        for c in &r.covers {
            cov.entry(c.clone()).or_default().push(r.id.clone());
        }
    }
    println!("\nCoverage Matrix:");
    for (item, scenarios) in &cov {
        println!("  {:<12} -> {} scenario(s)", item, scenarios.len());
    }
}

pub fn write_json_report(path: &Path, results: &[ScenarioResult]) -> std::io::Result<()> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?;
    }
    let json = serde_json::to_string_pretty(results).map_err(std::io::Error::other)?;
    fs::write(path, json)
}

pub fn write_junit_report(path: &Path, results: &[ScenarioResult]) -> std::io::Result<()> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?;
    }
    let failures = results.iter().filter(|r| !r.passed).count();
    let mut xml = format!(
        "<testsuite name=\"pidgin-testbed\" tests=\"{}\" failures=\"{}\">\n",
        results.len(),
        failures
    );
    for r in results {
        xml.push_str(&format!(
            "  <testcase name=\"{}\" time=\"{:.3}\">\n",
            r.id,
            r.elapsed_ms as f64 / 1000.0
        ));
        if !r.passed {
            xml.push_str(&format!(
                "    <failure message=\"scenario failed\">{}</failure>\n",
                r.details.join("; ").replace('&', "&amp;").replace('<', "&lt;")
            ));
        }
        xml.push_str("  </testcase>\n");
    }
    xml.push_str("</testsuite>\n");
    fs::write(path, xml)
}

pub fn write_html_report(path: &Path, results: &[ScenarioResult]) -> std::io::Result<()> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?;
    }
    let mut rows = String::new();
    for r in results {
        let cls = if r.passed { "pass" } else { "fail" };
        let status = if r.passed { "PASS" } else { "FAIL" };
        rows.push_str(&format!(
            "<tr class=\"{}\"><td>{}</td><td>{}</td><td>{}</td><td>{} ms</td><td>{}</td></tr>\n",
            cls,
            r.id,
            status,
            r.covers.join(", "),
            r.elapsed_ms,
            r.details.join("<br>")
        ));
    }
    let html = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Pidgin Testbed Report</title><style>body{{font-family:sans-serif;margin:2rem}}table{{border-collapse:collapse;width:100%}}th,td{{border:1px solid #ddd;padding:8px;text-align:left}}.pass{{background:#eefaf0}}.fail{{background:#fdecec}}</style></head><body><h1>Pidgin Testbed (pgn-sim)</h1><table><thead><tr><th>Scenario</th><th>Status</th><th>Covers</th><th>Elapsed</th><th>Details</th></tr></thead><tbody>{}</tbody></table></body></html>",
        rows
    );
    fs::write(path, html)
}
