//! Kök sözlüğü: Zemberek `.dict` dosyalarından kökler ve gövde biçimleri, sıfır-kopya `KKL1`
//! okuyucu ([`CompiledLexicon`]) ve çalışma zamanı ek sözlüğü ([`OverlayLexicon`]).
//!
//! Biçim: `kelime [P:Noun, Prop; A:Voicing, LastVowelDrop]`. Öznitelik çıkarımı Zemberek'in
//! `TurkishDictionaryLoader.inferMorphemicAttributes` kuralıyla aynıdır.

pub(crate) mod binutil;
pub mod kkl1;
pub mod overlay;

pub use kkl1::{
    CompiledLexicon, Kkl1Header, KokRef, LexiconSource, LexiconView, PronIter, StemHitRef,
    StemRecord,
};
pub use overlay::{OverlayLexicon, OverlayStemRecord};

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::{KokekError, Result};
use crate::phonology::{ascii_katla, kisaltma_okunusu, kucult, sapkasiz, sert_durak, unlu_mu};
pub use crate::types::{Pos, PronounKind};

/// Turkish compatibility alias for [`Pos`].
pub type Tur = Pos;
/// Turkish compatibility alias for [`PronounKind`].
pub type ZamirTur = PronounKind;

/// Monotonic version counter shared by custom [`CompiledLexicon`] bases and [`OverlayLexicon`]
/// mutations (`1` is reserved for the embedded static `KKL1` image).
static NEXT_LEXICON_VERSION: AtomicU64 = AtomicU64::new(2);

#[inline]
pub(crate) fn next_lexicon_version() -> u64 {
    NEXT_LEXICON_VERSION.fetch_add(1, Ordering::Relaxed)
}

/// Kısa anahtarlar için hızlı, kriptografik olmayan hash (rustc'nin FxHash'i). Sözlük
/// anahtarları dışarıdan seçilmediği için SipHash'in saldırı direncine gerek yok.
#[derive(Default)]
pub struct FxHasher(u64);

impl Hasher for FxHasher {
    fn write(&mut self, bytes: &[u8]) {
        let (parcalar, artan) = bytes.as_chunks::<8>();
        for p in parcalar {
            self.ekle(u64::from_le_bytes(*p));
        }
        for &b in artan {
            self.ekle(b as u64);
        }
    }

    #[inline]
    fn write_u8(&mut self, b: u8) {
        self.ekle(b as u64);
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.ekle(i);
    }

    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
}

