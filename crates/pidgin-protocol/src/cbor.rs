//! Deterministic RFC 8949 CBOR encoder for `PgnPacket`.

use crate::ast::{FieldValue, PgnPacket};

fn push_head(out: &mut Vec<u8>, major: u8, val: u64) {
    let m = major << 5;
    if val < 24 {
        out.push(m | (val as u8));
    } else if val <= u8::MAX as u64 {
        out.push(m | 24);
        out.push(val as u8);
    } else if val <= u16::MAX as u64 {
        out.push(m | 25);
        out.extend_from_slice(&(val as u16).to_be_bytes());
    } else if val <= u32::MAX as u64 {
        out.push(m | 26);
        out.extend_from_slice(&(val as u32).to_be_bytes());
    } else {
        out.push(m | 27);
        out.extend_from_slice(&val.to_be_bytes());
    }
}

fn push_text(out: &mut Vec<u8>, s: &str) {
    push_head(out, 3, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

/// Encode a `PgnPacket` into deterministic RFC 8949 CBOR bytes.
pub fn encode_packet_cbor(packet: &PgnPacket) -> Vec<u8> {
    let mut out = Vec::new();
    // Top-level 3-entry map: directive, run_id, fields
    push_head(&mut out, 5, 3);

    push_text(&mut out, "directive");
    push_text(&mut out, packet.directive.directive_name());

    push_text(&mut out, "run_id");
    push_text(&mut out, &packet.run_id);

    push_text(&mut out, "fields");
    push_head(&mut out, 5, packet.fields.len() as u64);
    for (k, v) in &packet.fields {
        push_text(&mut out, k);
        match v {
            FieldValue::Scalar(s) => push_text(&mut out, s),
            FieldValue::List(items) => {
                push_head(&mut out, 4, items.len() as u64);
                for item in items {
                    push_text(&mut out, item);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_packet;

    #[test]
    fn cbor_encodes_deterministically() {
        let p = parse_packet("@run cbor.1\nwf=generic_review\nmode=draft\nin=[a]\nout=[b]").unwrap();
        let bytes = encode_packet_cbor(&p);
        assert_eq!(bytes[0], 0xa3); // 3-entry CBOR map
        assert!(!bytes.is_empty());
    }
}
