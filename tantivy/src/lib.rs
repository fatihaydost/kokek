//! Tantivy için Türkçe tokenizer. Her kelime kokek ile çözümlenir ve olası her kök aynı
//! pozisyonda ayrı terim olarak yayılır (`kitaplarımızdan` → `kitap`, `yüzü` → `yüz`).
//! Arama için belirsizlik gidermeye gerek yok: bütün kökleri indekslemek, sorguda da aynı
//! analizörü kullanmak yeter. Çözülemeyen kelime küçük harfle olduğu gibi kalır.
//!
//! ```no_run
//! let mut index = tantivy::Index::create_in_ram(tantivy::schema::Schema::builder().build());
//! kokek_tantivy::kaydet(&index);
//! ```

use std::sync::{Arc, OnceLock};

use kokek::{Cozumleyici, ses};
use tantivy::Index;
use tantivy::tokenizer::{TextAnalyzer, Token, TokenStream, Tokenizer};

/// Şemada `set_tokenizer` ile verilecek ad.
pub const AD: &str = "kokek";

static PAYLASILAN: OnceLock<Arc<Cozumleyici>> = OnceLock::new();

/// Sözlüğü süreç başına bir kez yükleyen tokenizer; kopyaları aynı çözümleyiciyi paylaşır.
#[derive(Clone)]
pub struct KokekTokenizer {
    cozumleyici: Arc<Cozumleyici>,
    tokenlar: Vec<Token>,
}

impl Default for KokekTokenizer {
    fn default() -> Self {
        KokekTokenizer {
            cozumleyici: PAYLASILAN
                .get_or_init(|| Arc::new(Cozumleyici::new()))
                .clone(),
            tokenlar: Vec::new(),
        }
    }
}

/// Tokenizer'ı `AD` adıyla indekse kaydeder.
pub fn kaydet(index: &Index) {
    index
        .tokenizers()
        .register(AD, TextAnalyzer::from(KokekTokenizer::default()));
}

impl KokekTokenizer {
    /// Kelimenin indekslenecek terimleri: olası kökler (tekrarsız), yoksa küçük harfli kelime.
    pub fn terimler(&self, kelime: &str) -> Vec<String> {
        let mut t: Vec<String> = Vec::new();
        for a in self.cozumleyici.cozumle(kelime) {
            if !t.contains(&a.kok) {
                t.push(a.kok);
            }
        }
        if t.is_empty() {
            // Kesmeden sonrası ek sayılır (Xyz'den → xyz); şapka sorguyla eşleşsin diye atılır.
            let govde = kelime.split(kesme_mi).next().unwrap_or(kelime);
            t.push(ses::sapkasiz(&ses::kucult(govde)));
        }
        t
    }
}

fn kesme_mi(c: char) -> bool {
    c == '\'' || c == '’'
}

impl Tokenizer for KokekTokenizer {
    type TokenStream<'a> = KokekAkis<'a>;

    fn token_stream<'a>(&'a mut self, metin: &'a str) -> KokekAkis<'a> {
        self.tokenlar.clear();
        let mut pozisyon = 0;
        for (bas, son) in kelimeler(metin) {
            for terim in self.terimler(&metin[bas..son]) {
                self.tokenlar.push(Token {
                    offset_from: bas,
                    offset_to: son,
                    position: pozisyon,
                    text: terim,
                    position_length: 1,
                });
            }
            pozisyon += 1;
        }
        KokekAkis {
            tokenlar: &mut self.tokenlar,
            sira: None,
        }
    }
}

/// Harf ve rakam dizileri; kelime içindeki kesme işareti kelimeye dahildir (Ankara'ya).
fn kelimeler(metin: &str) -> Vec<(usize, usize)> {
    let mut sonuc = Vec::new();
    let mut bas: Option<usize> = None;
    let mut onceki_kesme = false;
    for (i, c) in metin.char_indices() {
        if c.is_alphanumeric() {
            bas.get_or_insert(i);
            onceki_kesme = false;
        } else if kesme_mi(c) && bas.is_some() && !onceki_kesme {
            onceki_kesme = true;
        } else if let Some(b) = bas.take() {
            let son = if onceki_kesme { i - c_len(metin, i) } else { i };
            sonuc.push((b, son));
            onceki_kesme = false;
        }
    }
    if let Some(b) = bas {
        let mut son = metin.len();
        if onceki_kesme {
            son -= metin[..son].chars().last().map_or(0, char::len_utf8);
        }
        sonuc.push((b, son));
    }
    sonuc
}

/// `i`'den hemen önceki karakterin (kesme) bayt uzunluğu.
fn c_len(metin: &str, i: usize) -> usize {
    metin[..i].chars().last().map_or(0, char::len_utf8)
}

pub struct KokekAkis<'a> {
    tokenlar: &'a mut Vec<Token>,
    sira: Option<usize>,
}

impl TokenStream for KokekAkis<'_> {
    fn advance(&mut self) -> bool {
        let s = self.sira.map_or(0, |s| s + 1);
        self.sira = Some(s);
        s < self.tokenlar.len()
    }

    fn token(&self) -> &Token {
        &self.tokenlar[self.sira.unwrap_or(0)]
    }

    fn token_mut(&mut self) -> &mut Token {
        &mut self.tokenlar[self.sira.unwrap_or(0)]
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    fn akis(metin: &str) -> Vec<(String, usize)> {
        let mut t = KokekTokenizer::default();
        let mut a = t.token_stream(metin);
        let mut v = Vec::new();
        while a.advance() {
            v.push((a.token().text.clone(), a.token().position));
        }
        v
    }

    #[test]
    fn kokler_ayni_pozisyonda() {
        let v = akis("Kitaplarımızdan, Ankara'ya; balıkçı' bal");
        assert!(v.contains(&("kitap".into(), 0)), "{v:?}");
        assert!(v.contains(&("ankara".into(), 1)), "{v:?}");
        assert!(v.iter().any(|(t, p)| t == "balık" && *p == 2), "{v:?}");
        assert!(v.contains(&("bal".into(), 3)), "{v:?}");
        assert!(!v.iter().any(|(t, p)| t == "bal" && *p == 2), "{v:?}");
    }

    #[test]
    fn kelime_sinirlari() {
        let m = "ab'cd 'x y' z’ ";
        let k: Vec<&str> = kelimeler(m).iter().map(|&(b, s)| &m[b..s]).collect();
        assert_eq!(k, ["ab'cd", "x", "y", "z"]);
    }

    #[test]
    fn cozulemeyen_kelime() {
        let t = KokekTokenizer::default();
        assert_eq!(t.terimler("Qwrtz'den"), ["qwrtz"]);
    }
}
