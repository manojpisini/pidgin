use serde::Serialize;

use crate::ast::PgnPacket;

#[derive(Debug, Serialize)]
pub struct TokenReport {
    pub char_count: usize,
    pub estimated_tokens: usize,
    pub line_count: usize,
    pub field_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenizerFamily {
    Cl100k,
    O200k,
    Claude,
    Gemini,
    Llama,
}

impl TokenizerFamily {
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "cl100k" | "gpt4" | "gpt-4" => Some(Self::Cl100k),
            "o200k" | "gpt4o" | "gpt-4o" | "o1" | "o3" => Some(Self::O200k),
            "claude" | "anthropic" => Some(Self::Claude),
            "gemini" | "google" => Some(Self::Gemini),
            "llama" | "meta" => Some(Self::Llama),
            _ => None,
        }
    }
}

/// Deterministic subword-aware token estimator per model family.
pub fn estimate_tokens_for_model(text: &str, family: TokenizerFamily) -> usize {
    if text.is_empty() {
        return 0;
    }
    let mut base_tokens = 0usize;
    let mut word_len = 0usize;
    let mut digit_len = 0usize;

    let flush_word = |wl: &mut usize, bt: &mut usize| {
        if *wl > 0 {
            *bt += (*wl).div_ceil(4);
            *wl = 0;
        }
    };
    let flush_digits = |dl: &mut usize, bt: &mut usize| {
        if *dl > 0 {
            *bt += (*dl).div_ceil(3);
            *dl = 0;
        }
    };

    for ch in text.chars() {
        if ch.is_ascii_alphabetic() || ch == '_' {
            flush_digits(&mut digit_len, &mut base_tokens);
            word_len += 1;
        } else if ch.is_ascii_digit() {
            flush_word(&mut word_len, &mut base_tokens);
            digit_len += 1;
        } else {
            flush_word(&mut word_len, &mut base_tokens);
            flush_digits(&mut digit_len, &mut base_tokens);
            if !ch.is_ascii_whitespace() {
                base_tokens += if ch.is_ascii() { 1 } else { 2 };
            }
        }
    }
    flush_word(&mut word_len, &mut base_tokens);
    flush_digits(&mut digit_len, &mut base_tokens);

    let scaled = match family {
        TokenizerFamily::O200k | TokenizerFamily::Gemini => (base_tokens * 92).div_ceil(100),
        TokenizerFamily::Claude => (base_tokens * 96).div_ceil(100),
        TokenizerFamily::Cl100k => base_tokens,
        TokenizerFamily::Llama => (base_tokens * 105).div_ceil(100),
    };
    scaled.max(1)
}

pub fn estimate_tokens(text: &str) -> usize {
    text.len().div_ceil(4)
}

pub fn measure_packet(packet: &PgnPacket) -> TokenReport {
    let mut char_count = 0;
    let mut line_count = 0;
    let field_count = packet.fields.len();

    // Header line
    let header = format!("@{} {}", packet.directive.directive_name(), packet.run_id);
    char_count += header.len();
    line_count += 1;

    // Field lines
    for (name, value) in &packet.fields {
        let line = match value {
            crate::ast::FieldValue::Scalar(s) => format!("{}={}", name, s),
            crate::ast::FieldValue::List(items) => format!("{}={}", name, items.join(",")),
        };
        char_count += line.len();
        line_count += 1;
    }

    TokenReport {
        char_count,
        estimated_tokens: char_count.div_ceil(4),
        line_count,
        field_count,
    }
}
