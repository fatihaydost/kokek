//! Execution of all `kokek` CLI subcommands with buffered streaming I/O.

use std::fmt::Write as _;
use std::fs;
use std::io::{self, BufRead, BufReader};
#[cfg(feature = "norm")]
use std::path::Path;
use std::path::PathBuf;
#[cfg(feature = "norm")]
use std::sync::Arc;

use kokek_core::{
    Analysis, AnalysisMode, Analyzer, ApostrophePolicy, KokekError, MorphemeId, MwtSplitMode,
    OutputFormat as MorphFormat, Pos, PronounKind, SpanKind, SuffixSpec, fallback_root,
    sentence_spans,
};
#[cfg(feature = "norm")]
use kokek_norm::{DeasciifyOptions, NormalizationModel, NormalizeOptions, Normalizer};

use crate::args::{AnalyzeFormat, Command, OutputFormat, ParsedPos, help_text, version_string};
use crate::inspect::run_inspect;
use crate::json::{
    push_analyses, push_analysis, push_json_opt_str, push_json_str, push_strings, push_suggestions,
};
#[cfg(feature = "norm")]
use crate::json::{push_normalized_sentence, push_spell_suggestions};
use crate::{CliError, Out};

pub(crate) fn execute(cmd: Command, out: &mut Out<'_>) -> Result<(), CliError> {
    match cmd {
        Command::Help(topic) => out.write_line(help_text(topic)),
        Command::Version => out.write_line(version_string()),
        Command::Analyze {
            mode,
            format,
            style,
            mwt,
            dicts,
            word_mode,
            text,
        } => {
            let analyzer = build_analyzer(mode, &dicts)?;
            if format == AnalyzeFormat::Conllu {
                run_analyze_conllu(&analyzer, mwt, &text, out)
            } else if word_mode {
                run_analyze_word(&analyzer, format, style, &text, out)
            } else {
                run_analyze_text(&analyzer, format, style, &text, out)
            }
        }
        Command::Stem {
            mode,
            format,
            dicts,
            text,
        } => {
            let analyzer = build_analyzer(mode, &dicts)?;
            run_terms(&analyzer, format, &text, true, out)
        }
        Command::Root {
            mode,
            format,
            dicts,
            text,
        } => {
            let analyzer = build_analyzer(mode, &dicts)?;
            run_terms(&analyzer, format, &text, false, out)
        }
        Command::Generate {
            root,
            pos,
            morphemes,
            format,
            dicts,
        } => {
            let analyzer = build_analyzer(AnalysisMode::Strict, &dicts)?;
            run_generate(&analyzer, &root, pos, &morphemes, format, out)
        }
        Command::Attach {
            word,
            suffix,
            apostrophe,
            pos,
            format,
            dicts,
        } => {
            let analyzer = build_analyzer(AnalysisMode::Strict, &dicts)?;
            run_attach(&analyzer, &word, &suffix, apostrophe, pos, format, out)
        }
        Command::Restore {
            mode,
            format,
            dicts,
            text,
        } => {
            let analyzer = build_analyzer(mode, &dicts)?;
            run_restore(&analyzer, format, &text, out)
        }
        Command::Suggest {
            max,
            format,
            dicts,
            words,
        } => {
            let analyzer = build_analyzer(AnalysisMode::Strict, &dicts)?;
            run_suggest(&analyzer, max, format, &words, out)
        }
        Command::Deasciify {
            circumflex,
            known_only,
            model,
            format,
            dicts,
            text,
        } => {
            #[cfg(feature = "norm")]
            {
                let analyzer = build_analyzer(AnalysisMode::Strict, &dicts)?;
                let normalizer = build_normalizer(&analyzer, model.as_deref())?;
                let opts = DeasciifyOptions {
                    circumflex: circumflex.into_policy(),
                    preserve_foreign: true,
                    known_words_only: known_only,
                };
                run_deasciify(&normalizer, opts, format, &text, out)
            }
            #[cfg(not(feature = "norm"))]
            {
                let _ = (circumflex, known_only, model, format, dicts, text);
                Err(CliError::usage(
                    "'deasciify' requires the 'norm' feature",
                    crate::NORM_REBUILD_HINT,
                ))
            }
        }
        Command::Normalize {
            circumflex,
            restore_casing,
            restore_apostrophe,
            split_and_merge,
            expand_informal,
            fix_typos,
            model,
            format,
            dicts,
            text,
        } => {
            #[cfg(feature = "norm")]
            {
                let analyzer = build_analyzer(AnalysisMode::Strict, &dicts)?;
                let normalizer = build_normalizer(&analyzer, model.as_deref())?;
                let opts = NormalizeOptions {
                    circumflex: circumflex.into_policy(),
                    restore_casing,
                    restore_apostrophe,
                    split_and_merge,
                    expand_informal,
                    fix_typos,
                    preserve_foreign: true,
                };
                run_normalize(&normalizer, opts, format, &text, out)
            }
            #[cfg(not(feature = "norm"))]
            {
                let _ = (
                    circumflex,
                    restore_casing,
                    restore_apostrophe,
                    split_and_merge,
                    expand_informal,
                    fix_typos,
                    model,
                    format,
                    dicts,
                    text,
                );
                Err(CliError::usage(
                    "'normalize' requires the 'norm' feature",
                    crate::NORM_REBUILD_HINT,
                ))
            }
        }
        Command::Spell {
            context,
            max,
            model,
            format,
            dicts,
            text,
        } => {
            #[cfg(feature = "norm")]
            {
                let analyzer = build_analyzer(AnalysisMode::Strict, &dicts)?;
                let normalizer = build_normalizer(&analyzer, model.as_deref())?;
                if context {
                    run_spell_context(&normalizer, max, format, &text, out)
                } else {
                    run_spell_isolated(&normalizer, max, format, &text, out)
                }
            }
            #[cfg(not(feature = "norm"))]
            {
                if context {
                    return Err(CliError::usage(
                        "'spell --context' requires the 'norm' feature",
                        crate::NORM_REBUILD_HINT,
                    ));
                }
                if model.is_some() {
                    return Err(CliError::usage(
                        "'spell --model' requires the 'norm' feature",
                        crate::NORM_REBUILD_HINT,
                    ));
                }
                let analyzer = build_analyzer(AnalysisMode::Strict, &dicts)?;
                run_suggest(&analyzer, max, format, &text, out)
            }
        }
        Command::Inspect { path, format } => run_inspect(&path, format, out),
    }
}

