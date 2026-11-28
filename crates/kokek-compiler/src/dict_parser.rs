//! Faithful Zemberek `.dict` and `noktali-kisaltmalar.txt` parser matching `kokek-core`'s
//! `sozluk.rs` and `bolutleme.rs` rules bit-for-bit.

use std::collections::{BTreeSet, HashSet};

use crate::prefix::ascii_char;

// Canonical POS codes matching `kokek-core::secim::tur_no` (1..=19).
pub const POS_NOUN: u8 = 1;
pub const POS_PROPER_NOUN: u8 = 2;
pub const POS_ABBREVIATION: u8 = 3;
pub const POS_PRONOUN_PERSONAL: u8 = 4;
pub const POS_VERB: u8 = 5;
pub const POS_ADJECTIVE: u8 = 6;
pub const POS_NUMERAL: u8 = 7;
pub const POS_ADVERB: u8 = 8;
pub const POS_POSTPOSITION: u8 = 9;
pub const POS_QUESTION: u8 = 10;
pub const POS_CONJUNCTION: u8 = 11;
pub const POS_INTERJECTION: u8 = 12;
pub const POS_DETERMINER: u8 = 13;
pub const POS_DUPLICATOR: u8 = 14;
pub const POS_PRONOUN_DEMONSTRATIVE: u8 = 15;
pub const POS_PRONOUN_REFLEXIVE: u8 = 16;
pub const POS_PRONOUN_QUESTION: u8 = 17;
pub const POS_PRONOUN_QUANTIFIER: u8 = 18;
pub const POS_PRONOUN_OTHER: u8 = 19;

// `RootFlags` bit definitions (`u16`).
pub const FLAG_VOICING: u16 = 1 << 0;
pub const FLAG_LAST_VOWEL_DROP: u16 = 1 << 1;
pub const FLAG_DOUBLING: u16 = 1 << 2;
pub const FLAG_INVERSE_HARMONY: u16 = 1 << 3;
pub const FLAG_IMPLICIT_PLURAL: u16 = 1 << 4;
pub const FLAG_COMPOUND_P3SG: u16 = 1 << 5;
pub const FLAG_AORIST_A: u16 = 1 << 6;
pub const FLAG_AORIST_I: u16 = 1 << 7;
pub const FLAG_PROGRESSIVE_VOWEL_DROP: u16 = 1 << 8;
pub const FLAG_PASSIVE_IN: u16 = 1 << 9;
pub const FLAG_CAUSATIVE_T: u16 = 1 << 10;
pub const FLAG_TIME: u16 = 1 << 11;
pub const FLAG_HAS_HAM_DIFF: u16 = 1 << 12;
pub const FLAG_HAS_PRONUNCIATION: u16 = 1 << 13;
pub const FLAG_HAS_COMPOUND_ROOT: u16 = 1 << 14;
pub const FLAG_HAS_VOWEL_STEM: u16 = 1 << 15;

// `ExtRootFlags` sparse extended attribute bit definitions (`u16`, `KKL2` Section 16).
pub const EXT_VULGAR: u16 = 1 << 0;
pub const EXT_LOCALE_EN: u16 = 1 << 1;
pub const EXT_NO_QUOTE: u16 = 1 << 2;
pub const EXT_FAMILY_MEMBER: u16 = 1 << 3;
pub const EXT_NO_SUFFIX: u16 = 1 << 4;
pub const EXT_OPT_LAST_VOWEL_DROP: u16 = 1 << 5;
pub const EXT_NOUN_CONS_INSERT_N: u16 = 1 << 6;
pub const EXT_IMPLICIT_P1SG: u16 = 1 << 7;
pub const EXT_IMPLICIT_P2SG: u16 = 1 << 8;
pub const EXT_IMPLICIT_DATIVE: u16 = 1 << 9;
pub const EXT_RECIPROCAL: u16 = 1 << 10;
pub const EXT_NON_RECIPROCAL: u16 = 1 << 11;
pub const EXT_REFLEXIVE: u16 = 1 << 12;
pub const EXT_INFORMAL_ROOT: u16 = 1 << 13;
pub const EXT_VALID_MASK: u16 = (1 << 14) - 1;

