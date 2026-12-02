//! Zero-dependency JSON serialization for `kokek-wasm` (`0 unsafe`, `0 .unwrap()`).
//!
//! Emits canonical English JSON keys and enum literals (`"Noun"`, `"word"`, `"number"`,
//! `"punctuation"`, `"address"`) matching `docs/specs/core-engine.md` §5.1 and ADR 0004.

use kokek::{
    Analysis, AnalysisMode, Analyzer, ByteCharCursor, Span, SpanKind, Suggestion, fallback_root,
    fallback_roots, sentence_spans,
};
#[cfg(feature = "norm-engine")]
use kokek_norm::{NormalizedSentence, SpanOp, SpellSuggestion};

#[inline(never)]
pub(crate) fn push_usize(out: &mut String, mut n: usize) {
    if n == 0 {
        out.push('0');
        return;
    }
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    while n > 0 {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    for &b in &buf[i..] {
        out.push(b as char);
    }
}

fn push_hex4(out: &mut String, v: u32) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    out.push(HEX[((v >> 12) & 0x0f) as usize] as char);
    out.push(HEX[((v >> 8) & 0x0f) as usize] as char);
    out.push(HEX[((v >> 4) & 0x0f) as usize] as char);
    out.push(HEX[(v & 0x0f) as usize] as char);
}

#[inline(never)]
fn push_distance(out: &mut String, raw: f32) {
    if !raw.is_finite() || raw <= 0.0 {
        out.push('0');
        return;
    }
    let scaled = (f64::from(raw) * 10_000.0 + 0.5) as u64;
    let int_part = (scaled / 10_000) as usize;
    let mut frac = (scaled % 10_000) as u32;
    push_usize(out, int_part);
    if frac == 0 {
        return;
    }
    out.push('.');
    let mut div = 1_000u32;
    while frac > 0 && div > 0 {
        let digit = (frac / div) as u8;
        out.push((b'0' + digit) as char);
        frac %= div;
        div /= 10;
    }
}

/// Escapes `s` as a JSON string literal (`"`, `\`, `\n`, `\r`, `\t`, `\b`, `\f`, `< 0x20`).
#[inline(never)]
pub(crate) fn escape_json(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                out.push_str("\\u");
                push_hex4(out, c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Writes a single [`Analysis`] object with canonical English keys and UD v2 morphological features.
pub(crate) fn write_analysis(out: &mut String, a: &Analysis) {
    out.push_str("{\"segmentation\":");
    escape_json(out, &a.segmentation());
    out.push_str(",\"root\":");
    escape_json(out, &a.root);
    out.push_str(",\"stem\":");
    escape_json(out, &a.stem());
    out.push_str(",\"dictionaryForm\":");
    escape_json(out, &a.dictionary_form);
    out.push_str(",\"pos\":");
    escape_json(out, a.pos.as_str());
    out.push_str(",\"derivedPos\":");
    escape_json(out, a.derived_pos().as_str());
    out.push_str(",\"morphemes\":[");
    for (idx, m) in a.morphemes.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str("{\"id\":");
        escape_json(out, m.id.as_str());
        out.push_str(",\"surface\":");
        escape_json(out, &m.surface);
        out.push('}');
    }
    let feats = a.to_ud_feats();
    let pairs = feats.as_pairs();
    out.push_str("],\"udFeats\":{");
    for (idx, (k, v)) in pairs.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        escape_json(out, k);
        out.push(':');
        escape_json(out, v);
    }
    out.push_str("},\"udFeatsStr\":\"");
    if pairs.is_empty() {
        out.push('_');
    } else {
        for (idx, (k, v)) in pairs.iter().enumerate() {
            if idx > 0 {
                out.push('|');
            }
            out.push_str(k);
            out.push('=');
            out.push_str(v);
        }
    }
    out.push_str("\"}");
}

/// Writes a JSON array of [`Analysis`] candidates.
pub(crate) fn write_analyses(out: &mut String, analyses: &[Analysis]) {
    out.push('[');
    for (idx, a) in analyses.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        write_analysis(out, a);
    }
    out.push(']');
}

/// Serializes an [`Analysis`] slice into a JSON array string.
pub(crate) fn analyses_json(analyses: &[Analysis]) -> String {
    let mut out = String::with_capacity(analyses.len().saturating_mul(160) + 2);
    write_analyses(&mut out, analyses);
    out
}

/// Serializes a slice of owned strings into a JSON string array.
pub(crate) fn strings_json(items: &[String]) -> String {
    let mut out = String::with_capacity(items.len().saturating_mul(16) + 2);
    out.push('[');
    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        escape_json(&mut out, item);
    }
    out.push(']');
    out
}

