//! Protected span scanning and byte-exact token splicing over [`kokek_core::tokenize::tokenize`].
//!
//! Layers adjacent-span emoticon coalescing (`:)`, `:(`, `:D`, `:P`, `;p`, `;)`, `<3`, `:/`,
//! `:-)`, `:-(`, `^_^`, `^^`, `XD`, `xD`, ...) on top of `kokek-core`'s zero-copy tokenizer and
//! preserves every inter-token whitespace byte (`"  "`, `"\n"`, `"\t"`) verbatim during splicing.

use kokek_core::tokenize::tokenize;
use kokek_core::{Span, SpanKind};

/// High-level normalization protection class for a scanned text span.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TokenClass {
    /// Lexical word eligible for diacritic restoration or normalization.
    Word,
    /// Protected span (URL, e-mail, `#hashtag`, `@mention`, emoticon, number, punctuation,
    /// symbol, or mixed alphanumeric code) that must pass through byte-for-byte untouched.
    Protected,
}

/// Zero-copy token slice with exact UTF-8 byte bounds into the source text and its
/// [`TokenClass`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct ProtectedToken<'a> {
    /// Exact UTF-8 slice `&source[start..end]`.
    pub text: &'a str,
    /// Inclusive UTF-8 start byte offset in source text.
    pub start: usize,
    /// Exclusive UTF-8 end byte offset in source text.
    pub end: usize,
    /// Protection classification (`Word` vs `Protected`).
    pub class: TokenClass,
}

#[inline]
fn is_multi_span_emoticon(s: &str) -> bool {
    matches!(
        s,
        ":)" | ":("
            | ":D"
            | ":P"
            | ":p"
            | ";p"
            | ";P"
            | ";)"
            | ";D"
            | "<3"
            | "</3"
            | ":/"
            | ":\\"
            | ":|"
            | ":*"
            | ":3"
            | ":-)"
            | ":-("
            | ":-D"
            | ":-P"
            | ":-p"
            | ";-)"
            | ";-D"
            | ";-P"
            | ";-p"
            | ":-/"
            | ":-|"
            | ":-*"
            | ":'("
            | ":')"
            | ":'-("
            | ":'-)"
            | "^_^"
            | "-_-"
            | "o_O"
            | "O_o"
            | "O_O"
            | "^^"
    )
}

#[inline]
fn is_single_word_emoticon(s: &str) -> bool {
    matches!(s, "XD" | "xD")
}