// `VerbStemKind` codes (4 bits, 0..=9).
pub const VSTEM_NONE: u8 = 0;
pub const VSTEM_ROOT: u8 = 1;
pub const VSTEM_IYOR: u8 = 2;
pub const VSTEM_DROP_BASE: u8 = 3;
pub const VSTEM_DROP_MOD: u8 = 4;
pub const VSTEM_DE_YE: u8 = 5;
pub const VSTEM_DI_YI: u8 = 6;
pub const VSTEM_IMEK: u8 = 7;
pub const VSTEM_DEGIL: u8 = 8;
pub const VSTEM_NOUN_DROP: u8 = 9;

// `vowel_req` codes (2 bits, 0..=2).
pub const VOWEL_REQ_NONE: u8 = 0;
pub const VOWEL_REQ_CONSONANT: u8 = 1;
pub const VOWEL_REQ_VOWEL: u8 = 2;

/// Parsed dictionary root record (deduplication key matches `kokek-core::lexicon::Kok` `Eq`/`Hash`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ParsedRoot {
    pub kok: String,
    pub ham: String,
    /// Ordered phonetic pronunciations (primary first, then alternatives).
    pub okunuslar: Vec<String>,
    pub pos: u8,
    /// Low 12 bits (`0..=11`) set during parsing; high 4 bits (`12..=15`) set during encoding.
    pub flags: u16,
    /// Sparse extended lexical attribute bitset (`ExtRootFlags`, `KKL2` Section 16).
    pub ext_flags: u16,
    pub bilesik_kok: Option<String>,
}

/// Parsed `.dict` line carrying transient build metadata (`tr_stem` for `LocaleEn`, `ref_target`
/// for optional `LastVowelDrop` inference).
#[derive(Clone, Debug)]
pub struct ParsedDictLine {
    pub root: ParsedRoot,
    pub tr_stem: Option<String>,
    pub ref_target: Option<String>,
}

/// Generated surface stem belonging to a parsed root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedStem {
    pub surface: String,
    pub vowel_req: u8,
    pub modified_pronoun: bool,
    pub compound_stem: bool,
    pub verb_stem_kind: u8,
}

#[inline]
pub fn is_vowel(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'ı' | 'i' | 'o' | 'ö' | 'u' | 'ü')
}

#[inline]
fn is_stop_consonant(c: char) -> bool {
    matches!(c, 'ç' | 'k' | 'p' | 't')
}

/// Turkish lowercase preserving circumflexes (`I -> ı`, `İ -> i`).
pub fn turkish_lower(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'I' => 'ı',
            'İ' => 'i',
            c => c.to_lowercase().next().unwrap_or(c),
        })
        .collect()
}

/// English/ASCII lowercase used for `A:LocaleEn` dictionary entries (`I -> i`, `İ -> i`),
/// preserving lowercase Turkish characters such as `ı` inside explicit pronunciations.
pub fn english_lower(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'I' | 'İ' => 'i',
            c => c.to_lowercase().next().unwrap_or(c),
        })
        .collect()
}

/// Strips circumflexes (`â -> a`, `î -> i`, `û -> u`).
pub fn strip_circumflex(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'â' => 'a',
            'î' => 'i',
            'û' => 'u',
            c => c,
        })
        .collect()
}

/// Folds a lowercase Turkish string to ASCII (`ç→c, ğ→g, ı/î→i, ö→o, ş→s, ü/û→u, â→a`).
pub fn ascii_fold(s: &str) -> String {
    if s.bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    {
        return s.to_string();
    }
    turkish_lower(s).chars().map(ascii_char).collect()
}

/// Zemberek `TurkishSyllableExtractor.STRICT`.
fn is_syllabifiable(k: &str) -> bool {
    let h: Vec<char> = k.chars().collect();
    let u = |i: usize| is_vowel(h[i]);
    let mut end = h.len();
    while end > 0 {
        let n = if u(end - 1) {
            if end == 1 || u(end - 2) {
                1
            } else if end == 2 {
                2
            } else if !u(end - 3) && end == 3 {
                3
            } else {
                2
            }
        } else if end == 1 {
            return false;
        } else if u(end - 2) {
            if end == 2 || u(end - 3) {
                2
            } else if end == 3 || u(end - 4) {
                3
            } else if end == 4 {
                return false;
            } else {
                3
            }
        } else {
            return false;
        };
        end -= n;
    }
    true
}