fn build_analyzer(mode: AnalysisMode, dicts: &[PathBuf]) -> Result<Analyzer, CliError> {
    let mut builder = Analyzer::builder().mode(mode);
    for path in dicts {
        let content = fs::read_to_string(path).map_err(|err| {
            CliError::runtime(format!(
                "failed to read dictionary {}: {err}",
                path.display()
            ))
        })?;
        builder = builder.add_dictionary(&content).map_err(|err| {
            CliError::runtime(format!("invalid dictionary {}: {err}", path.display()))
        })?;
    }
    builder
        .build()
        .map_err(|err| CliError::runtime(format!("failed to initialize analyzer: {err}")))
}

fn is_stdin_input(args: &[String]) -> bool {
    args.is_empty() || (args.len() == 1 && args[0] == "-")
}

fn for_each_stdin_line(mut f: impl FnMut(&str) -> Result<(), CliError>) -> Result<(), CliError> {
    let stdin = io::stdin();
    let mut reader = BufReader::new(stdin.lock());
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader
            .read_line(&mut line)
            .map_err(|err| CliError::runtime(format!("stdin read error: {err}")))?;
        if n == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        f(trimmed)?;
    }
    Ok(())
}

fn format_pos_label(a: &Analysis) -> String {
    let p = a.pos.as_str();
    let dp = a.derived_pos().as_str();
    if p == dp {
        p.to_string()
    } else {
        format!("{p}->{dp}")
    }
}

fn format_morph_cell(
    a: &Analysis,
    surface: &str,
    style: Option<MorphFormat>,
    tsv_safe: bool,
) -> String {
    match style {
        Some(fmt) => {
            let raw = a.format_as(surface, fmt);
            if tsv_safe && raw.contains(['\t', '\n', '\r']) {
                raw.chars()
                    .map(|c| {
                        if matches!(c, '\t' | '\n' | '\r') {
                            ' '
                        } else {
                            c
                        }
                    })
                    .collect()
            } else {
                raw
            }
        }
        None => a.segmentation(),
    }
}

fn write_tsv_analysis_row(
    buf: &mut String,
    text: &str,
    analysis: Option<&Analysis>,
    style: Option<MorphFormat>,
    #[cfg(feature = "ud")] lemma: Option<&str>,
    #[cfg(feature = "ud")] upos: Option<&str>,
) {
    buf.push_str(text);
    buf.push('\t');
    match analysis {
        Some(a) => {
            let _ = write!(
                buf,
                "{}\t{}\t{}\t{}\t{}\t{}",
                a.root,
                a.stem(),
                a.pos.as_str(),
                a.derived_pos().as_str(),
                format_morph_cell(a, text, style, true),
                a.to_ud_feats(),
            );
        }
        None => {
            buf.push_str("_\t_\t_\t_\t_\t_");
        }
    }
    #[cfg(feature = "ud")]
    {
        buf.push('\t');
        buf.push_str(lemma.unwrap_or("_"));
        buf.push('\t');
        buf.push_str(upos.unwrap_or("_"));
    }
    buf.push('\n');
}

fn write_text_analysis_row(
    buf: &mut String,
    text: &str,
    kind: Option<SpanKind>,
    analysis: Option<&Analysis>,
    style: Option<MorphFormat>,
    #[cfg(feature = "ud")] lemma: Option<&str>,
    #[cfg(feature = "ud")] upos: Option<&str>,
) {
    match analysis {
        Some(a) => {
            let _ = write!(
                buf,
                "{text}\t{}\t[{}]\troot={}\tstem={}\t{}",
                format_morph_cell(a, text, style, false),
                format_pos_label(a),
                a.root,
                a.stem(),
                a.to_ud_feats(),
            );
        }
        None => {
            if let Some(k) = kind {
                if matches!(k, SpanKind::Word | SpanKind::Number) {
                    let _ = write!(buf, "{text}\t_\t[OOV]\tfallback={}", fallback_root(text));
                } else {
                    let _ = write!(buf, "{text}\t_\t[{}]", k.as_str());
                }
            } else {
                let _ = write!(buf, "{text}\t<no analysis>");
            }
        }
    }
    #[cfg(feature = "ud")]
    {
        if let Some(u) = upos {
            let _ = write!(buf, "\tlemma={}\tupos={u}", lemma.unwrap_or("_"));
        }
    }
    buf.push('\n');
}