/// Serializes a slice of `&str` into a JSON string array.
pub(crate) fn str_slice_json(items: &[&str]) -> String {
    let mut out = String::with_capacity(items.len().saturating_mul(10) + 2);
    out.push('[');
    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        escape_json(&mut out, item);
    }
    out.push(']');
    out
}

/// Serializes an optional slice of owned strings as either `"null"` or a JSON string array.
pub(crate) fn optional_strings_json(items: Option<&[String]>) -> String {
    match items {
        Some(slice) => strings_json(slice),
        None => "null".to_string(),
    }
}

/// Serializes an optional slice of `&str` as either `"null"` or a JSON string array.
pub(crate) fn optional_str_slice_json(items: Option<&[&str]>) -> String {
    match items {
        Some(slice) => str_slice_json(slice),
        None => "null".to_string(),
    }
}

/// Serializes a slice of spelling [`Suggestion`] values into a JSON array.
///
/// Guarantees valid JSON numbers by clamping any non-finite or `-0.0` distance to `0`.
pub(crate) fn suggestions_json(suggestions: &[Suggestion]) -> String {
    let mut out = String::with_capacity(suggestions.len().saturating_mul(40) + 2);
    out.push('[');
    for (idx, s) in suggestions.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str("{\"word\":");
        escape_json(&mut out, &s.word);
        out.push_str(",\"distance\":");
        push_distance(&mut out, s.distance);
        out.push('}');
    }
    out.push(']');
    out
}

type PositionedToken<'a> = (Span<'a>, usize, usize, Option<usize>, Vec<Analysis>);

/// Tokenizes and disambiguates `text` into sentences and tokens with character offsets,
/// contextual selections, full candidate lists, and OOV fallback roots.
pub(crate) fn text_analysis_json(analyzer: &Analyzer, text: &str, mode: AnalysisMode) -> String {
    let sentence_list = sentence_spans(text);
    let mut cursor = ByteCharCursor::new(text);
    let mut out = String::with_capacity(text.len().saturating_mul(8) + 32);
    out.push_str("{\"sentences\":[");

    let mode_analyzer = (mode != analyzer.mode()).then(|| analyzer.with_mode(mode));
    let active = mode_analyzer.as_ref().unwrap_or(analyzer);

    for (si, (sentence, spans)) in sentence_list.into_iter().enumerate() {
        if si > 0 {
            out.push(',');
        }
        let surfaces: Vec<&str> = spans.iter().map(|s| s.text).collect();
        let detailed = active.disambiguate_detailed(&surfaces);

        let positioned: Vec<PositionedToken<'_>> = spans
            .into_iter()
            .zip(detailed)
            .map(|(span, (selected, candidates))| {
                let tok_start = cursor.byte_to_char(span.start);
                let tok_end = cursor.byte_to_char(span.end);
                (span, tok_start, tok_end, selected, candidates)
            })
            .collect();
        let sent_start = positioned.first().map_or(0, |t| t.1);
        let sent_end = positioned.last().map_or(0, |t| t.2);

        out.push_str("{\"text\":");
        escape_json(&mut out, sentence);
        out.push_str(",\"start\":");
        push_usize(&mut out, sent_start);
        out.push_str(",\"end\":");
        push_usize(&mut out, sent_end);
        out.push_str(",\"tokens\":[");

        for (ti, (span, tok_start, tok_end, selected, mut candidates)) in
            positioned.into_iter().enumerate()
        {
            if ti > 0 {
                out.push(',');
            }
            let analyzable = matches!(span.kind, SpanKind::Word | SpanKind::Number);
            if !analyzable {
                candidates.clear();
            }
            let selection = if analyzable {
                selected.and_then(|idx| candidates.get(idx))
            } else {
                None
            };

            out.push_str("{\"text\":");
            escape_json(&mut out, span.text);
            out.push_str(",\"start\":");
            push_usize(&mut out, tok_start);
            out.push_str(",\"end\":");
            push_usize(&mut out, tok_end);
            out.push_str(",\"kind\":\"");
            out.push_str(span.kind.as_str());
            out.push_str("\",\"selection\":");
            match selection {
                Some(a) => write_analysis(&mut out, a),
                None => out.push_str("null"),
            }
            out.push_str(",\"candidates\":");
            write_analyses(&mut out, &candidates);
            if analyzable && candidates.is_empty() {
                out.push_str(",\"fallbackRoot\":");
                escape_json(&mut out, &fallback_root(span.text));
                out.push_str(",\"fallbackRoots\":[");
                for (fi, fb) in fallback_roots(span.text).iter().enumerate() {
                    if fi > 0 {
                        out.push(',');
                    }
                    escape_json(&mut out, fb);
                }
                out.push(']');
            } else {
                out.push_str(",\"fallbackRoot\":null,\"fallbackRoots\":[]");
            }
            out.push('}');
        }

        out.push_str("]}");
    }

    out.push_str("]}");
    out
}

