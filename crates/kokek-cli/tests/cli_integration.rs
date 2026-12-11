//! End-to-end integration tests exercising the compiled `kokek` binary across all 8 subcommands,
//! all 3 analysis modes (`strict`, `flexible`, `informal`), all 3 formats (`text`, `tsv`, `json`),
//! `stdin` streaming, `BrokenPipe` handling, `--dict` custom overlays, corrupt `KKL1`/`KKM1`
//! artifact detection, and UNIX exit codes (`0`, `1`, `2`).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

fn kokek_bin() -> &'static str {
    env!("CARGO_BIN_EXE_kokek")
}

fn core_data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../kokek-core/data")
}

fn ud_data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../kokek-ud-data/data")
}

fn norm_data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../kokek-norm/data")
}

fn run_cli(args: &[&str]) -> Output {
    Command::new(kokek_bin())
        .args(args)
        .output()
        .expect("spawn kokek binary")
}

fn run_cli_stdin(args: &[&str], stdin_data: &str) -> Output {
    let mut child = Command::new(kokek_bin())
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn kokek binary with piped stdin");
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(stdin_data.as_bytes())
            .expect("write stdin bytes");
    }
    child.wait_with_output().expect("wait for kokek binary")
}

fn stdout_str(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).expect("stdout must be valid UTF-8")
}

fn stderr_str(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).expect("stderr must be valid UTF-8")
}

struct TempFileGuard {
    path: PathBuf,
}

impl TempFileGuard {
    fn new(name: &str, bytes: &[u8]) -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "kokek_cli_test_{}_{}_{}",
            std::process::id(),
            id,
            name
        ));
        fs::write(&path, bytes).expect("write temp test file");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

// ---------------------------------------------------------------------------
// Minimal zero-dependency RFC 8259 JSON parser/validator for test assertions.
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
enum JsonVal {
    Null,
    Bool(bool),
    Number(f64),
    Str(String),
    Array(Vec<JsonVal>),
    Object(Vec<(String, JsonVal)>),
}

impl JsonVal {
    fn as_obj_get(&self, key: &str) -> Option<&JsonVal> {
        let Self::Object(entries) = self else {
            return None;
        };
        entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_array(&self) -> Option<&[JsonVal]> {
        match self {
            Self::Array(arr) => Some(arr.as_slice()),
            _ => None,
        }
    }

    fn as_num(&self) -> Option<f64> {
        match self {
            Self::Number(n) => Some(*n),
            _ => None,
        }
    }

    fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn parse(input: &'a str) -> Result<JsonVal, String> {
        let mut p = Self {
            bytes: input.as_bytes(),
            pos: 0,
        };
        p.skip_ws();
        let val = p.parse_value()?;
        p.skip_ws();
        if p.pos != p.bytes.len() {
            return Err(format!("trailing bytes at offset {}: {:?}", p.pos, input));
        }
        Ok(val)
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Result<JsonVal, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'n') => self.parse_lit(b"null", JsonVal::Null),
            Some(b't') => self.parse_lit(b"true", JsonVal::Bool(true)),
            Some(b'f') => self.parse_lit(b"false", JsonVal::Bool(false)),
            Some(b'"') => self.parse_string().map(JsonVal::Str),
            Some(b'[') => self.parse_array(),
            Some(b'{') => self.parse_object(),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            other => Err(format!("unexpected byte {other:?} at offset {}", self.pos)),
        }
    }

    fn parse_lit(&mut self, lit: &[u8], val: JsonVal) -> Result<JsonVal, String> {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("expected literal at offset {}", self.pos))
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.peek() != Some(b'"') {
            return Err(format!("expected '\"' at offset {}", self.pos));
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b < 0x20 {
                return Err(format!("unescaped control byte 0x{b:02x} at {}", self.pos));
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = *self
                    .bytes
                    .get(self.pos)
                    .ok_or_else(|| "unexpected EOF in string escape".to_string())?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{08}'),
                    b'f' => out.push('\u{0c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex = std::str::from_utf8(
                            self.bytes
                                .get(self.pos..self.pos + 4)
                                .ok_or_else(|| "truncated \\u escape".to_string())?,
                        )
                        .map_err(|e| e.to_string())?;
                        let code = u32::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
                        let ch =
                            char::from_u32(code).ok_or_else(|| format!("invalid char {code}"))?;
                        out.push(ch);
                        self.pos += 4;
                    }
                    other => return Err(format!("invalid escape \\{}", other as char)),
                }
            } else {
                let tail = std::str::from_utf8(&self.bytes[self.pos..])
                    .map_err(|e| format!("invalid UTF-8: {e}"))?;
                let ch = tail.chars().next().ok_or_else(|| "eof".to_string())?;
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        Err("unterminated JSON string".to_string())
    }

    fn parse_number(&mut self) -> Result<JsonVal, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(format!("invalid number at offset {}", self.pos)),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(format!("expected digit after '.' at {}", self.pos));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(format!("expected exponent digit at {}", self.pos));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|e| e.to_string())?;
        let n = s
            .parse::<f64>()
            .map_err(|e| format!("bad float {s:?}: {e}"))?;
        Ok(JsonVal::Number(n))
    }

    fn parse_array(&mut self) -> Result<JsonVal, String> {
        self.pos += 1; // '['
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonVal::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonVal::Array(items));
                }
                other => return Err(format!("expected ',' or ']' in array, got {other:?}")),
            }
        }
    }

    fn parse_object(&mut self) -> Result<JsonVal, String> {
        self.pos += 1; // '{'
        self.skip_ws();
        let mut entries = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonVal::Object(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(format!("expected ':' at offset {}", self.pos));
            }
            self.pos += 1;
            let val = self.parse_value()?;
            entries.push((key, val));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonVal::Object(entries));
                }
                other => return Err(format!("expected ',' or '}}' in object, got {other:?}")),
            }
        }
    }
}

fn parse_json(s: &str) -> JsonVal {
    JsonParser::parse(s).unwrap_or_else(|e| panic!("invalid JSON: {e}\nraw: {s}"))
}

// ---------------------------------------------------------------------------
// Global flags, help, version, and exit codes (0 / 1 / 2).
// ---------------------------------------------------------------------------

