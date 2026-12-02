//! Zero-dependency RFC 8259 JSON serialization helpers for `kokek-cli`.

use std::fmt::Write as _;

use kokek_core::{Analysis, OutputFormat as MorphFormat, Suggestion};
#[cfg(feature = "norm")]
use kokek_norm::{NormalizedSentence, SpanOp, SpellSuggestion};

/// Appends `s` as an RFC 8259 JSON string literal (`"`, `\`, control characters `< 0x20`).
pub(crate) fn push_json_str(out: &mut String, s: &str) {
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

/// Appends an optional string as a JSON string literal or `null`.
pub(crate) fn push_json_opt_str(out: &mut String, opt: Option<&str>) {
    match opt {
        Some(s) => push_json_str(out, s),
        None => out.push_str("null"),
    }
}

/// Appends a finite `f32` formatted to 2 decimal places (`null` if non-finite).
pub(crate) fn push_json_f32_fixed2(out: &mut String, val: f32) {
    if val.is_finite() {
        let _ = write!(out, "{val:.2}");
    } else {
        out.push_str("null");
    }
}

/// Appends a finite `f32` in full precision (`null` if non-finite).
pub(crate) fn push_json_f32(out: &mut String, val: f32) {
    if val.is_finite() {
        let _ = write!(out, "{val}");
    } else {
        out.push_str("null");
    }
}

/// Appends a single [`Analysis`] JSON object with canonical English snake_case keys.
pub(crate) fn push_analysis(out: &mut String, a: &Analysis, surface: &str, style: MorphFormat) {
    out.push_str("{\"root\":");
    push_json_str(out, &a.root);
    out.push_str(",\"stem\":");
    push_json_str(out, &a.stem());
    out.push_str(",\"dictionary_form\":");
    push_json_str(out, &a.dictionary_form);
    out.push_str(",\"pos\":");
    push_json_str(out, a.pos.as_str());
    out.push_str(",\"derived_pos\":");
    push_json_str(out, a.derived_pos().as_str());
    out.push_str(",\"segmentation\":");
    push_json_str(out, &a.segmentation());
    out.push_str(",\"morphemes\":[");
    for (idx, m) in a.morphemes.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str("{\"id\":");
        push_json_str(out, m.id.as_str());
        out.push_str(",\"surface\":");
        push_json_str(out, &m.surface);
        out.push('}');
    }
    let feats = a.to_ud_feats();
    let pairs = feats.as_pairs();
    out.push_str("],\"ud_feats\":{");
    for (idx, (k, v)) in pairs.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        push_json_str(out, k);
        out.push(':');
        push_json_str(out, v);
    }
    out.push_str("},\"ud_feats_str\":");
    push_json_str(out, &feats.to_string());
    out.push_str(",\"formatted\":");
    push_json_str(out, &a.format_as(surface, style));
    out.push('}');
}

/// Appends a JSON array of [`Analysis`] objects.
pub(crate) fn push_analyses(
    out: &mut String,
    analyses: &[Analysis],
    surface: &str,
    style: MorphFormat,
) {
    out.push('[');
    for (idx, a) in analyses.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        push_analysis(out, a, surface, style);
    }
    out.push(']');
}

/// Appends a JSON array of strings.
pub(crate) fn push_strings(out: &mut String, items: &[String]) {
    out.push('[');
    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        push_json_str(out, item);
    }
    out.push(']');
}

/// Appends a JSON array of [`Suggestion`] objects (`[{"word":"...","distance":...}]`).
pub(crate) fn push_suggestions(out: &mut String, items: &[Suggestion]) {
    out.push('[');
    for (idx, s) in items.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str("{\"word\":");
        push_json_str(out, &s.word);
        out.push_str(",\"distance\":");
        push_json_f32_fixed2(out, s.distance);
        out.push('}');
    }
    out.push(']');
}

/// Returns the canonical PascalCase JSON string label for a [`SpanOp`].
#[cfg(feature = "norm")]
pub(crate) fn span_op_as_str(op: SpanOp) -> &'static str {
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

/// Appends a [`NormalizedSentence`] JSON object (`{"text":"...","edits":[...]}`).
#[cfg(feature = "norm")]
pub(crate) fn push_normalized_sentence(out: &mut String, res: &NormalizedSentence) {
    out.push_str("{\"text\":");
    push_json_str(out, &res.text);
    out.push_str(",\"edits\":[");
    for (idx, edit) in res.edits.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        let _ = write!(
            out,
            "{{\"source_start\":{},\"source_end\":{},\"source\":",
            edit.source_start, edit.source_end
        );
        push_json_str(out, &edit.source);
        out.push_str(",\"target\":");
        push_json_str(out, &edit.target);
        out.push_str(",\"op\":");
        push_json_str(out, span_op_as_str(edit.op));
        out.push('}');
    }
    out.push_str("]}");
}

/// Appends a JSON array of [`SpellSuggestion`] objects (`[{"word":"...","distance":...,"score":...}]`).
#[cfg(feature = "norm")]
pub(crate) fn push_spell_suggestions(out: &mut String, items: &[SpellSuggestion]) {
    out.push('[');
    for (idx, s) in items.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str("{\"word\":");
        push_json_str(out, &s.word);
        out.push_str(",\"distance\":");
        push_json_f32_fixed2(out, s.distance);
        out.push_str(",\"score\":");
        push_json_f32_fixed2(out, s.score);
        out.push('}');
    }
    out.push(']');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_escapes_special_and_control_chars() {
        let mut s = String::new();
        push_json_str(&mut s, "İğne \"a\\b\"\n\r\t\u{0008}\u{000c}\u{0007}");
        assert_eq!(s, "\"İğne \\\"a\\\\b\\\"\\n\\r\\t\\b\\f\\u0007\"");
    }

    #[test]
    fn json_non_finite_float_becomes_null() {
        let mut s = String::new();
        push_json_f32(&mut s, f32::NAN);
        s.push(',');
        push_json_f32_fixed2(&mut s, f32::INFINITY);
        assert_eq!(s, "null,null");
    }
}
