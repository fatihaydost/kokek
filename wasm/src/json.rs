//! Zero-dependency JSON serialization for `kokek-wasm` (`0 unsafe`, `0 .unwrap()`).
//!
//! Emits canonical English JSON keys and enum literals (`"Noun"`, `"word"`, `"number"`,
//! `"punctuation"`, `"address"`) matching `docs/specs/core-engine.md` §5.1 and ADR 0004.

use std::fmt::Write as _;

use kokek::{
    Analysis, AnalysisMode, Analyzer, ByteCharCursor, Span, SpanKind, fallback_root,
    fallback_roots, sentence_spans,
};

/// Escapes `s` as a JSON string literal (`"`, `\`, `\n`, `\r`, `\t`, `\b`, `\f`, `< 0x20`).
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
                let _ = write!(out, "\\u{:04x}", c as u32);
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

type PositionedToken<'a> = (Span<'a>, usize, usize, Option<usize>, Vec<Analysis>);

/// Tokenizes and disambiguates `text` into sentences and tokens with character offsets,
/// contextual selections, full candidate lists, and OOV fallback roots.
pub(crate) fn text_analysis_json(analyzer: &Analyzer, text: &str, flexible: bool) -> String {
    let sentence_list = sentence_spans(text);
    let mut cursor = ByteCharCursor::new(text);
    let mut out = String::with_capacity(text.len().saturating_mul(8) + 32);
    out.push_str("{\"sentences\":[");

    let flex_analyzer = flexible.then(|| analyzer.with_mode(AnalysisMode::Flexible));
    let active = flex_analyzer.as_ref().unwrap_or(analyzer);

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
        let _ = write!(
            out,
            ",\"start\":{sent_start},\"end\":{sent_end},\"tokens\":["
        );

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
            let _ = write!(
                out,
                ",\"start\":{tok_start},\"end\":{tok_end},\"kind\":\"{}\",\"selection\":",
                span.kind.as_str()
            );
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