/// Zemberek `PronunciationGuesser.guessForAbbreviation`.
fn guess_abbreviation_pronunciation(k: &str) -> String {
    let h: Vec<char> = k.chars().collect();
    let letter_by_letter =
        !is_syllabifiable(k) || h.len() < 3 || (!is_vowel(h[0]) && !is_vowel(h[1]));
    if !letter_by_letter {
        return k.replace('w', "v").replace('q', "k").replace('x', "ks");
    }
    h.iter()
        .enumerate()
        .map(|(i, &c)| match c {
            'k' if i == h.len() - 1 => "ka".to_string(),
            'b' => "be".to_string(),
            'c' => "ce".to_string(),
            'ç' => "çe".to_string(),
            'd' => "de".to_string(),
            'f' => "fe".to_string(),
            'g' => "ge".to_string(),
            'ğ' => "yumuşakge".to_string(),
            'h' => "he".to_string(),
            'j' => "je".to_string(),
            'k' => "ke".to_string(),
            'l' => "le".to_string(),
            'm' => "me".to_string(),
            'n' => "ne".to_string(),
            'p' => "pe".to_string(),
            'r' => "re".to_string(),
            's' => "se".to_string(),
            'ş' => "şe".to_string(),
            't' => "te".to_string(),
            'v' => "ve".to_string(),
            'y' => "ye".to_string(),
            'z' => "ze".to_string(),
            'w' => "dabılyu".to_string(),
            'q' => "kü".to_string(),
            'x' => "iks".to_string(),
            c => c.to_string(),
        })
        .collect()
}

fn parse_ext_flags(attrs: &[&str]) -> u16 {
    let mut ext = 0u16;
    for &attr in attrs {
        match attr {
            "Vulgar" => ext |= EXT_VULGAR,
            "LocaleEn" => ext |= EXT_LOCALE_EN,
            "NoQuote" => ext |= EXT_NO_QUOTE,
            "FamilyMember" => ext |= EXT_FAMILY_MEMBER,
            "NoSuffix" => ext |= EXT_NO_SUFFIX,
            "OptLastVowelDrop" => ext |= EXT_OPT_LAST_VOWEL_DROP,
            "NounConsInsert_n" => ext |= EXT_NOUN_CONS_INSERT_N,
            "ImplicitP1sg" => ext |= EXT_IMPLICIT_P1SG,
            "ImplicitP2sg" => ext |= EXT_IMPLICIT_P2SG,
            "ImplicitDative" => ext |= EXT_IMPLICIT_DATIVE,
            "Reciprocal" => ext |= EXT_RECIPROCAL,
            "NonReciprocal" => ext |= EXT_NON_RECIPROCAL,
            "Reflexive" => ext |= EXT_REFLEXIVE,
            "Informal" => ext |= EXT_INFORMAL_ROOT,
            _ => {}
        }
    }
    ext
}

/// Parses one Zemberek `.dict` line into a [`ParsedRoot`], mirroring `lexicon::satir` exactly.
pub fn parse_dict_line(line: &str) -> Option<ParsedRoot> {
    parse_dict_line_with_meta(line).map(|entry| entry.root)
}