fn run_analyze_conllu(
    analyzer: &Analyzer,
    mwt: MwtSplitMode,
    text: &[String],
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    if is_stdin_input(text) {
        let mut buf = String::with_capacity(512);
        let mut sent_counter = 0usize;
        let mut emitted_any = false;
        for_each_stdin_line(|line| {
            let sentences = analyzer.to_conllu_sentences(line, mwt);
            if sentences.is_empty() {
                return Ok(());
            }
            buf.clear();
            for mut s in sentences {
                sent_counter += 1;
                s.sent_id = Some(sent_counter.to_string());
                if emitted_any {
                    buf.push('\n');
                }
                let _ = s.write_conllu(&mut buf);
                emitted_any = true;
            }
            out.write_str(&buf)?;
            out.flush()
        })
    } else {
        let joined = text.join(" ");
        let rendered = analyzer.format_conllu(&joined, mwt);
        if rendered.is_empty() {
            Ok(())
        } else {
            out.write_str(&rendered)
        }
    }
}

fn emit_analyzed_text(
    analyzer: &Analyzer,
    format: AnalyzeFormat,
    style: Option<MorphFormat>,
    input: &str,
    buf: &mut String,
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    buf.clear();
    let sentence_list = sentence_spans(input);
    let json_style = style.unwrap_or(MorphFormat::ZemberekDefault);

    match format {
        AnalyzeFormat::Json => {
            buf.push_str("{\"sentences\":[");
            for (si, (sentence, spans)) in sentence_list.into_iter().enumerate() {
                if si > 0 {
                    buf.push(',');
                }
                let surfaces: Vec<&str> = spans.iter().map(|s| s.text).collect();
                buf.push_str("{\"text\":");
                push_json_str(buf, sentence);
                buf.push_str(",\"tokens\":[");

                #[cfg(feature = "ud")]
                {
                    let readings = analyzer.disambiguate_full(&surfaces);
                    for (ti, (span, reading)) in spans.into_iter().zip(readings).enumerate() {
                        if ti > 0 {
                            buf.push(',');
                        }
                        let analyzable = matches!(span.kind, SpanKind::Word | SpanKind::Number);
                        let chosen = if analyzable {
                            reading.analysis.as_ref()
                        } else {
                            None
                        };
                        let fb = if analyzable && chosen.is_none() {
                            Some(fallback_root(span.text))
                        } else {
                            None
                        };
                        buf.push_str("{\"text\":");
                        push_json_str(buf, span.text);
                        let _ = write!(
                            buf,
                            ",\"start\":{},\"end\":{},\"kind\":\"{}\",\"analysis\":",
                            span.start,
                            span.end,
                            span.kind.as_str()
                        );
                        match chosen {
                            Some(a) => push_analysis(buf, a, span.text, json_style),
                            None => buf.push_str("null"),
                        }
                        buf.push_str(",\"fallback_root\":");
                        push_json_opt_str(buf, fb.as_deref());
                        buf.push_str(",\"lemma\":");
                        push_json_opt_str(buf, reading.lemma.as_ref().map(|l| l.root.as_str()));
                        buf.push_str(",\"upos\":");
                        push_json_str(buf, reading.upos.as_str());
                        buf.push('}');
                    }
                }

                #[cfg(not(feature = "ud"))]
                {
                    let detailed = analyzer.disambiguate_detailed(&surfaces);
                    for (ti, (span, (selected, candidates))) in
                        spans.into_iter().zip(detailed).enumerate()
                    {
                        if ti > 0 {
                            buf.push(',');
                        }
                        let analyzable = matches!(span.kind, SpanKind::Word | SpanKind::Number);
                        let chosen = if analyzable {
                            selected.and_then(|idx| candidates.get(idx))
                        } else {
                            None
                        };
                        let fb = if analyzable && chosen.is_none() {
                            Some(fallback_root(span.text))
                        } else {
                            None
                        };
                        buf.push_str("{\"text\":");
                        push_json_str(buf, span.text);
                        let _ = write!(
                            buf,
                            ",\"start\":{},\"end\":{},\"kind\":\"{}\",\"analysis\":",
                            span.start,
                            span.end,
                            span.kind.as_str()
                        );
                        match chosen {
                            Some(a) => push_analysis(buf, a, span.text, json_style),
                            None => buf.push_str("null"),
                        }
                        buf.push_str(",\"fallback_root\":");
                        push_json_opt_str(buf, fb.as_deref());
                        buf.push('}');
                    }
                }

                buf.push_str("]}");
            }
            buf.push_str("]}\n");
            out.write_str(buf)
        }
        AnalyzeFormat::Text | AnalyzeFormat::Tsv | AnalyzeFormat::Conllu => {
            for (_sentence, spans) in sentence_list {
                let surfaces: Vec<&str> = spans.iter().map(|s| s.text).collect();

                #[cfg(feature = "ud")]
                {
                    let readings = analyzer.disambiguate_full(&surfaces);
                    for (span, reading) in spans.into_iter().zip(readings) {
                        let analyzable = matches!(span.kind, SpanKind::Word | SpanKind::Number);
                        let chosen = if analyzable {
                            reading.analysis.as_ref()
                        } else {
                            None
                        };
                        let lemma = reading.lemma.as_ref().map(|l| l.root.as_str());
                        let upos = Some(reading.upos.as_str());
                        match format {
                            AnalyzeFormat::Tsv => {
                                write_tsv_analysis_row(buf, span.text, chosen, style, lemma, upos);
                            }
                            AnalyzeFormat::Text => {
                                write_text_analysis_row(
                                    buf,
                                    span.text,
                                    Some(span.kind),
                                    chosen,
                                    style,
                                    lemma,
                                    upos,
                                );
                            }
                            AnalyzeFormat::Json | AnalyzeFormat::Conllu => {}
                        }
                    }
                }

                #[cfg(not(feature = "ud"))]
                {
                    let detailed = analyzer.disambiguate_detailed(&surfaces);
                    for (span, (selected, candidates)) in spans.into_iter().zip(detailed) {
                        let analyzable = matches!(span.kind, SpanKind::Word | SpanKind::Number);
                        let chosen = if analyzable {
                            selected.and_then(|idx| candidates.get(idx))
                        } else {
                            None
                        };
                        match format {
                            AnalyzeFormat::Tsv => {
                                write_tsv_analysis_row(buf, span.text, chosen, style);
                            }
                            AnalyzeFormat::Text => {
                                write_text_analysis_row(
                                    buf,
                                    span.text,
                                    Some(span.kind),
                                    chosen,
                                    style,
                                );
                            }
                            AnalyzeFormat::Json | AnalyzeFormat::Conllu => {}
                        }
                    }
                }
            }
            out.write_str(buf)
        }
    }
}