/// Returns `true` when `spans[start..start + count]` are contiguous with zero inter-token gap.
#[inline]
fn are_adjacent(spans: &[Span<'_>], start: usize, count: usize) -> bool {
    if start + count > spans.len() {
        return false;
    }
    for k in start..(start + count - 1) {
        if spans[k].end != spans[k + 1].start {
            return false;
        }
    }
    true
}

/// Guards emoticons containing ASCII letters/digits against coalescing when directly glued onto
/// an adjacent alphabetic/numeric word or number (`foo:D`, `10:p`), while still allowing standalone
/// or punctuation-delimited emoticons (`:D`, `(:D)`, `merhaba:)`).
#[inline]
fn has_safe_emoticon_boundaries(
    spans: &[Span<'_>],
    start: usize,
    count: usize,
    cand: &str,
) -> bool {
    if !cand.bytes().any(|b| b.is_ascii_alphanumeric()) {
        return true;
    }
    let left_glued = start > 0
        && spans[start - 1].end == spans[start].start
        && spans[start - 1].kind != SpanKind::Punctuation;
    let end_idx = start + count - 1;
    let right_glued = end_idx + 1 < spans.len()
        && spans[end_idx].end == spans[end_idx + 1].start
        && spans[end_idx + 1].kind != SpanKind::Punctuation;
    !left_glued && !right_glued
}

/// Scans `text` into zero-copy [`ProtectedToken`] spans with exact UTF-8 byte offsets,
/// coalescing adjacent multi-character emoticons and protecting URLs, e-mails, `#hashtags`,
/// `@mentions`, numbers, mixed alphanumeric codes, punctuation, and symbols.
pub fn scan_protected_tokens(text: &str) -> Vec<ProtectedToken<'_>> {
    let spans = tokenize(text);
    let mut out = Vec::with_capacity(spans.len());
    let mut i = 0usize;

    while i < spans.len() {
        // Longest-match adjacent emoticon coalescing (4, 3, 2 spans).
        let mut coalesced = false;
        for count in [4usize, 3, 2] {
            if !are_adjacent(&spans, i, count) {
                continue;
            }
            let start = spans[i].start;
            let end = spans[i + count - 1].end;
            if let Some(cand) = text.get(start..end)
                && is_multi_span_emoticon(cand)
                && has_safe_emoticon_boundaries(&spans, i, count, cand)
            {
                out.push(ProtectedToken {
                    text: cand,
                    start,
                    end,
                    class: TokenClass::Protected,
                });
                i += count;
                coalesced = true;
                break;
            }
        }
        if coalesced {
            continue;
        }

        let span = spans[i];
        let class = match span.kind {
            SpanKind::Address | SpanKind::Number | SpanKind::Punctuation => TokenClass::Protected,
            SpanKind::Word => {
                if is_single_word_emoticon(span.text)
                    || span.text.bytes().any(|b| b.is_ascii_digit())
                    || !span.text.chars().any(char::is_alphabetic)
                {
                    TokenClass::Protected
                } else {
                    TokenClass::Word
                }
            }
        };

        out.push(ProtectedToken {
            text: span.text,
            start: span.start,
            end: span.end,
            class,
        });
        i += 1;
    }

    out
}

#[inline]
fn overlaps_protected(tokens: &[ProtectedToken<'_>], start: usize, end: usize) -> bool {
    tokens
        .iter()
        .any(|tok| tok.class == TokenClass::Protected && start < tok.end && end > tok.start)
}

/// Applies non-overlapping UTF-8 byte-span `replacements` (`(start, end, replacement)`) onto
/// `text` while preserving every inter-token whitespace byte and every [`TokenClass::Protected`]
/// span in `tokens` byte-for-byte.
///
/// Out-of-bounds, non-char-boundary, overlapping, or protected-span-intersecting replacements are
/// safely ignored without panicking.
pub fn splice_tokens(
    text: &str,
    tokens: &[ProtectedToken<'_>],
    replacements: &[(usize, usize, &str)],
) -> String {
    if replacements.is_empty() {
        return text.to_owned();
    }

    let is_sorted = replacements
        .windows(2)
        .all(|w| (w[0].0, w[0].1) <= (w[1].0, w[1].1));

    let sorted_storage: Vec<(usize, usize, &str)>;
    let ordered: &[(usize, usize, &str)] = if is_sorted {
        replacements
    } else {
        let mut tmp = replacements.to_vec();
        tmp.sort_by_key(|&(start, end, _)| (start, end));
        sorted_storage = tmp;
        &sorted_storage
    };

    let tokens_sorted = tokens.windows(2).all(|w| w[0].start <= w[1].start);
    let mut tok_idx = 0usize;

    let mut out = String::with_capacity(text.len() + 16);
    let mut cursor = 0usize;

    for &(start, end, rep) in ordered {
        if start < cursor
            || start > end
            || end > text.len()
            || !text.is_char_boundary(start)
            || !text.is_char_boundary(end)
        {
            continue;
        }
        let blocked = if tokens_sorted {
            while tok_idx < tokens.len() && tokens[tok_idx].end <= start {
                tok_idx += 1;
            }
            let mut k = tok_idx;
            let mut hit = false;
            while k < tokens.len() && tokens[k].start < end {
                if tokens[k].class == TokenClass::Protected && start < tokens[k].end {
                    hit = true;
                    break;
                }
                k += 1;
            }
            hit
        } else {
            overlaps_protected(tokens, start, end)
        };
        if blocked {
            continue;
        }
        out.push_str(&text[cursor..start]);
        out.push_str(rep);
        cursor = end;
    }

    out.push_str(&text[cursor..]);
    out
}