/// Parses one Zemberek `.dict` line together with transient `LocaleEn` / `Ref:` metadata.
pub fn parse_dict_line_with_meta(line: &str) -> Option<ParsedDictLine> {
    let s = line.trim();
    if s.is_empty() || s.starts_with('#') {
        return None;
    }
    let (word, meta) = match s.find('[') {
        Some(i) => (s[..i].trim(), s[i + 1..].trim_end_matches(']')),
        None => (s, ""),
    };
    if word.contains(' ') || word.is_empty() {
        return None;
    }
    let mut pos_str = "";
    let mut sub_pos = "";
    let mut attrs: Vec<&str> = Vec::new();
    let mut raw_prons: Option<Vec<&str>> = None;
    let mut roots_attr: Option<String> = None;
    let mut ref_target: Option<String> = None;
    for part in meta.split(';') {
        let Some((k, v)) = part.split_once(':') else {
            continue;
        };
        let vals: Vec<&str> = v.split(',').map(str::trim).collect();
        match k.trim().to_ascii_lowercase().as_str() {
            "p" => {
                pos_str = vals.first().copied().unwrap_or("");
                sub_pos = vals.get(1).copied().unwrap_or("");
            }
            "a" => attrs = vals,
            "pr" => {
                let pr_vals: Vec<&str> = vals.into_iter().filter(|x| !x.is_empty()).collect();
                if !pr_vals.is_empty() {
                    raw_prons = Some(pr_vals);
                }
            }
            "roots" => roots_attr = Some(turkish_lower(v.trim()).replace('-', "")),
            "ref" => {
                let r = v.trim();
                if !r.is_empty() {
                    ref_target = Some(r.to_string());
                }
            }
            _ => {}
        }
    }
    let starts_upper = word.chars().next().is_some_and(char::is_uppercase);
    let pos = match (pos_str, sub_pos) {
        ("Pron", "Pers") => POS_PRONOUN_PERSONAL,
        ("Pron", "Demons") => POS_PRONOUN_DEMONSTRATIVE,
        ("Pron", "Ques") => POS_PRONOUN_QUESTION,
        ("Pron", "Reflex") => POS_PRONOUN_REFLEXIVE,
        ("Pron", "Quant") => POS_PRONOUN_QUANTIFIER,
        ("Pron", _) => POS_PRONOUN_OTHER,
        ("Noun", "Prop") | ("Prop", _) => POS_PROPER_NOUN,
        ("Noun", "Abbrv") | ("Abbrv", _) => POS_ABBREVIATION,
        ("Noun", _) => POS_NOUN,
        ("Adj", _) => POS_ADJECTIVE,
        ("Num", _) => POS_NUMERAL,
        ("Adv", _) => POS_ADVERB,
        ("Postp", _) => POS_POSTPOSITION,
        ("Ques", _) => POS_QUESTION,
        ("Conj", _) => POS_CONJUNCTION,
        ("Interj", _) => POS_INTERJECTION,
        ("Det", _) => POS_DETERMINER,
        ("Dup", _) => POS_DUPLICATOR,
        ("", _) if starts_upper => POS_PROPER_NOUN,
        ("Verb", _) => POS_VERB,
        ("", _) if word.ends_with("mak") || word.ends_with("mek") => POS_VERB,
        ("", _) => POS_NOUN,
        _ => return None,
    };

    let ext_flags = parse_ext_flags(&attrs);
    let locale_en = (ext_flags & EXT_LOCALE_EN) != 0;
    let lower_fn = if locale_en {
        english_lower
    } else {
        turkish_lower
    };

    let ham_raw: String = lower_fn(word)
        .chars()
        .filter(|&c| c != '-' && c != '\'' && c != '’')
        .collect();
    let ham = if pos == POS_VERB && (ham_raw.ends_with("mak") || ham_raw.ends_with("mek")) {
        ham_raw[..ham_raw.len() - 3].to_string()
    } else {
        ham_raw
    };
    let kok = strip_circumflex(&ham);
    if kok.is_empty() {
        return None;
    }

    let tr_stem = if locale_en {
        let tr_raw: String = turkish_lower(word)
            .chars()
            .filter(|&c| c != '-' && c != '\'' && c != '’')
            .collect();
        let tr_stripped = if pos == POS_VERB && (tr_raw.ends_with("mak") || tr_raw.ends_with("mek"))
        {
            &tr_raw[..tr_raw.len() - 3]
        } else {
            tr_raw.as_str()
        };
        let tr_norm = strip_circumflex(tr_stripped);
        (tr_norm != kok && !tr_norm.is_empty()).then_some(tr_norm)
    } else {
        None
    };

    let mut okunuslar: Vec<String> = match raw_prons {
        Some(vals) => vals.into_iter().map(lower_fn).collect(),
        None => Vec::new(),
    };
    if okunuslar.is_empty() && (pos == POS_ABBREVIATION || !kok.chars().any(is_vowel)) {
        okunuslar.push(guess_abbreviation_pronunciation(&kok));
    }

    let has = |a: &str| attrs.contains(&a);
    let mut flags = 0u16;
    if has("Voicing") {
        flags |= FLAG_VOICING;
    }
    if has("LastVowelDrop") {
        flags |= FLAG_LAST_VOWEL_DROP;
    }
    if has("Doubling") {
        flags |= FLAG_DOUBLING;
    }
    if has("InverseHarmony") {
        flags |= FLAG_INVERSE_HARMONY;
    }
    if has("ImplicitPlural") {
        flags |= FLAG_IMPLICIT_PLURAL;
    }
    if has("CompoundP3sg") {
        flags |= FLAG_COMPOUND_P3SG;
    }

    let vowel_count = kok.chars().filter(|&c| is_vowel(c)).count();
    let last_ch = kok.chars().last()?;

    let is_noun_adj = matches!(pos, POS_NOUN | POS_ADJECTIVE);
    if is_noun_adj
        && vowel_count > 1
        && is_stop_consonant(last_ch)
        && !has("NoVoicing")
        && (flags & FLAG_INVERSE_HARMONY) == 0
    {
        flags |= FLAG_VOICING;
    }
    let is_nk_og = matches!(
        pos,
        POS_NOUN | POS_ADJECTIVE | POS_ABBREVIATION | POS_DUPLICATOR
    );
    if is_nk_og && (kok.ends_with("nk") || kok.ends_with("og")) && !has("NoVoicing") {
        flags |= FLAG_VOICING;
    }
    if pos == POS_VERB {
        let ends_vowel = is_vowel(last_ch);
        if has("Aorist_A") {
            flags |= FLAG_AORIST_A;
        }
        if has("Aorist_I") {
            flags |= FLAG_AORIST_I;
        }
        if ends_vowel {
            flags |= FLAG_PROGRESSIVE_VOWEL_DROP | FLAG_PASSIVE_IN;
        }
        if vowel_count > 1 && (flags & FLAG_AORIST_A) == 0 {
            flags |= FLAG_AORIST_I;
        }
        if vowel_count == 1 && (flags & FLAG_AORIST_I) == 0 {
            flags |= FLAG_AORIST_A;
        }
        if last_ch == 'l' {
            flags |= FLAG_PASSIVE_IN;
        }
        if ends_vowel || (matches!(last_ch, 'l' | 'r') && vowel_count > 1) {
            flags |= FLAG_CAUSATIVE_T;
        }
    }
    if sub_pos == "Time" {
        flags |= FLAG_TIME;
    }
    let bilesik_kok = roots_attr
        .filter(|_| (flags & FLAG_COMPOUND_P3SG) != 0)
        .map(|p| strip_circumflex(&p));

    Some(ParsedDictLine {
        root: ParsedRoot {
            kok,
            ham,
            okunuslar,
            pos,
            flags,
            ext_flags,
            bilesik_kok,
        },
        tr_stem,
        ref_target,
    })
}

