#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

//! Locked Phase-2 normalization & spellchecking evaluation harness (`norm_olc`).
//!
//! Subcommands / modes:
//! - `--dump-tweets-input <out.txt> --gold <data.txt>`
//! - `--score-preds <preds.txt> --gold <data.txt> [--label <name>] [--json <out.json>]`
//! - `--eval-kokek-core --gold <data.txt> [--mode flexible|informal] [--dump-preds <out.txt>] [--json <out.json>]`
//! - `--eval-kokek-norm --gold <data.txt> [--model <norm.kkn1>] [--task deasciify|normalize|both] [--dump-preds <prefix>] [--label <name>] [--json <out.json>]`
//! - `--eval-kokek-norm-spell --typos <typos.tsv> [--model <norm.kkn1>] [--mode isolated|context|both] [--dump-preds <prefix>] [--label <name>] [--json <out.json>]`
//! - `--eval-trmor-clean [--trmor <path>] [--model <norm.kkn1>] [--json <out.json>]`
//! - `--bench-cold --gold <data.txt> [--model <norm.kkn1>]`
//! - `--gen-typos-4000 <out.tsv> [--trmor <path>] [--seed <u64>] [--per-cat <usize>]`
//! - `--eval-kokek-core-spell --typos <typos.tsv> [--dump-preds <out.tsv>] [--json <out.json>]`
//! - `--score-spell-preds <preds.tsv> --typos <typos.tsv> [--label <name>] [--json <out.json>]`

use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use kokek_core::lexicon::CompiledLexicon;
use kokek_core::{AnalysisMode, Analyzer, CacheConfig};
use kokek_norm::{NormalizationModel, Normalizer};

const DEFAULT_TRMOR_LOCAL: &str = "veri/trmor/trmor2018.train";
const DEFAULT_TYPO_SEED: u64 = 20_261_124;
const DEFAULT_PER_CAT: usize = 1_000;

const TR_ALPHABET: [char; 29] = [
    'a', 'b', 'c', 'ç', 'd', 'e', 'f', 'g', 'ğ', 'h', 'ı', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'ö',
    'p', 'r', 's', 'ş', 't', 'u', 'ü', 'v', 'y', 'z',
];

const INDEX_TO_KEY: [char; 32] = [
    'a', 'b', 'c', 'ç', 'd', 'e', 'f', 'g', 'ğ', 'h', 'ı', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'ö',
    'p', 'q', 'r', 's', 'ş', 't', 'u', 'ü', 'v', 'w', 'x', 'y', 'z',
];

const SPELL_CATEGORIES: [&str; 4] = ["diacritic", "edit1", "qkey", "edit2"];

#[inline]
const fn key_index(c: char) -> Option<usize> {
    match c {
        'a' => Some(0),
        'b' => Some(1),
        'c' => Some(2),
        'ç' => Some(3),
        'd' => Some(4),
        'e' => Some(5),
        'f' => Some(6),
        'g' => Some(7),
        'ğ' => Some(8),
        'h' => Some(9),
        'ı' => Some(10),
        'i' => Some(11),
        'j' => Some(12),
        'k' => Some(13),
        'l' => Some(14),
        'm' => Some(15),
        'n' => Some(16),
        'o' => Some(17),
        'ö' => Some(18),
        'p' => Some(19),
        'q' => Some(20),
        'r' => Some(21),
        's' => Some(22),
        'ş' => Some(23),
        't' => Some(24),
        'u' => Some(25),
        'ü' => Some(26),
        'v' => Some(27),
        'w' => Some(28),
        'x' => Some(29),
        'y' => Some(30),
        'z' => Some(31),
        _ => None,
    }
}

/// Compile-time symmetric adjacency bitmask for the standard Turkish Q keyboard
/// (identical to `kokek-core/src/normalize/suggest.rs`).
const Q_NEIGHBOR_MASKS: [u32; 32] = {
    const ROW0: &[char] = &['q', 'w', 'e', 'r', 't', 'y', 'u', 'ı', 'o', 'p', 'ğ', 'ü'];
    const ROW1: &[char] = &['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l', 'ş', 'i'];
    const ROW2: &[char] = &['z', 'x', 'c', 'v', 'b', 'n', 'm', 'ö', 'ç'];

    const fn link(masks: &mut [u32; 32], a: char, b: char) {
        if let (Some(ia), Some(ib)) = (key_index(a), key_index(b))
            && ia != ib
        {
            masks[ia] |= 1u32 << ib;
            masks[ib] |= 1u32 << ia;
        }
    }

    const fn link_row(masks: &mut [u32; 32], row: &[char]) {
        let mut i = 0;
        while i + 1 < row.len() {
            link(masks, row[i], row[i + 1]);
            i += 1;
        }
    }

    const fn link_between(masks: &mut [u32; 32], upper: &[char], lower: &[char]) {
        let mut c = 0;
        while c < lower.len() {
            if c < upper.len() {
                link(masks, lower[c], upper[c]);
            }
            if c + 1 < upper.len() {
                link(masks, lower[c], upper[c + 1]);
            }
            c += 1;
        }
    }

    let mut masks = [0u32; 32];
    link_row(&mut masks, ROW0);
    link_row(&mut masks, ROW1);
    link_row(&mut masks, ROW2);
    link_between(&mut masks, ROW0, ROW1);
    link_between(&mut masks, ROW1, ROW2);
    masks
};

#[inline]
fn for_each_q_neighbor(c: char, mut f: impl FnMut(char)) {
    let Some(idx) = key_index(c) else {
        return;
    };
    let mut mask = Q_NEIGHBOR_MASKS[idx];
    while mask != 0 {
        let bit = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        f(INDEX_TO_KEY[bit]);
    }
}

#[inline]
fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '’')
}

#[inline]
fn tr_upper_char(c: char) -> char {
    match c {
        'i' => 'İ',
        'ı' => 'I',
        'ç' => 'Ç',
        'ğ' => 'Ğ',
        'ö' => 'Ö',
        'ş' => 'Ş',
        'ü' => 'Ü',
        'â' => 'Â',
        'î' => 'Î',
        'û' => 'Û',
        other => other.to_uppercase().next().unwrap_or(other),
    }
}

/// Turkish-aware lowercase folding (`I` -> `ı`, `İ` / `I\u{0307}` -> `i`, `Ç→ç`, `Ğ→ğ`,
/// `Ö→ö`, `Ş→ş`, `Ü→ü`, `Â→â`, `Î→î`, `Û→û`).
fn tr_lower(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            'I' => {
                if chars.peek() == Some(&'\u{0307}') {
                    let _ = chars.next();
                    out.push('i');
                } else {
                    out.push('ı');
                }
            }
            'İ' => out.push('i'),
            other => {
                for lc in other.to_lowercase() {
                    out.push(lc);
                }
            }
        }
    }
    out
}

/// Exact word-level Levenshtein edit distance.
fn word_levenshtein<T: PartialEq>(gold: &[T], pred: &[T]) -> usize {
    let n = gold.len();
    let m = pred.len();
    if n == 0 {
        return m;
    }
    if m == 0 {
        return n;
    }
    let mut dp: Vec<usize> = (0..=m).collect();
    for (i, g_tok) in gold.iter().enumerate() {
        let mut prev_diag = dp[0];
        dp[0] = i + 1;
        for (j, p_tok) in pred.iter().enumerate() {
            let saved_up = dp[j + 1];
            let sub_cost = usize::from(g_tok != p_tok);
            let del = saved_up + 1;
            let ins = dp[j] + 1;
            let sub = prev_diag + sub_cost;
            dp[j + 1] = del.min(ins).min(sub);
            prev_diag = saved_up;
        }
    }
    dp[m]
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TweetRow {
    raw: String,
    pre: String,
    gold_pipe: String,
    ann: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct TagCount {
    cs_ok: usize,
    ci_ok: usize,
    total: usize,
}

impl TagCount {
    fn pct_cs(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            100.0 * (self.cs_ok as f64) / (self.total as f64)
        }
    }

    fn pct_ci(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            100.0 * (self.ci_ok as f64) / (self.total as f64)
        }
    }
}

#[derive(Debug, Clone)]
struct TweetReport {
    total_sents: usize,
    sent_exact_cs: usize,
    sent_exact_ci: usize,
    total_gold_words: usize,
    edits_cs: usize,
    edits_ci: usize,
    matched_sents: usize,
    pure_tags: BTreeMap<String, TagCount>,
    atomic_tags: BTreeMap<String, TagCount>,
}

impl TweetReport {
    fn sent_exact_cs_pct(&self) -> f64 {
        if self.total_sents == 0 {
            0.0
        } else {
            100.0 * (self.sent_exact_cs as f64) / (self.total_sents as f64)
        }
    }

    fn sent_exact_ci_pct(&self) -> f64 {
        if self.total_sents == 0 {
            0.0
        } else {
            100.0 * (self.sent_exact_ci as f64) / (self.total_sents as f64)
        }
    }

    fn one_minus_wer_cs(&self) -> f64 {
        if self.total_gold_words == 0 {
            1.0
        } else {
            1.0 - (self.edits_cs as f64) / (self.total_gold_words as f64)
        }
    }

    fn one_minus_wer_ci(&self) -> f64 {
        if self.total_gold_words == 0 {
            1.0
        } else {
            1.0 - (self.edits_ci as f64) / (self.total_gold_words as f64)
        }
    }
}