#[cfg(feature = "norm-engine")]
#[inline(never)]
fn push_u64(out: &mut String, mut n: u64) {
    if n == 0 {
        out.push('0');
        return;
    }
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    while n > 0 {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    for &b in &buf[i..] {
        out.push(b as char);
    }
}

#[cfg(feature = "norm-engine")]
#[inline(never)]
fn push_signed_f32(out: &mut String, raw: f32) {
    if !raw.is_finite() || raw == 0.0 {
        out.push('0');
        return;
    }
    let neg = raw < 0.0;
    let abs_val = f64::from(raw.abs());
    if abs_val > 1e12 {
        if neg {
            out.push('-');
        }
        out.push_str("1000000000000");
        return;
    }
    let scaled = (abs_val * 10_000.0 + 0.5) as u64;
    if scaled == 0 {
        out.push('0');
        return;
    }
    if neg {
        out.push('-');
    }
    let int_part = scaled / 10_000;
    let mut frac = (scaled % 10_000) as u32;
    push_u64(out, int_part);
    if frac == 0 {
        return;
    }
    out.push('.');
    let mut div = 1_000u32;
    while frac > 0 && div > 0 {
        let digit = (frac / div) as u8;
        out.push((b'0' + digit) as char);
        frac %= div;
        div /= 10;
    }
}

#[cfg(feature = "norm-engine")]
#[inline]
const fn span_op_str(op: SpanOp) -> &'static str {
    match op {
        SpanOp::Deascii => "Deascii",
        SpanOp::Elongation => "Elongation",
        SpanOp::InformalVerb => "InformalVerb",
        SpanOp::Shorthand => "Shorthand",
        SpanOp::Typo => "Typo",
        SpanOp::Split => "Split",
        SpanOp::Merge => "Merge",
        SpanOp::ProperCasing => "ProperCasing",
        SpanOp::Apostrophe => "Apostrophe",
    }
}

/// Serializes a [`NormalizedSentence`] into canonical English JSON with UTF-8 byte offsets.
#[cfg(feature = "norm-engine")]
pub(crate) fn normalized_sentence_json(sent: &NormalizedSentence) -> String {
    let mut out = String::with_capacity(sent.text.len() + sent.edits.len().saturating_mul(80) + 24);
    out.push_str("{\"text\":");
    escape_json(&mut out, &sent.text);
    out.push_str(",\"edits\":[");
    for (idx, edit) in sent.edits.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str("{\"sourceStart\":");
        push_usize(&mut out, edit.source_start);
        out.push_str(",\"sourceEnd\":");
        push_usize(&mut out, edit.source_end);
        out.push_str(",\"source\":");
        escape_json(&mut out, &edit.source);
        out.push_str(",\"target\":");
        escape_json(&mut out, &edit.target);
        out.push_str(",\"op\":");
        escape_json(&mut out, span_op_str(edit.op));
        out.push('}');
    }
    out.push_str("]}");
    out
}

/// Serializes LM + context-ranked [`SpellSuggestion`] entries into canonical English JSON.
///
/// Guarantees valid JSON numbers by clamping non-finite or `-0.0` floats to `0` while preserving
/// signed finite LM log-scores.
#[cfg(feature = "norm-engine")]
pub(crate) fn spell_suggestions_json(suggestions: &[SpellSuggestion]) -> String {
    let mut out = String::with_capacity(suggestions.len().saturating_mul(56) + 2);
    out.push('[');
    for (idx, s) in suggestions.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str("{\"word\":");
        escape_json(&mut out, &s.word);
        out.push_str(",\"distance\":");
        push_distance(&mut out, s.distance);
        out.push_str(",\"score\":");
        push_signed_f32(&mut out, s.score);
        out.push('}');
    }
    out.push(']');
    out
}

#[cfg(all(test, feature = "norm-engine"))]
mod tests {
    use super::push_signed_f32;

    #[test]
    fn push_signed_f32_handles_large_values_without_32bit_truncation() {
        let mut out = String::new();
        push_signed_f32(&mut out, 5_000_000_000.0_f32);
        assert_eq!(out, "5000000000");
        out.clear();
        push_signed_f32(&mut out, -5_000_000_000.0_f32);
        assert_eq!(out, "-5000000000");
        out.clear();
        push_signed_f32(&mut out, 1e15_f32);
        assert_eq!(out, "1000000000000");
        out.clear();
        push_signed_f32(&mut out, f32::NAN);
        assert_eq!(out, "0");
    }
}