fn run_analyze_text(
    analyzer: &Analyzer,
    format: AnalyzeFormat,
    style: Option<MorphFormat>,
    text: &[String],
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    let mut buf = String::with_capacity(512);
    if is_stdin_input(text) {
        for_each_stdin_line(|line| {
            emit_analyzed_text(analyzer, format, style, line, &mut buf, out)?;
            out.flush()
        })
    } else {
        let joined = text.join(" ");
        emit_analyzed_text(analyzer, format, style, &joined, &mut buf, out)
    }
}

fn emit_word_analyses_non_json(
    analyzer: &Analyzer,
    format: AnalyzeFormat,
    style: Option<MorphFormat>,
    word: &str,
    buf: &mut String,
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    buf.clear();
    let parses = analyzer.analyze(word);
    if parses.is_empty() {
        match format {
            AnalyzeFormat::Tsv => {
                #[cfg(feature = "ud")]
                write_tsv_analysis_row(buf, word, None, style, None, None);
                #[cfg(not(feature = "ud"))]
                write_tsv_analysis_row(buf, word, None, style);
            }
            AnalyzeFormat::Text => {
                #[cfg(feature = "ud")]
                write_text_analysis_row(buf, word, None, None, style, None, None);
                #[cfg(not(feature = "ud"))]
                write_text_analysis_row(buf, word, None, None, style);
            }
            AnalyzeFormat::Json | AnalyzeFormat::Conllu => {}
        }
    } else {
        for a in &parses {
            match format {
                AnalyzeFormat::Tsv => {
                    #[cfg(feature = "ud")]
                    write_tsv_analysis_row(buf, word, Some(a), style, None, None);
                    #[cfg(not(feature = "ud"))]
                    write_tsv_analysis_row(buf, word, Some(a), style);
                }
                AnalyzeFormat::Text => {
                    #[cfg(feature = "ud")]
                    write_text_analysis_row(buf, word, None, Some(a), style, None, None);
                    #[cfg(not(feature = "ud"))]
                    write_text_analysis_row(buf, word, None, Some(a), style);
                }
                AnalyzeFormat::Json | AnalyzeFormat::Conllu => {}
            }
        }
    }
    out.write_str(buf)
}

fn push_word_analyses_json(buf: &mut String, word: &str, parses: &[Analysis], style: MorphFormat) {
    buf.push_str("{\"word\":");
    push_json_str(buf, word);
    buf.push_str(",\"analyses\":");
    push_analyses(buf, parses, word, style);
    buf.push('}');
}