fn parse_turkishtweets_tsv(content: &str) -> Result<Vec<TweetRow>, String> {
    let trimmed = content.strip_prefix('\u{FEFF}').unwrap_or(content);
    let mut rows = Vec::new();
    let mut header_skipped = false;
    for (line_no, raw_line) in trimmed.lines().enumerate() {
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        if !header_skipped {
            header_skipped = true;
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 4 {
            return Err(format!(
                "malformed #Turki$hTweets row at line {}: expected >=4 TSV columns, got {}",
                line_no + 1,
                cols.len()
            ));
        }
        rows.push(TweetRow {
            raw: cols[0].to_string(),
            pre: cols[1].to_string(),
            gold_pipe: cols[2].to_string(),
            ann: cols[3].to_string(),
        });
    }
    if rows.is_empty() {
        return Err("no data rows found in #Turki$hTweets TSV".to_string());
    }
    Ok(rows)
}

fn score_tweets(rows: &[TweetRow], preds: &[String]) -> Result<TweetReport, String> {
    if rows.len() != preds.len() {
        return Err(format!(
            "prediction count mismatch: gold has {} rows, predictions has {} lines",
            rows.len(),
            preds.len()
        ));
    }

    let mut report = TweetReport {
        total_sents: rows.len(),
        sent_exact_cs: 0,
        sent_exact_ci: 0,
        total_gold_words: 0,
        edits_cs: 0,
        edits_ci: 0,
        matched_sents: 0,
        pure_tags: BTreeMap::new(),
        atomic_tags: BTreeMap::new(),
    };

    for (row, pred) in rows.iter().zip(preds.iter()) {
        let pre_toks: Vec<&str> = row.pre.split_whitespace().collect();
        let gold_pipe_toks: Vec<&str> = row.gold_pipe.split_whitespace().collect();
        let gold_exp_toks: Vec<&str> = gold_pipe_toks
            .iter()
            .flat_map(|t| t.split('|').filter(|p| !p.is_empty()))
            .collect();
        let ann_toks: Vec<&str> = row.ann.split_whitespace().collect();
        let pred_toks: Vec<&str> = pred.split_whitespace().collect();

        let gold_str = gold_exp_toks.join(" ");
        let pred_str = pred_toks.join(" ");
        if pred_str == gold_str {
            report.sent_exact_cs += 1;
        }
        if tr_lower(&pred_str) == tr_lower(&gold_str) {
            report.sent_exact_ci += 1;
        }

        report.edits_cs += word_levenshtein(&gold_exp_toks, &pred_toks);
        let gold_lo: Vec<String> = gold_exp_toks.iter().map(|t| tr_lower(t)).collect();
        let pred_lo: Vec<String> = pred_toks.iter().map(|t| tr_lower(t)).collect();
        report.edits_ci += word_levenshtein(&gold_lo, &pred_lo);
        report.total_gold_words += gold_exp_toks.len();

        if pre_toks.len() == gold_pipe_toks.len()
            && gold_pipe_toks.len() == ann_toks.len()
            && pred_toks.len() == gold_exp_toks.len()
        {
            report.matched_sents += 1;
            let mut idx = 0usize;
            for (&gt, &an) in gold_pipe_toks.iter().zip(ann_toks.iter()) {
                let parts: Vec<&str> = gt.split('|').filter(|p| !p.is_empty()).collect();
                let k = parts.len();
                let Some(p_slice) = pred_toks.get(idx..idx + k) else {
                    break;
                };
                idx += k;

                let g_span = parts.join(" ");
                let p_span = p_slice.join(" ");
                let ok_cs = p_span == g_span;
                let ok_ci = tr_lower(&p_span) == tr_lower(&g_span);

                let pure_entry = report.pure_tags.entry(an.to_string()).or_default();
                pure_entry.total += 1;
                if ok_cs {
                    pure_entry.cs_ok += 1;
                }
                if ok_ci {
                    pure_entry.ci_ok += 1;
                }

                let mut seen_atomic: Vec<&str> = Vec::new();
                for atomic in an.split('&') {
                    if atomic.is_empty() || seen_atomic.contains(&atomic) {
                        continue;
                    }
                    seen_atomic.push(atomic);
                    let atomic_entry = report.atomic_tags.entry(atomic.to_string()).or_default();
                    atomic_entry.total += 1;
                    if ok_cs {
                        atomic_entry.cs_ok += 1;
                    }
                    if ok_ci {
                        atomic_entry.ci_ok += 1;
                    }
                }
            }
        }
    }

    Ok(report)
}

fn short_tag_label(tag: &str) -> &str {
    tag.strip_prefix("OOV-ill_formed-")
        .or_else(|| tag.strip_prefix("OOV-well_formed-"))
        .unwrap_or(tag)
}

fn print_tweet_report(label: &str, report: &TweetReport) {
    println!("=== #Turki$hTweets Locked Evaluation ({label}) ===");
    println!(
        "  Sent Exact : {:6.2}% CS ({}/{}) | {:6.2}% CI ({}/{})",
        report.sent_exact_cs_pct(),
        report.sent_exact_cs,
        report.total_sents,
        report.sent_exact_ci_pct(),
        report.sent_exact_ci,
        report.total_sents,
    );
    println!(
        "  1 - WER    : {:6.2}% CS (edits={}/{}) | {:6.2}% CI (edits={}/{})",
        100.0 * report.one_minus_wer_cs(),
        report.edits_cs,
        report.total_gold_words,
        100.0 * report.one_minus_wer_ci(),
        report.edits_ci,
        report.total_gold_words,
    );
    println!(
        "  Length-matched rows for per-tag attribution: {}/{}",
        report.matched_sents, report.total_sents
    );

    println!("  Headline Pure Tags:");
    for (title, key) in [
        ("Pure Deascii", "OOV-ill_formed-deascii"),
        ("Clean-IV", "IV"),
        ("Foreign-keep", "OOV-well_formed-foreign"),
    ] {
        let tc = report.pure_tags.get(key).copied().unwrap_or_default();
        println!(
            "    {:<14}: {:6.2}% CS ({}/{}) | {:6.2}% CI ({}/{})",
            title,
            tc.pct_cs(),
            tc.cs_ok,
            tc.total,
            tc.pct_ci(),
            tc.ci_ok,
            tc.total
        );
    }

    println!("  Atomic Tag Breakdown (split on '&'):");
    let mut atomic_sorted: Vec<(&String, &TagCount)> = report.atomic_tags.iter().collect();
    atomic_sorted.sort_by(|a, b| b.1.total.cmp(&a.1.total).then_with(|| a.0.cmp(b.0)));
    for (tag, tc) in atomic_sorted {
        println!(
            "    {:<14} ({:<28}): {:6.2}% CS ({:5}/{:5}) | {:6.2}% CI ({:5}/{:5})",
            short_tag_label(tag),
            tag,
            tc.pct_cs(),
            tc.cs_ok,
            tc.total,
            tc.pct_ci(),
            tc.ci_ok,
            tc.total,
        );
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn tag_count_json(tc: TagCount) -> String {
    format!(
        "{{\"cs_ok\": {}, \"ci_ok\": {}, \"total\": {}, \"cs_pct\": {:.4}, \"ci_pct\": {:.4}}}",
        tc.cs_ok,
        tc.ci_ok,
        tc.total,
        tc.pct_cs(),
        tc.pct_ci()
    )
}

#[derive(Debug, Clone, Copy)]
struct ThroughputStats {
    tokens: usize,
    wall_ms: f64,
    tokens_per_sec: f64,
}

fn tweet_report_to_json(label: &str, report: &TweetReport) -> String {
    tweet_report_to_json_with_perf(label, report, None)
}

fn tweet_report_to_json_with_perf(
    label: &str,
    report: &TweetReport,
    perf: Option<ThroughputStats>,
) -> String {
    let pure_deascii = report
        .pure_tags
        .get("OOV-ill_formed-deascii")
        .copied()
        .unwrap_or_default();
    let clean_iv = report.pure_tags.get("IV").copied().unwrap_or_default();
    let foreign_keep = report
        .pure_tags
        .get("OOV-well_formed-foreign")
        .copied()
        .unwrap_or_default();

    let mut out = String::new();
    let _ = writeln!(out, "{{");
    let _ = writeln!(out, "  \"label\": {},", json_escape(label));
    let _ = writeln!(out, "  \"total_sents\": {},", report.total_sents);
    let _ = writeln!(out, "  \"sent_exact_cs\": {},", report.sent_exact_cs);
    let _ = writeln!(out, "  \"sent_exact_ci\": {},", report.sent_exact_ci);
    let _ = writeln!(
        out,
        "  \"sent_exact_cs_pct\": {:.4},",
        report.sent_exact_cs_pct()
    );
    let _ = writeln!(
        out,
        "  \"sent_exact_ci_pct\": {:.4},",
        report.sent_exact_ci_pct()
    );
    let _ = writeln!(out, "  \"total_gold_words\": {},", report.total_gold_words);
    let _ = writeln!(out, "  \"edits_cs\": {},", report.edits_cs);
    let _ = writeln!(out, "  \"edits_ci\": {},", report.edits_ci);
    let _ = writeln!(
        out,
        "  \"one_minus_wer_cs_pct\": {:.4},",
        100.0 * report.one_minus_wer_cs()
    );
    let _ = writeln!(
        out,
        "  \"one_minus_wer_ci_pct\": {:.4},",
        100.0 * report.one_minus_wer_ci()
    );
    let _ = writeln!(out, "  \"matched_sents\": {},", report.matched_sents);
    if let Some(p) = perf {
        let _ = writeln!(out, "  \"tokens\": {},", p.tokens);
        let _ = writeln!(out, "  \"wall_ms\": {:.3},", p.wall_ms);
        let _ = writeln!(out, "  \"tokens_per_sec\": {:.1},", p.tokens_per_sec);
    }
    let _ = writeln!(out, "  \"headline\": {{");
    let _ = writeln!(
        out,
        "    \"pure_deascii\": {},",
        tag_count_json(pure_deascii)
    );
    let _ = writeln!(out, "    \"clean_iv\": {},", tag_count_json(clean_iv));
    let _ = writeln!(
        out,
        "    \"foreign_keep\": {}",
        tag_count_json(foreign_keep)
    );
    let _ = writeln!(out, "  }},");

    let _ = writeln!(out, "  \"atomic_tags\": {{");
    let atomic_len = report.atomic_tags.len();
    for (idx, (tag, &tc)) in report.atomic_tags.iter().enumerate() {
        let comma = if idx + 1 < atomic_len { "," } else { "" };
        let _ = writeln!(
            out,
            "    {}: {}{}",
            json_escape(tag),
            tag_count_json(tc),
            comma
        );
    }
    let _ = writeln!(out, "  }},");

    let _ = writeln!(out, "  \"pure_tags\": {{");
    let pure_len = report.pure_tags.len();
    for (idx, (tag, &tc)) in report.pure_tags.iter().enumerate() {
        let comma = if idx + 1 < pure_len { "," } else { "" };
        let _ = writeln!(
            out,
            "    {}: {}{}",
            json_escape(tag),
            tag_count_json(tc),
            comma
        );
    }
    let _ = writeln!(out, "  }}");
    let _ = writeln!(out, "}}");
    out
}

// ============================================================================
// Deterministic 4,000-Typo TrMor2018 <DOC> Spellcheck Benchmark
// ============================================================================

struct Rng64(u64);

impl Rng64 {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9E37_79B9_7F4A_7C15))
    }

    fn next_u64(&mut self) -> u64 {
        let mut z = self.0;
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn range(&mut self, bound: usize) -> usize {
        if bound == 0 {
            return 0;
        }
        (self.next_u64() as usize) % bound
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TypoQuery {
    id: usize,
    category: String,
    typo: String,
    gold: String,
    left_ctx: String,
    right_ctx: String,
}

#[derive(Debug, Clone)]
struct PoolWord {
    word: String,
    left_ctx: String,
    right_ctx: String,
}

fn fold_keep_case(w: &str) -> String {
    w.chars()
        .map(|c| match c {
            'ç' => 'c',
            'Ç' => 'C',
            'ğ' => 'g',
            'Ğ' => 'G',
            'ı' | 'î' => 'i',
            'İ' | 'Î' => 'I',
            'ö' => 'o',
            'Ö' => 'O',
            'ş' => 's',
            'Ş' => 'S',
            'ü' | 'û' => 'u',
            'Ü' | 'Û' => 'U',
            'â' => 'a',
            'Â' => 'A',
            other => other,
        })
        .collect()
}

fn apply_one_edit(chars: &[char], rng: &mut Rng64) -> Option<Vec<char>> {
    let mut v = chars.to_vec();
    let alpha_idxs: Vec<usize> = v
        .iter()
        .enumerate()
        .filter_map(|(i, c)| c.is_alphabetic().then_some(i))
        .collect();
    if alpha_idxs.len() < 3 {
        return None;
    }
    match rng.range(4) {
        0 => {
            let pos = alpha_idxs[rng.range(alpha_idxs.len())];
            v.remove(pos);
        }
        1 => {
            let pos = alpha_idxs[rng.range(alpha_idxs.len())];
            let ch = TR_ALPHABET[rng.range(TR_ALPHABET.len())];
            v.insert(pos, ch);
        }
        2 => {
            let candidates: Vec<usize> = (0..v.len().saturating_sub(1))
                .filter(|&i| {
                    v[i].is_alphabetic()
                        && v[i + 1].is_alphabetic()
                        && tr_lower(&v[i].to_string()) != tr_lower(&v[i + 1].to_string())
                })
                .collect();
            if candidates.is_empty() {
                return None;
            }
            let pos = candidates[rng.range(candidates.len())];
            v.swap(pos, pos + 1);
        }
        _ => {
            let pos = alpha_idxs[rng.range(alpha_idxs.len())];
            let orig_lo = tr_lower(&v[pos].to_string()).chars().next().unwrap_or('a');
            let rep = match TR_ALPHABET.iter().position(|&c| c == orig_lo) {
                Some(orig_idx) => {
                    TR_ALPHABET
                        [(orig_idx + 1 + rng.range(TR_ALPHABET.len() - 1)) % TR_ALPHABET.len()]
                }
                None => TR_ALPHABET[rng.range(TR_ALPHABET.len())],
            };
            v[pos] = if v[pos].is_uppercase() {
                tr_upper_char(rep)
            } else {
                rep
            };
        }
    }
    Some(v)
}

fn apply_q_sub(chars: &[char], rng: &mut Rng64) -> Option<Vec<char>> {
    let mut v = chars.to_vec();
    let idxs: Vec<usize> = v
        .iter()
        .enumerate()
        .filter_map(|(i, &c)| {
            let lo = tr_lower(&c.to_string()).chars().next()?;
            (c.is_alphabetic() && key_index(lo).is_some()).then_some(i)
        })
        .collect();
    if idxs.is_empty() {
        return None;
    }
    let pos = idxs[rng.range(idxs.len())];
    let lo = tr_lower(&v[pos].to_string()).chars().next()?;
    let mut neigh = Vec::new();
    for_each_q_neighbor(lo, |q| {
        if !matches!(q, 'q' | 'w' | 'x') {
            neigh.push(q);
        }
    });
    if neigh.is_empty() {
        return None;
    }
    let rep = neigh[rng.range(neigh.len())];
    v[pos] = if v[pos].is_uppercase() {
        tr_upper_char(rep)
    } else {
        rep
    };
    Some(v)
}

fn sanitize_tsv_cell(s: &str) -> String {
    s.chars()
        .filter(|&c| !matches!(c, '\t' | '\r' | '\n'))
        .collect()
}

/// True (unrestricted) character-level Damerau-Levenshtein distance.
fn char_damerau_levenshtein(a: &[char], b: &[char]) -> usize {
    let n = a.len();
    let m = b.len();
    if n == 0 {
        return m;
    }
    if m == 0 {
        return n;
    }
    let max_dist = n + m;
    let cols = m + 2;
    let mut d = vec![0usize; (n + 2) * cols];
    d[0] = max_dist;
    for i in 0..=n {
        d[(i + 1) * cols] = max_dist;
        d[(i + 1) * cols + 1] = i;
    }
    for j in 0..=m {
        d[j + 1] = max_dist;
        d[cols + j + 1] = j;
    }

    let mut da: BTreeMap<char, usize> = BTreeMap::new();
    for i in 1..=n {
        let mut db = 0usize;
        let ch_a = a[i - 1];
        for j in 1..=m {
            let ch_b = b[j - 1];
            let i1 = da.get(&ch_b).copied().unwrap_or(0);
            let j1 = db;
            let cost = if ch_a == ch_b {
                db = j;
                0
            } else {
                1
            };
            let sub = d[i * cols + j] + cost;
            let ins = d[(i + 1) * cols + j] + 1;
            let del = d[i * cols + (j + 1)] + 1;
            let trans = d[i1 * cols + j1] + (i - i1 - 1) + 1 + (j - j1 - 1);
            d[(i + 1) * cols + (j + 1)] = sub.min(ins).min(del).min(trans);
        }
        da.insert(ch_a, i);
    }
    d[(n + 1) * cols + (m + 1)]
}

fn char_damerau_levenshtein_ci(a: &str, b: &str) -> usize {
    let ac: Vec<char> = tr_lower(a).chars().collect();
    let bc: Vec<char> = tr_lower(b).chars().collect();
    char_damerau_levenshtein(&ac, &bc)
}

fn check_no_forbidden_corpus_tag(label: &str) -> Result<(), String> {
    let normalized = tr_lower(label).replace('ı', "i");
    for forbidden in ["handtagged", "turkishtweets", "imst"] {
        if normalized.contains(forbidden) {
            return Err(format!(
                "anti-leakage guard: forbidden corpus reference '{forbidden}' in '{label}'"
            ));
        }
    }
    Ok(())
}

fn generate_typos_from_trmor_text(
    text: &str,
    seed: u64,
    per_cat_target: usize,
) -> Result<Vec<TypoQuery>, String> {
    let analyzer = Analyzer::builder()
        .mode(AnalysisMode::Strict)
        .cache(CacheConfig::Disabled)
        .build()
        .map_err(|e| format!("failed to build Analyzer: {e}"))?;
    let lex = CompiledLexicon::embedded();
    let is_tier2 = |w: &str| {
        analyzer
            .analyze_with_mode(w, AnalysisMode::Strict)
            .iter()
            .any(|a| lex.root_tier(&a.root, a.pos) == 2)
    };

    let mut pool: Vec<PoolWord> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut doc_count = 0usize;
    let mut active_doc = 0usize;
    let mut current_sent: Vec<String> = Vec::new();

    let flush_sentence = |sent: &mut Vec<String>,
                          active_doc: usize,
                          pool: &mut Vec<PoolWord>,
                          seen: &mut HashSet<String>| {
        if active_doc % 10 == 9 && !sent.is_empty() {
            for (idx, surface) in sent.iter().enumerate() {
                let char_len = surface.chars().count();
                if !(4..=24).contains(&char_len) {
                    continue;
                }
                if !surface
                    .chars()
                    .all(|c| c.is_alphabetic() || is_apostrophe(c))
                {
                    continue;
                }
                if !is_tier2(surface) {
                    continue;
                }
                if seen.insert(surface.clone()) {
                    let left_ctx = if idx > 0 {
                        sanitize_tsv_cell(&sent[idx - 1])
                    } else {
                        String::new()
                    };
                    let right_ctx = if idx + 1 < sent.len() {
                        sanitize_tsv_cell(&sent[idx + 1])
                    } else {
                        String::new()
                    };
                    pool.push(PoolWord {
                        word: surface.clone(),
                        left_ctx,
                        right_ctx,
                    });
                }
            }
        }
        sent.clear();
    };

    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        if line.starts_with("<CORPUS") || line.starts_with("<DOC") {
            check_no_forbidden_corpus_tag(line)?;
            flush_sentence(&mut current_sent, active_doc, &mut pool, &mut seen);
            if line.starts_with("<DOC") {
                active_doc = doc_count;
                doc_count += 1;
            }
            continue;
        }
        if line.starts_with("<S") {
            flush_sentence(&mut current_sent, active_doc, &mut pool, &mut seen);
            continue;
        }
        if line.starts_with("</S>") || line.starts_with("</DOC>") {
            flush_sentence(&mut current_sent, active_doc, &mut pool, &mut seen);
            continue;
        }
        if line.starts_with('<') || line.trim().is_empty() || active_doc % 10 != 9 {
            continue;
        }
        if let Some(surface) = line.split('\t').next()
            && !surface.is_empty()
        {
            current_sent.push(surface.to_string());
        }
    }
    flush_sentence(&mut current_sent, active_doc, &mut pool, &mut seen);

    let mut rng = Rng64::new(seed);
    for i in (1..pool.len()).rev() {
        let j = rng.range(i + 1);
        pool.swap(i, j);
    }

    let mut cat1: Vec<(String, &PoolWord)> = Vec::with_capacity(per_cat_target);
    let mut cat2: Vec<(String, &PoolWord)> = Vec::with_capacity(per_cat_target);
    let mut cat3: Vec<(String, &PoolWord)> = Vec::with_capacity(per_cat_target);
    let mut cat4: Vec<(String, &PoolWord)> = Vec::with_capacity(per_cat_target);

    for entry in &pool {
        let w = entry.word.as_str();
        if cat1.len() < per_cat_target {
            let folded = fold_keep_case(w);
            if folded != w && !is_tier2(&folded) {
                cat1.push((folded, entry));
            }
        }
        if cat2.len() < per_cat_target {
            let chars: Vec<char> = w.chars().collect();
            for _ in 0..8 {
                if let Some(mutated) = apply_one_edit(&chars, &mut rng) {
                    let s: String = mutated.into_iter().collect();
                    if s != w && !is_tier2(&s) && char_damerau_levenshtein_ci(&s, w) == 1 {
                        cat2.push((s, entry));
                        break;
                    }
                }
            }
        }
        if cat3.len() < per_cat_target {
            let chars: Vec<char> = w.chars().collect();
            for _ in 0..8 {
                if let Some(mutated) = apply_q_sub(&chars, &mut rng) {
                    let s: String = mutated.into_iter().collect();
                    if s != w && !is_tier2(&s) && char_damerau_levenshtein_ci(&s, w) == 1 {
                        cat3.push((s, entry));
                        break;
                    }
                }
            }
        }
        if cat4.len() < per_cat_target && w.chars().count() >= 6 && !w.chars().any(is_apostrophe) {
            let analyses = analyzer.analyze_with_mode(w, AnalysisMode::Strict);
            if analyses
                .iter()
                .any(|a| !a.morphemes.is_empty() && a.root.chars().count() >= 3)
            {
                let chars: Vec<char> = w.chars().collect();
                let root_len = analyses
                    .iter()
                    .filter(|a| !a.morphemes.is_empty() && a.root.chars().count() >= 3)
                    .map(|a| a.root.chars().count())
                    .max()
                    .unwrap_or(chars.len() / 2)
                    .min(chars.len() - 2);
                for _ in 0..10 {
                    let (left, right) = chars.split_at(root_len);
                    let Some(l_mut) = apply_one_edit(left, &mut rng) else {
                        continue;
                    };
                    if l_mut == left {
                        continue;
                    }
                    let Some(r_mut) = (if right.len() >= 3 {
                        apply_one_edit(right, &mut rng)
                    } else {
                        apply_q_sub(right, &mut rng)
                    }) else {
                        continue;
                    };
                    if r_mut == right {
                        continue;
                    }
                    let mut combined = l_mut;
                    combined.extend(r_mut);
                    let s: String = combined.into_iter().collect();
                    if s != w && !is_tier2(&s) && char_damerau_levenshtein_ci(&s, w) == 2 {
                        cat4.push((s, entry));
                        break;
                    }
                }
            }
        }
        if cat1.len() >= per_cat_target
            && cat2.len() >= per_cat_target
            && cat3.len() >= per_cat_target
            && cat4.len() >= per_cat_target
        {
            break;
        }
    }

    if cat1.len() < per_cat_target
        || cat2.len() < per_cat_target
        || cat3.len() < per_cat_target
        || cat4.len() < per_cat_target
    {
        return Err(format!(
            "insufficient Tier-2 pool (size={}) to reach per_cat={per_cat_target}: diacritic={}, edit1={}, qkey={}, edit2={}",
            pool.len(),
            cat1.len(),
            cat2.len(),
            cat3.len(),
            cat4.len()
        ));
    }

    let mut queries = Vec::with_capacity(per_cat_target * 4);
    let mut next_id = 1usize;
    for (cat_name, items) in [
        ("diacritic", &cat1),
        ("edit1", &cat2),
        ("qkey", &cat3),
        ("edit2", &cat4),
    ] {
        for (typo, entry) in items {
            queries.push(TypoQuery {
                id: next_id,
                category: cat_name.to_string(),
                typo: sanitize_tsv_cell(typo),
                gold: sanitize_tsv_cell(&entry.word),
                left_ctx: entry.left_ctx.clone(),
                right_ctx: entry.right_ctx.clone(),
            });
            next_id += 1;
        }
    }
    Ok(queries)
}

fn format_typos_tsv(queries: &[TypoQuery]) -> String {
    let mut out = String::with_capacity(queries.len() * 48 + 40);
    out.push_str("id\tcategory\ttypo\tgold\tleft_ctx\tright_ctx\n");
    for q in queries {
        let _ = writeln!(
            out,
            "{}\t{}\t{}\t{}\t{}\t{}",
            q.id, q.category, q.typo, q.gold, q.left_ctx, q.right_ctx
        );
    }
    out
}

fn parse_typos_tsv(content: &str) -> Result<Vec<TypoQuery>, String> {
    let trimmed = content.strip_prefix('\u{FEFF}').unwrap_or(content);
    let mut queries = Vec::new();
    for (line_no, raw_line) in trimmed.lines().enumerate() {
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if line_no == 0 && cols.first() == Some(&"id") {
            continue;
        }
        if cols.len() < 4 {
            return Err(format!(
                "malformed typos TSV at line {}: expected 6 columns, got {}",
                line_no + 1,
                cols.len()
            ));
        }
        let id = cols[0]
            .parse::<usize>()
            .map_err(|e| format!("invalid id at line {}: {e}", line_no + 1))?;
        queries.push(TypoQuery {
            id,
            category: cols[1].to_string(),
            typo: cols[2].to_string(),
            gold: cols[3].to_string(),
            left_ctx: cols.get(4).copied().unwrap_or("").to_string(),
            right_ctx: cols.get(5).copied().unwrap_or("").to_string(),
        });
    }
    if queries.is_empty() {
        return Err("no typo queries found in TSV".to_string());
    }
    Ok(queries)
}

fn parse_spell_preds_tsv(content: &str) -> Result<BTreeMap<usize, Vec<String>>, String> {
    let trimmed = content.strip_prefix('\u{FEFF}').unwrap_or(content);
    let mut map = BTreeMap::new();
    for (line_no, raw_line) in trimmed.lines().enumerate() {
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        let (id_str, cands_str) = match line.split_once('\t') {
            Some(pair) => pair,
            None => (line, ""),
        };
        if line_no == 0 && id_str == "id" {
            continue;
        }
        let id = id_str
            .parse::<usize>()
            .map_err(|e| format!("invalid prediction id at line {}: {e}", line_no + 1))?;
        let cands: Vec<String> = if cands_str.is_empty() {
            Vec::new()
        } else {
            cands_str
                .split('|')
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        };
        map.insert(id, cands);
    }
    Ok(map)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct SpellCategoryScore {
    n: usize,
    top1_ci: usize,
    top5_ci: usize,
    top1_cs: usize,
    top5_cs: usize,
}

impl SpellCategoryScore {
    fn top1_ci_pct(&self) -> f64 {
        if self.n == 0 {
            0.0
        } else {
            100.0 * (self.top1_ci as f64) / (self.n as f64)
        }
    }

    fn top5_ci_pct(&self) -> f64 {
        if self.n == 0 {
            0.0
        } else {
            100.0 * (self.top5_ci as f64) / (self.n as f64)
        }
    }

    fn top1_cs_pct(&self) -> f64 {
        if self.n == 0 {
            0.0
        } else {
            100.0 * (self.top1_cs as f64) / (self.n as f64)
        }
    }

    fn top5_cs_pct(&self) -> f64 {
        if self.n == 0 {
            0.0
        } else {
            100.0 * (self.top5_cs as f64) / (self.n as f64)
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct LatencyStats {
    p50_us: f64,
    p95_us: f64,
    mean_us: f64,
}

fn compute_latency_stats(samples_us: &[f64]) -> LatencyStats {
    if samples_us.is_empty() {
        return LatencyStats::default();
    }
    let mut sorted = samples_us.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let n = sorted.len();
    let p50_us = sorted[n / 2];
    let p95_us = sorted[(n * 95) / 100];
    let mean_us = sorted.iter().sum::<f64>() / (n as f64);
    LatencyStats {
        p50_us,
        p95_us,
        mean_us,
    }
}

fn score_spell_predictions(
    queries: &[TypoQuery],
    preds: &BTreeMap<usize, Vec<String>>,
) -> BTreeMap<String, SpellCategoryScore> {
    let mut scores: BTreeMap<String, SpellCategoryScore> = BTreeMap::new();
    for q in queries {
        let entry = scores.entry(q.category.clone()).or_default();
        entry.n += 1;
        let gold_lo = tr_lower(&q.gold);
        if let Some(cands) = preds.get(&q.id) {
            if let Some(first) = cands.first() {
                if tr_lower(first) == gold_lo {
                    entry.top1_ci += 1;
                }
                if first == &q.gold {
                    entry.top1_cs += 1;
                }
            }
            if cands.iter().take(5).any(|c| tr_lower(c) == gold_lo) {
                entry.top5_ci += 1;
            }
            if cands.iter().take(5).any(|c| c == &q.gold) {
                entry.top5_cs += 1;
            }
        }
    }
    scores
}

fn aggregate_spell_scores(scores: &BTreeMap<String, SpellCategoryScore>) -> SpellCategoryScore {
    let mut total = SpellCategoryScore::default();
    for s in scores.values() {
        total.n += s.n;
        total.top1_ci += s.top1_ci;
        total.top5_ci += s.top5_ci;
        total.top1_cs += s.top1_cs;
        total.top5_cs += s.top5_cs;
    }
    total
}

fn ordered_categories(scores: &BTreeMap<String, SpellCategoryScore>) -> Vec<String> {
    let mut cats: Vec<String> = SPELL_CATEGORIES
        .iter()
        .filter(|&&c| scores.contains_key(c))
        .map(|&c| c.to_string())
        .collect();
    for k in scores.keys() {
        if !cats.iter().any(|c| c == k) {
            cats.push(k.clone());
        }
    }
    cats
}

fn print_spell_report(
    label: &str,
    scores: &BTreeMap<String, SpellCategoryScore>,
    latencies: Option<&BTreeMap<String, LatencyStats>>,
    overall_lat: Option<LatencyStats>,
) {
    println!("=== Spellcheck 4,000-Typo Evaluation ({label}) ===");
    for cat in ordered_categories(scores) {
        let sc = scores.get(&cat).copied().unwrap_or_default();
        if let Some(lat_map) = latencies
            && let Some(lat) = lat_map.get(&cat)
        {
            println!(
                "  {:<10} N={:<4} Top-1={:6.2}% ({:4}/{:4}) Top-5={:6.2}% ({:4}/{:4}) [CS: {:5.2}%/{:5.2}%] p50={:7.1}us p95={:7.1}us mean={:7.1}us",
                cat,
                sc.n,
                sc.top1_ci_pct(),
                sc.top1_ci,
                sc.n,
                sc.top5_ci_pct(),
                sc.top5_ci,
                sc.n,
                sc.top1_cs_pct(),
                sc.top5_cs_pct(),
                lat.p50_us,
                lat.p95_us,
                lat.mean_us,
            );
        } else {
            println!(
                "  {:<10} N={:<4} Top-1={:6.2}% ({:4}/{:4}) Top-5={:6.2}% ({:4}/{:4}) [CS: {:5.2}%/{:5.2}%]",
                cat,
                sc.n,
                sc.top1_ci_pct(),
                sc.top1_ci,
                sc.n,
                sc.top5_ci_pct(),
                sc.top5_ci,
                sc.n,
                sc.top1_cs_pct(),
                sc.top5_cs_pct(),
            );
        }
    }
    let ov = aggregate_spell_scores(scores);
    if let Some(lat) = overall_lat {
        println!(
            "  {:<10} N={:<4} Top-1={:6.2}% ({:4}/{:4}) Top-5={:6.2}% ({:4}/{:4}) [CS: {:5.2}%/{:5.2}%] p50={:7.1}us p95={:7.1}us mean={:7.1}us",
            "OVERALL",
            ov.n,
            ov.top1_ci_pct(),
            ov.top1_ci,
            ov.n,
            ov.top5_ci_pct(),
            ov.top5_ci,
            ov.n,
            ov.top1_cs_pct(),
            ov.top5_cs_pct(),
            lat.p50_us,
            lat.p95_us,
            lat.mean_us,
        );
    } else {
        println!(
            "  {:<10} N={:<4} Top-1={:6.2}% ({:4}/{:4}) Top-5={:6.2}% ({:4}/{:4}) [CS: {:5.2}%/{:5.2}%]",
            "OVERALL",
            ov.n,
            ov.top1_ci_pct(),
            ov.top1_ci,
            ov.n,
            ov.top5_ci_pct(),
            ov.top5_ci,
            ov.n,
            ov.top1_cs_pct(),
            ov.top5_cs_pct(),
        );
    }
}

fn spell_entry_json(sc: SpellCategoryScore, lat: Option<LatencyStats>) -> String {
    match lat {
        Some(l) => format!(
            "{{\"n\": {}, \"top1\": {}, \"top5\": {}, \"top1_pct\": {:.4}, \"top5_pct\": {:.4}, \"top1_cs\": {}, \"top5_cs\": {}, \"top1_cs_pct\": {:.4}, \"top5_cs_pct\": {:.4}, \"p50_us\": {:.2}, \"p95_us\": {:.2}, \"mean_us\": {:.2}}}",
            sc.n,
            sc.top1_ci,
            sc.top5_ci,
            sc.top1_ci_pct(),
            sc.top5_ci_pct(),
            sc.top1_cs,
            sc.top5_cs,
            sc.top1_cs_pct(),
            sc.top5_cs_pct(),
            l.p50_us,
            l.p95_us,
            l.mean_us,
        ),
        None => format!(
            "{{\"n\": {}, \"top1\": {}, \"top5\": {}, \"top1_pct\": {:.4}, \"top5_pct\": {:.4}, \"top1_cs\": {}, \"top5_cs\": {}, \"top1_cs_pct\": {:.4}, \"top5_cs_pct\": {:.4}}}",
            sc.n,
            sc.top1_ci,
            sc.top5_ci,
            sc.top1_ci_pct(),
            sc.top5_ci_pct(),
            sc.top1_cs,
            sc.top5_cs,
            sc.top1_cs_pct(),
            sc.top5_cs_pct(),
        ),
    }
}

fn spell_report_to_json(
    label: &str,
    scores: &BTreeMap<String, SpellCategoryScore>,
    latencies: Option<&BTreeMap<String, LatencyStats>>,
    overall_lat: Option<LatencyStats>,
) -> String {
    let cats = ordered_categories(scores);
    let ov = aggregate_spell_scores(scores);
    let mut out = String::new();
    let _ = writeln!(out, "{{");
    let _ = writeln!(out, "  \"label\": {},", json_escape(label));
    let _ = writeln!(out, "  \"overall\": {},", spell_entry_json(ov, overall_lat));
    let _ = writeln!(out, "  \"categories\": {{");
    for (idx, cat) in cats.iter().enumerate() {
        let sc = scores.get(cat).copied().unwrap_or_default();
        let lat = latencies.and_then(|m| m.get(cat).copied());
        let comma = if idx + 1 < cats.len() { "," } else { "" };
        let _ = writeln!(
            out,
            "    {}: {}{}",
            json_escape(cat),
            spell_entry_json(sc, lat),
            comma
        );
    }
    let _ = writeln!(out, "  }}");
    let _ = writeln!(out, "}}");
    out
}

// ============================================================================
// CLI Driver
// ============================================================================

fn print_usage() {
    eprintln!(
        "Usage: norm_olc <command> [options]

Commands:
  --dump-tweets-input <out.txt> --gold <data.txt>
      Export exact 2,000 Column-2 (PREPROCESSED DATA) lines for locked scoring.

  --score-preds <preds.txt> --gold <data.txt> [--label <name>] [--json <out.json>]
      Score 2,000 normalized predictions against #Turki$hTweets locked §5.4 metrics.

  --eval-kokek-core --gold <data.txt> [--mode flexible|informal] [--dump-preds <out.txt>] [--json <out.json>]
      Evaluate kokek-core restore_diacritics baseline on #Turki$hTweets.

  --eval-kokek-norm --gold <data.txt> [--model <norm.kkn1>] [--task deasciify|normalize|both] [--dump-preds <prefix>] [--label <name>] [--json <out.json>]
      Evaluate kokek-norm Normalizer (deasciify and/or full Semi-Markov normalize) on #Turki$hTweets,
      reporting locked §5.4 metrics plus wall ms and tok/s throughput.

  --eval-kokek-norm-spell --typos <typos.tsv> [--model <norm.kkn1>] [--mode isolated|context|both] [--dump-preds <prefix>] [--label <name>] [--json <out.json>]
      Benchmark kokek-norm Normalizer::suggest and/or suggest_in_context (CacheConfig::Disabled)
      on the locked 4,000-typo TSV, reporting Top-1/Top-5 CI & CS + p50/p95/mean us.

  --eval-trmor-clean [--trmor <trmor2018.train>] [--model <norm.kkn1>] [--json <out.json>]
      Evaluate clean formal Turkish preservation on locked TrMor2018 <DOC> test split (b%10==9).

  --bench-cold --gold <data.txt> [--model <norm.kkn1>]
      Measure cold Analyzer + Normalizer startup latency and independent cold-cache deasciify
      and normalize throughput (fresh Analyzer per task) on the 2,000-tweet input set.

  --gen-typos-4000 <out.tsv> [--trmor <trmor2018.train>] [--seed 20261124] [--per-cat 1000]
      Generate deterministic 4,000-typo TrMor2018 <DOC> (b%10==9) benchmark TSV.

  --eval-kokek-core-spell --typos <typos.tsv> [--dump-preds <out.tsv>] [--json <out.json>]
      Benchmark kokek-core Analyzer::suggest (CacheConfig::Disabled) on the typo TSV.

  --score-spell-preds <preds.tsv> --typos <typos.tsv> [--label <name>] [--json <out.json>]
      Score external spellchecker predictions (id\\tcand1|cand2|...) on the typo TSV."
    );
}

fn next_arg(args: &[String], idx: &mut usize, flag: &str) -> Result<String, String> {
    *idx += 1;
    args.get(*idx)
        .cloned()
        .ok_or_else(|| format!("missing value for {flag}"))
}

fn write_text_file(path: &str, content: &str) -> Result<(), String> {
    if let Some(parent) = Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create parent dirs for {path}: {e}"))?;
    }
    fs::write(path, content).map_err(|e| format!("failed to write {path}: {e}"))
}

fn load_normalizer<'a>(
    analyzer: &'a Analyzer,
    model_path: Option<&str>,
) -> Result<Normalizer<'a>, String> {
    match model_path {
        Some(path) => {
            let model = NormalizationModel::from_file(path)
                .map_err(|e| format!("failed to load KKN1 model '{path}': {e}"))?;
            Ok(Normalizer::with_model(analyzer, Arc::new(model)))
        }
        None => Ok(Normalizer::new(analyzer)),
    }
}

fn eval_norm_tweet_task(
    normalizer: &Normalizer<'_>,
    rows: &[TweetRow],
    is_normalize: bool,
    label: &str,
    dump_path: Option<&str>,
) -> Result<(TweetReport, ThroughputStats, String), String> {
    let total_tokens: usize = rows.iter().map(|r| r.pre.split_whitespace().count()).sum();
    let t0 = Instant::now();
    let preds: Vec<String> = rows
        .iter()
        .map(|r| {
            if is_normalize {
                normalizer.normalize(&r.pre)
            } else {
                normalizer.deasciify(&r.pre)
            }
        })
        .collect();
    let elapsed_secs = t0.elapsed().as_secs_f64();
    let wall_ms = elapsed_secs * 1e3;
    let tokens_per_sec = (total_tokens as f64) / elapsed_secs.max(1e-9);
    let perf = ThroughputStats {
        tokens: total_tokens,
        wall_ms,
        tokens_per_sec,
    };

    if let Some(dp) = dump_path {
        let mut buf = String::with_capacity(preds.len() * 64);
        for p in &preds {
            buf.push_str(p);
            buf.push('\n');
        }
        write_text_file(dp, &buf)?;
    }

    let report = score_tweets(rows, &preds)?;
    print_tweet_report(label, &report);
    println!(
        "  Throughput : {:10.1} tok/s ({} tokens in {:.2} ms)",
        perf.tokens_per_sec, perf.tokens, perf.wall_ms
    );
    let json = tweet_report_to_json_with_perf(label, &report, Some(perf));
    Ok((report, perf, json))
}

fn eval_norm_spell_mode(
    normalizer: &Normalizer<'_>,
    queries: &[TypoQuery],
    use_context: bool,
    label: &str,
    dump_path: Option<&str>,
) -> Result<String, String> {
    let mut preds_map: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let mut cat_lats: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut all_lats: Vec<f64> = Vec::with_capacity(queries.len());
    let mut pred_tsv = String::new();
    if dump_path.is_some() {
        pred_tsv.push_str("id\tcandidates\n");
    }

    let mut ctx_words: Vec<&str> = Vec::with_capacity(3);
    for q in queries {
        let t0 = Instant::now();
        let res = if use_context {
            ctx_words.clear();
            if !q.left_ctx.is_empty() {
                ctx_words.push(q.left_ctx.as_str());
            }
            let typo_idx = ctx_words.len();
            ctx_words.push(q.typo.as_str());
            if !q.right_ctx.is_empty() {
                ctx_words.push(q.right_ctx.as_str());
            }
            normalizer.suggest_in_context(&ctx_words, typo_idx, 5)
        } else {
            normalizer.suggest(&q.typo, 5)
        };
        let us = t0.elapsed().as_secs_f64() * 1e6;
        all_lats.push(us);
        cat_lats.entry(q.category.clone()).or_default().push(us);
        let cands: Vec<String> = res.into_iter().map(|s| s.word).collect();
        if dump_path.is_some() {
            let _ = writeln!(pred_tsv, "{}\t{}", q.id, cands.join("|"));
        }
        preds_map.insert(q.id, cands);
    }

    if let Some(dp) = dump_path {
        write_text_file(dp, &pred_tsv)?;
    }

    let scores = score_spell_predictions(queries, &preds_map);
    let lat_stats: BTreeMap<String, LatencyStats> = cat_lats
        .iter()
        .map(|(k, v)| (k.clone(), compute_latency_stats(v)))
        .collect();
    let overall_lat = compute_latency_stats(&all_lats);
    print_spell_report(label, &scores, Some(&lat_stats), Some(overall_lat));
    Ok(spell_report_to_json(
        label,
        &scores,
        Some(&lat_stats),
        Some(overall_lat),
    ))
}

fn run_cli(args: &[String]) -> Result<ExitCode, String> {
    if args.len() <= 1 || args.iter().any(|a| a == "-h" || a == "--help") {
        print_usage();
        return Ok(ExitCode::SUCCESS);
    }

    let mut dump_tweets_input: Option<String> = None;
    let mut score_preds_path: Option<String> = None;
    let mut eval_kokek_core = false;
    let mut eval_kokek_norm = false;
    let mut eval_kokek_norm_spell = false;
    let mut eval_trmor_clean = false;
    let mut bench_cold = false;
    let mut gen_typos_out: Option<String> = None;
    let mut eval_kokek_core_spell = false;
    let mut score_spell_preds_path: Option<String> = None;

    let mut gold_path: Option<String> = None;
    let mut typos_path: Option<String> = None;
    let mut trmor_path: Option<String> = None;
    let mut model_path: Option<String> = None;
    let mut task_str = "both".to_string();
    let mut json_out: Option<String> = None;
    let mut dump_preds_out: Option<String> = None;
    let mut label: Option<String> = None;
    let mut mode_opt: Option<String> = None;
    let mut seed = DEFAULT_TYPO_SEED;
    let mut per_cat = DEFAULT_PER_CAT;

    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "--dump-tweets-input" => {
                dump_tweets_input = Some(next_arg(args, &mut i, "--dump-tweets-input")?)
            }
            "--score-preds" => score_preds_path = Some(next_arg(args, &mut i, "--score-preds")?),
            "--eval-kokek-core" => eval_kokek_core = true,
            "--eval-kokek-norm" => eval_kokek_norm = true,
            "--eval-kokek-norm-spell" => eval_kokek_norm_spell = true,
            "--eval-trmor-clean" => eval_trmor_clean = true,
            "--bench-cold" => bench_cold = true,
            "--gen-typos-4000" => gen_typos_out = Some(next_arg(args, &mut i, "--gen-typos-4000")?),
            "--eval-kokek-core-spell" => eval_kokek_core_spell = true,
            "--score-spell-preds" => {
                score_spell_preds_path = Some(next_arg(args, &mut i, "--score-spell-preds")?)
            }
            "--gold" => gold_path = Some(next_arg(args, &mut i, "--gold")?),
            "--typos" => typos_path = Some(next_arg(args, &mut i, "--typos")?),
            "--trmor" => trmor_path = Some(next_arg(args, &mut i, "--trmor")?),
            "--model" => model_path = Some(next_arg(args, &mut i, "--model")?),
            "--task" => task_str = next_arg(args, &mut i, "--task")?,
            "--json" => json_out = Some(next_arg(args, &mut i, "--json")?),
            "--dump-preds" => dump_preds_out = Some(next_arg(args, &mut i, "--dump-preds")?),
            "--label" => label = Some(next_arg(args, &mut i, "--label")?),
            "--mode" => mode_opt = Some(next_arg(args, &mut i, "--mode")?),
            "--seed" => {
                let raw = next_arg(args, &mut i, "--seed")?;
                seed = raw
                    .parse::<u64>()
                    .map_err(|e| format!("invalid --seed '{raw}': {e}"))?;
            }
            "--per-cat" => {
                let raw = next_arg(args, &mut i, "--per-cat")?;
                per_cat = raw
                    .parse::<usize>()
                    .map_err(|e| format!("invalid --per-cat '{raw}': {e}"))?;
            }
            other => return Err(format!("unknown argument: {other}")),
        }
        i += 1;
    }

    if eval_trmor_clean {
        let tp = trmor_path.unwrap_or_else(|| DEFAULT_TRMOR_LOCAL.to_string());
        let raw_trmor = fs::read_to_string(&tp).map_err(|e| format!("cannot read {tp}: {e}"))?;
        let mut sents: Vec<String> = Vec::new();
        let mut cur: Vec<String> = Vec::new();
        let mut doc_count = 0usize;
        let mut active_doc = 0usize;
        let flush = |cur: &mut Vec<String>, active_doc: usize, sents: &mut Vec<String>| {
            if active_doc % 10 == 9 && !cur.is_empty() {
                sents.push(cur.join(" "));
            }
            cur.clear();
        };
        for raw_line in raw_trmor.lines() {
            let line = raw_line.trim_end_matches('\r');
            if line.starts_with("<CORPUS") || line.starts_with("<DOC") {
                check_no_forbidden_corpus_tag(line)?;
                flush(&mut cur, active_doc, &mut sents);
                if line.starts_with("<DOC") {
                    active_doc = doc_count;
                    doc_count += 1;
                }
                continue;
            }
            if line.starts_with("<S") || line.starts_with("</S>") || line.starts_with("</DOC>") {
                flush(&mut cur, active_doc, &mut sents);
                continue;
            }
            if line.starts_with('<') || line.trim().is_empty() || active_doc % 10 != 9 {
                continue;
            }
            if let Some(surface) = line.split('\t').next()
                && !surface.is_empty()
            {
                cur.push(surface.to_string());
            }
        }
        flush(&mut cur, active_doc, &mut sents);

        let analyzer = Analyzer::new();
        let normalizer = load_normalizer(&analyzer, model_path.as_deref())?;
        let total_tokens: usize = sents.iter().map(|s| s.split_whitespace().count()).sum();
        let t0 = Instant::now();
        let preds: Vec<String> = sents.iter().map(|s| normalizer.normalize(s)).collect();
        let elapsed_secs = t0.elapsed().as_secs_f64();
        let tps = (total_tokens as f64) / elapsed_secs.max(1e-9);

        let mut tok_ok = 0usize;
        let mut tok_tot = 0usize;
        let mut sent_ok = 0usize;
        for (gold, pred) in sents.iter().zip(preds.iter()) {
            let g_toks: Vec<&str> = gold.split_whitespace().collect();
            let p_toks: Vec<&str> = pred.split_whitespace().collect();
            tok_tot += g_toks.len();
            if g_toks == p_toks {
                sent_ok += 1;
                tok_ok += g_toks.len();
            } else {
                let edits = word_levenshtein(&g_toks, &p_toks);
                tok_ok += g_toks.len().saturating_sub(edits);
            }
        }
        let tok_pct = 100.0 * (tok_ok as f64) / (tok_tot.max(1) as f64);
        let sent_pct = 100.0 * (sent_ok as f64) / (sents.len().max(1) as f64);
        println!(
            "=== TrMor2018 Locked Clean Formal Preservation (b%10==9, N={} sents) ===",
            sents.len()
        );
        println!(
            "  Token Preservation : {:6.2}% ({}/{})",
            tok_pct, tok_ok, tok_tot
        );
        println!(
            "  Sent Exact         : {:6.2}% ({}/{})",
            sent_pct,
            sent_ok,
            sents.len()
        );
        println!(
            "  Throughput         : {:10.1} tok/s ({} tokens in {:.2} ms)",
            tps,
            total_tokens,
            elapsed_secs * 1e3
        );
        if let Some(jp) = json_out {
            let json = format!(
                "{{\n  \"sentences\": {},\n  \"tokens\": {},\n  \"tokens_preserved\": {},\n  \"token_preservation_pct\": {:.4},\n  \"sent_exact\": {},\n  \"sent_exact_pct\": {:.4},\n  \"wall_ms\": {:.3},\n  \"tokens_per_sec\": {:.2}\n}}\n",
                sents.len(),
                tok_tot,
                tok_ok,
                tok_pct,
                sent_ok,
                sent_pct,
                elapsed_secs * 1e3,
                tps,
            );
            write_text_file(&jp, &json)?;
        }
        return Ok(ExitCode::SUCCESS);
    }

    if bench_cold {
        let gold = gold_path.ok_or("--bench-cold requires --gold <data.txt>")?;
        let raw_gold = fs::read_to_string(&gold).map_err(|e| format!("cannot read {gold}: {e}"))?;
        let rows = parse_turkishtweets_tsv(&raw_gold)?;
        let total_tokens: usize = rows.iter().map(|r| r.pre.split_whitespace().count()).sum();

        let t_ana = Instant::now();
        let analyzer = Analyzer::new();
        let ana_ms = t_ana.elapsed().as_secs_f64() * 1e3;

        let t_norm_init = Instant::now();
        let normalizer = load_normalizer(&analyzer, model_path.as_deref())?;
        let norm_init_ms = t_norm_init.elapsed().as_secs_f64() * 1e3;

        let t_deasc = Instant::now();
        let mut deasc_bytes = 0usize;
        for r in &rows {
            deasc_bytes += normalizer.deasciify(&r.pre).len();
        }
        let deasc_secs = t_deasc.elapsed().as_secs_f64();

        // Construct a fresh Analyzer + Normalizer for `normalize` so `deasciify` never pre-warms
        // `Analyzer`'s internal cache before measuring `normalize` throughput.
        let analyzer_norm = Analyzer::new();
        let normalizer_norm = load_normalizer(&analyzer_norm, model_path.as_deref())?;
        let t_norm = Instant::now();
        let mut norm_bytes = 0usize;
        for r in &rows {
            norm_bytes += normalizer_norm.normalize(&r.pre).len();
        }
        let norm_secs = t_norm.elapsed().as_secs_f64();

        println!(
            "COLD_BENCH analyzer_init_ms={:.3} normalizer_init_ms={:.3} tokens={} deasc_ms={:.2} deasc_tps={:.1} norm_ms={:.2} norm_tps={:.1} sink={}",
            ana_ms,
            norm_init_ms,
            total_tokens,
            deasc_secs * 1e3,
            (total_tokens as f64) / deasc_secs.max(1e-9),
            norm_secs * 1e3,
            (total_tokens as f64) / norm_secs.max(1e-9),
            deasc_bytes ^ norm_bytes,
        );
        return Ok(ExitCode::SUCCESS);
    }

    if eval_kokek_norm {
        let gold = gold_path.ok_or("--eval-kokek-norm requires --gold <data.txt>")?;
        let raw_gold = fs::read_to_string(&gold).map_err(|e| format!("cannot read {gold}: {e}"))?;
        let rows = parse_turkishtweets_tsv(&raw_gold)?;
        let analyzer = Analyzer::new();
        let normalizer = load_normalizer(&analyzer, model_path.as_deref())?;
        let base_lbl = label.unwrap_or_else(|| match model_path.as_deref() {
            Some(p) => format!("kokek-norm ({p})"),
            None => "kokek-norm (embedded)".to_string(),
        });

        match task_str.to_ascii_lowercase().as_str() {
            "deasciify" => {
                let lbl = format!("{base_lbl} [deasciify]");
                let (_, _, json) = eval_norm_tweet_task(
                    &normalizer,
                    &rows,
                    false,
                    &lbl,
                    dump_preds_out.as_deref(),
                )?;
                if let Some(jp) = json_out {
                    write_text_file(&jp, &json)?;
                }
            }
            "normalize" => {
                let lbl = format!("{base_lbl} [normalize]");
                let (_, _, json) = eval_norm_tweet_task(
                    &normalizer,
                    &rows,
                    true,
                    &lbl,
                    dump_preds_out.as_deref(),
                )?;
                if let Some(jp) = json_out {
                    write_text_file(&jp, &json)?;
                }
            }
            "both" => {
                let deasc_dump = dump_preds_out
                    .as_deref()
                    .map(|p| format!("{p}.deasciify.txt"));
                let norm_dump = dump_preds_out
                    .as_deref()
                    .map(|p| format!("{p}.normalize.txt"));
                let (_, _, deasc_json) = eval_norm_tweet_task(
                    &normalizer,
                    &rows,
                    false,
                    &format!("{base_lbl} [deasciify]"),
                    deasc_dump.as_deref(),
                )?;
                let analyzer_norm = Analyzer::new();
                let normalizer_norm = load_normalizer(&analyzer_norm, model_path.as_deref())?;
                let (_, _, norm_json) = eval_norm_tweet_task(
                    &normalizer_norm,
                    &rows,
                    true,
                    &format!("{base_lbl} [normalize]"),
                    norm_dump.as_deref(),
                )?;
                if let Some(jp) = json_out {
                    let combined = format!(
                        "{{\n  \"deasciify\": {},\n  \"normalize\": {}\n}}\n",
                        deasc_json.trim_end(),
                        norm_json.trim_end()
                    );
                    write_text_file(&jp, &combined)?;
                }
            }
            other => {
                return Err(format!(
                    "invalid --task '{other}' (expected deasciify|normalize|both)"
                ));
            }
        }
        return Ok(ExitCode::SUCCESS);
    }

    if eval_kokek_norm_spell {
        let tp = typos_path.ok_or("--eval-kokek-norm-spell requires --typos <typos.tsv>")?;
        let raw_typos = fs::read_to_string(&tp).map_err(|e| format!("cannot read {tp}: {e}"))?;
        let queries = parse_typos_tsv(&raw_typos)?;
        let analyzer = Analyzer::builder()
            .cache(CacheConfig::Disabled)
            .build()
            .map_err(|e| format!("failed to build Analyzer: {e}"))?;
        let normalizer = load_normalizer(&analyzer, model_path.as_deref())?;
        let base_lbl = label.unwrap_or_else(|| match model_path.as_deref() {
            Some(p) => format!("kokek-norm::spell ({p}, CacheConfig::Disabled)"),
            None => "kokek-norm::spell (embedded, CacheConfig::Disabled)".to_string(),
        });
        let spell_mode = mode_opt.unwrap_or_else(|| "both".to_string());

        match spell_mode.to_ascii_lowercase().as_str() {
            "isolated" => {
                let json = eval_norm_spell_mode(
                    &normalizer,
                    &queries,
                    false,
                    &format!("{base_lbl} [isolated]"),
                    dump_preds_out.as_deref(),
                )?;
                if let Some(jp) = json_out {
                    write_text_file(&jp, &json)?;
                }
            }
            "context" => {
                let json = eval_norm_spell_mode(
                    &normalizer,
                    &queries,
                    true,
                    &format!("{base_lbl} [context]"),
                    dump_preds_out.as_deref(),
                )?;
                if let Some(jp) = json_out {
                    write_text_file(&jp, &json)?;
                }
            }
            "both" => {
                let iso_dump = dump_preds_out
                    .as_deref()
                    .map(|p| format!("{p}.isolated.tsv"));
                let ctx_dump = dump_preds_out
                    .as_deref()
                    .map(|p| format!("{p}.context.tsv"));
                let iso_json = eval_norm_spell_mode(
                    &normalizer,
                    &queries,
                    false,
                    &format!("{base_lbl} [isolated]"),
                    iso_dump.as_deref(),
                )?;
                let ctx_json = eval_norm_spell_mode(
                    &normalizer,
                    &queries,
                    true,
                    &format!("{base_lbl} [context]"),
                    ctx_dump.as_deref(),
                )?;
                if let Some(jp) = json_out {
                    let combined = format!(
                        "{{\n  \"isolated\": {},\n  \"context\": {}\n}}\n",
                        iso_json.trim_end(),
                        ctx_json.trim_end()
                    );
                    write_text_file(&jp, &combined)?;
                }
            }
            other => {
                return Err(format!(
                    "invalid --mode '{other}' for --eval-kokek-norm-spell (expected isolated|context|both)"
                ));
            }
        }
        return Ok(ExitCode::SUCCESS);
    }

    if let Some(out_path) = dump_tweets_input {
        let gold = gold_path.ok_or("--dump-tweets-input requires --gold <data.txt>")?;
        let raw = fs::read_to_string(&gold).map_err(|e| format!("cannot read {gold}: {e}"))?;
        let rows = parse_turkishtweets_tsv(&raw)?;
        let mut buf = String::with_capacity(rows.len() * 64);
        for row in &rows {
            buf.push_str(&row.pre);
            buf.push('\n');
        }
        write_text_file(&out_path, &buf)?;
        println!(
            "Wrote {} #Turki$hTweets input lines to {}",
            rows.len(),
            out_path
        );
        return Ok(ExitCode::SUCCESS);
    }

    if let Some(preds_path) = score_preds_path {
        let gold = gold_path.ok_or("--score-preds requires --gold <data.txt>")?;
        let raw_gold = fs::read_to_string(&gold).map_err(|e| format!("cannot read {gold}: {e}"))?;
        let rows = parse_turkishtweets_tsv(&raw_gold)?;
        let raw_preds = fs::read_to_string(&preds_path)
            .map_err(|e| format!("cannot read {preds_path}: {e}"))?;
        let preds: Vec<String> = raw_preds
            .strip_prefix('\u{FEFF}')
            .unwrap_or(&raw_preds)
            .lines()
            .map(|l| l.trim_end_matches('\r').to_string())
            .collect();
        let report = score_tweets(&rows, &preds)?;
        let lbl = label.unwrap_or(preds_path);
        print_tweet_report(&lbl, &report);
        if let Some(jp) = json_out {
            write_text_file(&jp, &tweet_report_to_json(&lbl, &report))?;
        }
        return Ok(ExitCode::SUCCESS);
    }

    if eval_kokek_core {
        let gold = gold_path.ok_or("--eval-kokek-core requires --gold <data.txt>")?;
        let raw_gold = fs::read_to_string(&gold).map_err(|e| format!("cannot read {gold}: {e}"))?;
        let rows = parse_turkishtweets_tsv(&raw_gold)?;
        let mode_str = mode_opt.unwrap_or_else(|| "flexible".to_string());
        let mode = match mode_str.to_ascii_lowercase().as_str() {
            "flexible" | "flex" => AnalysisMode::Flexible,
            "informal" => AnalysisMode::Informal,
            other => {
                return Err(format!(
                    "invalid --mode '{other}' (expected flexible|informal)"
                ));
            }
        };
        let analyzer = Analyzer::new().with_mode(mode);
        let preds: Vec<String> = rows
            .iter()
            .map(|r| analyzer.restore_diacritics(&r.pre))
            .collect();
        if let Some(dp) = dump_preds_out {
            let mut buf = String::with_capacity(preds.len() * 64);
            for p in &preds {
                buf.push_str(p);
                buf.push('\n');
            }
            write_text_file(&dp, &buf)?;
        }
        let lbl = label.unwrap_or_else(|| format!("kokek-core ({mode_str})"));
        let report = score_tweets(&rows, &preds)?;
        print_tweet_report(&lbl, &report);
        if let Some(jp) = json_out {
            write_text_file(&jp, &tweet_report_to_json(&lbl, &report))?;
        }
        return Ok(ExitCode::SUCCESS);
    }

    if let Some(out_tsv) = gen_typos_out {
        let trmor = trmor_path.unwrap_or_else(|| {
            env::var("TRMOR_PATH")
                .ok()
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| DEFAULT_TRMOR_LOCAL.to_string())
        });
        check_no_forbidden_corpus_tag(&trmor)?;
        let text = fs::read_to_string(&trmor).map_err(|e| {
            format!(
                "cannot read TrMor corpus '{trmor}': {e} \
                 (hint: pass --trmor <path/to/trmor2018.train>, set TRMOR_PATH, or run ./tools/veri-indir.sh)"
            )
        })?;
        let queries = generate_typos_from_trmor_text(&text, seed, per_cat)?;
        let tsv = format_typos_tsv(&queries);
        write_text_file(&out_tsv, &tsv)?;
        println!(
            "Generated {} deterministic typos (seed={}, per_cat={}) from {} -> {}",
            queries.len(),
            seed,
            per_cat,
            trmor,
            out_tsv
        );
        return Ok(ExitCode::SUCCESS);
    }

    if eval_kokek_core_spell {
        let tp = typos_path.ok_or("--eval-kokek-core-spell requires --typos <typos.tsv>")?;
        let raw_typos = fs::read_to_string(&tp).map_err(|e| format!("cannot read {tp}: {e}"))?;
        let queries = parse_typos_tsv(&raw_typos)?;
        let analyzer = Analyzer::builder()
            .cache(CacheConfig::Disabled)
            .build()
            .map_err(|e| format!("failed to build Analyzer: {e}"))?;

        let mut preds_map: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        let mut cat_lats: BTreeMap<String, Vec<f64>> = BTreeMap::new();
        let mut all_lats: Vec<f64> = Vec::with_capacity(queries.len());
        let mut pred_tsv = String::new();
        if dump_preds_out.is_some() {
            pred_tsv.push_str("id\tcandidates\n");
        }

        for q in &queries {
            let t0 = Instant::now();
            let res = analyzer.suggest(&q.typo, 5);
            let us = t0.elapsed().as_secs_f64() * 1e6;
            all_lats.push(us);
            cat_lats.entry(q.category.clone()).or_default().push(us);
            let cands: Vec<String> = res.into_iter().map(|s| s.word).collect();
            if dump_preds_out.is_some() {
                let _ = writeln!(pred_tsv, "{}\t{}", q.id, cands.join("|"));
            }
            preds_map.insert(q.id, cands);
        }

        if let Some(dp) = dump_preds_out {
            write_text_file(&dp, &pred_tsv)?;
        }

        let scores = score_spell_predictions(&queries, &preds_map);
        let lat_stats: BTreeMap<String, LatencyStats> = cat_lats
            .iter()
            .map(|(k, v)| (k.clone(), compute_latency_stats(v)))
            .collect();
        let overall_lat = compute_latency_stats(&all_lats);
        let lbl =
            label.unwrap_or_else(|| "kokek-core::suggest (CacheConfig::Disabled)".to_string());
        print_spell_report(&lbl, &scores, Some(&lat_stats), Some(overall_lat));
        if let Some(jp) = json_out {
            write_text_file(
                &jp,
                &spell_report_to_json(&lbl, &scores, Some(&lat_stats), Some(overall_lat)),
            )?;
        }
        return Ok(ExitCode::SUCCESS);
    }

    if let Some(preds_path) = score_spell_preds_path {
        let tp = typos_path.ok_or("--score-spell-preds requires --typos <typos.tsv>")?;
        let raw_typos = fs::read_to_string(&tp).map_err(|e| format!("cannot read {tp}: {e}"))?;
        let queries = parse_typos_tsv(&raw_typos)?;
        let raw_preds = fs::read_to_string(&preds_path)
            .map_err(|e| format!("cannot read {preds_path}: {e}"))?;
        let preds_map = parse_spell_preds_tsv(&raw_preds)?;
        let scores = score_spell_predictions(&queries, &preds_map);
        let lbl = label.unwrap_or(preds_path);
        print_spell_report(&lbl, &scores, None, None);
        if let Some(jp) = json_out {
            write_text_file(&jp, &spell_report_to_json(&lbl, &scores, None, None))?;
        }
        return Ok(ExitCode::SUCCESS);
    }

    print_usage();
    Err("no action flag specified".to_string())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    match run_cli(&args) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("norm_olc error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn tr_lower_handles_turkish_dotted_and_dotless_i_and_diacritics() {
        assert_eq!(tr_lower("İSTANBUL IŞIK"), "istanbul ışık");
        assert_eq!(tr_lower("I\u{0307}STANBUL ÇĞÖŞÜ ÂÎÛ"), "istanbul çğöşü âîû");
        assert_eq!(tr_lower("Irak İran Iğdır"), "ırak iran ığdır");
    }

    #[test]
    fn word_levenshtein_one_minus_wer_baklava_example() {
        let gold = ["baklava", "da", "getir"];
        let pred = ["baklavada", "getir"];
        let edits = word_levenshtein(&gold, &pred);
        assert_eq!(edits, 2);
        let one_minus_wer = 1.0 - (edits as f64) / (gold.len() as f64);
        assert!((one_minus_wer - (1.0 / 3.0)).abs() < 1e-12);
        assert_eq!(word_levenshtein(&gold, &gold), 0);
        let empty: [&str; 0] = [];
        assert_eq!(word_levenshtein(&gold, &empty), 3);
    }

    #[test]
    fn turkishtweets_pipe_expansion_and_per_tag_attribution() {
        let tsv = concat!(
            "\u{FEFF}RAW DATA\tPREPROCESSED DATA\tCORRECTED DATA\t\tANNOTATED DATA\r\n",
            "Barbie tabiki aksamlar\tbarbie tabiki aksamlar\tbarbie tabii|ki akşamlar\tOOV-well_formed-foreign OOV-ill_formed-unint&OOV-ill_formed-sep OOV-ill_formed-deascii\r\n",
            "baklavada getir\tbaklavada getir\tbaklava|da getir\tOOV-ill_formed-sep IV\r\n",
            "iyi gunler\tiyi gunler\tiyi günler\tIV OOV-ill_formed-deascii\r\n",
        );
        let rows = parse_turkishtweets_tsv(tsv).expect("parse tsv");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].pre, "barbie tabiki aksamlar");
        assert_eq!(rows[0].gold_pipe, "barbie tabii|ki akşamlar");

        // Row 0: exact length match with expanded pipe ("tabii ki") and case diff on Barbie
        // Row 1: pred fails to split "baklavada" -> length mismatch (2 pred vs 3 gold), still in WER
        // Row 2: exact match
        let preds = vec![
            "Barbie tabii ki akşamlar".to_string(),
            "baklavada getir".to_string(),
            "iyi günler".to_string(),
        ];
        let report = score_tweets(&rows, &preds).expect("score tweets");
        assert_eq!(report.total_sents, 3);
        assert_eq!(report.sent_exact_cs, 1);
        assert_eq!(report.sent_exact_ci, 2);
        // Gold words: 4 + 3 + 2 = 9.
        // CS edits: row0=1 (Barbie vs barbie), row1=2 (baklavada getir vs baklava da getir), row2=0 => 3
        // CI edits: row0=0, row1=2, row2=0 => 2
        assert_eq!(report.total_gold_words, 9);
        assert_eq!(report.edits_cs, 3);
        assert_eq!(report.edits_ci, 2);
        assert!((report.one_minus_wer_cs() - (6.0 / 9.0)).abs() < 1e-12);
        assert!((report.one_minus_wer_ci() - (7.0 / 9.0)).abs() < 1e-12);

        // Matched rows for per-tag attribution: row 0 (len 4 == 4) and row 2 (len 2 == 2) => 2 sents
        assert_eq!(report.matched_sents, 2);
        let deasc = report
            .pure_tags
            .get("OOV-ill_formed-deascii")
            .copied()
            .unwrap_or_default();
        assert_eq!(
            deasc,
            TagCount {
                cs_ok: 2,
                ci_ok: 2,
                total: 2
            }
        );
        let iv = report.pure_tags.get("IV").copied().unwrap_or_default();
        assert_eq!(
            iv,
            TagCount {
                cs_ok: 1,
                ci_ok: 1,
                total: 1
            }
        );
        let foreign = report
            .pure_tags
            .get("OOV-well_formed-foreign")
            .copied()
            .unwrap_or_default();
        assert_eq!(
            foreign,
            TagCount {
                cs_ok: 0,
                ci_ok: 1,
                total: 1
            }
        );
        let sep = report
            .atomic_tags
            .get("OOV-ill_formed-sep")
            .copied()
            .unwrap_or_default();
        assert_eq!(
            sep,
            TagCount {
                cs_ok: 1,
                ci_ok: 1,
                total: 1
            }
        );
    }

    #[test]
    fn typo_generator_is_deterministic_and_preserves_context() {
        // 10 DOC blocks so DOC #9 (0-indexed: doc 9 % 10 == 9) is selected as test split.
        let mut corpus = String::from("<DATA>\n<CORPUS id=\"0\" path=\"Train\">\n");
        for d in 0..9 {
            corpus.push_str(&format!(
                "<DOC id=\"0.{d}\">\n<S id=\"0.{d}.1\">\nyalnızca\tDUMMY\n</S>\n</DOC>\n"
            ));
        }
        corpus.push_str(concat!(
            "<DOC id=\"0.9\">\n",
            "<S id=\"0.9.1\">\n",
            "Öğrencilerimiz\tDUMMY\n",
            "kitaplarımızı\tDUMMY\n",
            "okullarında\tDUMMY\n",
            "çalışıyorlar\tDUMMY\n",
            "düşüncelerini\tDUMMY\n",
            "paylaşıyorlar\tDUMMY\n",
            "</S>\n",
            "<S id=\"0.9.2\">\n",
            "görüştüğümüzde\tDUMMY\n",
            "konuşmalarımızı\tDUMMY\n",
            "hazırladığımız\tDUMMY\n",
            "çözümlerimizi\tDUMMY\n",
            "</S>\n",
            "</DOC>\n",
        ));
        let run1 = generate_typos_from_trmor_text(&corpus, 20_261_124, 3).expect("run1");
        let run2 = generate_typos_from_trmor_text(&corpus, 20_261_124, 3).expect("run2");
        assert_eq!(run1, run2);
        assert_eq!(run1.len(), 12);
        for q in &run1 {
            assert_ne!(q.typo, q.gold);
            assert_ne!(q.gold, "yalnızca", "non-test doc must be excluded");
            let dist = char_damerau_levenshtein_ci(&q.typo, &q.gold);
            match q.category.as_str() {
                "diacritic" => assert!(dist >= 1, "diacritic dist must be > 0 for {q:?}"),
                "edit1" => assert_eq!(dist, 1, "edit1 dist must be == 1 for {q:?}"),
                "qkey" => assert_eq!(dist, 1, "qkey dist must be == 1 for {q:?}"),
                "edit2" => assert_eq!(dist, 2, "edit2 dist must be == 2 for {q:?}"),
                other => panic!("unexpected category: {other}"),
            }
        }
        // Check context of boundary and interior tokens
        for q in &run1 {
            if q.gold == "Öğrencilerimiz" {
                assert_eq!(q.left_ctx, "");
                assert_eq!(q.right_ctx, "kitaplarımızı");
            }
            if q.gold == "kitaplarımızı" {
                assert_eq!(q.left_ctx, "Öğrencilerimiz");
                assert_eq!(q.right_ctx, "okullarında");
            }
            if q.gold == "çözümlerimizi" {
                assert_eq!(q.left_ctx, "hazırladığımız");
                assert_eq!(q.right_ctx, "");
            }
        }
        // Round-trip TSV formatting & parsing
        let tsv = format_typos_tsv(&run1);
        let parsed = parse_typos_tsv(&tsv).expect("parse typos tsv");
        assert_eq!(parsed, run1);
        // Anti-leakage check: handtagged must be rejected
        let bad = "<CORPUS path=\"handtagged\">\n";
        assert!(generate_typos_from_trmor_text(bad, 20_261_124, 1).is_err());
    }

    #[test]
    fn spell_preds_scorer_computes_top1_and_top5_per_category() {
        let queries = vec![
            TypoQuery {
                id: 1,
                category: "diacritic".to_string(),
                typo: "Istanbul".to_string(),
                gold: "İstanbul".to_string(),
                left_ctx: String::new(),
                right_ctx: String::new(),
            },
            TypoQuery {
                id: 2,
                category: "edit1".to_string(),
                typo: "ktiap".to_string(),
                gold: "kitap".to_string(),
                left_ctx: String::new(),
                right_ctx: String::new(),
            },
        ];
        let mut preds = BTreeMap::new();
        preds.insert(1, vec!["istanbul".to_string(), "istnbul".to_string()]);
        preds.insert(
            2,
            vec!["kapı".to_string(), "kitap".to_string(), "katip".to_string()],
        );
        let scores = score_spell_predictions(&queries, &preds);
        let d = scores.get("diacritic").copied().unwrap_or_default();
        assert_eq!(
            d,
            SpellCategoryScore {
                n: 1,
                top1_ci: 1,
                top5_ci: 1,
                top1_cs: 0,
                top5_cs: 0
            }
        );
        let e1 = scores.get("edit1").copied().unwrap_or_default();
        assert_eq!(
            e1,
            SpellCategoryScore {
                n: 1,
                top1_ci: 0,
                top5_ci: 1,
                top1_cs: 0,
                top5_cs: 1
            }
        );
        // Round-trip parse_spell_preds_tsv with header and empty candidate list
        let pred_tsv = "id\tcandidates\n1\tistanbul|istnbul\n2\tkapı|kitap|katip\n3\t\n";
        let parsed_preds = parse_spell_preds_tsv(pred_tsv).expect("parse spell preds");
        assert_eq!(parsed_preds.get(&1), preds.get(&1));
        assert_eq!(parsed_preds.get(&2), preds.get(&2));
        assert_eq!(parsed_preds.get(&3), Some(&Vec::new()));
    }

    #[test]
    fn error_paths_and_eval_kokek_norm_arg_validation() {
        assert!(parse_turkishtweets_tsv("RAW\tPRE\tGOLD\tANN\nonly_two\tcols\n").is_err());
        let rows = vec![TweetRow {
            raw: "a".to_string(),
            pre: "a".to_string(),
            gold_pipe: "a".to_string(),
            ann: "IV".to_string(),
        }];
        assert!(score_tweets(&rows, &[]).is_err());
        assert!(
            run_cli(&["norm_olc".to_string(), "--eval-kokek-norm".to_string()]).is_err(),
            "--eval-kokek-norm without --gold must error"
        );
        assert!(
            run_cli(&[
                "norm_olc".to_string(),
                "--eval-kokek-norm-spell".to_string()
            ])
            .is_err(),
            "--eval-kokek-norm-spell without --typos must error"
        );
        assert!(check_no_forbidden_corpus_tag("veri/IMST-test.conllu").is_err());
        assert!(check_no_forbidden_corpus_tag("veri/İMST-test.conllu").is_err());
        assert!(check_no_forbidden_corpus_tag("TURKİSHTWEETS/data.txt").is_err());
        assert!(check_no_forbidden_corpus_tag("turkishtweets/data.txt").is_err());
        assert!(check_no_forbidden_corpus_tag("veri/trmor/trmor2018.train").is_ok());
    }

    #[test]
    fn apply_one_edit_never_produces_noop_substitution() {
        // Specifically exercises substitution on non-'a' characters across many RNG states
        // so the legacy `(rng.range(28) + 1) % 29` bug (which only avoided index 0='a') is caught.
        let word: Vec<char> = "zzzz".chars().collect();
        let mut rng = Rng64::new(1);
        for _ in 0..500 {
            if let Some(mutated) = apply_one_edit(&word, &mut rng) {
                assert_ne!(
                    mutated, word,
                    "apply_one_edit must never return an unchanged word"
                );
                assert_eq!(char_damerau_levenshtein(&mutated, &word), 1);
            }
        }
    }

    #[test]
    fn char_damerau_levenshtein_catches_edit1_and_edit2_cases() {
        assert_eq!(char_damerau_levenshtein_ci("yaptını", "yapıtını"), 1);
        assert_eq!(char_damerau_levenshtein_ci("kasmnin", "kasenin"), 1);
        assert_eq!(char_damerau_levenshtein_ci("ktiap", "kitap"), 1);
        assert_eq!(char_damerau_levenshtein_ci("baklava", "baklavada"), 2);
        assert_eq!(char_damerau_levenshtein_ci("ab", "bxa"), 2);
        assert_eq!(char_damerau_levenshtein_ci("İstanbul", "istanbul"), 0);
    }
}
