use super::ValidationError;
use crate::ast::{Directive, FieldValue, PgnPacket};

pub fn validate_syntax(packet: &PgnPacket) -> Vec<ValidationError> {
    let mut errors = Vec::new();

    match packet.directive {
        Directive::Run => {
            require_field(packet, "wf", &mut errors);
            require_field(packet, "mode", &mut errors);
            require_list_field(packet, "in", &mut errors);
            require_list_field(packet, "out", &mut errors);
        }
        Directive::Result => {
            require_field(packet, "wf", &mut errors);
            require_list_field(packet, "out", &mut errors);
            require_field(packet, "status", &mut errors);
        }
        Directive::Approval => {
            require_field(packet, "status", &mut errors);
        }
        Directive::Context => {
            require_field(packet, "wf", &mut errors);
            require_list_field(packet, "in", &mut errors);
        }
        Directive::Delegate => {
            require_field(packet, "wf", &mut errors);
            require_field(packet, "mode", &mut errors);
            require_field(packet, "parent", &mut errors);
            require_list_field(packet, "in", &mut errors);
            require_list_field(packet, "out", &mut errors);
        }
        Directive::Progress => {
            require_field(packet, "status", &mut errors);
        }
        Directive::Error => {
            require_field(packet, "code", &mut errors);
            require_field(packet, "message", &mut errors);
        }
        Directive::Cancel => {
            require_field(packet, "reason", &mut errors);
        }
        Directive::Batch => {
            require_list_field(packet, "tasks", &mut errors);
        }
    }

    // Optional protocol version check (`pgn_version=1` or `v=1`)
    if let Some(FieldValue::Scalar(ver)) = packet.fields.get("v").or_else(|| packet.fields.get("pgn_version"))
        && ver != "1"
        && ver != "1.0"
    {
        errors.push(ValidationError {
            code: "PGN_E017".to_string(),
            message: format!("unsupported protocol version '{}'; supported: 1", ver),
        });
    }

    errors
}

fn require_field(packet: &PgnPacket, field: &str, errors: &mut Vec<ValidationError>) {
    if !packet.fields.contains_key(field) {
        errors.push(ValidationError {
            code: "PGN_E001".to_string(),
            message: format!("missing required field: {}", field),
        });
    }
}

fn require_list_field(packet: &PgnPacket, field: &str, errors: &mut Vec<ValidationError>) {
    match packet.fields.get(field) {
        None => {
            errors.push(ValidationError {
                code: "PGN_E001".to_string(),
                message: format!("missing required field: {}", field),
            });
        }
        Some(value) => {
            if !matches!(value, FieldValue::List(_)) {
                errors.push(ValidationError {
                    code: "PGN_E016".to_string(),
                    message: format!("field '{}' must be a list, got scalar", field),
                });
            }
        }
    }
}