fn run_analyze_word(
    analyzer: &Analyzer,
    format: AnalyzeFormat,
    style: Option<MorphFormat>,
    args: &[String],
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    let mut buf = String::with_capacity(512);
    let json_style = style.unwrap_or(MorphFormat::ZemberekDefault);
    if is_stdin_input(args) {
        for_each_stdin_line(|line| {
            for word in line.split_whitespace() {
                if format == AnalyzeFormat::Json {
                    buf.clear();
                    let parses = analyzer.analyze(word);
                    push_word_analyses_json(&mut buf, word, &parses, json_style);
                    buf.push('\n');
                    out.write_str(&buf)?;
                } else {
                    emit_word_analyses_non_json(analyzer, format, style, word, &mut buf, out)?;
                }
            }
            out.flush()
        })
    } else {
        let words: Vec<&str> = args.iter().flat_map(|s| s.split_whitespace()).collect();
        if format == AnalyzeFormat::Json {
            buf.clear();
            if words.len() == 1 {
                let w = words[0];
                let parses = analyzer.analyze(w);
                push_word_analyses_json(&mut buf, w, &parses, json_style);
            } else {
                buf.push('[');
                for (idx, w) in words.iter().enumerate() {
                    if idx > 0 {
                        buf.push(',');
                    }
                    let parses = analyzer.analyze(w);
                    push_word_analyses_json(&mut buf, w, &parses, json_style);
                }
                buf.push(']');
            }
            buf.push('\n');
            out.write_str(&buf)
        } else {
            for w in words {
                emit_word_analyses_non_json(analyzer, format, style, w, &mut buf, out)?;
            }
            Ok(())
        }
    }
}

fn emit_terms_line(
    analyzer: &Analyzer,
    format: OutputFormat,
    input: &str,
    use_stems: bool,
    buf: &mut String,
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    buf.clear();
    match format {
        OutputFormat::Text => {
            let terms = if use_stems {
                analyzer.search_stems(input)
            } else {
                analyzer.search_roots(input)
            };
            for (idx, term) in terms.iter().enumerate() {
                if idx > 0 {
                    buf.push(' ');
                }
                buf.push_str(term);
            }
            buf.push('\n');
            out.write_str(buf)
        }
        OutputFormat::Json => {
            let terms = if use_stems {
                analyzer.search_stems(input)
            } else {
                analyzer.search_roots(input)
            };
            push_strings(buf, &terms);
            buf.push('\n');
            out.write_str(buf)
        }
        OutputFormat::Tsv => {
            if analyzer.mode() == AnalysisMode::Informal {
                for sentence in analyzer.analyze_text(input) {
                    for tok in sentence {
                        if !matches!(tok.kind, SpanKind::Word | SpanKind::Number) {
                            continue;
                        }
                        let term = match tok.analysis {
                            Some(a) if use_stems => a.stem(),
                            Some(a) => a.root,
                            None => fallback_root(&tok.text),
                        };
                        let _ = writeln!(buf, "{}\t{term}", tok.text);
                    }
                }
            } else {
                for (_sentence, spans) in sentence_spans(input) {
                    let surfaces: Vec<&str> = spans.iter().map(|s| s.text).collect();
                    let chosen = analyzer.disambiguate(&surfaces);
                    for (span, item) in spans.into_iter().zip(chosen) {
                        if !matches!(span.kind, SpanKind::Word | SpanKind::Number) {
                            continue;
                        }
                        let term = match item {
                            Some(a) if use_stems => a.stem(),
                            Some(a) => a.root,
                            None => fallback_root(span.text),
                        };
                        let _ = writeln!(buf, "{}\t{term}", span.text);
                    }
                }
            }
            out.write_str(buf)
        }
    }
}

fn run_terms(
    analyzer: &Analyzer,
    format: OutputFormat,
    text: &[String],
    use_stems: bool,
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    let mut buf = String::with_capacity(256);
    if is_stdin_input(text) {
        for_each_stdin_line(|line| {
            emit_terms_line(analyzer, format, line, use_stems, &mut buf, out)?;
            out.flush()
        })
    } else {
        let joined = text.join(" ");
        emit_terms_line(analyzer, format, &joined, use_stems, &mut buf, out)
    }
}

fn parse_morpheme_args(raw_args: &[String]) -> Result<Vec<MorphemeId>, CliError> {
    let mut morphemes = Vec::new();
    for raw in raw_args {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        for part in trimmed.split([',', '+']) {
            let tok = part.trim();
            if tok.is_empty() {
                return Err(CliError::runtime(format!(
                    "empty morpheme tag in sequence {raw:?}"
                )));
            }
            let id = MorphemeId::parse(tok)
                .filter(|&id| id != MorphemeId::Zero)
                .ok_or_else(|| CliError::runtime(format!("unknown morpheme tag {tok:?}")))?;
            morphemes.push(id);
        }
    }
    Ok(morphemes)
}

