//! Turkish circumflex (`â`, `î`, `û`) realization policy ([`CircumflexPolicy`]) layered outside
//! `kokek-core`'s `render_analysis_surface`.

use kokek_core::phonology::kucult;

/// Policy controlling Turkish circumflex (`â`, `î`, `û`) handling during deasciification and
/// surface realization.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CircumflexPolicy {
    /// Keep circumflexes already written by the user (`"hâlâ"` → `"hâlâ"`), and when input lacks
    /// circumflexes, expose circumflex candidates only for TDK meaning-distinguishing minimal
    /// pairs (`"kar"` vs `"kâr"`, `"hala"` vs `"hâlâ"`, `"hal"` vs `"hâl"`, ...) so sentence
    /// context disambiguates them without forcing circumflexes onto modern `"kağıt"`/`"rüzgar"`.
    #[default]
    Preserve,
    /// Project dictionary circumflexes from `Analysis::dictionary_form` onto the rendered stem
    /// (`"kagit"` → `"kâğıt"`, `"KAGIT"` → `"KÂĞIT"`, `"kagidi"` → `"kâğıdı"`).
    Restore,
    /// Remove all circumflexes (`â/î/û/Â/Î/Û` → `a/i/u/A/İ/U`, e.g., `"kâğıt"` → `"kağıt"`).
    Strip,
}

/// Sorted canonical lowercase TDK contrastive circumflex lemmas whose non-circumflex form is a
/// distinct Turkish word or possessive inflection (meaning-distinguishing minimal pairs).
const CONTRASTIVE_CIRCUMFLEX_LEMMAS: &[&str] = &[
    "askerî",
    "dinî",
    "dâhi",
    "edebî",
    "fizikî",
    "harbî",
    "hukukî",
    "hâkim",
    "hâl",
    "hâlâ",
    "idarî",
    "ilmî",
    "insanî",
    "kanunî",
    "kâr",
    "malî",
    "mecburî",
    "medenî",
    "meslekî",
    "millî",
    "nâr",
    "resmî",
    "samimî",
    "siyasî",
    "sunî",
    "tahminî",
    "tarihî",
    "tesadüfî",
    "ticarî",
    "tâbi",
    "tıbbî",
    "vâris",
    "yâr",
    "zatî",
    "âciz",
    "âdem",
    "âdet",
    "âlem",
    "âlim",
    "âmâ",
    "âşık",
    "şahsî",
    "şûra",
];

/// ASCII-safe contrastive stems (lacking `c, g, i, o, s, u`) that can still produce a contrastive
/// circumflex candidate under [`CircumflexPolicy::Preserve`].
const ASCII_SAFE_CONTRASTIVE_STEMS: &[&str] =
    &["adem", "adet", "alem", "ama", "hal", "kar", "nar", "yar"];

/// Returns `true` if `c` is a Turkish circumflex vowel (`â`, `î`, `û`, `Â`, `Î`, `Û`).
#[inline]
pub const fn is_circumflex_char(c: char) -> bool {
    matches!(c, 'â' | 'î' | 'û' | 'Â' | 'Î' | 'Û')
}

/// Returns `true` if `s` contains any Turkish circumflex vowel (`â`, `î`, `û`, `Â`, `Î`, `Û`).
#[inline]
pub fn has_circumflex(s: &str) -> bool {
    s.chars().any(is_circumflex_char)
}

/// Strips a circumflex from a single character while preserving Turkish casing
/// (`Â→A`, `Î→İ`, `Û→U`, `â→a`, `î→i`, `û→u`).
#[inline]
pub const fn strip_circumflex_char(c: char) -> char {
    match c {
        'â' => 'a',
        'î' => 'i',
        'û' => 'u',
        'Â' => 'A',
        'Î' => 'İ',
        'Û' => 'U',
        other => other,
    }
}

/// Strips all Turkish circumflex vowels from `s`, preserving Turkish casing.
pub fn strip_circumflex(s: &str) -> String {
    if !has_circumflex(s) {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        out.push(strip_circumflex_char(c));
    }
    out
}

/// Lowercases a single character using Turkish rules and strips any circumflex, for base-letter
/// alignment between `input`, `rendered`, and `dict_form`.
#[inline]
fn base_lower_char(c: char) -> char {
    match c {
        'A'..='Z' => match c {
            'I' => 'ı',
            _ => (c as u8 + 32) as char,
        },
        'İ' | 'î' | 'Î' => 'i',
        'â' | 'Â' => 'a',
        'û' | 'Û' => 'u',
        'Ç' => 'ç',
        'Ğ' => 'ğ',
        'Ö' => 'ö',
        'Ş' => 'ş',
        'Ü' => 'ü',
        other => other,
    }
}