fn has_final_vowel_drop_special(k: &ParsedRoot) -> bool {
    matches!(
        (k.kok.as_str(), k.pos),
        ("içeri", POS_NOUN | POS_ADJECTIVE)
            | ("dışarı", POS_NOUN | POS_ADJECTIVE | POS_POSTPOSITION)
            | ("yukarı", POS_NOUN | POS_ADJECTIVE)
            | ("ileri", POS_NOUN)
            | ("şura" | "bura" | "ora", POS_NOUN)
    )
}

fn verb_stems(k: &ParsedRoot) -> Vec<GeneratedStem> {
    match k.kok.as_str() {
        "de" | "ye" => {
            let d = if k.kok == "de" { "di" } else { "yi" };
            return vec![
                GeneratedStem {
                    surface: k.kok.clone(),
                    vowel_req: VOWEL_REQ_NONE,
                    modified_pronoun: false,
                    compound_stem: false,
                    verb_stem_kind: VSTEM_DE_YE,
                },
                GeneratedStem {
                    surface: d.to_string(),
                    vowel_req: VOWEL_REQ_NONE,
                    modified_pronoun: false,
                    compound_stem: false,
                    verb_stem_kind: VSTEM_DI_YI,
                },
            ];
        }
        "i" => {
            return vec![GeneratedStem {
                surface: k.kok.clone(),
                vowel_req: VOWEL_REQ_NONE,
                modified_pronoun: false,
                compound_stem: false,
                verb_stem_kind: VSTEM_IMEK,
            }];
        }
        "değil" => {
            return vec![GeneratedStem {
                surface: k.kok.clone(),
                vowel_req: VOWEL_REQ_NONE,
                modified_pronoun: false,
                compound_stem: false,
                verb_stem_kind: VSTEM_DEGIL,
            }];
        }
        _ => {}
    }

    let voicing = (k.flags & FLAG_VOICING) != 0;
    let drop = (k.flags & FLAG_LAST_VOWEL_DROP) != 0;
    let prog_drop = (k.flags & FLAG_PROGRESSIVE_VOWEL_DROP) != 0;
    let base_kind = if drop { VSTEM_DROP_BASE } else { VSTEM_ROOT };
    let mut out = vec![GeneratedStem {
        surface: k.kok.clone(),
        vowel_req: if voicing {
            VOWEL_REQ_CONSONANT
        } else {
            VOWEL_REQ_NONE
        },
        modified_pronoun: false,
        compound_stem: false,
        verb_stem_kind: base_kind,
    }];

    let mut h: Vec<char> = k.kok.chars().collect();
    let n = h.len();
    if voicing {
        let prev = if n >= 2 { h[n - 2] } else { ' ' };
        h[n - 1] = match h[n - 1] {
            'p' => 'b',
            'ç' => 'c',
            't' => 'd',
            'k' if prev == 'n' => 'g',
            'k' | 'g' => 'ğ',
            c => c,
        };
        out.push(GeneratedStem {
            surface: h.into_iter().collect(),
            vowel_req: VOWEL_REQ_VOWEL,
            modified_pronoun: false,
            compound_stem: false,
            verb_stem_kind: VSTEM_ROOT,
        });
    } else if drop && n >= 2 && !is_vowel(h[n - 1]) {
        h.remove(n - 2);
        out.push(GeneratedStem {
            surface: h.into_iter().collect(),
            vowel_req: VOWEL_REQ_VOWEL,
            modified_pronoun: false,
            compound_stem: false,
            verb_stem_kind: VSTEM_DROP_MOD,
        });
    } else if prog_drop && n > 1 {
        h.pop();
        out.push(GeneratedStem {
            surface: h.into_iter().collect(),
            vowel_req: VOWEL_REQ_NONE,
            modified_pronoun: false,
            compound_stem: false,
            verb_stem_kind: VSTEM_IYOR,
        });
    }
    out
}