fn run_generate(
    analyzer: &Analyzer,
    root: &str,
    pos: ParsedPos,
    morpheme_args: &[String],
    format: OutputFormat,
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    let morphemes = parse_morpheme_args(morpheme_args)?;
    let forms = match pos {
        ParsedPos::Exact(p) => analyzer
            .generate(root, p, &morphemes)
            .map_err(|err| CliError::runtime(err.to_string()))?,
        ParsedPos::AnyPronoun => {
            const KINDS: [PronounKind; 6] = [
                PronounKind::Personal,
                PronounKind::Demonstrative,
                PronounKind::Quantifier,
                PronounKind::Question,
                PronounKind::Reflexive,
                PronounKind::Other,
            ];
            let mut combined = Vec::new();
            let mut last_seq_err: Option<KokekError> = None;
            let mut last_unknown_err: Option<KokekError> = None;
            for kind in KINDS {
                match analyzer.generate(root, Pos::Pronoun(kind), &morphemes) {
                    Ok(list) => {
                        for form in list {
                            if !combined.contains(&form) {
                                combined.push(form);
                            }
                        }
                    }
                    Err(err @ KokekError::InvalidMorphemeSequence { .. }) => {
                        last_seq_err = Some(err);
                    }
                    Err(err) => {
                        last_unknown_err = Some(err);
                    }
                }
            }
            if !combined.is_empty() {
                combined
            } else if let Some(err) = last_seq_err {
                return Err(CliError::runtime(err.to_string()));
            } else if let Some(err) = last_unknown_err {
                return Err(CliError::runtime(err.to_string()));
            } else {
                return Err(CliError::runtime(format!("unknown pronoun root {root:?}")));
            }
        }
    };

    let mut buf = String::with_capacity(forms.len().saturating_mul(24) + 4);
    match format {
        OutputFormat::Text => {
            for form in &forms {
                buf.push_str(form);
                buf.push('\n');
            }
        }
        OutputFormat::Json => {
            push_strings(&mut buf, &forms);
            buf.push('\n');
        }
        OutputFormat::Tsv => {
            return Err(CliError::usage(
                "invalid --format \"tsv\" for 'generate' (expected text or json)",
                "Try 'kokek generate --help' for usage.",
            ));
        }
    }
    out.write_str(&buf)
}

fn run_attach(
    analyzer: &Analyzer,
    word: &str,
    suffix: &str,
    apostrophe: ApostrophePolicy,
    pos: Option<Pos>,
    format: OutputFormat,
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    let mut spec = SuffixSpec::parse(suffix)
        .map_err(|err| CliError::runtime(err.to_string()))?
        .with_apostrophe(apostrophe);
    if let Some(p) = pos {
        spec = spec.with_pos(p);
    }
    let result = analyzer.attach(word, &spec);

    let mut buf = String::with_capacity(result.len() + 64);
    match format {
        OutputFormat::Text => {
            buf.push_str(&result);
            buf.push('\n');
        }
        OutputFormat::Json => {
            buf.push_str("{\"word\":");
            push_json_str(&mut buf, word);
            buf.push_str(",\"suffix\":");
            push_json_str(&mut buf, suffix);
            buf.push_str(",\"result\":");
            push_json_str(&mut buf, &result);
            buf.push_str("}\n");
        }
        OutputFormat::Tsv => {
            return Err(CliError::usage(
                "invalid --format \"tsv\" for 'attach' (expected text or json)",
                "Try 'kokek attach --help' for usage.",
            ));
        }
    }
    out.write_str(&buf)
}

fn emit_restore_line(
    analyzer: &Analyzer,
    format: OutputFormat,
    input: &str,
    buf: &mut String,
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    buf.clear();
    let restored = analyzer.restore_diacritics(input);
    match format {
        OutputFormat::Text => {
            buf.push_str(&restored);
            buf.push('\n');
        }
        OutputFormat::Json => {
            buf.push_str("{\"input\":");
            push_json_str(buf, input);
            buf.push_str(",\"restored\":");
            push_json_str(buf, &restored);
            buf.push_str("}\n");
        }
        OutputFormat::Tsv => {
            return Err(CliError::usage(
                "invalid --format \"tsv\" for 'restore' (expected text or json)",
                "Try 'kokek restore --help' for usage.",
            ));
        }
    }
    out.write_str(buf)
}

fn run_restore(
    analyzer: &Analyzer,
    format: OutputFormat,
    text: &[String],
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    let mut buf = String::with_capacity(256);
    if is_stdin_input(text) {
        for_each_stdin_line(|line| {
            emit_restore_line(analyzer, format, line, &mut buf, out)?;
            out.flush()
        })
    } else {
        let joined = text.join(" ");
        emit_restore_line(analyzer, format, &joined, &mut buf, out)
    }
}

fn emit_suggestions_text_or_tsv(
    analyzer: &Analyzer,
    max: usize,
    word: &str,
    buf: &mut String,
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    buf.clear();
    let suggestions = analyzer.suggest(word, max);
    for s in &suggestions {
        let _ = writeln!(buf, "{}\t{:.2}", s.word, s.distance);
    }
    out.write_str(buf)
}

fn run_suggest(
    analyzer: &Analyzer,
    max: usize,
    format: OutputFormat,
    words: &[String],
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    let mut buf = String::with_capacity(256);
    if is_stdin_input(words) {
        for_each_stdin_line(|line| {
            for word in line.split_whitespace() {
                if format == OutputFormat::Json {
                    buf.clear();
                    let suggestions = analyzer.suggest(word, max);
                    push_suggestions(&mut buf, &suggestions);
                    buf.push('\n');
                    out.write_str(&buf)?;
                } else {
                    emit_suggestions_text_or_tsv(analyzer, max, word, &mut buf, out)?;
                }
            }
            out.flush()
        })
    } else {
        let list: Vec<&str> = words.iter().flat_map(|s| s.split_whitespace()).collect();
        if format == OutputFormat::Json {
            buf.clear();
            if list.len() == 1 {
                let suggestions = analyzer.suggest(list[0], max);
                push_suggestions(&mut buf, &suggestions);
            } else {
                buf.push('[');
                for (idx, word) in list.iter().enumerate() {
                    if idx > 0 {
                        buf.push(',');
                    }
                    let suggestions = analyzer.suggest(word, max);
                    buf.push_str("{\"input\":");
                    push_json_str(&mut buf, word);
                    buf.push_str(",\"suggestions\":");
                    push_suggestions(&mut buf, &suggestions);
                    buf.push('}');
                }
                buf.push(']');
            }
            buf.push('\n');
            out.write_str(&buf)
        } else {
            for (idx, word) in list.iter().enumerate() {
                if idx > 0 && format == OutputFormat::Text {
                    out.write_str("\n")?;
                }
                emit_suggestions_text_or_tsv(analyzer, max, word, &mut buf, out)?;
            }
            Ok(())
        }
    }
}