/// Applies the circumflex mark from `circ_src` onto `target` if their base vowel matches,
/// preserving `target`'s uppercase/lowercase form.
#[inline]
fn apply_circumflex_mark(target: char, circ_src: char) -> char {
    match (circ_src, target) {
        ('â' | 'Â', 'a' | 'â') => 'â',
        ('â' | 'Â', 'A' | 'Â') => 'Â',
        ('î' | 'Î', 'i' | 'î') => 'î',
        ('î' | 'Î', 'İ' | 'I' | 'Î') => 'Î',
        ('û' | 'Û', 'u' | 'û') => 'û',
        ('û' | 'Û', 'U' | 'Û') => 'Û',
        _ => target,
    }
}

/// Returns `true` if `dict_form` is a TDK meaning-distinguishing contrastive circumflex lemma
/// (`kâr`, `hâlâ`, `hâl`, `âdet`, `askerî`, ...).
pub fn is_contrastive_circumflex_lemma(dict_form: &str) -> bool {
    if !has_circumflex(dict_form) {
        return false;
    }
    let lower = kucult(dict_form);
    CONTRASTIVE_CIRCUMFLEX_LEMMAS
        .binary_search(&lower.as_str())
        .is_ok()
}

/// Fast O(1) check used by the deasciifier fast-path to determine whether a word without
/// `{c, g, i, o, s, u}` or circumflexes could still match a contrastive circumflex stem under
/// [`CircumflexPolicy::Preserve`].
#[inline]
pub(crate) fn may_trigger_contrastive_circumflex(word: &str) -> bool {
    let bytes = word.as_bytes();
    if bytes.len() < 3 {
        return false;
    }
    let mut prefix = [0u8; 8];
    let mut len = 0usize;
    for &b in bytes.iter().take(8) {
        if !b.is_ascii_alphabetic() {
            break;
        }
        prefix[len] = b.to_ascii_lowercase();
        len += 1;
    }
    if len < 3 {
        return false;
    }
    let Ok(lower_prefix) = std::str::from_utf8(&prefix[..len]) else {
        return false;
    };
    ASCII_SAFE_CONTRASTIVE_STEMS
        .iter()
        .any(|stem| lower_prefix.starts_with(stem))
}

/// Projects circumflex positions from `dict_form` onto the aligned stem prefix of `rendered`,
/// preserving `rendered`'s Turkish casing.
fn project_dict_circumflex(rendered: &str, dict_form: &str) -> String {
    if !has_circumflex(dict_form) {
        return rendered.to_owned();
    }
    let mut out = String::with_capacity(rendered.len() + 4);
    let mut d_iter = dict_form.chars();
    let mut aligned = true;

    for rc in rendered.chars() {
        if !aligned {
            out.push(rc);
            continue;
        }
        if matches!(rc, '\'' | '’') {
            aligned = false;
            out.push(rc);
            continue;
        }
        match d_iter.next() {
            Some(dc) => {
                if base_lower_char(rc) == base_lower_char(dc) {
                    if is_circumflex_char(dc) {
                        out.push(apply_circumflex_mark(rc, dc));
                    } else {
                        out.push(rc);
                    }
                } else {
                    // Stem alternation boundary (e.g. `kâğıt` -> `kağıdı` at `t` vs `d`).
                    aligned = false;
                    out.push(rc);
                }
            }
            None => {
                aligned = false;
                out.push(rc);
            }
        }
    }

    out
}

/// Projects circumflex positions already present in `input` onto matching base vowels in
/// `rendered`, preserving `rendered`'s Turkish casing.
fn project_input_circumflex(input: &str, rendered: &str) -> String {
    let mut out = String::with_capacity(rendered.len() + 4);
    let mut in_iter = input.chars();
    for rc in rendered.chars() {
        match in_iter.next() {
            Some(ic) if is_circumflex_char(ic) && base_lower_char(rc) == base_lower_char(ic) => {
                out.push(apply_circumflex_mark(rc, ic));
            }
            _ => out.push(rc),
        }
    }
    out
}

/// Applies [`CircumflexPolicy`] to a rendered Turkish surface form given the original `input`
/// surface and the selected analysis's `dict_form` (`Analysis::dictionary_form`).
pub fn apply_circumflex_policy(
    input: &str,
    rendered: &str,
    dict_form: &str,
    policy: CircumflexPolicy,
) -> String {
    match policy {
        CircumflexPolicy::Strip => strip_circumflex(rendered),
        CircumflexPolicy::Restore => project_dict_circumflex(rendered, dict_form),
        CircumflexPolicy::Preserve => {
            if has_circumflex(input) {
                project_input_circumflex(input, rendered)
            } else if is_contrastive_circumflex_lemma(dict_form) {
                project_dict_circumflex(rendered, dict_form)
            } else {
                strip_circumflex(rendered)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrastive_table_is_strictly_sorted() {
        for pair in CONTRASTIVE_CIRCUMFLEX_LEMMAS.windows(2) {
            assert!(
                pair[0] < pair[1],
                "CONTRASTIVE_CIRCUMFLEX_LEMMAS not sorted: {:?} >= {:?}",
                pair[0],
                pair[1]
            );
        }
    }
}