impl FxHasher {
    #[inline]
    fn ekle(&mut self, x: u64) {
        self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
}

pub type HizliMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHasher>>;

#[inline]
pub(crate) fn fx(s: &str) -> u64 {
    let mut x = FxHasher::default();
    x.write(s.as_bytes());
    x.finish()
}

#[inline]
pub(crate) fn tur_no(t: Pos) -> u64 {
    match t {
        Pos::Noun => 1,
        Pos::ProperNoun => 2,
        Pos::Abbreviation => 3,
        Pos::Pronoun(PronounKind::Personal) => 4,
        Pos::Verb => 5,
        Pos::Adjective => 6,
        Pos::Numeral => 7,
        Pos::Adverb => 8,
        Pos::Postposition => 9,
        Pos::Question => 10,
        Pos::Conjunction => 11,
        Pos::Interjection => 12,
        Pos::Determiner => 13,
        Pos::Duplicator => 14,
        Pos::Pronoun(PronounKind::Demonstrative) => 15,
        Pos::Pronoun(PronounKind::Reflexive) => 16,
        Pos::Pronoun(PronounKind::Question) => 17,
        Pos::Pronoun(PronounKind::Quantifier) => 18,
        Pos::Pronoun(PronounKind::Other) => 19,
    }
}

/// Fiil gövdesinin başlangıç durumu (Zemberek kök durumları).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FiilGovde {
    /// Fiil değil.
    #[default]
    Yok,
    /// verbRoot_S.
    Kok,
    /// `-Iyor` önünde ünlüsü düşen gövde (ara → ar-ıyor), verbRoot_VowelDrop_S.
    Iyor,
    /// kavur: edilgen hariç her şey (verbLastVowelDropUnmodRoot_S).
    DusmeAsil,
    /// kavr: yalnız edilgen `-Il` (verbLastVowelDropModRoot_S).
    DusmeDegisik,
    /// de / ye ve di / yi (vDeYeRoot_S).
    DeYe,
    DiYi,
    /// imek: i-di, i-miş, i-se.
    Imek,
    /// değil: ek-fiil gibi çekilir.
    Degil,
    /// Fiil değil: son ünlüsü düşmüş özel gövde (içer-de, bur-dan; Zemberek
    /// nounLastVowelDropRoot_S), yalnız -lAr, -DA, -DAn.
    UnluDusmus,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Oznitelik {
    pub yumusama: bool,
    pub dusme: bool,
    pub ikizlesme: bool,
    pub ters_uyum: bool,
    /// Örtük çoğul (hayvanat, akarlar): `-lAr` almaz, çoğul gibi çekilir.
    pub ortuk_cogul: bool,
    /// Bileşik isim, 3. kişi iyeliği içinde (anasınıfı): haller n'li gelir.
    pub bilesik: bool,
    // Fiil öznitelikleri (Zemberek inferMorphemicAttributes, Verb).
    pub aorist_a: bool,
    pub aorist_i: bool,
    /// Ünlüyle biten fiil: `-Iyor` önünde ünlü düşer.
    pub ilerleyen_dusme: bool,
    /// Edilgen `-In` (ünlüyle ya da l ile biten fiil).
    pub edilgen_in: bool,
    /// Ettirgen `-t` (ünlüyle, ya da çok heceli ve l/r ile biten fiil).
    pub ettirgen_t: bool,
}

/// Sparse extended lexical attributes stored in `KKL2` Section 16 (`extra_attrs`) and
/// [`OverlayLexicon`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ExtRootFlags(u16);

impl ExtRootFlags {
    pub const EMPTY: Self = Self(0);
    pub const VULGAR: Self = Self(1 << 0);
    pub const LOCALE_EN: Self = Self(1 << 1);
    pub const NO_QUOTE: Self = Self(1 << 2);
    pub const FAMILY_MEMBER: Self = Self(1 << 3);
    pub const NO_SUFFIX: Self = Self(1 << 4);
    pub const OPT_LAST_VOWEL_DROP: Self = Self(1 << 5);
    pub const NOUN_CONS_INSERT_N: Self = Self(1 << 6);
    pub const IMPLICIT_P1SG: Self = Self(1 << 7);
    pub const IMPLICIT_P2SG: Self = Self(1 << 8);
    pub const IMPLICIT_DATIVE: Self = Self(1 << 9);
    pub const RECIPROCAL: Self = Self(1 << 10);
    pub const NON_RECIPROCAL: Self = Self(1 << 11);
    pub const REFLEXIVE: Self = Self(1 << 12);
    pub const INFORMAL_ROOT: Self = Self(1 << 13);

    /// Bitmask of all defined extended attribute bits (`bits 0..=13`; `bits 14..=15` reserved).
    pub const VALID_MASK: u16 = (1 << 14) - 1;

    #[inline]
    pub const fn empty() -> Self {
        Self(0)
    }

    #[inline]
    pub const fn from_bits(bits: u16) -> Option<Self> {
        if (bits & !Self::VALID_MASK) == 0 {
            Some(Self(bits))
        } else {
            None
        }
    }

    #[inline]
    pub const fn from_bits_truncate(bits: u16) -> Self {
        Self(bits & Self::VALID_MASK)
    }