#[cfg(feature = "norm")]
fn build_normalizer<'a>(
    analyzer: &'a Analyzer,
    model_path: Option<&Path>,
) -> Result<Normalizer<'a>, CliError> {
    match model_path {
        Some(path) => {
            let model = NormalizationModel::from_file(path).map_err(|err| {
                CliError::runtime(format!("failed to load model {}: {err}", path.display()))
            })?;
            Ok(Normalizer::with_model(analyzer, Arc::new(model)))
        }
        None => Ok(Normalizer::new(analyzer)),
    }
}

#[cfg(feature = "norm")]
fn emit_deasciify_line(
    normalizer: &Normalizer<'_>,
    opts: DeasciifyOptions,
    format: OutputFormat,
    input: &str,
    buf: &mut String,
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    buf.clear();
    let result = normalizer.deasciify_with(input, opts);
    match format {
        OutputFormat::Text => {
            buf.push_str(&result);
            buf.push('\n');
        }
        OutputFormat::Json => {
            buf.push_str("{\"input\":");
            push_json_str(buf, input);
            buf.push_str(",\"text\":");
            push_json_str(buf, &result);
            buf.push_str("}\n");
        }
        OutputFormat::Tsv => {
            return Err(CliError::usage(
                "invalid --format \"tsv\" for 'deasciify' (expected text or json)",
                "Try 'kokek deasciify --help' for usage.",
            ));
        }
    }
    out.write_str(buf)
}

#[cfg(feature = "norm")]
fn run_deasciify(
    normalizer: &Normalizer<'_>,
    opts: DeasciifyOptions,
    format: OutputFormat,
    text: &[String],
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    let mut buf = String::with_capacity(256);
    if is_stdin_input(text) {
        for_each_stdin_line(|line| {
            emit_deasciify_line(normalizer, opts, format, line, &mut buf, out)?;
            out.flush()
        })
    } else {
        let joined = text.join(" ");
        emit_deasciify_line(normalizer, opts, format, &joined, &mut buf, out)
    }
}

#[cfg(feature = "norm")]
fn emit_normalize_line(
    normalizer: &Normalizer<'_>,
    opts: NormalizeOptions,
    format: OutputFormat,
    input: &str,
    buf: &mut String,
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    buf.clear();
    match format {
        OutputFormat::Text => {
            let result = normalizer.normalize_with(input, opts);
            buf.push_str(&result);
            buf.push('\n');
        }
        OutputFormat::Json => {
            let detailed = normalizer.normalize_detailed(input, opts);
            push_normalized_sentence(buf, &detailed);
            buf.push('\n');
        }
        OutputFormat::Tsv => {
            return Err(CliError::usage(
                "invalid --format \"tsv\" for 'normalize' (expected text or json)",
                "Try 'kokek normalize --help' for usage.",
            ));
        }
    }
    out.write_str(buf)
}

#[cfg(feature = "norm")]
fn run_normalize(
    normalizer: &Normalizer<'_>,
    opts: NormalizeOptions,
    format: OutputFormat,
    text: &[String],
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    let mut buf = String::with_capacity(256);
    if is_stdin_input(text) {
        for_each_stdin_line(|line| {
            emit_normalize_line(normalizer, opts, format, line, &mut buf, out)?;
            out.flush()
        })
    } else {
        let joined = text.join(" ");
        emit_normalize_line(normalizer, opts, format, &joined, &mut buf, out)
    }
}

#[cfg(feature = "norm")]
fn emit_spell_isolated_text_or_tsv(
    normalizer: &Normalizer<'_>,
    max: usize,
    word: &str,
    buf: &mut String,
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    buf.clear();
    let suggestions = normalizer.suggest(word, max);
    for s in &suggestions {
        let _ = writeln!(buf, "{}\t{:.2}\t{:.2}", s.word, s.distance, s.score);
    }
    out.write_str(buf)
}