#[test]
fn global_help_version_and_usage_exit_codes() {
    let help = run_cli(&["--help"]);
    assert_eq!(help.status.code(), Some(0));
    let help_out = stdout_str(&help);
    for cmd in [
        "analyze", "stem", "root", "generate", "attach", "restore", "suggest", "inspect",
    ] {
        assert!(help_out.contains(cmd), "help missing {cmd}: {help_out}");
    }

    let short_help = run_cli(&["-h"]);
    assert_eq!(short_help.status.code(), Some(0));
    assert_eq!(stdout_str(&short_help), help_out);

    let sub_help = run_cli(&["analyze", "--help"]);
    assert_eq!(sub_help.status.code(), Some(0));
    assert!(stdout_str(&sub_help).contains("kokek analyze"));

    let help_topic = run_cli(&["help", "inspect"]);
    assert_eq!(help_topic.status.code(), Some(0));
    assert!(stdout_str(&help_topic).contains("KKL1"));

    let ver = run_cli(&["--version"]);
    assert_eq!(ver.status.code(), Some(0));
    assert_eq!(
        stdout_str(&ver).trim(),
        concat!("kokek ", env!("CARGO_PKG_VERSION"))
    );

    let short_ver = run_cli(&["-V"]);
    assert_eq!(short_ver.status.code(), Some(0));
    assert_eq!(
        stdout_str(&short_ver).trim(),
        concat!("kokek ", env!("CARGO_PKG_VERSION"))
    );

    // Exit code 2 for CLI argument / usage errors.
    for bad_args in [
        &[][..],
        &["unknown-subcmd"][..],
        &["analyze", "--format", "xml", "kitap"][..],
        &["analyze", "--mode", "turbo", "kitap"][..],
        &["analyze", "--bogus-flag", "kitap"][..],
        &["stem", "--format"][..],
        &["generate", "kitap"][..],
        &["generate", "kitap", "BogusPos", "Loc"][..],
        &["generate", "kitap", "Noun", "--format", "tsv"][..],
        &["attach", "1923"][..],
        &["attach", "1923", "Loc", "--apostrophe", "maybe"][..],
        &["attach", "1923", "Loc", "--pos", "BogusPos"][..],
        &["restore", "--format", "tsv", "gozluk"][..],
        &["suggest", "--max", "notanumber", "ktap"][..],
        &["inspect"][..],
        &["inspect", "a.kkl1", "--format", "xml"][..],
        &["inspect", "a.kkl1", "--format", "conllu"][..],
    ] {
        let out = run_cli(bad_args);
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit code 2 for {bad_args:?}, got {:?}; stderr={}",
            out.status.code(),
            stderr_str(&out)
        );
        assert!(
            stderr_str(&out).contains("error:"),
            "expected stderr message for {bad_args:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 1. analyze (all 3 modes, all 3 formats, --word, stdin NDJSON, ud fields).
// ---------------------------------------------------------------------------

#[test]
fn analyze_contextual_modes_and_formats() {
    // Text format (strict)
    let out = run_cli(&["analyze", "Ali kitabını aldı."]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let txt = stdout_str(&out);
    assert!(txt.contains("kitabını\tkitap+ı+nı\t[Noun]"), "{txt}");
    assert!(txt.contains("aldı\tal+dı\t[Verb]"), "{txt}");

    // TSV format (strict): 7 columns without ud, 9 columns with ud
    let tsv = run_cli(&["analyze", "--format", "tsv", "Önemli kitaplarımızdan aldı."]);
    assert_eq!(tsv.status.code(), Some(0));
    let tsv_out = stdout_str(&tsv);
    let rows: Vec<Vec<&str>> = tsv_out.lines().map(|l| l.split('\t').collect()).collect();
    assert_eq!(rows.len(), 4, "expected 4 tokens including '.': {tsv_out}");
    #[cfg(not(feature = "ud"))]
    let expected_cols = 7usize;
    #[cfg(feature = "ud")]
    let expected_cols = 9usize;
    for row in &rows {
        assert_eq!(row.len(), expected_cols, "bad TSV row: {row:?}");
    }
    assert_eq!(rows[0][0], "Önemli");
    assert_eq!(rows[0][1], "önem");
    assert_eq!(rows[0][2], "önemli");
    assert_eq!(rows[0][3], "Noun");
    assert_eq!(rows[0][4], "Adjective");
    assert_eq!(rows[1][0], "kitaplarımızdan");
    assert_eq!(rows[1][1], "kitap");
    assert_eq!(rows[1][5], "kitap+lar+ımız+dan");
    assert!(rows[1][6].contains("Case=Abl"), "{:?}", rows[1]);
    #[cfg(feature = "ud")]
    {
        assert_eq!(rows[0][8], "ADJ");
        assert_eq!(rows[1][8], "NOUN");
        assert_eq!(rows[2][8], "VERB");
        assert_eq!(rows[3][8], "PUNCT");
    }

    // JSON format (flexible mode)
    let flex_json = run_cli(&[
        "analyze",
        "--mode",
        "flexible",
        "--format",
        "json",
        "Yeni urun cok begenildi.",
    ]);
    assert_eq!(flex_json.status.code(), Some(0));
    let doc = parse_json(&stdout_str(&flex_json));
    let sentences = doc
        .as_obj_get("sentences")
        .and_then(JsonVal::as_array)
        .expect("sentences array");
    assert_eq!(sentences.len(), 1);
    let tokens = sentences[0]
        .as_obj_get("tokens")
        .and_then(JsonVal::as_array)
        .expect("tokens array");
    assert_eq!(
        tokens[1].as_obj_get("text").and_then(JsonVal::as_str),
        Some("urun")
    );
    assert_eq!(
        tokens[1]
            .as_obj_get("analysis")
            .and_then(|a| a.as_obj_get("root"))
            .and_then(JsonVal::as_str),
        Some("ürün")
    );
    assert_eq!(
        tokens[2]
            .as_obj_get("analysis")
            .and_then(|a| a.as_obj_get("root"))
            .and_then(JsonVal::as_str),
        Some("çok")
    );
    #[cfg(feature = "ud")]
    {
        assert!(
            tokens[1]
                .as_obj_get("upos")
                .and_then(JsonVal::as_str)
                .is_some()
        );
        assert!(tokens[1].as_obj_get("lemma").is_some());
    }

    // Informal mode
    let inf_tsv = run_cli(&[
        "analyze",
        "--mode",
        "informal",
        "--format",
        "tsv",
        "geliyom çokkk güzel",
    ]);
    assert_eq!(inf_tsv.status.code(), Some(0));
    let inf_out = stdout_str(&inf_tsv);
    assert!(inf_out.contains("geliyom\tgel\tgel\tVerb"), "{inf_out}");
    assert!(inf_out.contains("çokkk\tçok\tçok"), "{inf_out}");

    // --word mode (all parses) in text, tsv, and json
    let word_json = run_cli(&["analyze", "--word", "--format", "json", "kitabı"]);
    assert_eq!(word_json.status.code(), Some(0));
    let wdoc = parse_json(&stdout_str(&word_json));
    assert_eq!(
        wdoc.as_obj_get("word").and_then(JsonVal::as_str),
        Some("kitabı")
    );
    let parses = wdoc
        .as_obj_get("analyses")
        .and_then(JsonVal::as_array)
        .expect("analyses array");
    assert!(parses.len() >= 2, "expected Acc and P3sg parses for kitabı");

    let word_tsv = run_cli(&["analyze", "--word", "--format", "tsv", "kitaplarımızdan"]);
    assert_eq!(word_tsv.status.code(), Some(0));
    assert!(
        stdout_str(&word_tsv)
            .contains("kitaplarımızdan\tkitap\tkitap\tNoun\tNoun\tkitap+lar+ımız+dan")
    );

    // Stdin streaming NDJSON (explicit '-' and omitted positional args)
    let piped = run_cli_stdin(
        &["analyze", "--format", "json", "-"],
        "Ali eve gitti.\nYeni gözlük aldı.\n",
    );
    assert_eq!(piped.status.code(), Some(0));
    let ndjson = stdout_str(&piped);
    let lines: Vec<&str> = ndjson.lines().collect();
    assert_eq!(lines.len(), 2, "expected 2 NDJSON lines: {ndjson}");
    for line in lines {
        let parsed = parse_json(line);
        assert!(parsed.as_obj_get("sentences").is_some());
    }
}

#[test]
fn analyze_conllu_mwt_modes_stdin_and_exit_codes() {
    // 1. Default MWT mode (copula-and-ki): splits both -ki and bound copula
    let def = run_cli(&[
        "analyze",
        "--format",
        "conllu",
        "Evdeki kitaplar başlıyorlarmış.",
    ]);
    assert_eq!(def.status.code(), Some(0), "stderr: {}", stderr_str(&def));
    let def_out = stdout_str(&def);
    assert!(def_out.contains("# sent_id = 1\n"), "{def_out}");
    assert!(
        def_out.contains("# text = Evdeki kitaplar başlıyorlarmış.\n"),
        "{def_out}"
    );
    assert!(def_out.contains("1-2\tEvdeki\t"), "{def_out}");
    assert!(def_out.contains("\n1\tEvde\t"), "{def_out}");
    assert!(def_out.contains("\n2\tki\t"), "{def_out}");
    assert!(def_out.contains("\n4-5\tbaşlıyorlarmış\t"), "{def_out}");
    for line in def_out.lines() {
        if !line.is_empty() && !line.starts_with('#') {
            assert_eq!(
                line.split('\t').count(),
                10,
                "expected 10 CoNLL-U columns: {line:?}"
            );
        }
    }

    // 2. --mwt copula-only: keeps Evdeki unsplit, splits başlıyorlarmış
    let cop_only = run_cli(&[
        "analyze",
        "-f",
        "conllu",
        "--mwt",
        "copula-only",
        "Evdeki kitaplar başlıyorlarmış.",
    ]);
    assert_eq!(
        cop_only.status.code(),
        Some(0),
        "stderr: {}",
        stderr_str(&cop_only)
    );
    let cop_out = stdout_str(&cop_only);
    assert!(!cop_out.contains("1-2\tEvdeki\t"), "{cop_out}");
    assert!(cop_out.contains("1\tEvdeki\t"), "{cop_out}");
    assert!(cop_out.contains("3-4\tbaşlıyorlarmış\t"), "{cop_out}");

    // 3. --mwt none: zero MWT range rows
    let mwt_none = run_cli(&[
        "analyze",
        "--format=conllu",
        "--mwt=none",
        "Evdeki kitaplar başlıyorlarmış.",
    ]);
    assert_eq!(
        mwt_none.status.code(),
        Some(0),
        "stderr: {}",
        stderr_str(&mwt_none)
    );
    let none_out = stdout_str(&mwt_none);
    assert!(none_out.contains("1\tEvdeki\t"), "{none_out}");
    assert!(none_out.contains("2\tkitaplar\t"), "{none_out}");
    assert!(none_out.contains("3\tbaşlıyorlarmış\t"), "{none_out}");
    assert!(none_out.contains("4\t.\t"), "{none_out}");
    for line in none_out.lines() {
        if !line.is_empty() && !line.starts_with('#') {
            let id_col = line.split('\t').next().unwrap_or("");
            assert!(
                !id_col.contains('-'),
                "unexpected MWT span in --mwt none: {line}"
            );
        }
    }

    // 4. Empty & multiline stdin (Review Focus #5)
    for fmt in ["text", "tsv", "json", "conllu"] {
        let empty = run_cli_stdin(&["analyze", "--format", fmt], "");
        assert_eq!(
            empty.status.code(),
            Some(0),
            "empty stdin failed for {fmt}: {}",
            stderr_str(&empty)
        );
        assert_eq!(stdout_str(&empty), "", "expected empty stdout for {fmt}");
    }
    let blank_conllu = run_cli_stdin(&["analyze", "--format", "conllu"], "   \n\n\t\n");
    assert_eq!(blank_conllu.status.code(), Some(0));
    assert_eq!(stdout_str(&blank_conllu), "");

    let multi_conllu = run_cli_stdin(
        &["analyze", "--format", "conllu"],
        "Evdeki kitaplar.\n\nBaşlıyorlarmış.\n",
    );
    assert_eq!(
        multi_conllu.status.code(),
        Some(0),
        "stderr: {}",
        stderr_str(&multi_conllu)
    );
    let multi_out = stdout_str(&multi_conllu);
    assert!(multi_out.contains("# sent_id = 1\n"), "{multi_out}");
    assert!(multi_out.contains("\n\n# sent_id = 2\n"), "{multi_out}");
    for line in multi_out.lines() {
        if !line.is_empty() && !line.starts_with('#') {
            assert_eq!(line.split('\t').count(), 10, "bad CoNLL-U row: {line:?}");
        }
    }

    // 5. Usage errors -> exit code 2 (--format conllu --word, unknown --mwt, conllu on stem)
    for bad in [
        &["analyze", "--format", "conllu", "--word", "kitabı"][..],
        &["analyze", "-w", "-f", "conllu", "kitabı"][..],
        &["analyze", "--format", "conllu", "--mwt", "bogus", "Evdeki"][..],
        &["analyze", "--mwt"][..],
        &["stem", "--format", "conllu", "kitaplar"][..],
    ] {
        let out = run_cli(bad);
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit code 2 for {bad:?}, got {:?}; stderr={}",
            out.status.code(),
            stderr_str(&out)
        );
    }
}

#[test]
fn analyze_styles_across_text_tsv_json_and_errors() {
    // 1. Default JSON includes "formatted" in zemberek style while preserving "segmentation"
    let def_json = run_cli(&["analyze", "--format", "json", "kitaplarımızdan"]);
    assert_eq!(
        def_json.status.code(),
        Some(0),
        "stderr: {}",
        stderr_str(&def_json)
    );
    let doc = parse_json(&stdout_str(&def_json));
    let tok0 = &doc
        .as_obj_get("sentences")
        .and_then(JsonVal::as_array)
        .expect("sentences")[0]
        .as_obj_get("tokens")
        .and_then(JsonVal::as_array)
        .expect("tokens")[0];
    let analysis0 = tok0.as_obj_get("analysis").expect("analysis");
    assert_eq!(
        analysis0
            .as_obj_get("segmentation")
            .and_then(JsonVal::as_str),
        Some("kitap+lar+ımız+dan")
    );
    assert_eq!(
        analysis0.as_obj_get("formatted").and_then(JsonVal::as_str),
        Some("[kitap:Noun] kitap:Noun+lar:A3pl+ımız:P1pl+dan:Abl")
    );

    // 2. --format json --style across all 8 styles (sentence & --word)
    for (style, word, expected) in [
        (
            "zemberek",
            "kitaplarımızdan",
            "[kitap:Noun] kitap:Noun+lar:A3pl+ımız:P1pl+dan:Abl",
        ),
        ("oflazer", "kitaplarımızdan", "kitap+Noun+A3pl+P1pl+Abl"),
        (
            "oflazer94",
            "gelmeyecekmiş",
            "gel+Verb+Neg+Fut^DB+Verb+Zero+Narr+A3sg",
        ),
        ("oflazer-sak", "gelmeyecekmiş", "gel+Verb+Neg+Fut+Narr+A3sg"),
        (
            "oflazer-starlang",
            "kitaplarımızdan",
            "kitap+NOUN+A3PL+P1PL+ABL",
        ),
        ("apertium", "kitaplarımızdan", "kitap<n><pl><px1pl><abl>"),
        (
            "unimorph",
            "kitaplarımızdan",
            "kitap\tkitaplarımızdan\tN;ABL;PL;PSS1P",
        ),
        (
            "leipzig",
            "kitaplarımızdan",
            "kitap-lar-ımız-dan\tkitap-PL-POSS.1PL-ABL",
        ),
    ] {
        let j = run_cli(&["analyze", "--format", "json", "--style", style, word]);
        assert_eq!(
            j.status.code(),
            Some(0),
            "style {style} json failed: {}",
            stderr_str(&j)
        );
        let jdoc = parse_json(&stdout_str(&j));
        let formatted = jdoc
            .as_obj_get("sentences")
            .and_then(JsonVal::as_array)
            .expect("sentences")[0]
            .as_obj_get("tokens")
            .and_then(JsonVal::as_array)
            .expect("tokens")[0]
            .as_obj_get("analysis")
            .and_then(|a| a.as_obj_get("formatted"))
            .and_then(JsonVal::as_str);
        assert_eq!(formatted, Some(expected), "mismatch for --style {style}");

        let wj = run_cli(&[
            "analyze", "--word", "--format", "json", "--style", style, word,
        ]);
        assert_eq!(wj.status.code(), Some(0));
        let wdoc = parse_json(&stdout_str(&wj));
        let wparses = wdoc
            .as_obj_get("analyses")
            .and_then(JsonVal::as_array)
            .expect("analyses");
        assert!(
            wparses
                .iter()
                .any(|p| p.as_obj_get("formatted").and_then(JsonVal::as_str) == Some(expected)),
            "--word json missing {expected:?} for style {style}: {wparses:?}"
        );
    }

    // 3. --style inside text and tsv envelopes
    let txt_leipzig = run_cli(&["analyze", "--style", "leipzig", "kitaplarımızdan"]);
    assert_eq!(txt_leipzig.status.code(), Some(0));
    let tl_out = stdout_str(&txt_leipzig);
    assert!(
        tl_out.contains("kitap-lar-ımız-dan\tkitap-PL-POSS.1PL-ABL"),
        "{tl_out}"
    );

    let txt_zem = run_cli(&["analyze", "--style=zemberek", "kitaplarımızdan"]);
    assert_eq!(txt_zem.status.code(), Some(0));
    assert!(stdout_str(&txt_zem).contains("[kitap:Noun] kitap:Noun+lar:A3pl+ımız:P1pl+dan:Abl"));

    let tsv_star = run_cli(&[
        "analyze",
        "--format",
        "tsv",
        "--style",
        "oflazer-starlang",
        "kitaplarımızdan aldı.",
    ]);
    assert_eq!(tsv_star.status.code(), Some(0));
    let tsv_out = stdout_str(&tsv_star);
    #[cfg(not(feature = "ud"))]
    let expected_cols = 7usize;
    #[cfg(feature = "ud")]
    let expected_cols = 9usize;
    let rows: Vec<Vec<&str>> = tsv_out.lines().map(|l| l.split('\t').collect()).collect();
    assert_eq!(rows.len(), 3);
    for r in &rows {
        assert_eq!(r.len(), expected_cols, "TSV col count broke: {r:?}");
    }
    assert_eq!(rows[0][5], "kitap+NOUN+A3PL+P1PL+ABL");

    // TSV column count stays invariant even with multi-tab styles like leipzig / unimorph
    let tsv_leipzig = run_cli(&[
        "analyze",
        "--format",
        "tsv",
        "--style",
        "leipzig",
        "kitaplarımızdan.",
    ]);
    assert_eq!(tsv_leipzig.status.code(), Some(0));
    for line in stdout_str(&tsv_leipzig).lines() {
        assert_eq!(line.split('\t').count(), expected_cols, "{line:?}");
    }

    // 4. Unknown or missing --style -> exit code 2
    for bad in [
        &["analyze", "--style", "bogus", "kitap"][..],
        &["analyze", "--style"][..],
    ] {
        let out = run_cli(bad);
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit code 2 for {bad:?}, got {:?}; stderr={}",
            out.status.code(),
            stderr_str(&out)
        );
    }
}

// ---------------------------------------------------------------------------
// 2 & 3. stem & root (all 3 modes, all 3 formats, stdin streaming).
// ---------------------------------------------------------------------------

#[test]
fn stem_and_root_all_modes_formats_and_stdin() {
    // stem vs root distinction on derivational words
    let stem_txt = run_cli(&["stem", "Yeni gözlükler ve kulaklığım önemlidir."]);
    assert_eq!(stem_txt.status.code(), Some(0));
    assert_eq!(
        stdout_str(&stem_txt).trim(),
        "yeni gözlük ve kulaklık önemli"
    );

    let root_txt = run_cli(&["root", "Yeni gözlükler ve kulaklığım önemlidir."]);
    assert_eq!(root_txt.status.code(), Some(0));
    assert_eq!(stdout_str(&root_txt).trim(), "yeni gözlük ve kulak önem");

    // TSV format (derivational stem vs deep root distinction)
    let stem_tsv = run_cli(&["stem", "--format", "tsv", "kulaklığım önemlidir."]);
    assert_eq!(stem_tsv.status.code(), Some(0));
    assert_eq!(
        stdout_str(&stem_tsv),
        "kulaklığım\tkulaklık\nönemlidir\tönemli\n"
    );

    let root_tsv = run_cli(&["root", "--format", "tsv", "kulaklığım önemlidir."]);
    assert_eq!(root_tsv.status.code(), Some(0));
    assert_eq!(
        stdout_str(&root_tsv),
        "kulaklığım\tkulak\nönemlidir\tönem\n"
    );

    // JSON format + flexible mode
    let stem_flex = run_cli(&[
        "stem",
        "--mode",
        "flexible",
        "--format",
        "json",
        "gozlugum bakanligin",
    ]);
    assert_eq!(stem_flex.status.code(), Some(0));
    let arr = parse_json(&stdout_str(&stem_flex));
    let items: Vec<&str> = arr
        .as_array()
        .expect("json array")
        .iter()
        .filter_map(JsonVal::as_str)
        .collect();
    assert_eq!(items, vec!["gözlük", "bakanlık"]);

    // Informal mode
    let root_inf = run_cli(&[
        "root",
        "--mode",
        "informal",
        "--format",
        "json",
        "geliyom herşey",
    ]);
    assert_eq!(root_inf.status.code(), Some(0));
    let inf_arr = parse_json(&stdout_str(&root_inf));
    let inf_items: Vec<&str> = inf_arr
        .as_array()
        .expect("json array")
        .iter()
        .filter_map(JsonVal::as_str)
        .collect();
    assert_eq!(inf_items, vec!["gel", "her", "şey"]);

    // Stdin streaming (omitted positional args)
    let piped = run_cli_stdin(&["stem"], "gözlükler\nkitaplarımızdan\n");
    assert_eq!(piped.status.code(), Some(0));
    assert_eq!(stdout_str(&piped), "gözlük\nkitap\n");
}

// ---------------------------------------------------------------------------
// 4. generate (space / '+' / ',' morphemes, Pronoun, JSON, error exit code 1).
// ---------------------------------------------------------------------------

#[test]
fn generate_forms_pronoun_and_errors() {
    let g1 = run_cli(&["generate", "kitap", "Noun", "A3pl", "P1pl", "Abl"]);
    assert_eq!(g1.status.code(), Some(0));
    assert_eq!(stdout_str(&g1).trim(), "kitaplarımızdan");

    let g2 = run_cli(&["generate", "kitap", "Noun", "A3pl+P1pl+Abl"]);
    assert_eq!(g2.status.code(), Some(0));
    assert_eq!(stdout_str(&g2).trim(), "kitaplarımızdan");

    let g3 = run_cli(&["generate", "git", "Verb", "Prog1,A1sg", "--format", "json"]);
    assert_eq!(g3.status.code(), Some(0));
    let arr = parse_json(&stdout_str(&g3));
    let items: Vec<&str> = arr
        .as_array()
        .expect("json array")
        .iter()
        .filter_map(JsonVal::as_str)
        .collect();
    assert_eq!(items, vec!["gidiyorum"]);

    // Generic Pronoun support
    let g_pron = run_cli(&["generate", "ben", "Pronoun", "Dat"]);
    assert_eq!(g_pron.status.code(), Some(0));
    assert_eq!(stdout_str(&g_pron).trim(), "bana");

    // Unknown root -> exit code 1
    let bad_root = run_cli(&["generate", "olmayankokxyz", "Noun", "Loc"]);
    assert_eq!(bad_root.status.code(), Some(1));
    assert!(stderr_str(&bad_root).contains("error:"));

    // Invalid morpheme sequence -> exit code 1
    let bad_seq = run_cli(&["generate", "kitap", "Noun", "Prog1"]);
    assert_eq!(bad_seq.status.code(), Some(1));
    assert!(stderr_str(&bad_seq).contains("Prog1"));
}

// ---------------------------------------------------------------------------
// 5. attach (numerals, abbreviations, apostrophe policy, --pos, json, error).
// ---------------------------------------------------------------------------

#[test]
fn attach_suffixes_policies_and_errors() {
    let a1 = run_cli(&["attach", "1923", "Loc"]);
    assert_eq!(a1.status.code(), Some(0));
    assert_eq!(stdout_str(&a1).trim(), "1923'te");

    let a2 = run_cli(&["attach", "TBMM", "Dat"]);
    assert_eq!(a2.status.code(), Some(0));
    assert_eq!(stdout_str(&a2).trim(), "TBMM'ye");

    let a3 = run_cli(&["attach", "Ankara", "da", "--apostrophe", "never"]);
    assert_eq!(a3.status.code(), Some(0));
    assert_eq!(stdout_str(&a3).trim(), "Ankarada");

    let a4 = run_cli(&["attach", "ev", "da", "--apostrophe", "always"]);
    assert_eq!(a4.status.code(), Some(0));
    assert_eq!(stdout_str(&a4).trim(), "ev'de");

    let a5 = run_cli(&[
        "attach",
        "Van",
        "Dat",
        "--pos",
        "ProperNoun",
        "--format",
        "json",
    ]);
    assert_eq!(a5.status.code(), Some(0));
    let doc = parse_json(&stdout_str(&a5));
    assert_eq!(
        doc.as_obj_get("word").and_then(JsonVal::as_str),
        Some("Van")
    );
    assert_eq!(
        doc.as_obj_get("result").and_then(JsonVal::as_str),
        Some("Van'a")
    );

    // Unknown suffix spec -> exit code 1
    let bad = run_cli(&["attach", "ev", "bilinmeyen_ek"]);
    assert_eq!(bad.status.code(), Some(1));
    assert!(stderr_str(&bad).contains("error:"));
}

// ---------------------------------------------------------------------------
// 6. restore (positional, JSON, stdin streaming, informal mode).
// ---------------------------------------------------------------------------

#[test]
fn restore_diacritics_positional_json_and_stdin() {
    let r1 = run_cli(&[
        "restore",
        "Ogrencilerimiz sirketin e-postasina kisa yanit yazdi.",
    ]);
    assert_eq!(r1.status.code(), Some(0));
    assert_eq!(
        stdout_str(&r1).trim(),
        "Öğrencilerimiz şirketin e-postasına kısa yanıt yazdı."
    );

    let r_json = run_cli(&["restore", "--format", "json", "Yeni urun cok begenildi."]);
    assert_eq!(r_json.status.code(), Some(0));
    let doc = parse_json(&stdout_str(&r_json));
    assert_eq!(
        doc.as_obj_get("restored").and_then(JsonVal::as_str),
        Some("Yeni ürün çok beğenildi.")
    );

    let r_stdin = run_cli_stdin(&["restore"], "Turkiye'den\nyeni gozluk aldi.\n");
    assert_eq!(r_stdin.status.code(), Some(0));
    assert_eq!(stdout_str(&r_stdin), "Türkiye'den\nyeni gözlük aldı.\n");
}

// ---------------------------------------------------------------------------
// 7. suggest (--max, text, tsv, json, stdin streaming).
// ---------------------------------------------------------------------------

#[test]
fn suggest_spellings_formats_max_and_stdin() {
    let s_json = run_cli(&["suggest", "--max", "3", "--format", "json", "kitpa"]);
    assert_eq!(s_json.status.code(), Some(0));
    let arr = parse_json(&stdout_str(&s_json));
    let items = arr.as_array().expect("json array");
    assert!(!items.is_empty() && items.len() <= 3);
    assert_eq!(
        items[0].as_obj_get("word").and_then(JsonVal::as_str),
        Some("kitap"),
        "expected 'kitap' as top suggestion for 'kitpa': {items:?}"
    );
    for item in items {
        let dist = item
            .as_obj_get("distance")
            .and_then(JsonVal::as_num)
            .expect("numeric distance");
        assert!((0.0..=2.0).contains(&dist));
    }

    let s_tsv = run_cli(&["suggest", "--max", "2", "--format", "tsv", "gozluk"]);
    assert_eq!(s_tsv.status.code(), Some(0));
    let tsv_out = stdout_str(&s_tsv);
    let rows: Vec<Vec<&str>> = tsv_out.lines().map(|l| l.split('\t').collect()).collect();
    assert!(!rows.is_empty() && rows.len() <= 2);
    assert_eq!(rows[0].len(), 2);
    assert_eq!(rows[0][0], "gözlük");

    let s_stdin = run_cli_stdin(
        &["suggest", "--max", "1", "--format", "json"],
        "gozluk\nkitap\n",
    );
    assert_eq!(s_stdin.status.code(), Some(0));
    let stdin_out = stdout_str(&s_stdin);
    let lines: Vec<&str> = stdin_out.lines().collect();
    assert_eq!(lines.len(), 2);
    let first = parse_json(lines[0]);
    assert_eq!(
        first.as_array().expect("arr")[0]
            .as_obj_get("word")
            .and_then(JsonVal::as_str),
        Some("gözlük")
    );
    let second = parse_json(lines[1]);
    assert_eq!(
        second.as_array().expect("arr")[0]
            .as_obj_get("word")
            .and_then(JsonVal::as_str),
        Some("kitap")
    );
    assert_eq!(
        second.as_array().expect("arr")[0]
            .as_obj_get("distance")
            .and_then(JsonVal::as_num),
        Some(0.0)
    );
}

// ---------------------------------------------------------------------------
// 8. inspect (valid KKL1 full/slim, valid KKM1 secim/secim_slim/lemma/upos, corrupt errors).
// ---------------------------------------------------------------------------

#[test]
fn inspect_valid_kkl1_and_kkm1_artifacts() {
    let dd = core_data_dir();
    let ud_dd = ud_data_dir();

    // KKL1 full lexicon
    let kkl_full = run_cli(&[
        "inspect",
        dd.join("lexicon.kkl1").to_str().expect("utf8 path"),
        "--format",
        "json",
    ]);
    assert_eq!(
        kkl_full.status.code(),
        Some(0),
        "stderr: {}",
        stderr_str(&kkl_full)
    );
    let doc = parse_json(&stdout_str(&kkl_full));
    assert_eq!(
        doc.as_obj_get("format").and_then(JsonVal::as_str),
        Some("KKL1")
    );
    assert_eq!(
        doc.as_obj_get("version").and_then(JsonVal::as_num),
        Some(2.0)
    );
    assert_eq!(
        doc.as_obj_get("crc32_valid").and_then(JsonVal::as_bool),
        Some(true)
    );
    assert_eq!(
        doc.as_obj_get("includes_corpus_proper")
            .and_then(JsonVal::as_bool),
        Some(true)
    );
    assert!(
        doc.as_obj_get("root_count")
            .and_then(JsonVal::as_num)
            .expect("roots")
            > 40_000.0
    );
    assert!(
        doc.as_obj_get("extra_attr_count")
            .and_then(JsonVal::as_num)
            .expect("extra_attr_count")
            >= 400.0
    );
    assert_eq!(
        doc.as_obj_get("multi_pron_count").and_then(JsonVal::as_num),
        Some(75.0)
    );

    // KKL2 full lexicon (text format)
    let kkl_full_txt = run_cli(&[
        "inspect",
        dd.join("lexicon.kkl1").to_str().expect("utf8 path"),
    ]);
    assert_eq!(
        kkl_full_txt.status.code(),
        Some(0),
        "stderr: {}",
        stderr_str(&kkl_full_txt)
    );
    let full_txt = stdout_str(&kkl_full_txt);
    assert!(full_txt.contains("version: 2"), "{full_txt}");
    assert!(full_txt.contains("extra_attr_count: 410"), "{full_txt}");
    assert!(full_txt.contains("multi_pron_count: 75"), "{full_txt}");

    // KKL2 full lexicon (tsv format)
    let kkl_full_tsv = run_cli(&[
        "inspect",
        dd.join("lexicon.kkl1").to_str().expect("utf8 path"),
        "--format",
        "tsv",
    ]);
    assert_eq!(
        kkl_full_tsv.status.code(),
        Some(0),
        "stderr: {}",
        stderr_str(&kkl_full_tsv)
    );
    let full_tsv = stdout_str(&kkl_full_tsv);
    let mut tsv_kv = std::collections::HashMap::new();
    for line in full_tsv.lines() {
        let cols: Vec<&str> = line.split('\t').collect();
        assert_eq!(cols.len(), 2, "expected 2 TSV columns in inspect: {line:?}");
        tsv_kv.insert(cols[0], cols[1]);
    }
    assert_eq!(tsv_kv.get("format"), Some(&"KKL1"));
    assert_eq!(tsv_kv.get("version"), Some(&"2"));
    assert_eq!(tsv_kv.get("extra_attr_count"), Some(&"410"));
    assert_eq!(tsv_kv.get("multi_pron_count"), Some(&"75"));

    // KKL1 slim lexicon (text format)
    let kkl_slim = run_cli(&[
        "inspect",
        dd.join("lexicon_slim.kkl1").to_str().expect("utf8 path"),
    ]);
    assert_eq!(
        kkl_slim.status.code(),
        Some(0),
        "stderr: {}",
        stderr_str(&kkl_slim)
    );
    let slim_txt = stdout_str(&kkl_slim);
    assert!(slim_txt.contains("format: KKL1"), "{slim_txt}");
    assert!(slim_txt.contains("0x0000"), "{slim_txt}");
    assert!(slim_txt.contains("(ok)"), "{slim_txt}");

    // KKM1 analysis (full)
    let secim = run_cli(&[
        "inspect",
        dd.join("secim.kkm1").to_str().expect("utf8 path"),
        "--format",
        "json",
    ]);
    assert_eq!(
        secim.status.code(),
        Some(0),
        "stderr: {}",
        stderr_str(&secim)
    );
    let sdoc = parse_json(&stdout_str(&secim));
    assert_eq!(
        sdoc.as_obj_get("format").and_then(JsonVal::as_str),
        Some("KKM1")
    );
    assert_eq!(
        sdoc.as_obj_get("model_kind").and_then(JsonVal::as_str),
        Some("analysis")
    );
    assert_eq!(
        sdoc.as_obj_get("crc32_valid").and_then(JsonVal::as_bool),
        Some(true)
    );
    assert_eq!(
        sdoc.as_obj_get("schema_valid").and_then(JsonVal::as_bool),
        Some(true)
    );
    assert!(
        sdoc.as_obj_get("entry_count")
            .and_then(JsonVal::as_num)
            .expect("entries")
            > 0.0
    );

    // KKM1 analysis (slim) — intentionally checks entry_count > 0, header, and CRC32 (not fixed count)
    let secim_slim = run_cli(&[
        "inspect",
        dd.join("secim_slim.kkm1").to_str().expect("utf8 path"),
        "--format",
        "json",
    ]);
    assert_eq!(
        secim_slim.status.code(),
        Some(0),
        "stderr: {}",
        stderr_str(&secim_slim)
    );
    let ssdoc = parse_json(&stdout_str(&secim_slim));
    assert_eq!(
        ssdoc.as_obj_get("format").and_then(JsonVal::as_str),
        Some("KKM1")
    );
    assert_eq!(
        ssdoc.as_obj_get("model_kind").and_then(JsonVal::as_str),
        Some("analysis")
    );
    assert_eq!(
        ssdoc.as_obj_get("version").and_then(JsonVal::as_num),
        Some(1.0)
    );
    assert_eq!(
        ssdoc.as_obj_get("crc32_valid").and_then(JsonVal::as_bool),
        Some(true)
    );
    assert_eq!(
        ssdoc.as_obj_get("schema_valid").and_then(JsonVal::as_bool),
        Some(true)
    );
    assert!(
        ssdoc
            .as_obj_get("entry_count")
            .and_then(JsonVal::as_num)
            .expect("entries")
            > 0.0
    );

    // KKM1 lemma
    let lemma = run_cli(&[
        "inspect",
        ud_dd.join("lemma.kkm1").to_str().expect("utf8 path"),
        "--format",
        "json",
    ]);
    assert_eq!(
        lemma.status.code(),
        Some(0),
        "stderr: {}",
        stderr_str(&lemma)
    );
    let ldoc = parse_json(&stdout_str(&lemma));
    assert_eq!(
        ldoc.as_obj_get("model_kind").and_then(JsonVal::as_str),
        Some("lemma")
    );
    assert_eq!(
        ldoc.as_obj_get("crc32_valid").and_then(JsonVal::as_bool),
        Some(true)
    );
    assert!(
        ldoc.as_obj_get("entry_count")
            .and_then(JsonVal::as_num)
            .expect("entries")
            > 0.0
    );

    // KKM1 upos
    let upos = run_cli(&[
        "inspect",
        ud_dd.join("upos.kkm1").to_str().expect("utf8 path"),
        "--format",
        "json",
    ]);
    assert_eq!(upos.status.code(), Some(0), "stderr: {}", stderr_str(&upos));
    let udoc = parse_json(&stdout_str(&upos));
    assert_eq!(
        udoc.as_obj_get("model_kind").and_then(JsonVal::as_str),
        Some("upos")
    );
    assert_eq!(
        udoc.as_obj_get("num_tags").and_then(JsonVal::as_num),
        Some(17.0)
    );
    assert!(
        udoc.as_obj_get("posting_count")
            .and_then(JsonVal::as_num)
            .expect("postings")
            > 0.0
    );
}

#[test]
fn inspect_rejects_corrupt_truncated_bad_magic_and_missing_files() {
    let dd = core_data_dir();

    // Missing file -> exit 1
    let missing = run_cli(&["inspect", "/nonexistent/path/to/missing.kkl1"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(stderr_str(&missing).contains("I/O error"));

    // Invalid magic -> exit 1
    let bad_magic = TempFileGuard::new("bad_magic.bin", b"NOPE1234567890");
    let out = run_cli(&["inspect", bad_magic.path().to_str().expect("utf8")]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr_str(&out).contains("invalid binary magic"));

    // Legacy KKL1 v1 header -> exit 1 (unsupported version)
    let v1_kkl = TempFileGuard::new("v1.kkl1", b"KKL1\x01\x00\x01\x00");
    let out = run_cli(&["inspect", v1_kkl.path().to_str().expect("utf8")]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr_str(&out).contains("unsupported KKL1 format version 1 (supported: 2)"),
        "unexpected stderr: {}",
        stderr_str(&out)
    );

    // Truncated KKL2 (version 2) -> exit 1
    let trunc_kkl = TempFileGuard::new("trunc.kkl1", b"KKL1\x02\x00\x01\x00");
    let out = run_cli(&["inspect", trunc_kkl.path().to_str().expect("utf8")]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr_str(&out).contains("truncated KKL1"),
        "unexpected stderr: {}",
        stderr_str(&out)
    );

    // Corrupt CRC-32 in KKM1 -> exit 1
    let mut corrupt_kkm = fs::read(dd.join("secim_slim.kkm1")).expect("read secim_slim.kkm1");
    let last = corrupt_kkm.len() - 1;
    corrupt_kkm[last] ^= 0xFF;
    let corrupt_file = TempFileGuard::new("corrupt.kkm1", &corrupt_kkm);
    let out = run_cli(&["inspect", corrupt_file.path().to_str().expect("utf8")]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr_str(&out).contains("corrupt KKM1 checksum"),
        "unexpected stderr: {}",
        stderr_str(&out)
    );
}

// ---------------------------------------------------------------------------
// Custom --dict overlay (single, repeatable, and malformed dictionary error).
// ---------------------------------------------------------------------------

#[test]
fn custom_dict_overlay_and_error_handling() {
    let dict1 = TempFileGuard::new("d1.dict", b"Solva [P:Prop]\n");
    let dict2 = TempFileGuard::new(
        "d2.dict",
        b"\xc3\xa7\xc3\xb6r\xc3\xa7ilok [P:Noun; A:Voicing]\n",
    );

    let out = run_cli(&[
        "analyze",
        "--word",
        "--format",
        "json",
        "--dict",
        dict1.path().to_str().expect("utf8"),
        "Solva'dan",
    ]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_str(&out));
    let doc = parse_json(&stdout_str(&out));
    let parses = doc
        .as_obj_get("analyses")
        .and_then(JsonVal::as_array)
        .expect("analyses");
    assert!(
        parses.iter().any(|p| {
            p.as_obj_get("root").and_then(JsonVal::as_str) == Some("solva")
                && p.as_obj_get("pos").and_then(JsonVal::as_str) == Some("ProperNoun")
        }),
        "expected Solva ProperNoun parse: {parses:?}"
    );

    // Repeatable --dict with generate
    let generated = run_cli(&[
        "generate",
        "çörçilok",
        "Noun",
        "Acc",
        "--dict",
        dict1.path().to_str().expect("utf8"),
        "--dict",
        dict2.path().to_str().expect("utf8"),
    ]);
    assert_eq!(
        generated.status.code(),
        Some(0),
        "stderr: {}",
        stderr_str(&generated)
    );
    assert_eq!(stdout_str(&generated).trim(), "çörçiloğu");

    // Malformed .dict -> exit code 1
    let bad_dict = TempFileGuard::new("bad.dict", b"[P:Prop]\n");
    let bad_out = run_cli(&[
        "stem",
        "--dict",
        bad_dict.path().to_str().expect("utf8"),
        "kitaplar",
    ]);
    assert_eq!(bad_out.status.code(), Some(1));
    assert!(stderr_str(&bad_out).contains("invalid dictionary"));
}

// ---------------------------------------------------------------------------
// BrokenPipe handling (exits cleanly with code 0 and zero panic on stderr).
// ---------------------------------------------------------------------------

#[test]
fn broken_pipe_exits_cleanly_without_panic() {
    let mut child = Command::new(kokek_bin())
        .args(["stem"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn kokek stem");

    // Immediately close stdout to induce EPIPE as soon as kokek flushes output.
    drop(child.stdout.take());

    if let Some(mut stdin) = child.stdin.take() {
        let payload = "kitaplarımızdan gözlükler kulaklığım önemlidir\n".repeat(4_000);
        // Ignore BrokenPipe on writing stdin if child already exited cleanly.
        let _ = stdin.write_all(payload.as_bytes());
    }

    let out = child.wait_with_output().expect("wait child");
    assert_eq!(
        out.status.code(),
        Some(0),
        "BrokenPipe must exit 0, got {:?}; stderr={}",
        out.status.code(),
        stderr_str(&out)
    );
    assert!(
        stderr_str(&out).is_empty(),
        "BrokenPipe must not print panic/errors to stderr: {}",
        stderr_str(&out)
    );
}

#[test]
fn analyze_rejects_style_with_format_conllu() {
    let out = run_cli(&[
        "analyze", "--format", "conllu", "--style", "oflazer", "Evdeki.",
    ]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr_str(&out).contains("--style"),
        "expected --style conflict message, got: {}",
        stderr_str(&out)
    );
}

// ---------------------------------------------------------------------------
// 9. v0.5 Normalization subcommands (deasciify, normalize, spell) & KKN1 inspect.
// ---------------------------------------------------------------------------

#[test]
fn help_lists_v05_norm_subcommands_and_topics() {
    let help = run_cli(&["--help"]);
    assert_eq!(help.status.code(), Some(0));
    let help_out = stdout_str(&help);
    for cmd in ["deasciify", "normalize", "spell", "KKN1"] {
        assert!(help_out.contains(cmd), "help missing {cmd}: {help_out}");
    }

    for (topic, needle) in [
        ("deasciify", "kokek deasciify"),
        ("normalize", "kokek normalize"),
        ("spell", "kokek spell"),
        ("inspect", "KKN1"),
    ] {
        let h1 = run_cli(&[topic, "--help"]);
        assert_eq!(h1.status.code(), Some(0), "stderr: {}", stderr_str(&h1));
        assert!(
            stdout_str(&h1).contains(needle),
            "{topic} --help missing {needle}: {}",
            stdout_str(&h1)
        );
        let h2 = run_cli(&["help", topic]);
        assert_eq!(h2.status.code(), Some(0), "stderr: {}", stderr_str(&h2));
        assert_eq!(stdout_str(&h1), stdout_str(&h2));
    }
}

#[cfg(feature = "norm")]
#[test]
fn deasciify_text_json_circumflex_known_only_model_and_stdin() {
    let model_path = norm_data_dir().join("norm.kkn1");
    let model_str = model_path.to_str().expect("utf8 path");

    // Basic text output
    let t = run_cli(&["deasciify", "iyi aksamlar, yeni gozluk aldim."]);
    assert_eq!(t.status.code(), Some(0), "stderr: {}", stderr_str(&t));
    assert_eq!(stdout_str(&t).trim(), "iyi akşamlar, yeni gözlük aldım.");

    // JSON output
    let j = run_cli(&["deasciify", "-f", "json", "iyi aksamlar"]);
    assert_eq!(j.status.code(), Some(0), "stderr: {}", stderr_str(&j));
    let jdoc = parse_json(&stdout_str(&j));
    assert_eq!(
        jdoc.as_obj_get("input").and_then(JsonVal::as_str),
        Some("iyi aksamlar")
    );
    assert_eq!(
        jdoc.as_obj_get("text").and_then(JsonVal::as_str),
        Some("iyi akşamlar")
    );

    // --circumflex preserve / restore / strip
    let c_pres = run_cli(&["deasciify", "--circumflex", "preserve", "hikâye rüzgâr"]);
    assert_eq!(c_pres.status.code(), Some(0));
    assert_eq!(stdout_str(&c_pres).trim(), "hikâye rüzgâr");

    let c_rest = run_cli(&["deasciify", "--circumflex", "restore", "hikaye ruzgar"]);
    assert_eq!(c_rest.status.code(), Some(0));
    assert_eq!(stdout_str(&c_rest).trim(), "hikâye rüzgâr");

    let c_strip = run_cli(&["deasciify", "--circumflex=strip", "hikâye rüzgâr"]);
    assert_eq!(c_strip.status.code(), Some(0));
    assert_eq!(stdout_str(&c_strip).trim(), "hikaye rüzgar");

    // --known-only disables S2 OOV char-harmony recovery
    let known = run_cli(&["deasciify", "--known-only", "panpisler"]);
    assert_eq!(known.status.code(), Some(0));
    assert_eq!(stdout_str(&known).trim(), "panpisler");

    // Custom --model path (valid & missing)
    let m_ok = run_cli(&["deasciify", "--model", model_str, "iyi aksamlar"]);
    assert_eq!(m_ok.status.code(), Some(0), "stderr: {}", stderr_str(&m_ok));
    assert_eq!(stdout_str(&m_ok).trim(), "iyi akşamlar");

    let m_bad = run_cli(&[
        "deasciify",
        "--model",
        "/nonexistent/path/model.kkn1",
        "iyi aksamlar",
    ]);
    assert_eq!(m_bad.status.code(), Some(1));
    assert!(stderr_str(&m_bad).contains("error:"));

    // Stdin streaming (text & NDJSON)
    let s_txt = run_cli_stdin(&["deasciify"], "iyi aksamlar\nyeni gozluk aldim.\n");
    assert_eq!(s_txt.status.code(), Some(0));
    assert_eq!(stdout_str(&s_txt), "iyi akşamlar\nyeni gözlük aldım.\n");

    let s_json = run_cli_stdin(
        &["deasciify", "-f", "json", "-"],
        "iyi aksamlar\nyeni gozluk\n",
    );
    assert_eq!(s_json.status.code(), Some(0));
    let s_json_out = stdout_str(&s_json);
    let lines: Vec<&str> = s_json_out.lines().collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(
        parse_json(lines[0])
            .as_obj_get("text")
            .and_then(JsonVal::as_str),
        Some("iyi akşamlar")
    );
    assert_eq!(
        parse_json(lines[1])
            .as_obj_get("text")
            .and_then(JsonVal::as_str),
        Some("yeni gözlük")
    );

    // Usage errors -> exit code 2
    for bad in [
        &["deasciify", "--circumflex", "bogus", "kitap"][..],
        &["deasciify", "--format", "tsv", "kitap"][..],
        &["deasciify", "--known-only=yes", "kitap"][..],
        &["deasciify", "--model"][..],
    ] {
        let out = run_cli(bad);
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit code 2 for {bad:?}, got {:?}; stderr={}",
            out.status.code(),
            stderr_str(&out)
        );
    }
}

#[cfg(feature = "norm")]
#[test]
fn normalize_text_json_edits_toggles_model_and_stdin() {
    let model_path = norm_data_dir().join("norm.kkn1");
    let model_str = model_path.to_str().expect("utf8 path");

    // The slim lexicon does not carry the proper noun `İsmail`, so a slim build leaves the token
    // as typed; every other rewrite in the sentence is identical.
    let (expected, min_edits) = if cfg!(feature = "slim") {
        ("iyi akşamlar ismail tabii ki Ümraniye'de", 3)
    } else {
        ("iyi akşamlar İsmail tabii ki Ümraniye'de", 4)
    };

    // Text output
    let t = run_cli(&["normalize", "iyi aksamlar ismail tabiki umraniyede"]);
    assert_eq!(t.status.code(), Some(0), "stderr: {}", stderr_str(&t));
    assert_eq!(stdout_str(&t).trim(), expected);

    // JSON output: {text, edits[]} non-identity schema with exact UTF-8 byte offsets
    let input = "iyi aksamlar ismail tabiki umraniyede";
    let j = run_cli(&["normalize", "-f", "json", input]);
    assert_eq!(j.status.code(), Some(0), "stderr: {}", stderr_str(&j));
    let jdoc = parse_json(&stdout_str(&j));
    assert_eq!(
        jdoc.as_obj_get("text").and_then(JsonVal::as_str),
        Some(expected)
    );
    let edits = jdoc
        .as_obj_get("edits")
        .and_then(JsonVal::as_array)
        .expect("edits array");
    assert!(
        edits.len() >= min_edits,
        "expected >= {min_edits} edits for {input:?}, got {edits:?}"
    );
    let mut prev_end = 0usize;
    let mut ops = Vec::new();
    for edit in edits {
        let start = edit
            .as_obj_get("source_start")
            .and_then(JsonVal::as_num)
            .expect("source_start") as usize;
        let end = edit
            .as_obj_get("source_end")
            .and_then(JsonVal::as_num)
            .expect("source_end") as usize;
        let src = edit
            .as_obj_get("source")
            .and_then(JsonVal::as_str)
            .expect("source");
        let tgt = edit
            .as_obj_get("target")
            .and_then(JsonVal::as_str)
            .expect("target");
        let op = edit.as_obj_get("op").and_then(JsonVal::as_str).expect("op");
        assert!(start >= prev_end, "edits must be ordered non-overlapping");
        assert!(start < end && end <= input.len(), "valid byte span");
        assert_eq!(&input[start..end], src, "exact source slice");
        assert_ne!(src, tgt, "edits must be strictly non-identity");
        prev_end = end;
        ops.push(op);
    }
    assert!(ops.contains(&"Deascii"), "missing Deascii in {ops:?}");
    if !cfg!(feature = "slim") {
        assert!(
            ops.contains(&"ProperCasing"),
            "missing ProperCasing in {ops:?}"
        );
    }
    assert!(ops.contains(&"Split"), "missing Split in {ops:?}");
    assert!(ops.contains(&"Apostrophe"), "missing Apostrophe in {ops:?}");

    // Identity input yields empty edits[]
    let id = run_cli(&["normalize", "-f", "json", "kitap"]);
    assert_eq!(id.status.code(), Some(0));
    let id_doc = parse_json(&stdout_str(&id));
    assert_eq!(
        id_doc.as_obj_get("text").and_then(JsonVal::as_str),
        Some("kitap")
    );
    assert_eq!(
        id_doc
            .as_obj_get("edits")
            .and_then(JsonVal::as_array)
            .map(<[JsonVal]>::len),
        Some(0)
    );

    // Toggle flags
    let no_casing = run_cli(&["normalize", "--no-casing", "ismail"]);
    assert_eq!(no_casing.status.code(), Some(0));
    assert_eq!(stdout_str(&no_casing).trim(), "ismail");

    let no_apos = run_cli(&["normalize", "--no-apostrophe", "umraniyede"]);
    assert_eq!(no_apos.status.code(), Some(0));
    assert!(
        !stdout_str(&no_apos).contains('\''),
        "expected no apostrophe: {}",
        stdout_str(&no_apos)
    );

    let no_split = run_cli(&["normalize", "--no-split", "tabiki"]);
    assert_eq!(no_split.status.code(), Some(0));
    assert_ne!(stdout_str(&no_split).trim(), "tabii ki");

    let inf_on = run_cli(&["normalize", "çooook"]);
    assert_eq!(inf_on.status.code(), Some(0));
    assert_eq!(stdout_str(&inf_on).trim(), "çok");

    let no_inf = run_cli(&["normalize", "--no-informal", "çooook"]);
    assert_eq!(no_inf.status.code(), Some(0));
    assert_eq!(stdout_str(&no_inf).trim(), "çooook");

    let no_inf_no_typo = run_cli(&["normalize", "--no-informal", "--no-typos", "geliyom"]);
    assert_eq!(no_inf_no_typo.status.code(), Some(0));
    assert_eq!(stdout_str(&no_inf_no_typo).trim(), "geliyom");

    let no_typos = run_cli(&["normalize", "--no-typos", "ktiap"]);
    assert_eq!(no_typos.status.code(), Some(0));
    assert_eq!(stdout_str(&no_typos).trim(), "ktiap");

    // --model valid & corrupt
    let m_ok = run_cli(&["normalize", "--model", model_str, "tabiki"]);
    assert_eq!(m_ok.status.code(), Some(0));
    assert_eq!(stdout_str(&m_ok).trim(), "tabii ki");

    let corrupt = TempFileGuard::new("corrupt_norm.kkn1", b"KKN1\x01\x00\x00\x00");
    let m_corrupt = run_cli(&[
        "normalize",
        "--model",
        corrupt.path().to_str().expect("utf8"),
        "tabiki",
    ]);
    assert_eq!(m_corrupt.status.code(), Some(1));
    assert!(stderr_str(&m_corrupt).contains("error:"));

    // Stdin streaming (text & NDJSON)
    let s_json = run_cli_stdin(&["normalize", "-f", "json"], "iyi aksamlar\ntabiki\n");
    assert_eq!(s_json.status.code(), Some(0));
    let s_json_out = stdout_str(&s_json);
    let lines: Vec<&str> = s_json_out.lines().collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(
        parse_json(lines[0])
            .as_obj_get("text")
            .and_then(JsonVal::as_str),
        Some("iyi akşamlar")
    );
    assert_eq!(
        parse_json(lines[1])
            .as_obj_get("text")
            .and_then(JsonVal::as_str),
        Some("tabii ki")
    );

    // Usage errors -> exit code 2
    for bad in [
        &["normalize", "--format", "tsv", "tabiki"][..],
        &["normalize", "--no-casing=true", "ismail"][..],
        &["normalize", "--bogus", "tabiki"][..],
    ] {
        let out = run_cli(bad);
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit code 2 for {bad:?}, got {:?}; stderr={}",
            out.status.code(),
            stderr_str(&out)
        );
    }
}

#[cfg(feature = "norm")]
#[test]
fn spell_isolated_context_formats_model_and_stdin() {
    let model_path = norm_data_dir().join("norm.kkn1");
    let model_str = model_path.to_str().expect("utf8 path");

    // Isolated JSON
    let s_json = run_cli(&["spell", "-n", "3", "-f", "json", "ktiap"]);
    assert_eq!(
        s_json.status.code(),
        Some(0),
        "stderr: {}",
        stderr_str(&s_json)
    );
    let arr = parse_json(&stdout_str(&s_json));
    let items = arr.as_array().expect("json array");
    assert!(!items.is_empty() && items.len() <= 3);
    assert_eq!(
        items[0].as_obj_get("word").and_then(JsonVal::as_str),
        Some("kitap")
    );
    assert!(
        items[0]
            .as_obj_get("distance")
            .and_then(JsonVal::as_num)
            .is_some()
    );
    assert!(
        items[0]
            .as_obj_get("score")
            .and_then(JsonVal::as_num)
            .is_some()
    );

    // Isolated TSV (3 columns: word\tdistance\tscore)
    let s_tsv = run_cli(&["spell", "-n", "2", "-f", "tsv", "ktiap"]);
    assert_eq!(s_tsv.status.code(), Some(0));
    let s_tsv_out = stdout_str(&s_tsv);
    let rows: Vec<Vec<&str>> = s_tsv_out.lines().map(|l| l.split('\t').collect()).collect();
    assert!(!rows.is_empty() && rows.len() <= 2);
    assert_eq!(rows[0].len(), 3, "expected 3 TSV cols: {:?}", rows[0]);
    assert_eq!(rows[0][0], "kitap");

    // --context JSON: S1 bigram context upgrades real-word ASCII homograph "aksamlar" -> "akşamlar"
    // whereas isolated spell keeps valid "aksamlar" first.
    let iso_aksam = run_cli(&["spell", "-n", "3", "-f", "json", "aksamlar"]);
    assert_eq!(iso_aksam.status.code(), Some(0));
    assert_eq!(
        parse_json(&stdout_str(&iso_aksam)).as_array().expect("arr")[0]
            .as_obj_get("word")
            .and_then(JsonVal::as_str),
        Some("aksamlar")
    );

    let ctx_aksam = run_cli(&[
        "spell",
        "--context",
        "-n",
        "3",
        "-f",
        "json",
        "iyi aksamlar",
    ]);
    assert_eq!(
        ctx_aksam.status.code(),
        Some(0),
        "stderr: {}",
        stderr_str(&ctx_aksam)
    );
    let adoc = parse_json(&stdout_str(&ctx_aksam));
    let atoks = adoc
        .as_obj_get("tokens")
        .and_then(JsonVal::as_array)
        .expect("tokens array");
    assert_eq!(atoks.len(), 2);
    assert_eq!(
        atoks[1].as_obj_get("word").and_then(JsonVal::as_str),
        Some("aksamlar")
    );
    assert_eq!(
        atoks[1].as_obj_get("valid").and_then(JsonVal::as_bool),
        Some(true)
    );
    let asuggs = atoks[1]
        .as_obj_get("suggestions")
        .and_then(JsonVal::as_array)
        .expect("suggestions");
    assert_eq!(
        asuggs[0].as_obj_get("word").and_then(JsonVal::as_str),
        Some("akşamlar"),
        "expected 'akşamlar' in 'iyi aksamlar', got {asuggs:?}"
    );

    let ctx_kitap = run_cli(&[
        "spell",
        "--context",
        "-n",
        "3",
        "-f",
        "json",
        "ktiap okudum",
    ]);
    assert_eq!(ctx_kitap.status.code(), Some(0));
    let kdoc = parse_json(&stdout_str(&ctx_kitap));
    let ktoks = kdoc
        .as_obj_get("tokens")
        .and_then(JsonVal::as_array)
        .expect("tokens array");
    assert_eq!(
        ktoks[0].as_obj_get("valid").and_then(JsonVal::as_bool),
        Some(false)
    );
    let ksuggs = ktoks[0]
        .as_obj_get("suggestions")
        .and_then(JsonVal::as_array)
        .expect("suggestions");
    assert_eq!(
        ksuggs[0].as_obj_get("word").and_then(JsonVal::as_str),
        Some("kitap"),
        "expected 'kitap' in 'ktiap okudum', got {ksuggs:?}"
    );

    // --context TSV (5 columns: word\tvalid\tsuggestion\tdistance\tscore)
    let ctx_tsv = run_cli(&["spell", "--context", "-n", "2", "-f", "tsv", "ktiap okudum"]);
    assert_eq!(ctx_tsv.status.code(), Some(0));
    let ctx_tsv_out = stdout_str(&ctx_tsv);
    let ctx_rows: Vec<Vec<&str>> = ctx_tsv_out
        .lines()
        .map(|l| l.split('\t').collect())
        .collect();
    assert!(!ctx_rows.is_empty());
    for row in &ctx_rows {
        assert_eq!(row.len(), 5, "expected 5 TSV cols: {row:?}");
    }
    assert_eq!(ctx_rows[0][0], "ktiap");
    assert_eq!(ctx_rows[0][1], "false");
    assert_eq!(ctx_rows[0][2], "kitap");

    // --context text & --model & stdin streaming
    let ctx_txt = run_cli(&[
        "spell",
        "--context",
        "--model",
        model_str,
        "-n",
        "2",
        "iyi aksamlar",
    ]);
    assert_eq!(ctx_txt.status.code(), Some(0));
    let txt_out = stdout_str(&ctx_txt);
    assert!(txt_out.contains("aksamlar"), "{txt_out}");
    assert!(txt_out.contains("akşamlar"), "{txt_out}");

    let ctx_stdin = run_cli_stdin(
        &["spell", "--context", "-n", "1", "-f", "json"],
        "iyi aksamlar\nktiap okudum\n",
    );
    assert_eq!(ctx_stdin.status.code(), Some(0));
    let ctx_stdin_out = stdout_str(&ctx_stdin);
    let lines: Vec<&str> = ctx_stdin_out.lines().collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(
        parse_json(lines[0])
            .as_obj_get("tokens")
            .and_then(JsonVal::as_array)
            .expect("tokens")[1]
            .as_obj_get("suggestions")
            .and_then(JsonVal::as_array)
            .expect("suggestions")[0]
            .as_obj_get("word")
            .and_then(JsonVal::as_str),
        Some("akşamlar")
    );
    assert_eq!(
        parse_json(lines[1])
            .as_obj_get("tokens")
            .and_then(JsonVal::as_array)
            .expect("tokens")[0]
            .as_obj_get("suggestions")
            .and_then(JsonVal::as_array)
            .expect("suggestions")[0]
            .as_obj_get("word")
            .and_then(JsonVal::as_str),
        Some("kitap")
    );

    // Usage errors -> exit code 2
    for bad in [
        &["spell", "-n", "notanumber", "ktiap"][..],
        &["spell", "--context=yes", "litap ettim"][..],
        &["spell", "-f", "xml", "ktiap"][..],
    ] {
        let out = run_cli(bad);
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit code 2 for {bad:?}, got {:?}; stderr={}",
            out.status.code(),
            stderr_str(&out)
        );
    }
}

#[cfg(feature = "norm")]
#[test]
fn inspect_valid_and_corrupt_kkn1_artifacts() {
    let kkn1_path = norm_data_dir().join("norm.kkn1");
    let kkn1_str = kkn1_path.to_str().expect("utf8 path");

    // JSON format
    let j = run_cli(&["inspect", kkn1_str, "--format", "json"]);
    assert_eq!(j.status.code(), Some(0), "stderr: {}", stderr_str(&j));
    let doc = parse_json(&stdout_str(&j));
    assert_eq!(
        doc.as_obj_get("format").and_then(JsonVal::as_str),
        Some("KKN1")
    );
    assert_eq!(
        doc.as_obj_get("version").and_then(JsonVal::as_num),
        Some(1.0)
    );
    assert_eq!(
        doc.as_obj_get("crc32_valid").and_then(JsonVal::as_bool),
        Some(true)
    );
    assert_eq!(
        doc.as_obj_get("schema_valid").and_then(JsonVal::as_bool),
        Some(true)
    );
    for hex_key in [
        "flags",
        "char_schema_hash",
        "deasc_schema_hash",
        "norm_schema_hash",
        "crc32",
    ] {
        let v = doc
            .as_obj_get(hex_key)
            .and_then(JsonVal::as_str)
            .unwrap_or_else(|| panic!("missing {hex_key}"));
        assert!(v.starts_with("0x"), "{hex_key} not hex: {v}");
    }
    assert!(
        doc.as_obj_get("unigram_count")
            .and_then(JsonVal::as_num)
            .expect("unigram_count")
            > 0.0
    );
    assert!(
        doc.as_obj_get("bigram_count")
            .and_then(JsonVal::as_num)
            .expect("bigram_count")
            > 0.0
    );
    assert_eq!(
        doc.as_obj_get("section_count").and_then(JsonVal::as_num),
        Some(8.0)
    );
    let sections = doc
        .as_obj_get("sections")
        .and_then(JsonVal::as_array)
        .expect("sections array");
    assert_eq!(sections.len(), 8);
    assert_eq!(
        sections[0].as_obj_get("id").and_then(JsonVal::as_str),
        Some("S0")
    );
    assert_eq!(
        sections[7].as_obj_get("id").and_then(JsonVal::as_str),
        Some("S7")
    );
    for sec in sections {
        assert!(sec.as_obj_get("name").and_then(JsonVal::as_str).is_some());
        assert!(sec.as_obj_get("offset").and_then(JsonVal::as_num).is_some());
        assert!(sec.as_obj_get("bytes").and_then(JsonVal::as_num).is_some());
    }

    // Text format
    let t = run_cli(&["inspect", kkn1_str]);
    assert_eq!(t.status.code(), Some(0), "stderr: {}", stderr_str(&t));
    let txt = stdout_str(&t);
    for needle in [
        "format: KKN1",
        "version: 1",
        "flags:",
        "char_schema_hash:",
        "deasc_schema_hash:",
        "norm_schema_hash:",
        "crc32:",
        "(ok)",
        "unigrams:",
        "bigrams:",
        "S0 unigram:",
        "S7 norm_perceptron:",
    ] {
        assert!(
            txt.contains(needle),
            "text inspect missing {needle}:\n{txt}"
        );
    }

    // TSV format (2-column key\tvalue)
    let tsv = run_cli(&["inspect", kkn1_str, "--format", "tsv"]);
    assert_eq!(tsv.status.code(), Some(0), "stderr: {}", stderr_str(&tsv));
    let tsv_out = stdout_str(&tsv);
    let mut kv = std::collections::HashMap::new();
    for line in tsv_out.lines() {
        let cols: Vec<&str> = line.split('\t').collect();
        assert_eq!(cols.len(), 2, "expected 2 TSV columns: {line:?}");
        kv.insert(cols[0], cols[1]);
    }
    assert_eq!(kv.get("format"), Some(&"KKN1"));
    assert_eq!(kv.get("version"), Some(&"1"));
    assert_eq!(kv.get("crc32_valid"), Some(&"true"));
    assert_eq!(kv.get("section_count"), Some(&"8"));
    assert!(kv.contains_key("unigram_count"));
    assert!(kv.contains_key("bigram_count"));
    assert!(kv.contains_key("section_s0_unigram_bytes"));
    assert!(kv.contains_key("section_s7_norm_perceptron_bytes"));

    // Corrupt KKN1 (flipped last byte -> CRC-32 error, exit code 1)
    let mut corrupt = fs::read(&kkn1_path).expect("read norm.kkn1");
    let last = corrupt.len() - 1;
    corrupt[last] ^= 0xFF;
    let corrupt_file = TempFileGuard::new("corrupt.kkn1", &corrupt);
    let c_out = run_cli(&["inspect", corrupt_file.path().to_str().expect("utf8")]);
    assert_eq!(c_out.status.code(), Some(1));
    assert!(
        stderr_str(&c_out).contains("KKN1"),
        "expected KKN1 error in stderr: {}",
        stderr_str(&c_out)
    );

    // Truncated KKN1 -> exit code 1
    let trunc = TempFileGuard::new("trunc.kkn1", b"KKN1\x01\x00\x00\x00");
    let tr_out = run_cli(&["inspect", trunc.path().to_str().expect("utf8")]);
    assert_eq!(tr_out.status.code(), Some(1));
    assert!(
        stderr_str(&tr_out).contains("truncated KKN1"),
        "expected truncated KKN1 error: {}",
        stderr_str(&tr_out)
    );
}

#[cfg(feature = "norm")]
#[test]
fn broken_pipe_exits_cleanly_for_deasciify_and_normalize() {
    for subcmd in ["deasciify", "normalize"] {
        let mut child = Command::new(kokek_bin())
            .args([subcmd])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn kokek norm subcmd");

        drop(child.stdout.take());

        if let Some(mut stdin) = child.stdin.take() {
            let payload = "iyi aksamlar yeni gozluk aldim\n".repeat(1_000);
            let _ = stdin.write_all(payload.as_bytes());
        }

        let out = child.wait_with_output().expect("wait child");
        assert_eq!(
            out.status.code(),
            Some(0),
            "{subcmd} BrokenPipe must exit 0, got {:?}; stderr={}",
            out.status.code(),
            stderr_str(&out)
        );
        assert!(
            stderr_str(&out).is_empty(),
            "{subcmd} BrokenPipe must not print to stderr: {}",
            stderr_str(&out)
        );
    }
}

#[cfg(not(feature = "norm"))]
#[test]
fn no_norm_feature_exits_with_rebuild_hint_and_preserves_core_fallback() {
    let kkn1_path = norm_data_dir().join("norm.kkn1");
    let kkn1_str = kkn1_path.to_str().expect("utf8 path");

    // deasciify, normalize, inspect <kkn1>, spell --context, spell --model -> exit code 2 + "--features norm"
    for args in [
        &["deasciify", "iyi aksamlar"][..],
        &["normalize", "iyi aksamlar"][..],
        &["inspect", kkn1_str][..],
        &["spell", "--context", "litap ettim"][..],
        &["spell", "--model", kkn1_str, "ktiap"][..],
    ] {
        let out = run_cli(args);
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit code 2 without norm feature for {args:?}, got {:?}; stderr={}",
            out.status.code(),
            stderr_str(&out)
        );
        assert!(
            stderr_str(&out).contains("--features norm"),
            "expected '--features norm' hint for {args:?}, got: {}",
            stderr_str(&out)
        );
    }

    // spell falls back cleanly to kokek-core::suggest
    let sp_json = run_cli(&["spell", "-n", "3", "-f", "json", "kitpa"]);
    assert_eq!(
        sp_json.status.code(),
        Some(0),
        "stderr: {}",
        stderr_str(&sp_json)
    );
    let arr = parse_json(&stdout_str(&sp_json));
    let items = arr.as_array().expect("json array");
    assert!(!items.is_empty() && items.len() <= 3);
    assert_eq!(
        items[0].as_obj_get("word").and_then(JsonVal::as_str),
        Some("kitap")
    );

    let sp_tsv = run_cli(&["spell", "-n", "2", "-f", "tsv", "gozluk"]);
    assert_eq!(sp_tsv.status.code(), Some(0));
    let sp_tsv_out = stdout_str(&sp_tsv);
    let rows: Vec<Vec<&str>> = sp_tsv_out
        .lines()
        .map(|l| l.split('\t').collect())
        .collect();
    assert!(!rows.is_empty());
    assert_eq!(rows[0][0], "gözlük");

    // restore & suggest remain intact on kokek-core
    let rest = run_cli(&["restore", "Yeni gozluk aldi."]);
    assert_eq!(rest.status.code(), Some(0));
    assert_eq!(stdout_str(&rest).trim(), "Yeni gözlük aldı.");

    let sugg = run_cli(&["suggest", "--max", "3", "-f", "json", "kitpa"]);
    assert_eq!(sugg.status.code(), Some(0));
    let sdoc = parse_json(&stdout_str(&sugg));
    assert_eq!(
        sdoc.as_array().expect("arr")[0]
            .as_obj_get("word")
            .and_then(JsonVal::as_str),
        Some("kitap")
    );
}
