use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub enum Directive {
    Run,
    Result,
    Approval,
    Context,
    Delegate,
    Progress,
    Error,
    Cancel,
    Batch,
}

impl Directive {
    pub fn directive_name(&self) -> &'static str {
        match self {
            Directive::Run => "run",
            Directive::Result => "result",
            Directive::Approval => "approval",
            Directive::Context => "context",
            Directive::Delegate => "delegate",
            Directive::Progress => "progress",
            Directive::Error => "error",
            Directive::Cancel => "cancel",
            Directive::Batch => "batch",
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub enum FieldValue {
    Scalar(String),
    List(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct PgnPacket {
    pub directive: Directive,
    pub run_id: String,
    pub fields: BTreeMap<String, FieldValue>,
}

fn format_canonical_scalar(s: &str) -> String {
    let needs_quotes = s.is_empty()
        || s.chars()
            .any(|c| c.is_whitespace() || matches!(c, '[' | ']' | ',' | '"' | '#'));
    if needs_quotes {
        format!("\"{}\"", s.replace('"', "'"))
    } else {
        s.to_string()
    }
}

impl PgnPacket {
    /// Deterministic canonical representation of the packet (sorted keys,
    /// normalized list spacing, no comments) for stable hashing and signing.
    pub fn canonicalize(&self) -> String {
        let mut out = format!("@{} {}\n", self.directive.directive_name(), self.run_id);
        for (k, v) in &self.fields {
            match v {
                FieldValue::Scalar(s) => {
                    out.push_str(&format!("{}={}\n", k, format_canonical_scalar(s)));
                }
                FieldValue::List(items) => {
                    let joined: Vec<String> =
                        items.iter().map(|i| format_canonical_scalar(i)).collect();
                    out.push_str(&format!("{}=[{}]\n", k, joined.join(",")));
                }
            }
        }
        out
    }

    /// SHA-256 hex digest of the canonical packet representation.
    pub fn canonical_sha256(&self) -> String {
        crate::cas::sha256_hex(self.canonicalize().as_bytes())
    }

    /// Hydrate missing fields from a parent packet when `delta_from=` is used.
    pub fn hydrate_from(&mut self, parent: &PgnPacket) {
        for (k, v) in &parent.fields {
            if k != "delta_from" && !self.fields.contains_key(k) {
                self.fields.insert(k.clone(), v.clone());
            }
        }
    }
}