#[cfg(feature = "norm")]
fn run_spell_isolated(
    normalizer: &Normalizer<'_>,
    max: usize,
    format: OutputFormat,
    words: &[String],
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    let mut buf = String::with_capacity(256);
    if is_stdin_input(words) {
        for_each_stdin_line(|line| {
            for word in line.split_whitespace() {
                if format == OutputFormat::Json {
                    buf.clear();
                    let suggestions = normalizer.suggest(word, max);
                    push_spell_suggestions(&mut buf, &suggestions);
                    buf.push('\n');
                    out.write_str(&buf)?;
                } else {
                    emit_spell_isolated_text_or_tsv(normalizer, max, word, &mut buf, out)?;
                }
            }
            out.flush()
        })
    } else {
        let list: Vec<&str> = words.iter().flat_map(|s| s.split_whitespace()).collect();
        if format == OutputFormat::Json {
            buf.clear();
            if list.len() == 1 {
                let suggestions = normalizer.suggest(list[0], max);
                push_spell_suggestions(&mut buf, &suggestions);
            } else {
                buf.push('[');
                for (idx, word) in list.iter().enumerate() {
                    if idx > 0 {
                        buf.push(',');
                    }
                    let valid = normalizer.check_spelling(word);
                    let suggestions = normalizer.suggest(word, max);
                    buf.push_str("{\"input\":");
                    push_json_str(&mut buf, word);
                    let _ = write!(buf, ",\"valid\":{valid},\"suggestions\":");
                    push_spell_suggestions(&mut buf, &suggestions);
                    buf.push('}');
                }
                buf.push(']');
            }
            buf.push('\n');
            out.write_str(&buf)
        } else {
            for (idx, word) in list.iter().enumerate() {
                if idx > 0 && format == OutputFormat::Text {
                    out.write_str("\n")?;
                }
                emit_spell_isolated_text_or_tsv(normalizer, max, word, &mut buf, out)?;
            }
            Ok(())
        }
    }
}

#[cfg(feature = "norm")]
fn emit_spell_context_line(
    normalizer: &Normalizer<'_>,
    max: usize,
    format: OutputFormat,
    input: &str,
    buf: &mut String,
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    buf.clear();
    let sentence_list = sentence_spans(input);
    match format {
        OutputFormat::Json => {
            buf.push_str("{\"tokens\":[");
            let mut emitted = 0usize;
            for (_sentence, spans) in sentence_list {
                let surfaces: Vec<&str> = spans.iter().map(|s| s.text).collect();
                for (idx, span) in spans.iter().enumerate() {
                    if !matches!(span.kind, SpanKind::Word) {
                        continue;
                    }
                    if emitted > 0 {
                        buf.push(',');
                    }
                    let valid = normalizer.check_spelling(span.text);
                    let suggestions = normalizer.suggest_in_context(&surfaces, idx, max);
                    buf.push_str("{\"word\":");
                    push_json_str(buf, span.text);
                    let _ = write!(buf, ",\"valid\":{valid},\"suggestions\":");
                    push_spell_suggestions(buf, &suggestions);
                    buf.push('}');
                    emitted += 1;
                }
            }
            buf.push_str("]}\n");
            out.write_str(buf)
        }
        OutputFormat::Tsv => {
            for (_sentence, spans) in sentence_list {
                let surfaces: Vec<&str> = spans.iter().map(|s| s.text).collect();
                for (idx, span) in spans.iter().enumerate() {
                    if !matches!(span.kind, SpanKind::Word) {
                        continue;
                    }
                    let valid = normalizer.check_spelling(span.text);
                    let suggestions = normalizer.suggest_in_context(&surfaces, idx, max);
                    if suggestions.is_empty() {
                        let _ = writeln!(buf, "{}\t{valid}\t_\t_\t_", span.text);
                    } else {
                        for s in &suggestions {
                            let _ = writeln!(
                                buf,
                                "{}\t{valid}\t{}\t{:.2}\t{:.2}",
                                span.text, s.word, s.distance, s.score
                            );
                        }
                    }
                }
            }
            out.write_str(buf)
        }
        OutputFormat::Text => {
            for (_sentence, spans) in sentence_list {
                let surfaces: Vec<&str> = spans.iter().map(|s| s.text).collect();
                for (idx, span) in spans.iter().enumerate() {
                    if !matches!(span.kind, SpanKind::Word) {
                        continue;
                    }
                    let valid = normalizer.check_spelling(span.text);
                    let status = if valid { "ok" } else { "invalid" };
                    let suggestions = normalizer.suggest_in_context(&surfaces, idx, max);
                    let _ = write!(buf, "{}\t{status}\t", span.text);
                    if suggestions.is_empty() {
                        buf.push('-');
                    } else {
                        for (si, s) in suggestions.iter().enumerate() {
                            if si > 0 {
                                buf.push_str(", ");
                            }
                            let _ = write!(buf, "{} ({:.2}, {:.2})", s.word, s.distance, s.score);
                        }
                    }
                    buf.push('\n');
                }
            }
            out.write_str(buf)
        }
    }
}

#[cfg(feature = "norm")]
fn run_spell_context(
    normalizer: &Normalizer<'_>,
    max: usize,
    format: OutputFormat,
    text: &[String],
    out: &mut Out<'_>,
) -> Result<(), CliError> {
    let mut buf = String::with_capacity(256);
    if is_stdin_input(text) {
        for_each_stdin_line(|line| {
            emit_spell_context_line(normalizer, max, format, line, &mut buf, out)?;
            out.flush()
        })
    } else {
        let joined = text.join(" ");
        emit_spell_context_line(normalizer, max, format, &joined, &mut buf, out)
    }
}