fn modified_nominal_stem(kok: &str, flags: u16) -> Option<String> {
    let voicing = (flags & FLAG_VOICING) != 0;
    let drop = (flags & FLAG_LAST_VOWEL_DROP) != 0;
    let doubling = (flags & FLAG_DOUBLING) != 0;
    if !(voicing || drop || doubling) {
        return None;
    }
    let mut h: Vec<char> = kok.chars().collect();
    if voicing {
        let n = h.len();
        let prev = if n >= 2 { h[n - 2] } else { ' ' };
        h[n - 1] = match h[n - 1] {
            'p' => 'b',
            'ç' => 'c',
            't' => 'd',
            'k' if prev == 'n' => 'g',
            'g' if prev == 'n' => 'g',
            'k' | 'g' => 'ğ',
            c => c,
        };
    }
    if drop {
        let idx = h.iter().rposition(|&c| is_vowel(c))?;
        h.remove(idx);
    }
    if doubling {
        let last = *h.last()?;
        h.push(last);
    }
    Some(h.into_iter().collect())
}

/// Generates all surface stems for a single root, mirroring `lexicon::Sozluk::kok_yerlestir`.
pub fn generate_stems(k: &ParsedRoot) -> Vec<GeneratedStem> {
    generate_stems_with_tr(k, None)
}