    #[inline]
    pub const fn bits(self) -> u16 {
        self.0
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    #[inline]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl BitOr for ExtRootFlags {
    type Output = Self;

    #[inline]
    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for ExtRootFlags {
    #[inline]
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for ExtRootFlags {
    type Output = Self;

    #[inline]
    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

impl BitAndAssign for ExtRootFlags {
    #[inline]
    fn bitand_assign(&mut self, rhs: Self) {
        self.0 &= rhs.0;
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Kok {
    /// Şapkasız küçük harf kök; bölütlemede bu yazılır.
    pub kok: String,
    /// Sözlükteki yazım, küçük harf, şapkalar korunur (kâğıt).
    pub ham: String,
    /// Uyum için birincil okunuş (ABD → abede, Renault → reno); yoksa kök.
    pub okunus: Option<String>,
    /// Birincil okunuş dışındaki ek telaffuzlar (`Pr:a,b,c` → `["b", "c"]`).
    pub alt_okunuslar: Vec<String>,
    pub tur: Tur,
    pub oz: Oznitelik,
    /// Seyrek genişletilmiş sözlük öznitelikleri (`KKL2` Bölüm 16 `extra_attrs`).
    pub ext_flags: ExtRootFlags,
    /// Zaman ismi (dün, hafta): yalın halde `-ki` alır (dünkü, haftaki).
    pub zaman: bool,
    /// Bileşik ismin parçaları birleşik (`Roots:baş-taç` → baştaç).
    pub bilesik_kok: Option<String>,
}

impl Kok {
    /// Yields all phonetic pronunciations of this root in dictionary order (primary first).
    #[inline]
    pub fn pronunciations(&self) -> impl Iterator<Item = &str> + '_ {
        self.okunus
            .as_deref()
            .into_iter()
            .chain(self.alt_okunuslar.iter().map(String::as_str))
    }
}

/// Bir kökün yüzeyde görünen gövdesi.
#[derive(Clone, Debug)]
pub struct Govde {
    pub kok: usize,
    pub yuzey: String,
    /// `Some(true)`: ardından ünlüyle başlayan ek gelmeli (kitab-ı).
    /// `Some(false)`: ünsüzle başlayan ek gelmeli ya da kelime bitmeli (kitap-lar).
    pub unlu_ister: Option<bool>,
    /// Zamirin özel gövdesi (ben → ban-a, birbiri → birbir-leri); kendi geçişleriyle başlar.
    pub degisik_zamir: bool,
    /// Bileşik ismin iyeliksiz gövdesi (baştacı → baştaç-lar-ı); yalnız `-lAr` ile sürer.
    pub bilesik_govde: bool,
    pub fiil: FiilGovde,
}

pub struct Sozluk {
    pub kokler: Vec<Kok>,
    pub govdeler: HizliMap<String, Vec<Govde>>,
    /// Türkçe özel harf içeren gövdeler için ASCII katlanmış anahtardan (`"gonl"`, `"isik"`)
    /// gerçek Türkçe gövde anahtarlarına eşleme (saf ASCII gövdeler `govdeler`'de doğrudan aranır).
    pub ascii_govdeler: HizliMap<String, Vec<String>>,
    /// Çalışma zamanında `ekle` ile eklenen köklerin şapkasız karmasından sözcük türü bit maskesine eşleme.
    pub ek_kok_turleri: HizliMap<u64, u32>,
    /// Gürültülü web derlemi (`proper-from-corpus.dict`) köklerinin `kokler` içindeki dizin aralığı.
    pub derlem_ozel_araligi: std::ops::Range<usize>,
}

/// Sözlükte olmayan kelime için geçici özel isim kökü (Zemberek `tryWordWithApostrophe`):
/// okunuşunda ünlü yoksa harf harf okunur (FP → fepe).
pub fn ozel_isim(on: &str) -> Option<Kok> {
    let on: String = on.chars().filter(|&c| c != '.').collect();
    // Zemberek yabancı harfli (é, á, ñ) gövdeyi tahmin etmez.
    if !on
        .chars()
        .all(|c| c.is_ascii_lowercase() || "çğıöşüâîû".contains(c))
    {
        return None;
    }
    satir(&format!("{on} [P:Noun,Prop]"))
}

/// Sözlükte bulunmayan noktalı kısaltma için geçici kısaltma kökü (`Corp.'un` → `corp+un`,
/// `Ltd.'nin` → `ltd+nin`). Ünlü içeriyorsa yazıldığı gibi, içermiyorsa harf harf okunur.
pub fn kisaltma(on: &str, ters_uyum: bool) -> Option<Kok> {
    let mut k = ozel_isim(on)?;
    k.tur = Pos::Abbreviation;
    k.oz.ters_uyum = ters_uyum;
    if !k.kok.chars().any(unlu_mu) {
        k.okunus = Some(kisaltma_okunusu(&k.kok));
    }
    Some(k)
}

/// ASCII/English lowercase used for `A:LocaleEn` dictionary entries (`I -> i`, `İ -> i`),
/// preserving lowercase Turkish characters such as `ı` inside explicit pronunciations.
fn english_lower(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'I' | 'İ' => 'i',
            c => c.to_lowercase().next().unwrap_or(c),
        })
        .collect()
}

pub(crate) struct ParsedDictEntry {
    pub(crate) kok: Kok,
    /// Optional Turkish-lowercased surface stem for `LocaleEn` roots when different from `kok`
    /// (e.g. `Icardi` → `kok = "icardi"`, `tr_stem = Some("ıcardi")`).
    pub(crate) tr_stem: Option<String>,
}

fn parse_ext_flags(oz_listesi: &[&str]) -> ExtRootFlags {
    let mut ext = ExtRootFlags::EMPTY;
    for &attr in oz_listesi {
        match attr {
            "Vulgar" => ext |= ExtRootFlags::VULGAR,
            "LocaleEn" => ext |= ExtRootFlags::LOCALE_EN,
            "NoQuote" => ext |= ExtRootFlags::NO_QUOTE,
            "FamilyMember" => ext |= ExtRootFlags::FAMILY_MEMBER,
            "NoSuffix" => ext |= ExtRootFlags::NO_SUFFIX,
            "OptLastVowelDrop" => ext |= ExtRootFlags::OPT_LAST_VOWEL_DROP,
            "NounConsInsert_n" => ext |= ExtRootFlags::NOUN_CONS_INSERT_N,
            "ImplicitP1sg" => ext |= ExtRootFlags::IMPLICIT_P1SG,
            "ImplicitP2sg" => ext |= ExtRootFlags::IMPLICIT_P2SG,
            "ImplicitDative" => ext |= ExtRootFlags::IMPLICIT_DATIVE,
            "Reciprocal" => ext |= ExtRootFlags::RECIPROCAL,
            "NonReciprocal" => ext |= ExtRootFlags::NON_RECIPROCAL,
            "Reflexive" => ext |= ExtRootFlags::REFLEXIVE,
            "Informal" => ext |= ExtRootFlags::INFORMAL_ROOT,
            _ => {}
        }
    }
    ext
}

fn parse_dict_line_entry_impl(
    line: usize,
    s: &str,
    strict: bool,
) -> Result<Option<ParsedDictEntry>> {
    let s = s.trim();
    if s.is_empty() || s.starts_with('#') {
        return Ok(None);
    }
    let (kelime, meta) = match s.find('[') {
        Some(i) => {
            let rest = &s[i + 1..];
            if strict {
                let Some(inner) = rest.strip_suffix(']') else {
                    return Err(KokekError::InvalidDictionaryLine {
                        line,
                        detail: "unclosed '[' metadata bracket".into(),
                    });
                };
                (s[..i].trim(), inner)
            } else {
                (s[..i].trim(), rest.trim_end_matches(']'))
            }
        }
        None => (s, ""),
    };
    if kelime.contains(' ') || kelime.is_empty() {
        return if strict {
            Err(KokekError::InvalidDictionaryLine {
                line,
                detail: "empty headword or whitespace inside headword".into(),
            })
        } else {
            Ok(None)
        };
    }
    let mut pos = "";
    let mut ikincil = "";
    let mut oz_listesi: Vec<&str> = Vec::new();
    let mut ham_okunus_parcalari: Option<Vec<&str>> = None;
    let mut parcalar: Option<String> = None;
    for parca in meta.split(';') {
        let p = parca.trim();
        if p.is_empty() {
            continue;
        }
        let Some((k, v)) = p.split_once(':') else {
            if strict {
                return Err(KokekError::InvalidDictionaryLine {
                    line,
                    detail: format!("malformed metadata entry {p:?} (missing ':')"),
                });
            }
            continue;
        };
        let degerler: Vec<&str> = v.split(',').map(str::trim).collect();
        // Zemberek anahtarları büyük-küçük harf duyarsız okur (`Ash [pr:eş]`).
        match k.trim().to_ascii_lowercase().as_str() {
            "p" => {
                pos = degerler.first().copied().unwrap_or("");
                ikincil = degerler.get(1).copied().unwrap_or("");
            }
            "a" => oz_listesi = degerler,
            "pr" => {
                let pr_vals: Vec<&str> = degerler.into_iter().filter(|x| !x.is_empty()).collect();
                if pr_vals.is_empty() {
                    if strict {
                        return Err(KokekError::InvalidDictionaryLine {
                            line,
                            detail: "empty pronunciation metadata".into(),
                        });
                    }
                } else {
                    ham_okunus_parcalari = Some(pr_vals);
                }
            }
            "roots" => parcalar = Some(kucult(v.trim()).replace('-', "")),
            _ => {}
        }
    }
    let buyuk = kelime.chars().next().is_some_and(char::is_uppercase);
    let tur = match (pos, ikincil) {
        ("Pron", "Pers") => Pos::Pronoun(PronounKind::Personal),
        ("Pron", "Demons") => Pos::Pronoun(PronounKind::Demonstrative),
        ("Pron", "Ques") => Pos::Pronoun(PronounKind::Question),
        ("Pron", "Reflex") => Pos::Pronoun(PronounKind::Reflexive),
        ("Pron", "Quant") => Pos::Pronoun(PronounKind::Quantifier),
        ("Pron", _) => Pos::Pronoun(PronounKind::Other),
        ("Noun", "Prop") | ("Prop", _) => Pos::ProperNoun,
        ("Noun", "Abbrv") | ("Abbrv", _) => Pos::Abbreviation,
        ("Noun", _) => Pos::Noun,
        ("Adj", _) => Pos::Adjective,
        ("Num", _) => Pos::Numeral,
        ("Adv", _) => Pos::Adverb,
        ("Postp", _) => Pos::Postposition,
        ("Ques", _) => Pos::Question,
        ("Conj", _) => Pos::Conjunction,
        ("Interj", _) => Pos::Interjection,
        ("Det", _) => Pos::Determiner,
        ("Dup", _) => Pos::Duplicator,
        ("", _) if buyuk => Pos::ProperNoun,
        ("Verb", _) => Pos::Verb,
        ("", _) if kelime.ends_with("mak") || kelime.ends_with("mek") => Pos::Verb,
        ("", _) => Pos::Noun,
        _ => {
            return if strict {
                Err(KokekError::InvalidDictionaryLine {
                    line,
                    detail: format!("unknown POS tag {pos:?}"),
                })
            } else {
                Ok(None)
            };
        }
    };
    let ext_flags = parse_ext_flags(&oz_listesi);
    let locale_en = ext_flags.contains(ExtRootFlags::LOCALE_EN);
    let lower_fn = if locale_en { english_lower } else { kucult };

    // Zemberek generateRoot: tire ve kesme silinir (e-posta → eposta).
    let ham: String = lower_fn(kelime)
        .chars()
        .filter(|&c| c != '-' && c != '\'' && c != '’')
        .collect();
    // Zemberek generateRoot: fiilde -mak/-mek atılır.
    let ham = if tur == Pos::Verb && (ham.ends_with("mak") || ham.ends_with("mek")) {
        ham[..ham.len() - 3].to_string()
    } else {
        ham
    };
    let kok = sapkasiz(&ham);
    let Some(son) = kok.chars().last() else {
        return if strict {
            Err(KokekError::InvalidDictionaryLine {
                line,
                detail: "empty root after normalization".into(),
            })
        } else {
            Ok(None)
        };
    };

    let tr_stem = if locale_en {
        let tr_raw: String = kucult(kelime)
            .chars()
            .filter(|&c| c != '-' && c != '\'' && c != '’')
            .collect();
        let tr_stripped =
            if tur == Pos::Verb && (tr_raw.ends_with("mak") || tr_raw.ends_with("mek")) {
                &tr_raw[..tr_raw.len() - 3]
            } else {
                tr_raw.as_str()
            };
        let tr_norm = sapkasiz(tr_stripped);
        (tr_norm != kok && !tr_norm.is_empty()).then_some(tr_norm)
    } else {
        None
    };

    let mut okunus: Option<String> = None;
    let mut alt_okunuslar: Vec<String> = Vec::new();
    if let Some(pr_vals) = ham_okunus_parcalari {
        let mut iter = pr_vals.into_iter().map(lower_fn);
        okunus = iter.next();
        alt_okunuslar.extend(iter);
    }
    // Zemberek getItem: okunuşu yazılmamış kısaltma tahminle, ünlüsüz kelime harf harf okunur
    // (Flynn → feleyenene).
    if okunus.is_none() && (tur == Pos::Abbreviation || !kok.chars().any(unlu_mu)) {
        okunus = Some(kisaltma_okunusu(&kok));
    }
    let var = |a: &str| oz_listesi.contains(&a);
    let mut oz = Oznitelik {
        yumusama: var("Voicing"),
        dusme: var("LastVowelDrop"),
        ikizlesme: var("Doubling"),
        ters_uyum: var("InverseHarmony"),
        ortuk_cogul: var("ImplicitPlural"),
        bilesik: var("CompoundP3sg"),
        ..Oznitelik::default()
    };
    // Zemberek çıkarımı: çok heceli, süreksiz ünsüzle biten cins isimler yumuşar.
    let unlu_sayisi = kok.chars().filter(|&c| unlu_mu(c)).count();
    // Zemberek: Noun, Adjective, Duplicator için.
    let ad_sifat = matches!(tur, Pos::Noun | Pos::Adjective);
    if ad_sifat && unlu_sayisi > 1 && sert_durak(son) && !var("NoVoicing") && !oz.ters_uyum {
        oz.yumusama = true;
    }
    // Zemberek: Noun (özel isim hariç; kısaltma dahil), Adjective, Duplicator.
    let nk_og = matches!(
        tur,
        Pos::Noun | Pos::Adjective | Pos::Abbreviation | Pos::Duplicator
    );
    if nk_og && (kok.ends_with("nk") || kok.ends_with("og")) && !var("NoVoicing") {
        oz.yumusama = true;
    }
    if tur == Pos::Verb {
        let unlu_son = unlu_mu(son);
        oz.aorist_a = var("Aorist_A");
        oz.aorist_i = var("Aorist_I");
        if unlu_son {
            oz.ilerleyen_dusme = true;
            oz.edilgen_in = true;
        }
        if unlu_sayisi > 1 && !oz.aorist_a {
            oz.aorist_i = true;
        }
        if unlu_sayisi == 1 && !oz.aorist_i {
            oz.aorist_a = true;
        }
        if son == 'l' {
            oz.edilgen_in = true;
        }
        if unlu_son || (matches!(son, 'l' | 'r') && unlu_sayisi > 1) {
            oz.ettirgen_t = true;
        }
    }
    let bilesik_kok = parcalar.filter(|_| oz.bilesik).map(|p| sapkasiz(&p));
    Ok(Some(ParsedDictEntry {
        kok: Kok {
            kok,
            ham,
            okunus,
            alt_okunuslar,
            tur,
            oz,
            ext_flags,
            zaman: ikincil == "Time",
            bilesik_kok,
        },
        tr_stem,
    }))
}

pub(crate) fn parse_dict_line_strict(line: usize, s: &str) -> Result<Option<Kok>> {
    Ok(parse_dict_line_entry_strict(line, s)?.map(|e| e.kok))
}

pub(crate) fn parse_dict_line_entry_strict(
    line: usize,
    s: &str,
) -> Result<Option<ParsedDictEntry>> {
    parse_dict_line_entry_impl(line, s, true)
}

pub(crate) fn parse_dict_line_entry_lenient(s: &str) -> Option<ParsedDictEntry> {
    parse_dict_line_entry_impl(0, s, false).ok().flatten()
}

pub(crate) fn satir(s: &str) -> Option<Kok> {
    parse_dict_line_entry_lenient(s).map(|e| e.kok)
}

/// Zemberek `specialRoots` içindeki son ünlüsü düşen kökler.
pub(crate) fn son_unlu_duser_ref(kok: &str, tur: Tur) -> bool {
    matches!(
        (kok, tur),
        ("içeri", Pos::Noun | Pos::Adjective)
            | ("dışarı", Pos::Noun | Pos::Adjective | Pos::Postposition)
            | ("yukarı", Pos::Noun | Pos::Adjective)
            | ("ileri", Pos::Noun)
            | ("şura" | "bura" | "ora", Pos::Noun)
    )
}

/// Zemberek `specialRoots` içindeki son ünlüsü düşen kökler.
pub(super) fn son_unlu_duser(k: &Kok) -> bool {
    son_unlu_duser_ref(&k.kok, k.tur)
}

/// Fiilin gövdeleri: (yüzey, ünlü ister mi, başlangıç). Zemberek `handleSpecialRoots` ve
/// `generateModifiedRootNodes` (Voicing, LastVowelDrop, ProgressiveVowelDrop).
pub(crate) fn fiil_govdeleri(k: &Kok) -> Vec<(String, Option<bool>, FiilGovde)> {
    match k.kok.as_str() {
        "de" | "ye" => {
            let d = if k.kok == "de" { "di" } else { "yi" };
            return vec![
                (k.kok.clone(), None, FiilGovde::DeYe),
                (d.to_string(), None, FiilGovde::DiYi),
            ];
        }
        "i" => return vec![(k.kok.clone(), None, FiilGovde::Imek)],
        "değil" => return vec![(k.kok.clone(), None, FiilGovde::Degil)],
        _ => {}
    }
    let oz = &k.oz;
    let asil_tur = if oz.dusme {
        FiilGovde::DusmeAsil
    } else {
        FiilGovde::Kok
    };
    let mut v = vec![(
        k.kok.clone(),
        if oz.yumusama { Some(false) } else { None },
        asil_tur,
    )];
    let mut h: Vec<char> = k.kok.chars().collect();
    let n = h.len();
    if oz.yumusama && n > 0 {
        let onceki = if n >= 2 { h[n - 2] } else { ' ' };
        h[n - 1] = match h[n - 1] {
            'p' => 'b',
            'ç' => 'c',
            't' => 'd',
            'k' if onceki == 'n' => 'g',
            'k' | 'g' => 'ğ',
            c => c,
        };
        v.push((h.iter().collect(), Some(true), FiilGovde::Kok));
    } else if oz.dusme && n >= 2 && !unlu_mu(h[n - 1]) {
        h.remove(n - 2);
        v.push((h.iter().collect(), Some(true), FiilGovde::DusmeDegisik));
    } else if oz.ilerleyen_dusme && n > 1 {
        h.pop();
        v.push((h.iter().collect(), None, FiilGovde::Iyor));
    }
    v
}

/// Ünlüyle başlayan ekten önceki gövde (kitap → kitab, burun → burn, hak → hakk).
pub(crate) fn degisik_govde(kok: &str, oz: &Oznitelik) -> Option<String> {
    if !(oz.yumusama || oz.dusme || oz.ikizlesme) {
        return None;
    }
    let mut h: Vec<char> = kok.chars().collect();
    if oz.yumusama {
        let n = h.len();
        if n == 0 {
            return None;
        }
        let onceki = if n >= 2 { h[n - 2] } else { ' ' };
        h[n - 1] = match h[n - 1] {
            'p' => 'b',
            'ç' => 'c',
            't' => 'd',
            'k' if onceki == 'n' => 'g',
            // rafting → raftingi: ng değişmez.
            'g' if onceki == 'n' => 'g',
            'k' | 'g' => 'ğ',
            c => c,
        };
    }
    if oz.dusme {
        let i = h.iter().rposition(|&c| unlu_mu(c))?;
        h.remove(i);
    }
    if oz.ikizlesme {
        let son = *h.last()?;
        h.push(son);
    }
    Some(h.into_iter().collect())
}

impl Sozluk {
    /// Gömülü `KKL1` ikili sözlüğünden geriye dönük uyumlu [`Sozluk`] yapısını kurar
    /// (çalışma zamanında `.dict` metni ayrıştırmaz).
    pub fn yukle() -> Sozluk {
        Self::from_compiled(CompiledLexicon::embedded())
    }

    /// Derlenmiş sıfır-kopya [`CompiledLexicon`] görüntüsünden sahip olunan [`Sozluk`] üretir.
    pub fn from_compiled(lex: &CompiledLexicon) -> Sozluk {
        let root_count = lex.root_count();
        let verified_count = lex.verified_root_count();
        let mut kokler = Vec::with_capacity(root_count);
        for rid in 0..root_count as u32 {
            if let Some(r) = lex.root_ref(rid) {
                let mut owned = r.to_owned_kok();
                owned.alt_okunuslar = lex
                    .root_pronunciations(rid)
                    .skip(1)
                    .map(str::to_string)
                    .collect();
                kokler.push(owned);
            }
        }
        let mut govdeler: HizliMap<String, Vec<Govde>> = HizliMap::default();
        govdeler.reserve(lex.stem_count());
        let mut ascii_govdeler: HizliMap<String, Vec<String>> = HizliMap::default();
        for sid in 0..lex.stem_count() as u32 {
            let Some(surface) = lex.stem_str(sid) else {
                continue;
            };
            let surf_str = surface.to_string();
            let ascii = ascii_katla(surface);
            if ascii != surface {
                ascii_govdeler
                    .entry(ascii)
                    .or_default()
                    .push(surf_str.clone());
            }
            let mut gs = Vec::new();
            for rec in lex.stem_records(sid) {
                gs.push(Govde {
                    kok: rec.root_id() as usize,
                    yuzey: surf_str.clone(),
                    unlu_ister: rec.vowel_req(),
                    degisik_zamir: rec.modified_pronoun(),
                    bilesik_govde: rec.compound_stem(),
                    fiil: rec.verb_stem_kind(),
                });
            }
            govdeler.insert(surf_str, gs);
        }
        Sozluk {
            kokler,
            govdeler,
            ascii_govdeler,
            ek_kok_turleri: HizliMap::default(),
            derlem_ozel_araligi: verified_count..root_count,
        }
    }

    /// Zemberek `.dict` biçimindeki satırları sözlüğe ekler; yeni eklenen kök sayısını döndürür.
    pub fn ekle(&mut self, satirlar: &str) -> usize {
        let mut eklenen = 0usize;
        for entry in satirlar.lines().filter_map(parse_dict_line_entry_lenient) {
            let k = entry.kok;
            let zaten_var = self
                .govdeler
                .get(&k.kok)
                .is_some_and(|gs| gs.iter().any(|g| self.kokler[g.kok] == k));
            if !zaten_var {
                let karma = fx(&k.kok);
                let bit = 1u32 << tur_no(k.tur);
                *self.ek_kok_turleri.entry(karma).or_insert(0) |= bit;
                self.kok_yerlestir(k, entry.tr_stem.as_deref());
                eklenen += 1;
            }
        }
        eklenen
    }

    fn govde_kaydet(&mut self, g: Govde) {
        let giris = self.govdeler.entry(g.yuzey.clone());
        let yeni_anahtar = matches!(giris, std::collections::hash_map::Entry::Vacant(_));
        if yeni_anahtar {
            let ascii = ascii_katla(&g.yuzey);
            if ascii != g.yuzey {
                self.ascii_govdeler
                    .entry(ascii)
                    .or_default()
                    .push(g.yuzey.clone());
            }
        }
        giris.or_default().push(g);
    }

    fn kok_yerlestir(&mut self, k: Kok, tr_stem: Option<&str>) {
        let i = self.kokler.len();
        if k.tur == Pos::Verb {
            for (yuzey, unlu_ister, fiil) in fiil_govdeleri(&k) {
                self.govde_kaydet(Govde {
                    kok: i,
                    yuzey,
                    unlu_ister,
                    degisik_zamir: false,
                    bilesik_govde: false,
                    fiil,
                });
            }
            self.kokler.push(k);
            return;
        }
        // Zemberek handleSpecialRoots: içeri_Noun, bura_Noun… ikinci gövde, ünsüz ister.
        if son_unlu_duser(&k) {
            let y: String = k.kok.chars().take(k.kok.chars().count() - 1).collect();
            self.govde_kaydet(Govde {
                kok: i,
                yuzey: y,
                unlu_ister: Some(false),
                degisik_zamir: false,
                bilesik_govde: false,
                fiil: FiilGovde::UnluDusmus,
            });
        }
        match degisik_govde(&k.kok, &k.oz) {
            Some(d) => {
                self.govde_kaydet(Govde {
                    kok: i,
                    yuzey: k.kok.clone(),
                    unlu_ister: Some(false),
                    degisik_zamir: false,
                    bilesik_govde: false,
                    fiil: FiilGovde::Yok,
                });
                self.govde_kaydet(Govde {
                    kok: i,
                    yuzey: d,
                    unlu_ister: Some(true),
                    degisik_zamir: false,
                    bilesik_govde: false,
                    fiil: FiilGovde::Yok,
                });
            }
            None => self.govde_kaydet(Govde {
                kok: i,
                yuzey: k.kok.clone(),
                unlu_ister: None,
                degisik_zamir: false,
                bilesik_govde: false,
                fiil: FiilGovde::Yok,
            }),
        }
        if k.ext_flags.contains(ExtRootFlags::LOCALE_EN) {
            let mut added_surfaces: Vec<String> = Vec::new();
            if let Some(tr) = tr_stem
                && tr != k.kok
            {
                added_surfaces.push(tr.to_string());
            }
            let dotless = k.kok.replace('i', "ı");
            if dotless != k.kok && !added_surfaces.iter().any(|s| s == &dotless) {
                added_surfaces.push(dotless);
            }
            for surf in added_surfaces {
                self.govde_kaydet(Govde {
                    kok: i,
                    yuzey: surf,
                    unlu_ister: None,
                    degisik_zamir: false,
                    bilesik_govde: false,
                    fiil: FiilGovde::Yok,
                });
            }
        }
        // Zemberek `StemTransitionsBase.handleSpecialRoots`.
        let ozel = match (k.tur, k.kok.as_str()) {
            (Pos::Pronoun(PronounKind::Personal), "ben") => Some("ban"),
            (Pos::Pronoun(PronounKind::Personal), "sen") => Some("san"),
            (Pos::Pronoun(PronounKind::Quantifier), "birbiri") => Some("birbir"),
            (Pos::Pronoun(PronounKind::Quantifier), "çoğu") => Some("çok"),
            (Pos::Pronoun(PronounKind::Quantifier), "öbürü") => Some("öbür"),
            (Pos::Pronoun(PronounKind::Quantifier), "birçoğu") => Some("birçok"),
            _ => None,
        };
        // Zemberek: bileşik isme iyeliksiz sahte kök (atkuyruğu → atkuyruk), yumuşamasız.
        if let (Some(b), Pos::Noun | Pos::ProperNoun | Pos::Adjective) = (&k.bilesik_kok, k.tur) {
            self.govde_kaydet(Govde {
                kok: i,
                yuzey: b.clone(),
                unlu_ister: None,
                degisik_zamir: false,
                bilesik_govde: true,
                fiil: FiilGovde::Yok,
            });
        }
        if let Some(o) = ozel {
            self.govde_kaydet(Govde {
                kok: i,
                yuzey: o.to_string(),
                unlu_ister: None,
                degisik_zamir: true,
                bilesik_govde: false,
                fiil: FiilGovde::Yok,
            });
        }
        self.kokler.push(k);
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn govde_kurallari() {
        let oz = |y, d, i| Oznitelik {
            yumusama: y,
            dusme: d,
            ikizlesme: i,
            ters_uyum: false,
            ortuk_cogul: false,
            bilesik: false,
            ..Oznitelik::default()
        };
        assert_eq!(
            degisik_govde("kitap", &oz(true, false, false)).as_deref(),
            Some("kitab")
        );
        assert_eq!(
            degisik_govde("renk", &oz(true, false, false)).as_deref(),
            Some("reng")
        );
        assert_eq!(
            degisik_govde("burun", &oz(false, true, false)).as_deref(),
            Some("burn")
        );
        assert_eq!(
            degisik_govde("hak", &oz(false, false, true)).as_deref(),
            Some("hakk")
        );
    }

    #[test]
    fn satir_cozumu() {
        let k = satir("kitap").unwrap();
        assert!(k.oz.yumusama);
        let f = satir("kanıtlamak").unwrap();
        assert_eq!((f.tur, f.kok.as_str()), (Pos::Verb, "kanıtla"));
        assert!(f.oz.ilerleyen_dusme && f.oz.aorist_i && f.oz.ettirgen_t);
        assert!(satir("gitmek [A:Voicing]").unwrap().oz.aorist_a);
        assert!(!satir("riayet [A:NoVoicing]").unwrap().oz.yumusama);
        assert_eq!(satir("Abad [P: Noun,Prop]").unwrap().tur, Pos::ProperNoun);
    }
}