/// Generates all surface stems for a single root, including `LocaleEn` Turkish-lowercased and
/// dotless variants matching Zemberek `StemTransitionsBase.generate`.
pub fn generate_stems_with_tr(k: &ParsedRoot, tr_stem: Option<&str>) -> Vec<GeneratedStem> {
    if k.pos == POS_VERB {
        return verb_stems(k);
    }
    let mut out = Vec::with_capacity(3);
    if has_final_vowel_drop_special(k) {
        let char_count = k.kok.chars().count();
        let dropped: String = k.kok.chars().take(char_count - 1).collect();
        out.push(GeneratedStem {
            surface: dropped,
            vowel_req: VOWEL_REQ_CONSONANT,
            modified_pronoun: false,
            compound_stem: false,
            verb_stem_kind: VSTEM_NOUN_DROP,
        });
    }
    match modified_nominal_stem(&k.kok, k.flags) {
        Some(modified) => {
            out.push(GeneratedStem {
                surface: k.kok.clone(),
                vowel_req: VOWEL_REQ_CONSONANT,
                modified_pronoun: false,
                compound_stem: false,
                verb_stem_kind: VSTEM_NONE,
            });
            out.push(GeneratedStem {
                surface: modified,
                vowel_req: VOWEL_REQ_VOWEL,
                modified_pronoun: false,
                compound_stem: false,
                verb_stem_kind: VSTEM_NONE,
            });
        }
        None => {
            out.push(GeneratedStem {
                surface: k.kok.clone(),
                vowel_req: VOWEL_REQ_NONE,
                modified_pronoun: false,
                compound_stem: false,
                verb_stem_kind: VSTEM_NONE,
            });
        }
    }
    if let (Some(comp), POS_NOUN | POS_PROPER_NOUN | POS_ADJECTIVE) = (&k.bilesik_kok, k.pos) {
        out.push(GeneratedStem {
            surface: comp.clone(),
            vowel_req: VOWEL_REQ_NONE,
            modified_pronoun: false,
            compound_stem: true,
            verb_stem_kind: VSTEM_NONE,
        });
    }
    let special_pronoun = match (k.pos, k.kok.as_str()) {
        (POS_PRONOUN_PERSONAL, "ben") => Some("ban"),
        (POS_PRONOUN_PERSONAL, "sen") => Some("san"),
        (POS_PRONOUN_QUANTIFIER, "birbiri") => Some("birbir"),
        (POS_PRONOUN_QUANTIFIER, "çoğu") => Some("çok"),
        (POS_PRONOUN_QUANTIFIER, "öbürü") => Some("öbür"),
        (POS_PRONOUN_QUANTIFIER, "birçoğu") => Some("birçok"),
        _ => None,
    };
    if let Some(surface) = special_pronoun {
        out.push(GeneratedStem {
            surface: surface.to_string(),
            vowel_req: VOWEL_REQ_NONE,
            modified_pronoun: true,
            compound_stem: false,
            verb_stem_kind: VSTEM_NONE,
        });
    }
    if (k.ext_flags & EXT_LOCALE_EN) != 0 {
        let mut extra_surfaces: Vec<String> = Vec::new();
        if let Some(tr) = tr_stem
            && tr != k.kok
        {
            extra_surfaces.push(tr.to_string());
        }
        let dotless = k.kok.replace('i', "ı");
        if dotless != k.kok && !extra_surfaces.iter().any(|s| s == &dotless) {
            extra_surfaces.push(dotless);
        }
        for surface in extra_surfaces {
            out.push(GeneratedStem {
                surface,
                vowel_req: VOWEL_REQ_NONE,
                modified_pronoun: false,
                compound_stem: false,
                verb_stem_kind: VSTEM_NONE,
            });
        }
    }
    out
}

/// Parses `noktali-kisaltmalar.txt` and `master-dictionary.dict` to produce the sorted
/// `(abbreviation, collides_with_word)` table matching `bolutleme::kisaltma_tablosu` bit-for-bit.
pub fn parse_abbreviations(abbr_text: &str, master_dict_text: &str) -> Vec<(String, bool)> {
    let all: BTreeSet<String> = abbr_text
        .lines()
        .filter(|s| !s.is_empty())
        .map(turkish_lower)
        .collect();
    let mut colliding = HashSet::new();
    for line in master_dict_text.lines() {
        let s = line.trim();
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        let (word, tags) = match s.find('[') {
            Some(i) => (s[..i].trim(), &s[i + 1..]),
            None => (s, ""),
        };
        if tags.contains("Abbrv") || tags.contains("Prop") || tags.contains("Punc") {
            continue;
        }
        let candidate = if (tags.contains("Verb") || !tags.contains("P:"))
            && (word.ends_with("mak") || word.ends_with("mek"))
        {
            turkish_lower(&word[..word.len() - 3])
        } else if word.chars().next().is_some_and(char::is_lowercase) {
            turkish_lower(word)
        } else {
            continue;
        };
        if candidate.chars().count() > 1 && candidate != "vs" && all.contains(&candidate) {
            colliding.insert(candidate);
        }
    }
    all.into_iter()
        .map(|abbr| {
            let collides = colliding.contains(&abbr);
            (abbr, collides)
        })
        .collect()
}
