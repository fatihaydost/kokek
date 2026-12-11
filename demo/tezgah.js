/**
 * kokek etkileşimli vitrin motoru (sıfır bağımlılık, ES modülü).
 * Bileşenler:
 * 1. Hero canlı kelime çözümleyici
 * 2. Canlı 3'lü Türkçe belge araması (Düz vs. Snowball 3.1.1 vs. kokek)
 * 3. Cümle morfoloji tezgâhı + özel sözlük (.dict) + tembel yüklü ./norm.kkn1 normalleştirme/yazım sekmesi
 * 4. Kurulum kod sekmeleri (ARIA tablist, ok tuşları) ve panoya kopyalama
 *
 * Lisans: MIT OR Apache-2.0
 */

import { load, yukle } from "./kokek.js";

export const HERO_ORNEKLER = [
  "kitaplarımızdan",
  "kulaklığım",
  "gönlümüzden",
  "isiktan"
];

export const VARSAYILAN_OZEL_SOZLUK = "Docker [P:Prop]\nTogg [P:Prop]\nSolva [P:Prop]";

export const ORNEKLER = [
  {
    etiket: "Bağlam",
    metin: "Doğadan ilham alan bakanlık, 1923'te kurulan Cumhuriyet'in 100. yılını kutladı.",
    esnek: false
  },
  {
    etiket: "Gövde",
    metin: "Gözlükçüler yeni kulaklığımı ve kitaplığımızda biriken okuyucuların notlarını inceledi.",
    esnek: false
  },
  {
    etiket: "Eş sesli",
    metin: "Yüzü güldü ama yüz metre yüzdü; kazı alanında kazlar vardı.",
    esnek: false
  },
  {
    etiket: "ASCII",
    metin: "Ogrencilerimiz sirketin yeni urun fiyatlari listesini inceledi, kitabini isikta okudu.",
    esnek: true
  }
];

export const SPAN_OP_ETIKET = Object.freeze({
  Deascii: "deascii",
  Elongation: "uzatma",
  InformalVerb: "konuşma",
  Shorthand: "kısaltma",
  Typo: "yazım",
  Split: "bölme",
  Merge: "birleştirme",
  ProperCasing: "özel ad",
  Apostrophe: "kesme"
});

export const NORM_ORNEKLER = [
  {
    etiket: "Sosyal medya",
    kip: "normalize",
    metin: "iyi aksamlar ismail bugun umraniyede cok guzel kahve ictim ama yarin geliyom tabiki :)"
  },
  {
    etiket: "Konuşma dili",
    kip: "normalize",
    metin: "slm arkadaslar cokkk guzel olmus braz gec kaldim simdi gidiyom hersey harika #kokek"
  },
  {
    etiket: "ASCII metin",
    kip: "deasciify",
    metin: "Ogrencilerimiz sirketin yeni urun fiyatlari listesini inceledi, kitabini isikta okudu."
  },
  {
    etiket: "Yazım hatası",
    kip: "spell",
    metin: "Bugun kutuphaneden yeni bir ktiap aldim ve aksam eve gidip okudum."
  }
];

export const EK_AD = {
  A1sg: "1. tekil kişi", A2sg: "2. tekil kişi", A3sg: "3. tekil",
  A1pl: "1. çoğul kişi", A2pl: "2. çoğul kişi", A3pl: "çoğul",
  P1sg: "iyelik 1. tekil", P2sg: "iyelik 2. tekil", P3sg: "iyelik 3. tekil",
  P1pl: "iyelik 1. çoğul", P2pl: "iyelik 2. çoğul", P3pl: "iyelik 3. çoğul", Pnon: "iyeliksiz",
  Nom: "yalın hâl", Acc: "belirtme hâli", Dat: "yönelme hâli", Loc: "bulunma hâli",
  Abl: "ayrılma hâli", Gen: "tamlayan hâli", Ins: "vasıta hâli", Equ: "eşitlik (-cA)",
  Past: "görülen geçmiş", Narr: "duyulan geçmiş", Fut: "gelecek zaman", Aor: "geniş zaman",
  Prog1: "şimdiki (-Iyor)", Prog2: "şimdiki (-mAktA)", Opt: "istek kipi", Desr: "dilek-şart",
  Cond: "şart (-sA)", Neces: "gereklilik (-mAlI)", Imp: "emir kipi", Cop: "bildirme (-dIr)",
  Neg: "olumsuzluk", Unable: "yetersizlik (-AmA)", Able: "yeterlik (-Abil)",
  Caus: "ettirgen", Pass: "edilgen", Pres: "ek-fiil geniş",
  PastPart: "sıfat-fiil (-dIk)", FutPart: "sıfat-fiil (-AcAk)", PresPart: "sıfat-fiil (-An)",
  AorPart: "sıfat-fiil (-Ir)", NarrPart: "sıfat-fiil (-mIş)",
  Inf1: "isim-fiil (-mAk)", Inf2: "isim-fiil (-mA)", Inf3: "isim-fiil (-Iş)",
  When: "ulaç (-IncA)", ByDoingSo: "ulaç (-ArAk)", While: "ulaç (-kEn)",
  AfterDoingSo: "ulaç (-Ip)", WithoutHavingDoneSo: "ulaç (-mAdAn)",
  WithoutBeingAbleToHaveDoneSo: "ulaç (-AmAdAn)", AsLongAs: "ulaç (-dIkçA)",
  SinceDoingSo: "ulaç (-AlI)", AsIf: "gibi (-cAsInA)", Adamantly: "ulaç (-AsIyA)",
  Become: "isimden fiil (-lAş)", Acquire: "isimden fiil (-lAn)",
  Ness: "isim yapım (-lIk)", With: "sıfat yapım (-lI)", Without: "sıfat yapım (-sIz)",
  Rel: "ilgi eki (-ki)", Related: "ilişki (-sAl)", Agt: "meslek/eden (-cI)",
  Dim: "küçültme (-cIk)", JustLike: "benzerlik (-ImsI)", FeelLike: "istek (-sI)",
  Ly: "zarf yapım (-cA)", ActOf: "eylem adı", NotState: "olumsuz durum (-mAzlIk)",
  Hastily: "tezlik (-Iver)", Stay: "sürerlik (-Akal)", Start: "başlama (-Akoy)",
  Repeat: "tekrar (-Adur)", Almost: "yaklaşma (-Ayaz)", EverSince: "beri", Zero: "sıfır geçiş"
};

export const TUR_AD = {
  Noun: "İsim", ProperNoun: "Özel İsim", Abbreviation: "Kısaltma", Pronoun: "Zamir",
  Verb: "Fiil", Adjective: "Sıfat", Numeral: "Sayı", Adverb: "Zarf",
  Postposition: "Edat", Question: "Soru Eki", Conjunction: "Bağlaç",
  Interjection: "Ünlem", Determiner: "Belirleyici", Duplicator: "İkileme",
  Isim: "İsim", OzelIsim: "Özel İsim", Ozel: "Özel İsim", Kisaltma: "Kısaltma", Zamir: "Zamir",
  Fiil: "Fiil", Sifat: "Sıfat", Sayi: "Sayı", Zarf: "Zarf", Edat: "Edat", Soru: "Soru Eki",
  Baglac: "Bağlaç", Unlem: "Ünlem", Belirleyici: "Belirleyici", Ikileme: "İkileme"
};

export const PARCA_TUR_AD = {
  word: "kelime", number: "sayı", punctuation: "noktalama", address: "adres / bağlantı",
  kelime: "kelime", sayi: "sayı", noktalama: "noktalama", adres: "adres / bağlantı"
};

export const ARAMA_BELGELERI = [
  { no: "B01", metin: "Çocuk kütüphaneden aldığı kitabı bitiremedi, son bölümü okuyamadı." },
  { no: "B02", metin: "Akşamları sessiz bir kitaplıkta roman okumayı çok sever." },
  { no: "B03", metin: "Parlak ışıktan gözlerimiz kamaştı, perdeyi kapattık." },
  { no: "B04", metin: "Gönlümüzden geçen dilek nihayet gerçek oldu." },
  { no: "B05", metin: "Irmak bahar yağmurlarıyla taştı, eski köprüyü su bastı." },
  { no: "B06", metin: "Doğadan ilham alan mimarlar ahşap malzeme seçti." },
  { no: "B07", metin: "Sabah güneş erkenden doğdu, ufuk kızıla boyandı." },
  { no: "B08", metin: "Bakanlık enerji verimliliği için kapsamlı yönetmelik yayımladı." },
  { no: "B09", metin: "Öğrenci sınavdan önce kırılan çerçevesi yerine yeni gözlük aldı." },
  { no: "B10", metin: "Geliştirici ekip Dockerdan konteyner imajı indirdi ve teknik podcastleri dinledi." },
  { no: "B11", metin: "Solva'nın araştırma ekibi Toggdan gelen batarya verilerini şirketin sunucusunda inceledi." },
  { no: "B12", metin: "Kahvaltıda petek bal vardı; tezgahtaki taze balıklar ise erkenden bitti." },
  { no: "B13", metin: "Soğuk rüzgârdan kulaklarımız üşüdü, atkıyı sıkıca sardık." },
  { no: "B14", metin: "Usta gözlükçüler ince camı onardı, kulaklığını masaya bıraktı." },
  { no: "B15", metin: "Mağazamızdaki yeni ürün fiyatları yarın güncellenecek." }
];

export const HAZIR_SORGULAR = [
  {
    sorgu: "isiktan",
    etiket: "ASCII",
    ilgili: ["B03"],
    not: "Türkçe klavyesiz ASCII sorgu: Snowball 'isiktan' kelimesini 'ışıktan' ile eşleştiremez; kokek ses uyumu doğrulamasıyla 'ışık' kökünü bulur."
  },
  {
    sorgu: "kulakligim",
    etiket: "gövde",
    ilgili: ["B14"],
    onerilenKip: "govde",
    not: "Derin kök kipinde 'kulak' üzerinden B13 ('kulaklarımız') de gelir; Gövde kipinde 'kulaklık' korunur ve yalnız B14 eşleşir.",
    notGovde: "Gövde kipi + ASCII: Snowball 0 sonuç döner; kokek yapım ekini koruyarak ('kulaklık') 'kulaklarımız' (B13) olmadan yalnız B14'ü bulur."
  },
  {
    sorgu: "okuyamadim",
    etiket: "fiil",
    ilgili: ["B01", "B02"],
    not: "Fiil çekimi + ASCII: Snowball B02'deki 'okumayı' çekimini kaçırır; kokek her iki belgeyi 'oku' kökünde birleştirir."
  },
  {
    sorgu: "doğa",
    etiket: "eş sesli",
    ilgili: ["B06"],
    not: "Snowball 'doğa' ve 'doğdu' kelimelerini 'dok' biçimine kesip ilgili B06'yı kaçırır, ilgisiz 'güneş doğdu' (B07) belgesini yanlış getirir."
  },
  {
    sorgu: "gönül",
    etiket: "ünlü düşmesi",
    ilgili: ["B04"],
    not: "Snowball 'Gönlümüzden' kelimesini 'gönl' olarak kesip eşleştiremez; kokek düşen ünlüyü onararak 'gönül' kökünü bulur."
  }
];

export const KOD_SEKMELERI = [
  {
    anahtar: "rust",
    etiket: "Rust",
    kod: `// Cargo.toml (crates.io yayımı henüz yok; git bağımlılığı):
// kokek = { git = "https://github.com/fatihaydost/kokek", features = ["norm"] }
use kokek::norm::{NormalizeOptions, Normalizer, SpanOp};
use kokek::{AnalysisMode, Analyzer, MorphemeId::*, Pos, SuffixSpec};

fn main() -> kokek::Result<()> {
    let analyzer = Analyzer::new();
    assert_eq!(analyzer.root("kulaklığım"), "kulak");
    assert_eq!(analyzer.stem("kulaklığım"), "kulaklık");
    assert_eq!(analyzer.generate("kitap", Pos::Noun, &[A3pl, P1pl, Abl])?, ["kitaplarımızdan"]);
    assert_eq!(analyzer.attach("1923", &SuffixSpec::parse("da")?), "1923'te");
    assert_eq!(analyzer.with_mode(AnalysisMode::Flexible).stem("kulakligim"), "kulaklık");

    let norm = Normalizer::new(&analyzer);
    assert_eq!(norm.deasciify("iyi aksamlar"), "iyi akşamlar");
    let detailed = norm.normalize_detailed("tabiki evde kaldım", NormalizeOptions::default());
    assert_eq!(detailed.text, "tabii ki evde kaldım");
    assert_eq!(detailed.edits[0].op, SpanOp::Split);
    Ok(())
}`
  },
  {
    anahtar: "cli",
    etiket: "CLI",
    kod: `# Kaynaktan kurulum (crates.io yayımı henüz yok):
cargo install --git https://github.com/fatihaydost/kokek kokek-cli

kokek deasciify "iyi aksamlar"
kokek deasciify --circumflex restore "hikaye ruzgar"
kokek normalize -f json "tabiki evde kaldım"
kokek spell --context "iyi aksamlar"
kokek inspect crates/kokek-norm/data/norm.kkn1`
  },
  {
    anahtar: "python",
    etiket: "Python",
    kod: `# Kaynaktan kurulum (PyPI yayımı henüz yok):
# maturin develop --release --manifest-path python/Cargo.toml
from kokek import Analyzer, Normalizer, fallback_root

a = Analyzer()
n = Normalizer(analyzer=a)

assert a.root("kulakligim", flexible=True) == "kulak"
assert a.stem("kulakligim", flexible=True) == "kulaklık"
assert a.generate("kitap", "Noun", ["A3pl", "P1pl", "Abl"]) == ["kitaplarımızdan"]
assert a.attach("1923", "da") == "1923'te"
assert fallback_root("Dockerdan") == "docker"
assert n.deasciify("iyi aksamlar") == "iyi akşamlar"
assert n.normalize("tabiki evde kaldım") == "tabii ki evde kaldım"`
  },
  {
    anahtar: "wasm",
    etiket: "JS / WASM",
    kod: `// Kaynaktan derleme: ./tools/wasm.sh (npm yayımı henüz yok)
import { load } from "./kokek.js";

const a = await load("./kokek_wasm.wasm");
console.log(a.stem("kulakligim", { flexible: true }));             // "kulaklık"
console.log(a.generate("kitap", "Noun", ["A3pl", "P1pl", "Abl"])); // ["kitaplarımızdan"]
console.log(a.attach("1923", "da"));                               // "1923'te"

await a.loadNormalizer("./norm.kkn1");                             // tembel yükleme (8,17 MB)
console.log(a.deasciify("iyi aksamlar"));                          // "iyi akşamlar"
console.log(a.normalize("tabiki evde kaldım"));                    // "tabii ki evde kaldım"
a.unloadNormalizer();`
  }
];

/* Tantivy 0.27 SimpleTokenizer + LowerCaser + Stemmer(Language::Turkish) (Snowball 3.1.1) birebir portu */
const SB_UNLU = new Set(["a", "e", "ı", "i", "o", "ö", "u", "ü"]);
const SB_DAR_UNLU = new Set(["ı", "i", "u", "ü"]);
const SB_UYUM = {
  a: new Set(["a", "ı", "o", "u"]),
  e: new Set(["e", "i", "ö", "ü"]),
  ı: new Set(["a", "ı"]),
  i: new Set(["e", "i"]),
  o: new Set(["o", "u"]),
  ö: new Set(["ö", "ü"]),
  u: new Set(["o", "u"]),
  ü: new Set(["ö", "ü"])
};
const sbDiz = (liste) => [...liste].sort((a, b) => b.length - a.length);
const SB_IYELIK = sbDiz(["m", "n", "miz", "niz", "muz", "nuz", "mız", "nız", "müz", "nüz"]);
const SB_LARI = ["leri", "ları"];
const SB_NI = ["ni", "nu", "nı", "nü"];
const SB_IN = ["in", "un", "ın", "ün"];
const SB_NA = ["na", "ne"];
const SB_DA = ["da", "ta", "de", "te"];
const SB_NDA = ["nda", "nde"];
const SB_DAN = ["dan", "tan", "den", "ten"];
const SB_NDAN = ["ndan", "nden"];
const SB_LA = ["la", "le"];
const SB_CA = ["ca", "ce"];
const SB_IM = ["im", "um", "ım", "üm"];
const SB_SIN = ["sin", "sun", "sın", "sün"];
const SB_IZ = ["iz", "uz", "ız", "üz"];
const SB_SINIZ = ["siniz", "sunuz", "sınız", "sünüz"];
const SB_LAR = ["lar", "ler"];
const SB_NIZ = ["niz", "nuz", "nız", "nüz"];
const SB_DIR = ["dir", "tir", "dur", "tur", "dır", "tır", "dür", "tür"];
const SB_CASINA = ["casına", "cesine"];
const SB_DI = sbDiz([
  "di", "ti", "dik", "tik", "duk", "tuk", "dık", "tık", "dük", "tük",
  "dim", "tim", "dum", "tum", "dım", "tım", "düm", "tüm",
  "din", "tin", "dun", "tun", "dın", "tın", "dün", "tün",
  "du", "tu", "dı", "tı", "dü", "tü"
]);
const SB_SA = sbDiz(["sa", "se", "sak", "sek", "sam", "sem", "san", "sen"]);
const SB_MIS = ["miş", "muş", "mış", "müş"];
const SB_YUMUSAMA = { b: "p", c: "ç", d: "t", ğ: "k" };

export function snowballTurkceKok(girdi) {
  let s = girdi;
  let c = 0;
  let l = s.length;
  let lb = 0;
  let bra = 0;
  let ket = 0;

  const kes = (yeni) => {
    const fark = yeni.length - (ket - bra);
    s = s.slice(0, bra) + yeni + s.slice(ket);
    l += fark;
    if (c >= ket) c += fark;
    else if (c > bra) c = bra;
    ket = bra + yeni.length;
  };
  const sil = () => kes("");
  const sonek = (ek) => {
    if (c - lb < ek.length || !s.endsWith(ek, c)) return false;
    c -= ek.length;
    return true;
  };
  const listeden = (liste) => {
    for (const ek of liste) {
      if (c - lb >= ek.length && s.endsWith(ek, c)) {
        c -= ek.length;
        return ek;
      }
    }
    return null;
  };
  const grupGeri = (kume) => {
    if (c <= lb || !kume.has(s[c - 1])) return false;
    c -= 1;
    return true;
  };
  const grupDisiGeri = (kume) => {
    if (c <= lb || kume.has(s[c - 1])) return false;
    c -= 1;
    return true;
  };
  const grubaGitGeri = (kume) => {
    while (c > lb) {
      if (kume.has(s[c - 1])) return true;
      c -= 1;
    }
    return false;
  };
  const unluUyumu = () => {
    const v1 = l - c;
    if (!grubaGitGeri(SB_UNLU)) return false;
    const sonUnlu = s[c - 1];
    c -= 1;
    const beklenen = SB_UYUM[sonUnlu];
    if (!beklenen || !grubaGitGeri(beklenen)) return false;
    c = l - v1;
    return true;
  };
  const opsiyonelUnsuz = (harf) => {
    const v1 = l - c;
    if (sonek(harf)) {
      const v2 = l - c;
      if (grupGeri(SB_UNLU)) { c = l - v2; return true; }
    }
    c = l - v1;
    if (sonek(harf)) return false;
    const v3 = l - c;
    if (c <= lb) return false;
    c -= 1;
    if (!grupGeri(SB_UNLU)) return false;
    c = l - v3;
    return true;
  };
  const iyelik = () => {
    if (!listeden(SB_IYELIK)) return false;
    const v1 = l - c;
    if (grupGeri(SB_DAR_UNLU)) {
      const v2 = l - c;
      if (grupDisiGeri(SB_UNLU)) { c = l - v2; return true; }
    }
    c = l - v1;
    if (grupGeri(SB_DAR_UNLU)) return false;
    const v3 = l - c;
    if (c <= lb) return false;
    c -= 1;
    if (!grupDisiGeri(SB_UNLU)) return false;
    c = l - v3;
    return true;
  };
  const sU = () => unluUyumu() && grupGeri(SB_DAR_UNLU) && opsiyonelUnsuz("s");
  const lArI = () => Boolean(listeden(SB_LARI));
  const nUn = () => unluUyumu() && Boolean(listeden(SB_IN)) && opsiyonelUnsuz("n");
  const DA = () => unluUyumu() && Boolean(listeden(SB_DA));
  const ndA = () => unluUyumu() && Boolean(listeden(SB_NDA));
  const yUm = () => unluUyumu() && Boolean(listeden(SB_IM)) && opsiyonelUnsuz("y");
  const sUn = () => unluUyumu() && Boolean(listeden(SB_SIN));
  const yUz = () => unluUyumu() && Boolean(listeden(SB_IZ)) && opsiyonelUnsuz("y");
  const sUnUz = () => Boolean(listeden(SB_SINIZ));
  const lAr = () => unluUyumu() && Boolean(listeden(SB_LAR));
  const DUr = () => unluUyumu() && Boolean(listeden(SB_DIR));
  const yDU = () => unluUyumu() && Boolean(listeden(SB_DI)) && opsiyonelUnsuz("y");
  const ysA = () => Boolean(listeden(SB_SA)) && opsiyonelUnsuz("y");
  const ymUs = () => unluUyumu() && Boolean(listeden(SB_MIS)) && opsiyonelUnsuz("y");

  const kiZinciri = () => {
    ket = c;
    if (!sonek("ki")) return false;
    const v1 = l - c;
    if (DA()) {
      bra = c; sil();
      const v2 = l - c;
      ket = c;
      const v3 = l - c;
      if (lAr()) {
        bra = c; sil();
        const v4 = l - c;
        if (!kiZinciri()) c = l - v4;
        return true;
      }
      c = l - v3;
      if (!iyelik()) { c = l - v2; return true; }
      bra = c; sil();
      const v5 = l - c;
      ket = c;
      if (!lAr()) { c = l - v5; return true; }
      bra = c; sil();
      if (!kiZinciri()) c = l - v5;
      return true;
    }
    c = l - v1;
    if (nUn()) {
      bra = c; sil();
      const v6 = l - c;
      ket = c;
      const v7 = l - c;
      if (lArI()) { bra = c; sil(); return true; }
      c = l - v7;
      ket = c;
      const v8 = l - c;
      let ok = iyelik();
      if (!ok) { c = l - v8; ok = sU(); }
      if (ok) {
        bra = c; sil();
        const v9 = l - c;
        ket = c;
        if (!lAr()) { c = l - v9; return true; }
        bra = c; sil();
        if (!kiZinciri()) c = l - v9;
        return true;
      }
      c = l - v7;
      if (!kiZinciri()) c = l - v6;
      return true;
    }
    c = l - v1;
    if (!ndA()) return false;
    const v10 = l - c;
    if (lArI()) { bra = c; sil(); return true; }
    c = l - v10;
    if (sU()) {
      bra = c; sil();
      const v11 = l - c;
      ket = c;
      if (!lAr()) { c = l - v11; return true; }
      bra = c; sil();
      if (!kiZinciri()) c = l - v11;
      return true;
    }
    c = l - v10;
    return kiZinciri();
  };

  let basKesme = 0;
  while (basKesme < s.length && s[basKesme] === "'") basKesme++;
  if (basKesme > 0 && basKesme < s.length) {
    s = s.slice(basKesme);
    l = s.length;
  }
  if (l >= 2) {
    const icKesme = s.indexOf("'", 2);
    if (icKesme !== -1) {
      s = s.slice(0, icKesme);
      l = s.length;
    }
  }

  let unluSayisi = 0;
  for (let i = 0; i < l; i++) {
    if (SB_UNLU.has(s[i]) && ++unluSayisi >= 2) break;
  }
  if (unluSayisi < 2) return s;

  lb = 0;
  c = l;
  const v7 = l - c;
  let isimDevam = true;

  (() => {
    ket = c;
    const v8 = l - c;
    const v9 = l - c;
    if (ymUs() || (c = l - v9, yDU()) || (c = l - v9, ysA()) || (c = l - v9, sonek("ken") && opsiyonelUnsuz("y"))) {
      bra = c; sil(); return;
    }
    c = l - v8;
    if (listeden(SB_CASINA)) {
      const v10 = l - c;
      if (!(sUnUz() || (c = l - v10, lAr()) || (c = l - v10, yUm()) || (c = l - v10, sUn()) || (c = l - v10, yUz()))) {
        c = l - v10;
      }
      if (ymUs()) { bra = c; sil(); return; }
    }
    c = l - v8;
    if (lAr()) {
      bra = c; sil();
      const v11 = l - c;
      ket = c;
      const v12 = l - c;
      if (!(DUr() || (c = l - v12, yDU()) || (c = l - v12, ysA()) || (c = l - v12, ymUs()))) {
        c = l - v11;
      }
      isimDevam = false;
      bra = c; sil(); return;
    }
    c = l - v8;
    if (unluUyumu() && listeden(SB_NIZ)) {
      const v13 = l - c;
      if (yDU() || (c = l - v13, ysA())) { bra = c; sil(); return; }
    }
    c = l - v8;
    const v14 = l - c;
    if (sUnUz() || (c = l - v14, yUz()) || (c = l - v14, sUn()) || (c = l - v14, yUm())) {
      bra = c; sil();
      const v15 = l - c;
      ket = c;
      if (!ymUs()) c = l - v15;
      bra = c; sil(); return;
    }
    c = l - v8;
    if (!DUr()) return;
    bra = c; sil();
    const v16 = l - c;
    ket = c;
    const v17 = l - c;
    if (!(sUnUz() || (c = l - v17, lAr()) || (c = l - v17, yUm()) || (c = l - v17, sUn()) || (c = l - v17, yUz()))) {
      c = l - v17;
    }
    if (!ymUs()) c = l - v16;
    bra = c; sil();
  })();

  c = l - v7;
  if (!isimDevam) return s;

  const v18 = l - c;
  (() => {
    const v19 = l - c;
    ket = c;
    if (lAr()) {
      bra = c; sil();
      const v20 = l - c;
      if (!kiZinciri()) c = l - v20;
      return;
    }
    c = l - v19;
    ket = c;
    if (unluUyumu() && listeden(SB_CA) && opsiyonelUnsuz("n")) {
      bra = c; sil();
      const v21 = l - c;
      const v22 = l - c;
      ket = c;
      if (lArI()) { bra = c; sil(); return; }
      c = l - v22;
      ket = c;
      const v23 = l - c;
      if (iyelik() || (c = l - v23, sU())) {
        bra = c; sil();
        const v24 = l - c;
        ket = c;
        if (!lAr()) { c = l - v24; return; }
        bra = c; sil();
        if (!kiZinciri()) c = l - v24;
        return;
      }
      c = l - v22;
      ket = c;
      if (!lAr()) { c = l - v21; return; }
      bra = c; sil();
      if (!kiZinciri()) c = l - v21;
      return;
    }
    c = l - v19;
    ket = c;
    const v25 = l - c;
    if (ndA() || (c = l - v25, unluUyumu() && Boolean(listeden(SB_NA)))) {
      const v26 = l - c;
      if (lArI()) { bra = c; sil(); return; }
      c = l - v26;
      if (sU()) {
        bra = c; sil();
        const v27 = l - c;
        ket = c;
        if (!lAr()) { c = l - v27; return; }
        bra = c; sil();
        if (!kiZinciri()) c = l - v27;
        return;
      }
      c = l - v26;
      if (kiZinciri()) return;
    }
    c = l - v19;
    ket = c;
    const v28 = l - c;
    if ((unluUyumu() && Boolean(listeden(SB_NDAN))) || (c = l - v28, unluUyumu() && Boolean(listeden(SB_NI)))) {
      const v29 = l - c;
      if (sU()) {
        bra = c; sil();
        const v30 = l - c;
        ket = c;
        if (!lAr()) { c = l - v30; return; }
        bra = c; sil();
        if (!kiZinciri()) c = l - v30;
        return;
      }
      c = l - v29;
      if (lArI()) return;
    }
    c = l - v19;
    ket = c;
    if (unluUyumu() && listeden(SB_DAN)) {
      bra = c; sil();
      const v31 = l - c;
      ket = c;
      const v32 = l - c;
      if (iyelik()) {
        bra = c; sil();
        const v33 = l - c;
        ket = c;
        if (!lAr()) { c = l - v33; return; }
        bra = c; sil();
        if (!kiZinciri()) c = l - v33;
        return;
      }
      c = l - v32;
      if (lAr()) {
        bra = c; sil();
        const v34 = l - c;
        if (!kiZinciri()) c = l - v34;
        return;
      }
      c = l - v32;
      if (!kiZinciri()) c = l - v31;
      return;
    }
    c = l - v19;
    ket = c;
    const v35 = l - c;
    if (nUn() || (c = l - v35, unluUyumu() && Boolean(listeden(SB_LA)) && opsiyonelUnsuz("y"))) {
      bra = c; sil();
      const v36 = l - c;
      const v37 = l - c;
      ket = c;
      if (lAr()) {
        bra = c; sil();
        if (kiZinciri()) return;
      }
      c = l - v37;
      ket = c;
      const v38 = l - c;
      if (iyelik() || (c = l - v38, sU())) {
        bra = c; sil();
        const v39 = l - c;
        ket = c;
        if (!lAr()) { c = l - v39; return; }
        bra = c; sil();
        if (!kiZinciri()) c = l - v39;
        return;
      }
      c = l - v37;
      if (!kiZinciri()) c = l - v36;
      return;
    }
    c = l - v19;
    ket = c;
    if (lArI()) { bra = c; sil(); return; }
    c = l - v19;
    if (kiZinciri()) return;
    c = l - v19;
    ket = c;
    const v40 = l - c;
    let dOk = DA();
    if (!dOk) { c = l - v40; dOk = unluUyumu() && grupGeri(SB_DAR_UNLU) && opsiyonelUnsuz("y"); }
    if (!dOk) {
      c = l - v40;
      if (unluUyumu() && c > lb && (s[c - 1] === "a" || s[c - 1] === "e")) {
        c -= 1;
        dOk = opsiyonelUnsuz("y");
      }
    }
    if (dOk) {
      bra = c; sil();
      const v41 = l - c;
      ket = c;
      const v42 = l - c;
      let pOk = false;
      if (iyelik()) {
        bra = c; sil();
        const v43 = l - c;
        ket = c;
        if (!lAr()) c = l - v43;
        pOk = true;
      } else {
        c = l - v42;
        if (lAr()) pOk = true;
      }
      if (!pOk) { c = l - v41; return; }
      bra = c; sil();
      ket = c;
      if (!kiZinciri()) c = l - v41;
      return;
    }
    c = l - v19;
    ket = c;
    const v44 = l - c;
    if (!(iyelik() || (c = l - v44, sU()))) return;
    bra = c; sil();
    const v45 = l - c;
    ket = c;
    if (!lAr()) { c = l - v45; return; }
    bra = c; sil();
    if (!kiZinciri()) c = l - v45;
  })();

  c = l - v18;
  lb = 0;
  c = l;
  if (s === "ad" || s === "soyad") return s;

  const v48 = l - c;
  (() => {
    ket = c;
    bra = c;
    if (!sonek("d") && !sonek("g")) return;
    if (!grubaGitGeri(SB_UNLU)) return;
    const sonUnlu = s[c - 1];
    if (sonUnlu === "a" || sonUnlu === "ı") kes("ı");
    else if (sonUnlu === "e" || sonUnlu === "i") kes("i");
    else if (sonUnlu === "o" || sonUnlu === "u") kes("u");
    else if (sonUnlu === "ö" || sonUnlu === "ü") kes("ü");
  })();

  c = l - v48;
  if (c > 0 && SB_YUMUSAMA[s[c - 1]]) {
    s = s.slice(0, c - 1) + SB_YUMUSAMA[s[c - 1]] + s.slice(c);
  }
  return s;
}

export function basitKelimeAkisi(metin) {
  const tokenlar = [];
  const kalip = /[\p{Alphabetic}\p{Number}]+/gu;
  let eslesme;
  while ((eslesme = kalip.exec(metin)) !== null) {
    const yuzey = eslesme[0];
    const kucuk = yuzey.toLowerCase();
    tokenlar.push({
      yuzey,
      bas: eslesme.index,
      son: eslesme.index + yuzey.length,
      duz: kucuk,
      snowball: snowballTurkceKok(kucuk)
    });
  }
  return tokenlar;
}

function parcaTuru(p) {
  return p ? (p.kind ?? p.tur ?? "") : "";
}

function parcaCozumlenebilirMi(p) {
  const t = parcaTuru(p);
  return t === "word" || t === "number" || t === "kelime" || t === "sayi";
}

function parcaNoktalamaMi(p) {
  const t = parcaTuru(p);
  return t === "punctuation" || t === "noktalama";
}

function parcaAdresMi(p) {
  const t = parcaTuru(p);
  return t === "address" || t === "adres";
}

function parcaKelimeMi(p) {
  const t = parcaTuru(p);
  return t === "word" || t === "kelime";
}

function parcaMetni(p) {
  return p ? (p.text ?? p.metin ?? "") : "";
}

function parcaBas(p) {
  return p ? (p.start ?? p.bas ?? 0) : 0;
}

function parcaSon(p) {
  return p ? (p.end ?? p.son ?? 0) : 0;
}

function parcaSecimi(p) {
  return p ? (p.selection ?? p.secim ?? null) : null;
}

function parcaAdaylari(p) {
  return p ? (p.candidates ?? p.adaylar ?? []) : [];
}

function parcaYedekKoku(p) {
  return p ? (p.fallbackRoot ?? p.yedek_kok ?? null) : null;
}

function parcaYedekKokleri(p) {
  return p ? (p.fallbackRoots ?? p.yedek_kokler ?? []) : [];
}

function analizKoku(a) {
  return a ? (a.root ?? a.kok ?? "") : "";
}

function analizGovdesi(a) {
  return a ? (a.stem ?? a.govde ?? analizKoku(a)) : "";
}

function analizSozlukBicimi(a) {
  return a ? (a.dictionaryForm ?? a.lemma ?? "") : "";
}

function analizBolutlemesi(a) {
  return a ? (a.segmentation ?? a.bolutleme ?? "") : "";
}

function analizTuru(a) {
  return a ? (a.pos ?? a.tur ?? "") : "";
}

function analizSonTuru(a) {
  return a ? (a.derivedPos ?? a.son_tur ?? analizTuru(a)) : "";
}

function analizEkleri(a) {
  return a ? (a.morphemes ?? a.ekler ?? []) : [];
}

export function turEtiketi(hamTur) {
  if (!hamTur) return "Belirsiz";
  if (hamTur.startsWith("Zamir") || hamTur.startsWith("Pronoun")) return "Zamir";
  return TUR_AD[hamTur] || hamTur;
}

export function turDonusumEtiketi(analiz) {
  if (!analiz) return "Sözlük dışı (OOV)";
  const hamKok = analizTuru(analiz);
  const hamSon = analizSonTuru(analiz);
  const kokTur = turEtiketi(hamKok);
  const sonTur = turEtiketi(hamSon);
  if (hamSon && sonTur !== kokTur) {
    return `${kokTur} -> ${sonTur}`;
  }
  return kokTur;
}

export function analizEsitMi(a, b) {
  if (!a || !b) return false;
  if (
    analizKoku(a) !== analizKoku(b) ||
    analizGovdesi(a) !== analizGovdesi(b) ||
    analizSozlukBicimi(a) !== analizSozlukBicimi(b) ||
    turEtiketi(analizTuru(a)) !== turEtiketi(analizTuru(b))
  ) {
    return false;
  }
  const ekA = analizEkleri(a);
  const ekB = analizEkleri(b);
  if (ekA.length !== ekB.length) return false;
  for (let i = 0; i < ekA.length; i++) {
    if (
      (ekA[i].id ?? ekA[i].kimlik) !== (ekB[i].id ?? ekB[i].kimlik) ||
      (ekA[i].surface ?? ekA[i].yuzey) !== (ekB[i].surface ?? ekB[i].yuzey)
    ) {
      return false;
    }
  }
  return true;
}

export function yedekAramaTerimi(metin) {
  const kesmesiz = metin.replace(/['’].*$/, "");
  return (kesmesiz || metin)
    .toLocaleLowerCase("tr-TR")
    .replace(/â/g, "a")
    .replace(/î/g, "i")
    .replace(/û/g, "u");
}

export function parcaSecimliKok(p) {
  if (!parcaCozumlenebilirMi(p)) return null;
  const secim = parcaSecimi(p);
  if (secim) return analizKoku(secim);
  return parcaYedekKoku(p) || yedekAramaTerimi(parcaMetni(p));
}

export function parcaSecimliGovde(p) {
  if (!parcaCozumlenebilirMi(p)) return null;
  const secim = parcaSecimi(p);
  if (secim) return analizGovdesi(secim);
  return parcaYedekKoku(p) || yedekAramaTerimi(parcaMetni(p));
}

export function sureBicimle(ms) {
  if (ms < 1) return `${Math.max(1, Math.round(ms * 1000))} µs`;
  return `${ms.toLocaleString("tr-TR", { minimumFractionDigits: 2, maximumFractionDigits: 2 })} ms`;
}

export function baytBicimle(bayt) {
  const mb = bayt / 1_000_000;
  if (mb >= 1) return `${mb.toLocaleString("tr-TR", { minimumFractionDigits: 2, maximumFractionDigits: 2 })} MB`;
  return `${Math.round(bayt / 1000)} KB`;
}

function simdiMs() {
  return typeof performance !== "undefined" && typeof performance.now === "function"
    ? performance.now()
    : Date.now();
}

export function oovParcala(parca) {
  const metin = parcaMetni(parca);
  const hamYedek = parcaYedekKoku(parca);
  const yedekKok = hamYedek || yedekAramaTerimi(metin);
  const kucuk = metin.toLocaleLowerCase("tr-TR");
  const kokHarfSayisi = Array.from(yedekKok).length;
  const metinHarfleri = Array.from(metin);
  if (
    hamYedek &&
    kucuk.startsWith(hamYedek) &&
    Array.from(kucuk).length > kokHarfSayisi
  ) {
    return {
      kok: yedekKok,
      kalanEk: metinHarfleri.slice(kokHarfSayisi).join("")
    };
  }
  return { kok: yedekKok, kalanEk: "" };
}

export function heroCozumleVerisi(cozumleyici, girdiMetni) {
  const temiz = String(girdiMetni || "").trim();
  if (!temiz) {
    return {
      kelimeler: [],
      sureMs: 0,
      ozetTur: "Girdi bekleniyor",
      bolutlemeMetni: "",
      govdeMetni: "",
      notMetni: "Çözümlemek için Türkçe bir kelime veya kısa ifade yazın."
    };
  }

  const t0 = simdiMs();
  const veri = cozumleyici.analyzeText(temiz, { flexible: true });
  let sureMs = simdiMs() - t0;
  if (sureMs < 1 && temiz.length <= 160) {
    let tekrar = 0;
    const tOlc = simdiMs();
    while (tekrar < 16 && simdiMs() - tOlc < 2) {
      cozumleyici.analyzeText(temiz, { flexible: true });
      tekrar++;
    }
    const gecen = simdiMs() - tOlc;
    if (gecen > 0 && tekrar > 0) sureMs = gecen / tekrar;
  }

  const kelimeler = [];
  for (const cumle of veri.sentences || veri.cumleler || []) {
    for (const p of cumle.tokens || cumle.parcalar || []) {
      if (parcaCozumlenebilirMi(p)) {
        kelimeler.push(p);
      }
    }
  }

  if (kelimeler.length === 0) {
    return {
      kelimeler: [],
      sureMs,
      ozetTur: "Sözcük bulunamadı",
      bolutlemeMetni: "",
      govdeMetni: "",
      notMetni: "Harf veya rakam içeren bir Türkçe ifade girin."
    };
  }

  if (kelimeler.length === 1) {
    const p = kelimeler[0];
    const secim = parcaSecimi(p);
    const adaylar = parcaAdaylari(p);
    const yuzey = parcaMetni(p);
    if (secim) {
      const kok = analizKoku(secim);
      const govde = analizGovdesi(secim);
      const bolutleme = analizBolutlemesi(secim);
      const kokTur = turEtiketi(analizTuru(secim));
      const sonTur = turEtiketi(analizSonTuru(secim));
      const ozetTur = sonTur && sonTur !== kokTur ? `${kokTur} → ${sonTur}` : kokTur;
      const govdeFarkliMi = govde !== kok;
      const turkceHarfVarMi = /[ğüşıöçĞÜŞİÖÇ]/.test(yuzey);
      const cozumdeTurkceVarMi = /[ğüşıöç]/.test(bolutleme);

      let notMetni = adaylar.length > 1
        ? `${adaylar.length} olası okumadan bağlamsal seçim`
        : "Tek morfolojik okuma";
      if (!turkceHarfVarMi && cozumdeTurkceVarMi) {
        notMetni = govdeFarkliMi
          ? `ASCII girdi onarıldı · kök: ${kok}`
          : "ASCII girdiden ses uyumu doğrulamasıyla çözümlendi";
      } else if (govdeFarkliMi) {
        notMetni = `Yapım-koruyan gövde ayrıldı · derin kök: ${kok}`;
      } else if (!yuzey.toLocaleLowerCase("tr-TR").startsWith(kok)) {
        notMetni = `Ses olayı onarıldı · sözlük kökü: ${kok}`;
      }
      return {
        kelimeler,
        sureMs,
        ozetTur,
        bolutlemeMetni: bolutleme,
        govdeMetni: govdeFarkliMi ? govde : "",
        notMetni
      };
    }
    const oov = oovParcala(p);
    return {
      kelimeler,
      sureMs,
      ozetTur: "Sözlük dışı (OOV)",
      bolutlemeMetni: oov.kalanEk ? `${oov.kok}+${oov.kalanEk}` : oov.kok,
      govdeMetni: "",
      notMetni: "Sözlük dışı terim; yedek arama kökü korundu"
    };
  }

  const bolutlemeler = kelimeler.map((p) => {
    const secim = parcaSecimi(p);
    if (secim) return analizBolutlemesi(secim);
    const oov = oovParcala(p);
    return oov.kalanEk ? `${oov.kok}+${oov.kalanEk}` : oov.kok;
  });

  return {
    kelimeler,
    sureMs,
    ozetTur: `${kelimeler.length} sözcük`,
    bolutlemeMetni: bolutlemeler.join(" · "),
    govdeMetni: "",
    notMetni: "Cümle bağlamında Viterbi seçimi uygulandı"
  };
}

export function belgeIndeksiOlustur(cozumleyici, belgeler = ARAMA_BELGELERI) {
  return belgeler.map((belge) => {
    const basit = basitKelimeAkisi(belge.metin);
    const duzKume = new Set(basit.map((t) => t.duz));
    const snowballKume = new Set(basit.map((t) => t.snowball));

    const veri = cozumleyici.analyzeText(belge.metin);
    const kokekTokenlar = [];
    const kokekKume = new Set();
    const kokekGovdeKume = new Set();
    for (const cumle of veri.sentences || veri.cumleler || []) {
      for (const p of cumle.tokens || cumle.parcalar || []) {
        const kok = parcaSecimliKok(p);
        const govde = parcaSecimliGovde(p);
        if (!kok || !govde) continue;
        kokekKume.add(kok);
        kokekGovdeKume.add(govde);
        const secim = parcaSecimi(p);
        kokekTokenlar.push({
          yuzey: parcaMetni(p),
          bas: parcaBas(p),
          son: parcaSon(p),
          kok,
          govde,
          bolutleme: secim ? analizBolutlemesi(secim) : `OOV→${kok}`
        });
      }
    }
    return {
      ...belge,
      basit,
      duzKume,
      snowballKume,
      kokekTokenlar,
      kokekKume,
      kokekGovdeKume
    };
  });
}

export function belgelerdeAra(cozumleyici, indekslenenBelgeler, hamSorgu, kokekKipi = "kok") {
  const govdeMi = kokekKipi === "govde" || kokekKipi === "stem";
  const temizSorgu = String(hamSorgu || "").trim();
  const hazirKayit = HAZIR_SORGULAR.find((h) => h.sorgu === temizSorgu) || null;
  const notMetni = hazirKayit
    ? (govdeMi && hazirKayit.notGovde ? hazirKayit.notGovde : hazirKayit.not)
    : (temizSorgu
      ? `Özel sorgu: Düz eşleşme, Snowball 3.1.1 ve kokek (${govdeMi ? "gövde" : "derin kök"} + ASCII) yan yana çalışıyor.`
      : "Karşılaştırmak için hazır bir sorgu seçin veya arama kutusuna Türkçe ya da ASCII bir ifade yazın.");

  const ilgiliListe = hazirKayit
    ? (govdeMi && Array.isArray(hazirKayit.ilgiliGovde) ? hazirKayit.ilgiliGovde : hazirKayit.ilgili)
    : null;
  const ilgiliKume = ilgiliListe ? new Set(ilgiliListe) : null;
  const basitSorgu = basitKelimeAkisi(temizSorgu);
  const duzSorguCiftler = basitSorgu.map((t) => ({ yuzey: t.yuzey, kok: t.duz }));
  const sbSorguCiftler = basitSorgu.map((t) => ({ yuzey: t.yuzey, kok: t.snowball }));

  const t0 = simdiMs();
  const kokekSorguVeri = temizSorgu ? cozumleyici.analyzeText(temizSorgu, { flexible: true }) : { sentences: [] };
  const kokekSorguCiftler = [];
  for (const c of kokekSorguVeri.sentences || kokekSorguVeri.cumleler || []) {
    for (const p of c.tokens || c.parcalar || []) {
      const terim = govdeMi ? parcaSecimliGovde(p) : parcaSecimliKok(p);
      if (terim) kokekSorguCiftler.push({ yuzey: parcaMetni(p), kok: terim });
    }
  }

  const duzAranan = [...new Set(duzSorguCiftler.map((x) => x.kok))];
  const sbAranan = [...new Set(sbSorguCiftler.map((x) => x.kok))];
  const kokekAranan = [...new Set(kokekSorguCiftler.map((x) => x.kok))];

  const duzSonuclar = [];
  const sbSonuclar = [];
  const kokekSonuclar = [];

  if (duzAranan.length > 0) {
    for (const b of indekslenenBelgeler) {
      if (duzAranan.every((k) => b.duzKume.has(k))) {
        const eslesen = b.basit.filter((t) => duzAranan.includes(t.duz));
        duzSonuclar.push({
          belge: b,
          araliklar: eslesen.map((t) => ({
            bas: Array.from(b.metin.slice(0, t.bas)).length,
            son: Array.from(b.metin.slice(0, t.son)).length
          })),
          ipucu: eslesen.map((t) => t.duz).join(", ")
        });
      }
    }
  }

  if (sbAranan.length > 0) {
    for (const b of indekslenenBelgeler) {
      if (sbAranan.every((k) => b.snowballKume.has(k))) {
        const eslesen = b.basit.filter((t) => sbAranan.includes(t.snowball));
        sbSonuclar.push({
          belge: b,
          araliklar: eslesen.map((t) => ({
            bas: Array.from(b.metin.slice(0, t.bas)).length,
            son: Array.from(b.metin.slice(0, t.son)).length
          })),
          ipucu: eslesen.map((t) => `${t.yuzey} → ${t.snowball}`).join(" · ")
        });
      }
    }
  }

  if (kokekAranan.length > 0) {
    for (const b of indekslenenBelgeler) {
      const hedefKume = govdeMi ? b.kokekGovdeKume : b.kokekKume;
      if (kokekAranan.every((k) => hedefKume.has(k))) {
        const eslesen = b.kokekTokenlar.filter((t) => kokekAranan.includes(govdeMi ? t.govde : t.kok));
        kokekSonuclar.push({
          belge: b,
          araliklar: eslesen.map((t) => ({ bas: t.bas, son: t.son })),
          ipucu: eslesen.map((t) => (
            govdeMi && t.govde !== t.kok
              ? `${t.yuzey} → ${t.bolutleme} (gövde: ${t.govde})`
              : `${t.yuzey} → ${t.bolutleme}`
          )).join(" · ")
        });
      }
    }
  }

  let sureMs = simdiMs() - t0;
  if (sureMs <= 1.05 && temizSorgu.length > 0 && temizSorgu.length <= 200) {
    let tekrar = 0;
    const tOlc = simdiMs();
    while (tekrar < 180 && simdiMs() - tOlc < 2.5) {
      const v = cozumleyici.analyzeText(temizSorgu, { flexible: true });
      for (const b of indekslenenBelgeler) {
        const hedefKume = govdeMi ? b.kokekGovdeKume : b.kokekKume;
        kokekAranan.every((k) => hedefKume.has(k));
      }
      if (!v) break;
      tekrar++;
    }
    const gecen = simdiMs() - tOlc;
    if (gecen > 0 && tekrar > 0) sureMs = gecen / tekrar;
  }

  return {
    temizSorgu,
    kokekKipi: govdeMi ? "govde" : "kok",
    hazirKayit,
    notMetni,
    ilgiliKume,
    sureMs,
    duz: { ciftler: duzSorguCiftler, sonuclar: duzSonuclar },
    snowball: { ciftler: sbSorguCiftler, sonuclar: sbSonuclar },
    kokek: { ciftler: kokekSorguCiftler, sonuclar: kokekSonuclar }
  };
}

export async function wasmYukle(secenekler) {
  const wasmUrl = new URL("./kokek_wasm.wasm", import.meta.url);
  const t0 = simdiMs();
  const nodeMu = typeof process !== "undefined" && Boolean(process.versions && process.versions.node);

  if (!nodeMu && typeof fetch === "function" && wasmUrl.protocol !== "file:") {
    const yanit = await fetch(wasmUrl);
    if (!yanit.ok) {
      throw new Error(`HTTP ${yanit.status}`);
    }
    const tampon = await yanit.arrayBuffer();
    const cozumleyici = await load(tampon, secenekler);
    return {
      cozumleyici,
      baytUzunlugu: tampon.byteLength,
      yuklemeMs: Math.round(simdiMs() - t0)
    };
  }

  const cozumleyici = await (load || yukle)(wasmUrl, secenekler);
  return {
    cozumleyici,
    baytUzunlugu: 0,
    yuklemeMs: Math.round(simdiMs() - t0)
  };
}

function rozetMetniGuncelle(hedef, onEk, deger) {
  if (!hedef) return;
  hedef.textContent = onEk ? `${onEk}: ${deger}` : deger;
}

function yedekPanoyaKopyala(belge, metin) {
  if (!belge || !belge.body) return false;
  const alan = belge.createElement("textarea");
  alan.value = metin;
  alan.setAttribute("readonly", "");
  alan.setAttribute("aria-hidden", "true");
  alan.className = "sr-only";
  belge.body.appendChild(alan);
  alan.select();
  let basarili = false;
  try {
    basarili = typeof belge.execCommand === "function" && belge.execCommand("copy");
  } catch {
    basarili = false;
  }
  alan.remove();
  return basarili;
}

export async function baslatTezgah(kokBelge = typeof document !== "undefined" ? document : null) {
  if (!kokBelge) return null;

  const $ = (secici) => kokBelge.querySelector(secici);
  const oge = (etiket, sinif, metin) => {
    const e = kokBelge.createElement(etiket);
    if (sinif) e.className = sinif;
    if (metin !== undefined && metin !== null) e.textContent = metin;
    return e;
  };

  /* Telemetri kancaları */
  const rozetWasm = $("#wasm-durum");
  const rozetSozluk = $("#sozluk-toplam-kok");
  const rozetSure = $("#tezgah-sure");

  /* Bileşen 1: Hero canlı kelime çözümleyici */
  const heroGirdi = $("#hero-girdi");
  const heroOrneklerKutu = $("#hero-ornekler");
  const heroZincir = $("#hero-zincir");
  const heroTur = $("#hero-tur");
  const heroBolutleme = $("#hero-bolutleme");
  const heroGovde = $("#hero-govde");
  const heroSure = $("#hero-sure");
  const heroNot = $("#hero-not");
  const heroTezgahaAktar = $("#hero-tezgaha-aktar");

  /* Bileşen 2: Canlı 3'lü Türkçe belge araması */
  const aramaGirdi = $("#arama-girdi");
  const hazirSorgularKutu = $("#hazir-sorgular");
  const aramaKipSecici = $("#arama-kip-secici");
  const kokekSutunAd = $("#kokek-sutun-ad");
  const aramaNotu = $("#arama-notu");
  const aramaSure = $("#arama-sure");
  const skorDuz = $("#skor-duz");
  const skorSnowball = $("#skor-snowball");
  const skorKokek = $("#skor-kokek");
  const terimDuz = $("#terim-duz");
  const terimSnowball = $("#terim-snowball");
  const terimKokek = $("#terim-kokek");
  const listeDuz = $("#liste-duz");
  const listeSnowball = $("#liste-snowball");
  const listeKokek = $("#liste-kokek");
  const havuzListesi = $("#havuz-listesi");

  /* Bileşen 3: Cümle morfoloji tezgâhı + özel sözlük */
  const tezgahBolumu = $("#morfoloji-tezgahi");
  const girdi = $("#girdi");
  const orneklerKutu = $("#ornekler");
  const metinOzet = $("#metin-ozet");
  const cumleListesi = $("#cumle-listesi");
  const incelemePaneli = $("#inceleme-paneli");
  const panelKelime = $("#panel-kelime");
  const panelKonum = $("#panel-konum");
  const panelIcerik = $("#panel-icerik");
  const panelKapat = $("#panel-kapat");
  const esnekAnahtar = $("#esnek-anahtar");
  const temizleDugme = $("#temizle-dugme");
  const ozelSozlukBolumu = $("#ozel-sozluk-bolumu");
  const ozelSozlukGirdi = $("#ozel-sozluk-girdi");
  const ozelSozlukDurum = $("#ozel-sozluk-durum");
  const sozlukUygulaDugme = $("#sozluk-uygula");
  const sozlukSifirlaDugme = $("#sozluk-sifirla");

  /* Bileşen 4: Kurulum kod sekmeleri */
  const kodSekmeleriKutu = $("#kod-sekmeleri");
  const kodPanelleriKutu = $("#kod-panelleri");
  const kopyaBildirim = $("#kopya-bildirim");

  let cozumleyici = null;
  let wasmHazirCoz = null;
  const wasmHazirSoz = new Promise((coz) => {
    wasmHazirCoz = coz;
  });
  let indekslenenBelgeler = [];
  let aramaKokekKipi = "kok";
  let esnekKip = esnekAnahtar ? esnekAnahtar.getAttribute("aria-checked") === "true" : false;
  let yuklemeMsYuvarlak = 0;
  let sozlukZamanlayici = null;
  let sonVeri = { cumleler: [] };
  let seciliAnahtar = null;

  if (kokBelge.documentElement) {
    kokBelge.documentElement.dataset.wasmDurum = "yukleniyor";
  }

  /* Yardımcı: kök + ek zinciri DOM üretimi */
  function zincirDugumuOlustur(analiz, kokAciklamasi = "kök") {
    const zincir = oge("div", "bicimbirim-zinciri");
    const kokKutu = oge("span", "bicim-kutu kok-kutu");
    kokKutu.dataset.birim = "kok";
    kokKutu.append(
      oge("code", "bicim-yuzey", analizKoku(analiz)),
      oge("span", "bicim-ad", kokAciklamasi)
    );
    zincir.append(kokKutu);

    for (const ek of analizEkleri(analiz)) {
      const ekId = ek.id ?? ek.kimlik;
      const ekYuzey = ek.surface ?? ek.yuzey;
      const arti = oge("span", "zincir-arti", "+");
      arti.setAttribute("aria-hidden", "true");
      zincir.append(arti);

      const ekKutu = oge("span", "bicim-kutu ek-kutu");
      ekKutu.dataset.birim = "ek";
      ekKutu.dataset.ekKimlik = ekId;
      const aciklama = EK_AD[ekId] ? `${EK_AD[ekId]} (${ekId})` : ekId;
      ekKutu.append(
        oge("code", "bicim-yuzey", ekYuzey || "∅"),
        oge("span", "bicim-ad", aciklama)
      );
      zincir.append(ekKutu);
    }

    return zincir;
  }

  function oovZincirDugumuOlustur(parca) {
    const { kok, kalanEk } = oovParcala(parca);
    const zincir = oge("div", "bicimbirim-zinciri");
    const kokKutu = oge("span", "bicim-kutu kok-kutu oov-kok-kutu");
    kokKutu.dataset.birim = "oov-kok";
    kokKutu.append(
      oge("code", "bicim-yuzey", kok),
      oge("span", "bicim-ad", "OOV yedek kök")
    );
    zincir.append(kokKutu);

    if (kalanEk) {
      const arti = oge("span", "zincir-arti", "+");
      arti.setAttribute("aria-hidden", "true");
      zincir.append(arti);

      const ekKutu = oge("span", "bicim-kutu ek-kutu oov-ek-kutu");
      ekKutu.dataset.birim = "oov-ek";
      ekKutu.append(
        oge("code", "bicim-yuzey", kalanEk),
        oge("span", "bicim-ad", "soyulan ek")
      );
      zincir.append(ekKutu);
    }

    return zincir;
  }

  /* ==================== BİLEŞEN 1: HERO KELİME ÇÖZÜMLEYİCİ ==================== */
  function heroCipDurumlariniGuncelle(aktifMetin) {
    if (!heroOrneklerKutu) return;
    const temiz = String(aktifMetin || "").trim();
    for (const cip of heroOrneklerKutu.querySelectorAll("[data-hero-ornek]")) {
      const seciliMi = cip.dataset.heroOrnek === temiz;
      cip.setAttribute("aria-pressed", seciliMi ? "true" : "false");
      cip.classList.toggle("aktif", seciliMi);
    }
  }

  function heroYenile() {
    const girilen = heroGirdi ? heroGirdi.value : HERO_ORNEKLER[0];
    heroCipDurumlariniGuncelle(girilen);

    if (!cozumleyici || !heroZincir) return;

    const sonuc = heroCozumleVerisi(cozumleyici, girilen);
    if (heroTur) {
      heroTur.textContent = sonuc.ozetTur.replace(" -> ", " → ");
    }
    if (heroBolutleme) {
      heroBolutleme.textContent = sonuc.bolutlemeMetni;
    }
    if (heroGovde) {
      if (sonuc.govdeMetni) {
        heroGovde.textContent = `gövde: ${sonuc.govdeMetni}`;
        heroGovde.hidden = false;
      } else {
        heroGovde.textContent = "";
        heroGovde.hidden = true;
      }
    }
    if (heroSure) {
      rozetMetniGuncelle(heroSure, "", sonuc.kelimeler.length > 0 ? sureBicimle(sonuc.sureMs) : "Hazır");
    }
    if (heroNot) {
      heroNot.textContent = sonuc.notMetni;
    }

    if (sonuc.kelimeler.length === 0) {
      heroZincir.replaceChildren(oge("p", "hero-bos", sonuc.notMetni));
      return;
    }

    if (sonuc.kelimeler.length === 1) {
      const p = sonuc.kelimeler[0];
      const secim = parcaSecimi(p);
      const dugum = secim
        ? zincirDugumuOlustur(secim, `kök · ${turEtiketi(analizTuru(secim))}`)
        : oovZincirDugumuOlustur(p);
      dugum.dataset.kelime = parcaMetni(p);
      heroZincir.replaceChildren(dugum);
      return;
    }

    const satirlar = sonuc.kelimeler.map((p) => {
      const secim = parcaSecimi(p);
      const satir = oge("div", "hero-kelime-satiri");
      satir.dataset.kelime = parcaMetni(p);
      const baslik = oge("div", "hero-kelime-baslik");
      baslik.append(
        oge("strong", "hero-kelime-yuzey", parcaMetni(p)),
        oge(
          "span",
          "tur-etiketi",
          secim ? turDonusumEtiketi(secim).replace(" -> ", " → ") : "Sözlük dışı (OOV)"
        )
      );
      const zincir = secim
        ? zincirDugumuOlustur(secim, `kök · ${turEtiketi(analizTuru(secim))}`)
        : oovZincirDugumuOlustur(p);
      satir.append(baslik, zincir);
      return satir;
    });
    heroZincir.replaceChildren(...satirlar);
  }

  if (heroOrneklerKutu) {
    for (const cip of heroOrneklerKutu.querySelectorAll("[data-hero-ornek]")) {
      cip.addEventListener("click", () => {
        const secilen = cip.dataset.heroOrnek || "";
        if (heroGirdi) heroGirdi.value = secilen;
        heroYenile();
      });
    }
    heroCipDurumlariniGuncelle(heroGirdi ? heroGirdi.value : HERO_ORNEKLER[0]);
  }

  if (heroGirdi) {
    heroGirdi.addEventListener("input", () => heroYenile());
    heroGirdi.addEventListener("keydown", (olay) => {
      if (olay.key === "Enter") {
        olay.preventDefault();
        heroYenile();
      }
    });
  }

  /* ==================== BİLEŞEN 3: CÜMLE MORFOLOJİ TEZGÂHI ==================== */
  function esnekKipAyarla(yeniDeger) {
    esnekKip = Boolean(yeniDeger);
    if (!esnekAnahtar) return;
    esnekAnahtar.setAttribute("aria-checked", esnekKip ? "true" : "false");
    esnekAnahtar.dataset.acik = esnekKip ? "true" : "false";
    esnekAnahtar.classList.toggle("aktif", esnekKip);
  }

  function okumaKartiOlustur(analiz, secildiMi) {
    const kart = oge("div", secildiMi ? "okuma-karti secilen-kart" : "okuma-karti");
    kart.dataset.secilen = secildiMi ? "true" : "false";
    const ust = oge("div", "okuma-ust");
    const sonTurYazi = turDonusumEtiketi(analiz).replace(" -> ", " → ");
    const kok = analizKoku(analiz);
    const govde = analizGovdesi(analiz);
    const lemma = analizSozlukBicimi(analiz);
    const parcalar = [sonTurYazi];
    if (govde && govde !== kok) {
      parcalar.push(`gövde: ${govde}`);
    }
    if (lemma && lemma !== kok && lemma !== govde) {
      parcalar.push(`sözlük: ${lemma}`);
    }
    ust.append(oge("span", "tur-etiketi", parcalar.join(" · ")));
    if (secildiMi) {
      ust.append(oge("span", "secim-etiketi", "Viterbi seçimi"));
    }
    kart.append(ust);
    kart.append(zincirDugumuOlustur(analiz, "kök"));

    const udSatir = oge("div", "okuma-ud-satir");
    udSatir.append(oge("span", "okuma-ud-baslik", "UD v2:"));
    const udObj = analiz && analiz.udFeats && typeof analiz.udFeats === "object" ? analiz.udFeats : null;
    const udEntries = udObj ? Object.entries(udObj) : [];
    if (udEntries.length > 0) {
      for (const [k, v] of udEntries) {
        udSatir.append(oge("code", "okuma-ud-cip", `${k}=${v}`));
      }
    } else {
      udSatir.append(oge("code", "okuma-ud-bos", "_"));
    }
    kart.append(udSatir);
    return kart;
  }

  function paneliGuncelle(parca, kullaniciActi = false) {
    if (!incelemePaneli || !panelIcerik) return;
    if (!parca) {
      if (panelKelime) panelKelime.textContent = "Seçim yok";
      if (panelKonum) panelKonum.textContent = "İncelemek için metin girin";
      panelIcerik.replaceChildren(oge("p", "panel-not", "Çözümlenecek parça yok."));
      incelemePaneli.classList.remove("cekmecede-acik");
      return;
    }

    const metin = parcaMetni(parca);
    const tur = parcaTuru(parca);
    const bas = parcaBas(parca);
    const son = parcaSon(parca);
    const secim = parcaSecimi(parca);
    const adaylar = parcaAdaylari(parca);

    if (panelKelime) panelKelime.textContent = metin;
    if (panelKonum) {
      panelKonum.textContent = `${PARCA_TUR_AD[tur] || tur} · [${bas}..${son}] · ${adaylar.length} aday`;
    }

    const parcalar = [];
    if (parcaNoktalamaMi(parca) || parcaAdresMi(parca)) {
      const bilgi = parcaAdresMi(parca)
        ? "Bağlantı, e-posta veya etiket parçası bütün olarak korunur."
        : "Noktalama işareti cümle sınırını belirler; arama dizinine girmez.";
      parcalar.push(oge("p", "panel-not", bilgi));
    } else if (adaylar.length === 0) {
      const yedek = parcaYedekKoku(parca) || yedekAramaTerimi(metin);
      const yedekler = parcaYedekKokleri(parca);
      const ekYedekler = yedekler.length > 1
        ? ` (adaylar: ${yedekler.map((k) => `"${k}"`).join(", ")})`
        : "";
      parcalar.push(oovZincirDugumuOlustur(parca));
      parcalar.push(
        oge(
          "p",
          "panel-not",
          `Sözlük dışı biçim. Arama dizininde yedek kök ("${yedek}")${ekYedekler} korunur.`
        )
      );
    } else {
      if (secim) {
        parcalar.push(oge("div", "okuma-grup-baslik", "Seçilen okuma"));
        parcalar.push(okumaKartiOlustur(secim, true));
      }
      const digerler = adaylar.filter((a) => !analizEsitMi(a, secim));
      if (digerler.length > 0) {
        parcalar.push(oge("div", "okuma-grup-baslik", `Diğer okumalar (${digerler.length})`));
        for (const aday of digerler) {
          parcalar.push(okumaKartiOlustur(aday, false));
        }
      } else {
        parcalar.push(oge("p", "panel-not", "Tek morfolojik okuma üretildi."));
      }
    }

    panelIcerik.replaceChildren(...parcalar);
    if (
      kullaniciActi &&
      typeof window !== "undefined" &&
      window.matchMedia &&
      window.matchMedia("(max-width: 920px)").matches
    ) {
      incelemePaneli.classList.add("cekmecede-acik");
    }
  }

  function gorunumuYenile(yenidenCozumle = true) {
    if (!cozumleyici || !girdi) return;

    const metin = girdi.value;
    if (orneklerKutu) {
      for (const dugme of orneklerKutu.querySelectorAll("[data-metin]")) {
        const eslestiMi = dugme.dataset.metin === metin;
        dugme.setAttribute("aria-pressed", eslestiMi ? "true" : "false");
        dugme.classList.toggle("aktif", eslestiMi);
      }
    }

    if (yenidenCozumle) {
      const t0 = simdiMs();
      sonVeri = cozumleyici.analyzeText(metin, { flexible: esnekKip });
      let sureMs = simdiMs() - t0;
      if (sureMs < 1 && metin.length > 0 && metin.length <= 400) {
        let tekrar = 0;
        const tOlc = simdiMs();
        while (tekrar < 12 && simdiMs() - tOlc < 2) {
          cozumleyici.analyzeText(metin, { flexible: esnekKip });
          tekrar++;
        }
        const gecen = simdiMs() - tOlc;
        if (gecen > 0 && tekrar > 0) sureMs = gecen / tekrar;
      }
      rozetMetniGuncelle(rozetSure, "", metin.trim() ? sureBicimle(sureMs) : "Hazır");
    }

    const cumleDizisi = sonVeri.sentences || sonVeri.cumleler || [];
    const tumParcalar = [];
    for (let ci = 0; ci < cumleDizisi.length; ci++) {
      const tokenDizisi = cumleDizisi[ci].tokens || cumleDizisi[ci].parcalar || [];
      for (let pi = 0; pi < tokenDizisi.length; pi++) {
        const p = tokenDizisi[pi];
        tumParcalar.push({ ...p, anahtar: `${ci}:${pi}` });
      }
    }

    const kelimeSayisi = tumParcalar.filter((p) => parcaCozumlenebilirMi(p)).length;
    const belirsizSayisi = tumParcalar.filter((p) => parcaAdaylari(p).length > 1).length;
    const kipEtiket = esnekKip ? " · ASCII esnek" : "";
    if (metinOzet) {
      metinOzet.textContent = `${cumleDizisi.length} cümle · ${kelimeSayisi} sözcük · ${belirsizSayisi} çok adaylı${kipEtiket}`;
    }

    if (!cumleListesi) {
      paneliGuncelle(tumParcalar[0] || null, false);
      return;
    }

    if (tumParcalar.length === 0) {
      seciliAnahtar = null;
      cumleListesi.replaceChildren(
        oge("div", "bos-durum", "Çözümlemek için yukarıya Türkçe bir kelime veya cümle yazın.")
      );
      paneliGuncelle(null, false);
      return;
    }

    let seciliParca = tumParcalar.find((p) => p.anahtar === seciliAnahtar);
    if (!seciliParca) {
      seciliParca = tumParcalar.find((p) => parcaAdaylari(p).length > 1 && parcaSecimi(p) && analizEkleri(parcaSecimi(p)).length > 0)
        || tumParcalar.find((p) => parcaAdaylari(p).length > 1)
        || tumParcalar.find((p) => parcaCozumlenebilirMi(p))
        || tumParcalar[0];
      seciliAnahtar = seciliParca.anahtar;
    }

    const cumleDugumleri = cumleDizisi.map((cumle, ci) => {
      const kutu = oge("div", "cumle-kutu");
      if (cumleDizisi.length > 1) {
        const cBas = cumle.start ?? cumle.bas ?? 0;
        const cSon = cumle.end ?? cumle.son ?? 0;
        kutu.append(oge("div", "cumle-meta", `Cümle ${ci + 1} · [${cBas}..${cSon}]`));
      }
      const akis = oge("div", "parca-akisi");

      (cumle.tokens || cumle.parcalar || []).forEach((p, pi) => {
        const anahtar = `${ci}:${pi}`;
        const seciliMi = seciliAnahtar === anahtar;
        const pMetin = parcaMetni(p);
        const pTur = parcaTuru(p);
        const pAdaylar = parcaAdaylari(p);
        const pSecim = parcaSecimi(p);

        if (parcaNoktalamaMi(p)) {
          const nok = oge("button", "noktalama-tasi", pMetin);
          nok.type = "button";
          nok.dataset.parcaAnahtar = anahtar;
          nok.setAttribute("aria-pressed", seciliMi ? "true" : "false");
          if (seciliMi) nok.classList.add("secili");
          nok.addEventListener("click", () => {
            seciliAnahtar = anahtar;
            gorunumuYenile(false);
            paneliGuncelle({ ...p, anahtar }, true);
          });
          akis.append(nok);
          return;
        }

        const tas = oge("button", "kelime-tasi");
        tas.type = "button";
        tas.dataset.parcaAnahtar = anahtar;
        tas.dataset.parcaTur = pTur;
        tas.dataset.cokAdayli = pAdaylar.length > 1 ? "true" : "false";
        tas.setAttribute("aria-pressed", seciliMi ? "true" : "false");
        if (seciliMi) tas.classList.add("secili");
        if (pAdaylar.length > 1) tas.classList.add("cok-adayli");
        if (parcaKelimeMi(p) && pAdaylar.length === 0) tas.classList.add("sozluk-disi");

        const ustSatir = oge("span", "yuzey-satir");
        ustSatir.append(oge("span", "yuzey-metin", pMetin));
        if (pAdaylar.length > 1) {
          const adayRozet = oge("span", "aday-sayisi", `${pAdaylar.length}`);
          adayRozet.title = `${pAdaylar.length} aday okuma`;
          ustSatir.append(adayRozet);
        }
        tas.append(ustSatir);

        const altSatir = oge("code", "alt-cozum");
        if (parcaAdresMi(p)) {
          altSatir.append(oge("span", "alt-yok", "adres"));
        } else if (pSecim) {
          const sKok = analizKoku(pSecim);
          altSatir.append(oge("span", "alt-kok", sKok));
          for (const ek of analizEkleri(pSecim)) {
            const ekYuzey = ek.surface ?? ek.yuzey;
            if (!ekYuzey) continue;
            altSatir.append(oge("span", "alt-arti", "+"), oge("span", "alt-ek", ekYuzey));
          }
        } else {
          altSatir.append(oge("span", "alt-yok", "sözlük dışı"));
        }
        tas.append(altSatir);

        tas.addEventListener("click", () => {
          seciliAnahtar = anahtar;
          gorunumuYenile(false);
          paneliGuncelle({ ...p, anahtar }, true);
        });

        akis.append(tas);
      });

      kutu.append(akis);
      return kutu;
    });

    cumleListesi.replaceChildren(...cumleDugumleri);
    paneliGuncelle(seciliParca, false);
  }

  function cumleyiTezgahtaAc(metin, esnek = false, belgeNo = "") {
    if (!girdi) return;
    const morfolojiSekme = $("#tezgah-sekme-morfoloji");
    if (morfolojiSekme && morfolojiSekme.getAttribute("aria-selected") !== "true") {
      morfolojiSekme.click();
    }
    girdi.value = metin;
    if (belgeNo) {
      girdi.dataset.sonAktarilanBelge = belgeNo;
      if (tezgahBolumu) tezgahBolumu.dataset.sonAktarilanBelge = belgeNo;
    }
    esnekKipAyarla(esnek);
    seciliAnahtar = null;
    gorunumuYenile(true);

    const azaltilmisHareket =
      typeof window !== "undefined" &&
      window.matchMedia &&
      window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const kaydirmaHedefi = tezgahBolumu || girdi;
    if (kaydirmaHedefi && typeof kaydirmaHedefi.scrollIntoView === "function") {
      kaydirmaHedefi.scrollIntoView({
        behavior: azaltilmisHareket ? "auto" : "smooth",
        block: "start"
      });
    }
  }

  if (heroTezgahaAktar && heroGirdi) {
    heroTezgahaAktar.addEventListener("click", () => {
      const deger = heroGirdi.value.trim();
      if (!deger) return;
      const asciiMi = !/[ğüşıöçĞÜŞİÖÇ]/.test(deger);
      cumleyiTezgahtaAc(deger, asciiMi);
    });
  }

  /* ==================== BİLEŞEN 2: CANLI 3'LÜ BELGE ARAMASI ==================== */
  function aramaKipiniAyarla(yeniKip) {
    aramaKokekKipi = yeniKip === "govde" ? "govde" : "kok";
    if (aramaKipSecici) {
      for (const dugme of aramaKipSecici.querySelectorAll("[data-kokek-kip]")) {
        const seciliMi = dugme.dataset.kokekKip === aramaKokekKipi;
        dugme.setAttribute("aria-pressed", seciliMi ? "true" : "false");
        dugme.classList.toggle("aktif", seciliMi);
      }
    }
    if (kokekSutunAd) {
      kokekSutunAd.textContent = aramaKokekKipi === "govde"
        ? "kokek (Gövde + ASCII)"
        : "kokek (Derin kök + ASCII)";
    }
  }

  function vurguluMetinOlustur(metin, araliklar) {
    const kapsul = oge("p", "belge-vurgulu");
    if (!araliklar || araliklar.length === 0) {
      kapsul.textContent = metin;
      return kapsul;
    }
    const sirali = [...araliklar].sort((a, b) => a.bas - b.bas);
    const karakterler = Array.from(metin);
    let imlec = 0;
    for (const { bas, son } of sirali) {
      if (bas < imlec) continue;
      if (bas > imlec) {
        kapsul.append(kokBelge.createTextNode(karakterler.slice(imlec, bas).join("")));
      }
      kapsul.append(oge("mark", "", karakterler.slice(bas, son).join("")));
      imlec = son;
    }
    if (imlec < karakterler.length) {
      kapsul.append(kokBelge.createTextNode(karakterler.slice(imlec).join("")));
    }
    return kapsul;
  }

  function terimSatiriCiz(hedef, onEk, ciftler) {
    if (!hedef) return;
    if (ciftler.length === 0) {
      hedef.replaceChildren(oge("span", "terim-bos", "Sorgu boş"));
      return;
    }
    const dugumler = [oge("span", "terim-baslik", onEk)];
    for (const { yuzey, kok } of ciftler) {
      const yazi = yuzey === kok ? kok : `${yuzey} → ${kok}`;
      dugumler.push(kokBelge.createTextNode(" "), oge("code", "sorgu-kok-etiket", yazi));
    }
    hedef.replaceChildren(...dugumler);
  }

  function sutunSonuclariniCiz(listeHedef, skorHedef, sonuclar, ilgiliKume, kokekSutunuMu = false) {
    if (skorHedef) {
      const dogruSayi = ilgiliKume
        ? sonuclar.filter((s) => ilgiliKume.has(s.belge.no)).length
        : sonuclar.length;
      const yanlisSayi = ilgiliKume ? sonuclar.length - dogruSayi : 0;

      skorHedef.className = "arama-skor";
      skorHedef.dataset.durum = "notr";
      if (ilgiliKume) {
        const beklenen = ilgiliKume.size;
        if (yanlisSayi > 0) {
          skorHedef.textContent = `${dogruSayi}/${beklenen} doğru · ${yanlisSayi} yanlış`;
          skorHedef.classList.add("arama-skor-uyari");
          skorHedef.dataset.durum = "uyari";
        } else if (dogruSayi === beklenen && beklenen > 0) {
          skorHedef.textContent = `${dogruSayi}/${beklenen} eşleşme`;
          skorHedef.classList.add("arama-skor-tam");
          skorHedef.dataset.durum = "tam";
        } else {
          skorHedef.textContent = `${dogruSayi}/${beklenen} eşleşme`;
          if (dogruSayi === 0) {
            skorHedef.classList.add("arama-skor-uyari");
            skorHedef.dataset.durum = "eksik";
          }
        }
      } else {
        skorHedef.textContent = `${sonuclar.length} eşleşme`;
        if (kokekSutunuMu && sonuclar.length > 0) {
          skorHedef.classList.add("arama-skor-tam");
          skorHedef.dataset.durum = "tam";
        }
      }
    }

    if (!listeHedef) return;
    if (sonuclar.length === 0) {
      listeHedef.replaceChildren(oge("div", "arama-bos", "Eşleşen belge yok."));
      return;
    }

    listeHedef.replaceChildren(...sonuclar.map(({ belge, araliklar, ipucu }) => {
      const yanlisMi = Boolean(ilgiliKume && !ilgiliKume.has(belge.no));
      const kart = oge("article", yanlisMi ? "arama-belge-karti yanlis-eslesme" : "arama-belge-karti");
      kart.dataset.belgeNo = belge.no;
      kart.dataset.yanlisEslesme = yanlisMi ? "true" : "false";

      const ust = oge("div", "arama-belge-ust");
      ust.append(oge("code", "belge-no", belge.no));
      if (yanlisMi) {
        ust.append(oge("span", "yanlis-rozet", "Yanlış eşleşme"));
      }
      kart.append(ust);
      kart.append(vurguluMetinOlustur(belge.metin, araliklar));

      const alt = oge("div", "belge-kok-ipucu");
      alt.append(oge("code", "belge-eslesme-iz", ipucu));
      const dugme = oge("button", "tezgaha-gonder", "Cümlede incele");
      dugme.type = "button";
      dugme.dataset.tezgahBelge = belge.no;
      dugme.addEventListener("click", (olay) => {
        olay.stopPropagation();
        cumleyiTezgahtaAc(belge.metin, false, belge.no);
      });
      alt.append(dugme);
      kart.append(alt);

      kart.addEventListener("click", () => {
        if (
          typeof window !== "undefined" &&
          typeof window.getSelection === "function" &&
          String(window.getSelection()).length > 0
        ) {
          return;
        }
        cumleyiTezgahtaAc(belge.metin, false, belge.no);
      });

      return kart;
    }));
  }

  function aramaIndeksiniKur() {
    if (!cozumleyici) return;
    indekslenenBelgeler = belgeIndeksiOlustur(cozumleyici, ARAMA_BELGELERI);

    if (!havuzListesi) return;
    havuzListesi.replaceChildren(...indekslenenBelgeler.map((b) => {
      const satir = oge("div", "havuz-satir");
      satir.dataset.belgeNo = b.no;
      const sol = oge("span", "havuz-metin");
      sol.append(oge("code", "belge-no", b.no), kokBelge.createTextNode(` ${b.metin}`));
      const dugme = oge("button", "tezgaha-gonder", "İncele");
      dugme.type = "button";
      dugme.dataset.tezgahBelge = b.no;
      dugme.addEventListener("click", (olay) => {
        olay.stopPropagation();
        cumleyiTezgahtaAc(b.metin, false, b.no);
      });
      satir.addEventListener("click", () => {
        if (
          typeof window !== "undefined" &&
          typeof window.getSelection === "function" &&
          String(window.getSelection()).length > 0
        ) {
          return;
        }
        cumleyiTezgahtaAc(b.metin, false, b.no);
      });
      satir.append(sol, dugme);
      return satir;
    }));
  }

  function canliAramayiYenile() {
    const hamSorgu = aramaGirdi ? aramaGirdi.value : HAZIR_SORGULAR[0].sorgu;
    const temizSorgu = String(hamSorgu || "").trim();

    if (hazirSorgularKutu) {
      for (const cip of hazirSorgularKutu.querySelectorAll("[data-sorgu]")) {
        const eslestiMi = cip.dataset.sorgu === temizSorgu;
        cip.setAttribute("aria-pressed", eslestiMi ? "true" : "false");
        cip.classList.toggle("aktif", eslestiMi);
      }
    }

    if (!cozumleyici || indekslenenBelgeler.length === 0) return;

    const aramaSonucu = belgelerdeAra(cozumleyici, indekslenenBelgeler, hamSorgu, aramaKokekKipi);
    if (aramaNotu) {
      aramaNotu.textContent = aramaSonucu.notMetni.replace(/->/g, "→");
    }
    rozetMetniGuncelle(
      aramaSure,
      "",
      aramaSonucu.temizSorgu ? sureBicimle(aramaSonucu.sureMs) : "Hazır"
    );

    terimSatiriCiz(terimDuz, "Terim:", aramaSonucu.duz.ciftler);
    terimSatiriCiz(terimSnowball, "Kesim:", aramaSonucu.snowball.ciftler);
    terimSatiriCiz(terimKokek, aramaKokekKipi === "govde" ? "Gövde:" : "Kök:", aramaSonucu.kokek.ciftler);

    sutunSonuclariniCiz(listeDuz, skorDuz, aramaSonucu.duz.sonuclar, aramaSonucu.ilgiliKume, false);
    sutunSonuclariniCiz(listeSnowball, skorSnowball, aramaSonucu.snowball.sonuclar, aramaSonucu.ilgiliKume, false);
    sutunSonuclariniCiz(listeKokek, skorKokek, aramaSonucu.kokek.sonuclar, aramaSonucu.ilgiliKume, true);
  }

  if (aramaKipSecici) {
    for (const dugme of aramaKipSecici.querySelectorAll("[data-kokek-kip]")) {
      dugme.addEventListener("click", () => {
        aramaKipiniAyarla(dugme.dataset.kokekKip || "kok");
        canliAramayiYenile();
      });
    }
  }

  if (hazirSorgularKutu) {
    const mevcutSorgular = hazirSorgularKutu.querySelectorAll("[data-sorgu]");
    if (mevcutSorgular.length === 0) {
      for (const h of HAZIR_SORGULAR) {
        const cip = oge("button", "sorgu-cip");
        cip.type = "button";
        cip.dataset.sorgu = h.sorgu;
        cip.append(
          oge("code", "sorgu-cip-kod", h.sorgu),
          oge("span", "sorgu-cip-etiket", h.etiket)
        );
        hazirSorgularKutu.append(cip);
      }
    }
    for (const cip of hazirSorgularKutu.querySelectorAll("[data-sorgu]")) {
      cip.addEventListener("click", () => {
        const secilen = cip.dataset.sorgu || "";
        const kayit = HAZIR_SORGULAR.find((h) => h.sorgu === secilen);
        if (kayit && kayit.onerilenKip) {
          aramaKipiniAyarla(kayit.onerilenKip);
        }
        if (aramaGirdi) aramaGirdi.value = secilen;
        canliAramayiYenile();
      });
    }
    const baslangicSorgu = aramaGirdi ? aramaGirdi.value.trim() : HAZIR_SORGULAR[0].sorgu;
    for (const cip of hazirSorgularKutu.querySelectorAll("[data-sorgu]")) {
      const eslestiMi = cip.dataset.sorgu === baslangicSorgu;
      cip.setAttribute("aria-pressed", eslestiMi ? "true" : "false");
      cip.classList.toggle("aktif", eslestiMi);
    }
  }

  if (aramaGirdi) {
    aramaGirdi.addEventListener("input", () => canliAramayiYenile());
    aramaGirdi.addEventListener("keydown", (olay) => {
      if (olay.key === "Enter") {
        olay.preventDefault();
        canliAramayiYenile();
      }
    });
  }

  /* ==================== ÖZEL SÖZLÜK VE ÖRNEK CÜMLELER ==================== */
  function ozelSozluguUygula(yenile = true) {
    if (!cozumleyici) return;
    const t0 = simdiMs();
    cozumleyici.resetDictionary();
    const sifirlamaMs = simdiMs() - t0;
    const hamSatirlar = ozelSozlukGirdi ? ozelSozlukGirdi.value : VARSAYILAN_OZEL_SOZLUK;
    const doluSatirlar = hamSatirlar
      .split(/\r?\n/)
      .map((s) => s.trim())
      .filter((s) => s.length > 0 && !s.startsWith("#"));
    let eklenen = 0;
    let hataMesaji = "";
    try {
      eklenen = doluSatirlar.length > 0 ? cozumleyici.addDictionary(hamSatirlar) : 0;
    } catch (err) {
      hataMesaji = err instanceof Error ? err.message : String(err);
    }
    const toplamMs = simdiMs() - t0;
    const toplam = cozumleyici.rootCount;

    if (ozelSozlukDurum) {
      if (hataMesaji) {
        ozelSozlukDurum.textContent = `Satır hatası: ${hataMesaji}`;
      } else if (doluSatirlar.length === 0) {
        ozelSozlukDurum.textContent = `özel kök yok (${sureBicimle(sifirlamaMs)})`;
      } else if (eklenen > 0) {
        ozelSozlukDurum.textContent = `+${eklenen} özel kök (${sureBicimle(toplamMs)})`;
      } else {
        ozelSozlukDurum.textContent = `${doluSatirlar.length} satır (sözlükte mevcut)`;
      }
    }

    const sozlukMetni = eklenen > 0
      ? `${toplam.toLocaleString("tr-TR")} kök (+${eklenen})`
      : `${toplam.toLocaleString("tr-TR")} kök`;
    rozetMetniGuncelle(rozetSozluk, "", sozlukMetni);

    aramaIndeksiniKur();
    if (yenile) {
      heroYenile();
      canliAramayiYenile();
      gorunumuYenile(true);
    }
  }

  if (orneklerKutu) {
    const mevcutOrnekler = orneklerKutu.querySelectorAll("[data-metin], [data-ornek-indeks]");
    if (mevcutOrnekler.length === 0) {
      ORNEKLER.forEach((ornek, indeks) => {
        const b = oge("button", "ornek-dugme", ornek.etiket);
        b.type = "button";
        b.dataset.ornekIndeks = String(indeks);
        b.dataset.metin = ornek.metin;
        orneklerKutu.append(b);
      });
    }
    orneklerKutu.querySelectorAll("button").forEach((dugme, sira) => {
      const kayitIndeks = dugme.dataset.ornekIndeks !== undefined
        ? Number(dugme.dataset.ornekIndeks)
        : sira;
      const ornek = ORNEKLER[kayitIndeks] || ORNEKLER.find((o) => o.metin === dugme.dataset.metin);
      if (!ornek) return;
      if (!dugme.dataset.metin) dugme.dataset.metin = ornek.metin;
      dugme.addEventListener("click", () => {
        if (girdi) girdi.value = ornek.metin;
        esnekKipAyarla(Boolean(ornek.esnek));
        if (ornek.ozelAc && ozelSozlukBolumu && "open" in ozelSozlukBolumu) {
          ozelSozlukBolumu.open = true;
        }
        seciliAnahtar = null;
        gorunumuYenile(true);
      });
    });
  }

  if (esnekAnahtar) {
    esnekAnahtar.addEventListener("click", () => {
      esnekKipAyarla(!esnekKip);
      gorunumuYenile(true);
    });
  }

  if (sozlukUygulaDugme) {
    sozlukUygulaDugme.addEventListener("click", () => {
      ozelSozluguUygula(true);
    });
  }

  if (sozlukSifirlaDugme) {
    sozlukSifirlaDugme.addEventListener("click", () => {
      if (ozelSozlukGirdi) ozelSozlukGirdi.value = "";
      ozelSozluguUygula(true);
    });
  }

  if (ozelSozlukGirdi) {
    ozelSozlukGirdi.addEventListener("input", () => {
      clearTimeout(sozlukZamanlayici);
      sozlukZamanlayici = setTimeout(() => ozelSozluguUygula(true), 140);
    });
  }

  if (temizleDugme && girdi) {
    temizleDugme.addEventListener("click", () => {
      girdi.value = "";
      seciliAnahtar = null;
      gorunumuYenile(true);
      girdi.focus();
    });
  }

  if (girdi) {
    girdi.addEventListener("input", () => gorunumuYenile(true));
  }

  if (panelKapat && incelemePaneli) {
    panelKapat.addEventListener("click", () => {
      incelemePaneli.classList.remove("cekmecede-acik");
    });
  }

  kokBelge.addEventListener("keydown", (olay) => {
    if (olay.key === "Escape" && incelemePaneli) {
      incelemePaneli.classList.remove("cekmecede-acik");
    }
  });

  /* ==================== BİLEŞEN 4: SEKMELER VE KOPYALAMA ==================== */
  if (kodSekmeleriKutu && kodSekmeleriKutu.querySelectorAll('[role="tab"]').length === 0) {
    kodSekmeleriKutu.setAttribute("role", "tablist");
    KOD_SEKMELERI.forEach((sekmeVeri, indeks) => {
      const sekme = oge("button", "kod-sekme", sekmeVeri.etiket);
      sekme.type = "button";
      sekme.setAttribute("role", "tab");
      sekme.id = `sekme-${sekmeVeri.anahtar}`;
      sekme.dataset.sekme = sekmeVeri.anahtar;
      sekme.setAttribute("aria-controls", `panel-${sekmeVeri.anahtar}`);
      sekme.setAttribute("aria-selected", indeks === 0 ? "true" : "false");
      sekme.tabIndex = indeks === 0 ? 0 : -1;
      if (indeks === 0) sekme.classList.add("aktif");
      kodSekmeleriKutu.append(sekme);

      if (kodPanelleriKutu && !kokBelge.getElementById(`panel-${sekmeVeri.anahtar}`)) {
        const panel = oge("div", "kod-panel");
        panel.setAttribute("role", "tabpanel");
        panel.id = `panel-${sekmeVeri.anahtar}`;
        panel.dataset.panel = sekmeVeri.anahtar;
        panel.setAttribute("aria-labelledby", sekme.id);
        panel.hidden = indeks !== 0;
        panel.dataset.aktif = indeks === 0 ? "true" : "false";

        const ustCubuk = oge("div", "kod-panel-ust");
        const kopyaDugme = oge("button", "kod-kopyala", "Kopyala");
        kopyaDugme.type = "button";
        kopyaDugme.dataset.kopyala = "";
        ustCubuk.append(kopyaDugme);

        const pre = oge("pre", "kod-icerik");
        pre.append(oge("code", "", sekmeVeri.kod));
        panel.append(ustCubuk, pre);
        kodPanelleriKutu.append(panel);
      }
    });
  }

  function kopyaDugmesiniSifirla(dugme) {
    if (!dugme) return;
    if (dugme._kopyaZamanlayici) {
      clearTimeout(dugme._kopyaZamanlayici);
      dugme._kopyaZamanlayici = null;
    }
    if (dugme.dataset.ilkMetin) {
      dugme.textContent = dugme.dataset.ilkMetin;
    }
    delete dugme.dataset.durum;
    dugme.classList.remove("kopyalandi");
  }

  for (const sekmeListesi of kokBelge.querySelectorAll('[role="tablist"]')) {
    const sekmeler = () => [...sekmeListesi.querySelectorAll('[role="tab"]')];

    const paneliBul = (sekme) => {
      const hedefId = sekme.getAttribute("aria-controls");
      if (hedefId) {
        const hedef = kokBelge.getElementById(hedefId);
        if (hedef) return hedef;
      }
      if (sekme.dataset.sekme) {
        return kokBelge.querySelector(`[role="tabpanel"][data-panel="${sekme.dataset.sekme}"]`);
      }
      return null;
    };

    const sekmeEtkinlestir = (hedefSekme, odakla = false, kullaniciEtkilesimi = false) => {
      const liste = sekmeler();
      for (const s of liste) {
        const seciliMi = s === hedefSekme;
        s.setAttribute("aria-selected", seciliMi ? "true" : "false");
        s.tabIndex = seciliMi ? 0 : -1;
        s.classList.toggle("aktif", seciliMi);
        const p = paneliBul(s);
        if (p) {
          p.hidden = !seciliMi;
          p.dataset.aktif = seciliMi ? "true" : "false";
        }
      }
      const kapsayiciBolum = sekmeListesi.closest("[data-kod-bolumu], section") || kokBelge;
      for (const kopyaDugme of kapsayiciBolum.querySelectorAll("[data-kopyala]")) {
        kopyaDugmesiniSifirla(kopyaDugme);
      }
      if (odakla && typeof hedefSekme.focus === "function") {
        hedefSekme.focus();
      }
      if (kullaniciEtkilesimi && typeof CustomEvent === "function") {
        hedefSekme.dispatchEvent(new CustomEvent("kokek-sekme-acildi", { bubbles: true }));
      }
    };

    const ilkSecili = sekmeler().find((s) => s.getAttribute("aria-selected") === "true") || sekmeler()[0];
    if (ilkSecili) {
      sekmeEtkinlestir(ilkSecili, false, false);
    }

    for (const sekme of sekmeler()) {
      sekme.addEventListener("click", () => sekmeEtkinlestir(sekme, false, true));
    }

    sekmeListesi.addEventListener("keydown", (olay) => {
      const liste = sekmeler();
      if (liste.length === 0) return;
      const aktifOge = olay.target && olay.target.closest ? olay.target.closest('[role="tab"]') : null;
      const mevcutIndeks = Math.max(0, liste.indexOf(aktifOge));
      let yeniIndeks = -1;

      if (olay.key === "ArrowRight") {
        yeniIndeks = (mevcutIndeks + 1) % liste.length;
      } else if (olay.key === "ArrowLeft") {
        yeniIndeks = (mevcutIndeks - 1 + liste.length) % liste.length;
      } else if (olay.key === "Home") {
        yeniIndeks = 0;
      } else if (olay.key === "End") {
        yeniIndeks = liste.length - 1;
      }

      if (yeniIndeks !== -1) {
        olay.preventDefault();
        sekmeEtkinlestir(liste[yeniIndeks], true, true);
      }
    });
  }

  function kopyalanacakMetniCikar(dugme) {
    const panel = dugme.closest('[role="tabpanel"]');
    if (panel) {
      const blok = panel.querySelector("pre code, pre");
      if (blok) return (blok.textContent || "").trim();
    }
    const bolum = dugme.closest("[data-kod-bolumu], section") || kokBelge;
    const aktifPanel = bolum.querySelector('[role="tabpanel"]:not([hidden])');
    if (aktifPanel) {
      const blok = aktifPanel.querySelector("pre code, pre");
      if (blok) return (blok.textContent || "").trim();
    }
    return "";
  }

  for (const dugme of kokBelge.querySelectorAll("[data-kopyala]")) {
    dugme.addEventListener("click", async () => {
      const metin = kopyalanacakMetniCikar(dugme);
      if (!metin) return;

      let kopyalandiMi = false;
      if (typeof navigator !== "undefined" && navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
        try {
          await navigator.clipboard.writeText(metin);
          kopyalandiMi = true;
        } catch {
          kopyalandiMi = yedekPanoyaKopyala(kokBelge, metin);
        }
      } else {
        kopyalandiMi = yedekPanoyaKopyala(kokBelge, metin);
      }

      if (!dugme.dataset.ilkMetin) {
        dugme.dataset.ilkMetin = (dugme.textContent || "Kopyala").trim();
      }
      dugme.textContent = "Kopyalandı";
      dugme.dataset.durum = "kopyalandi";
      dugme.classList.add("kopyalandi");
      if (kopyaBildirim) {
        kopyaBildirim.textContent = kopyalandiMi ? "Kod panoya kopyalandı." : "Kod seçildi.";
      }

      if (dugme._kopyaZamanlayici) clearTimeout(dugme._kopyaZamanlayici);
      dugme._kopyaZamanlayici = setTimeout(() => kopyaDugmesiniSifirla(dugme), 1800);
    });
  }

  /* ==================== BİLEŞEN 5: TEMBEL YÜKLÜ NORMALLEŞTİRME SEKMESİ ==================== */
  const normSekme = $("#tezgah-sekme-norm");
  const normModelDurum = $("#norm-model-durum");
  const normSure = $("#norm-sure");
  const normYuklemeKutu = $("#norm-yukleme-kutu");
  const normYuklemeMetin = $("#norm-yukleme-metin");
  const normTekrarDene = $("#norm-tekrar-dene");
  const normIlerlemeCubuk = $("#norm-ilerleme-cubuk");
  const normIlerlemeDolgu = $("#norm-ilerleme-dolgu");
  const normKipSecici = $("#norm-kip-secici");
  const normSapkaKutu = $("#norm-sapka-kutu");
  const normSapkaSec = $("#norm-sapka");
  const normOrneklerKutu = $("#norm-ornekler");
  const normGirdi = $("#norm-girdi");
  const normOzet = $("#norm-ozet");
  const normTezgahaAktar = $("#norm-tezgaha-aktar");
  const normTemizle = $("#norm-temizle");
  const normMetinGorunumu = $("#norm-metin-gorunumu");
  const normSonucEtiket = $("#norm-sonuc-etiket");
  const normDegisimSayac = $("#norm-degisim-sayac");
  const normSonucMetin = $("#norm-sonuc-metin");
  const normFarkEtiket = $("#norm-fark-etiket");
  const normFarkListesi = $("#norm-fark-listesi");
  const normYazimGorunumu = $("#norm-yazim-gorunumu");
  const normYazimOzet = $("#norm-yazim-ozet");
  const normYazimTaslari = $("#norm-yazim-taslari");
  const normOneriBaslik = $("#norm-oneri-baslik");
  const normOneriListesi = $("#norm-oneri-listesi");

  const normEncoder = new TextEncoder();
  const normDecoder = new TextDecoder();
  let normKip = "normalize";
  let normSapka = normSapkaSec ? normSapkaSec.value : "preserve";
  let normYuklemeSoz = null;
  let normSonCikti = "";
  let normSeciliYazimIndeks = -1;

  if (normOrneklerKutu) {
    for (const ornek of NORM_ORNEKLER) {
      const btn = oge("button", "ornek-dugme", ornek.etiket);
      btn.type = "button";
      btn.dataset.normOrnek = ornek.metin;
      btn.dataset.normOrnekKip = ornek.kip || "normalize";
      btn.setAttribute("aria-pressed", "false");
      btn.addEventListener("click", () => {
        if (normGirdi) normGirdi.value = ornek.metin;
        normSeciliYazimIndeks = -1;
        normKipAyarla(ornek.kip || "normalize", false);
        void normModeliTembeleYukle();
      });
      normOrneklerKutu.append(btn);
    }
  }

  function normFarkCipiOlustur(op, kaynak, hedef, bas, son) {
    const cip = oge("span", "norm-fark-cip");
    cip.dataset.op = op;
    const etiket = SPAN_OP_ETIKET[op] || op;
    const rozet = oge("span", "norm-op-rozet", etiket);
    const kEl = oge("code", "norm-fark-kaynak", kaynak);
    const okEl = oge("span", "norm-fark-ok", "→");
    okEl.setAttribute("aria-hidden", "true");
    const hEl = oge("code", "norm-fark-hedef", hedef);
    cip.append(rozet, kEl, okEl, hEl);
    if (Number.isInteger(bas) && Number.isInteger(son)) {
      cip.title = `${etiket} (UTF-8 bayt ${bas}..${son})`;
    }
    return cip;
  }

  function normKipAyarla(yeniKip, yenile = true) {
    normKip = yeniKip === "deasciify" || yeniKip === "spell" ? yeniKip : "normalize";
    if (normKipSecici) {
      for (const dugme of normKipSecici.querySelectorAll("[data-norm-kip]")) {
        const aktifMi = dugme.dataset.normKip === normKip;
        dugme.classList.toggle("aktif", aktifMi);
        dugme.setAttribute("aria-pressed", aktifMi ? "true" : "false");
      }
    }
    if (normSapkaKutu) {
      normSapkaKutu.hidden = normKip === "spell";
    }
    if (normMetinGorunumu) {
      normMetinGorunumu.hidden = normKip === "spell";
    }
    if (normYazimGorunumu) {
      normYazimGorunumu.hidden = normKip !== "spell";
    }
    if (yenile) {
      normYenile();
    }
  }

  function normYenile() {
    if (!cozumleyici || !cozumleyici.isNormalizerLoaded() || !normGirdi) return;
    const ham = normGirdi.value;

    if (normOrneklerKutu) {
      for (const dugme of normOrneklerKutu.querySelectorAll("[data-norm-ornek]")) {
        const aktifMi = dugme.dataset.normOrnek === ham.trim();
        dugme.classList.toggle("aktif", aktifMi);
        dugme.setAttribute("aria-pressed", aktifMi ? "true" : "false");
      }
    }

    if (!ham.trim()) {
      normSonCikti = "";
      if (normSure) rozetMetniGuncelle(normSure, "", "Hazır");
      if (normOzet) normOzet.textContent = "Denemek için bir cümle yazın veya örnek seçin.";
      if (normSonucMetin) normSonucMetin.textContent = "Henüz metin girilmedi.";
      if (normDegisimSayac) normDegisimSayac.textContent = "0 düzenleme";
      if (normFarkListesi) normFarkListesi.replaceChildren(oge("span", "terim-bos", "Henüz düzenleme yok."));
      if (normYazimTaslari) normYazimTaslari.replaceChildren(oge("span", "terim-bos", "Denetlenecek sözcük yok."));
      if (normOneriListesi) normOneriListesi.replaceChildren(oge("span", "terim-bos", "Sözcük seçilmedi."));
      return;
    }

    if (normKip === "normalize") {
      const t0 = simdiMs();
      const sonuc = cozumleyici.normalizeDetailed(ham, { circumflex: normSapka });
      const sureMs = simdiMs() - t0;
      normSonCikti = sonuc.text;

      if (normSure) rozetMetniGuncelle(normSure, "", sureBicimle(sureMs));
      if (normSonucEtiket) normSonucEtiket.textContent = "Normalleştirilmiş metin";
      if (normFarkEtiket) normFarkEtiket.textContent = "Düzenlemeler (SpanEdit)";
      const sayi = sonuc.edits.length;
      if (normDegisimSayac) normDegisimSayac.textContent = `${sayi} düzenleme`;
      if (normOzet) {
        normOzet.textContent =
          sayi > 0
            ? `${sayi} düzenleme uygulandı.`
            : "Metin zaten temiz (değişiklik gerekmedi).";
      }

      if (normSonucMetin) {
        if (sayi === 0) {
          normSonucMetin.textContent = sonuc.text;
        } else {
          const hamBayt = normEncoder.encode(ham);
          const dugumler = [];
          let imlec = 0;
          for (const edit of sonuc.edits) {
            if (edit.sourceStart > imlec) {
              dugumler.push(
                kokBelge.createTextNode(normDecoder.decode(hamBayt.subarray(imlec, edit.sourceStart)))
              );
            }
            const mark = oge("mark", "norm-degisen", edit.target);
            mark.dataset.op = edit.op;
            mark.title = `${SPAN_OP_ETIKET[edit.op] || edit.op}: ${edit.source} → ${edit.target}`;
            dugumler.push(mark);
            imlec = edit.sourceEnd;
          }
          if (imlec < hamBayt.length) {
            dugumler.push(kokBelge.createTextNode(normDecoder.decode(hamBayt.subarray(imlec))));
          }
          normSonucMetin.replaceChildren(...dugumler);
        }
      }

      if (normFarkListesi) {
        if (sayi === 0) {
          normFarkListesi.replaceChildren(oge("span", "terim-bos", "Değişiklik gerekmedi."));
        } else {
          normFarkListesi.replaceChildren(
            ...sonuc.edits.map((e) =>
              normFarkCipiOlustur(e.op, e.source, e.target, e.sourceStart, e.sourceEnd)
            )
          );
        }
      }
      return;
    }

    if (normKip === "deasciify") {
      const t0 = simdiMs();
      const onarilan = cozumleyici.deasciify(ham, { circumflex: normSapka });
      const sureMs = simdiMs() - t0;
      normSonCikti = onarilan;

      const hamParcalar = ham.split(/(\s+)/);
      const yeniParcalar = onarilan.split(/(\s+)/);
      const dugumler = [];
      const farklar = [];
      const maxLen = Math.max(hamParcalar.length, yeniParcalar.length);
      for (let i = 0; i < maxLen; i++) {
        const eski = hamParcalar[i] ?? "";
        const yeni = yeniParcalar[i] ?? "";
        if (yeni.trim().length > 0 && eski !== yeni) {
          const mark = oge("mark", "norm-degisen", yeni);
          mark.dataset.op = "Deascii";
          mark.title = `deascii: ${eski} → ${yeni}`;
          dugumler.push(mark);
          farklar.push({ kaynak: eski, hedef: yeni });
        } else if (yeni) {
          dugumler.push(kokBelge.createTextNode(yeni));
        }
      }

      if (normSure) rozetMetniGuncelle(normSure, "", sureBicimle(sureMs));
      if (normSonucEtiket) normSonucEtiket.textContent = "Deasciifier çıktısı";
      if (normFarkEtiket) normFarkEtiket.textContent = "Onarılan sözcükler";
      if (normDegisimSayac) normDegisimSayac.textContent = `${farklar.length} sözcük`;
      if (normOzet) {
        normOzet.textContent =
          farklar.length > 0
            ? `${farklar.length} sözcükte Türkçe harf onarıldı.`
            : "Değişiklik gerekmedi.";
      }
      if (normSonucMetin) {
        normSonucMetin.replaceChildren(...dugumler);
      }
      if (normFarkListesi) {
        if (farklar.length === 0) {
          normFarkListesi.replaceChildren(oge("span", "terim-bos", "Değişiklik gerekmedi."));
        } else {
          normFarkListesi.replaceChildren(
            ...farklar.map((f) => normFarkCipiOlustur("Deascii", f.kaynak, f.hedef, null, null))
          );
        }
      }
      return;
    }

    // Bağlamsal yazım denetimi
    const t0 = simdiMs();
    const eslesmeler = [];
    const kelimeDeseni = /[\p{L}\p{N}]+(?:['’][\p{L}\p{N}]+)*/gu;
    let m;
    while ((m = kelimeDeseni.exec(ham)) !== null) {
      const sozcuk = m[0];
      eslesmeler.push({
        sozcuk,
        bas: m.index,
        son: m.index + sozcuk.length,
        dogru: cozumleyici.checkSpelling(sozcuk)
      });
    }
    const kelimeler = eslesmeler.map((e) => e.sozcuk);

    if (eslesmeler.length === 0) {
      if (normSure) rozetMetniGuncelle(normSure, "", sureBicimle(simdiMs() - t0));
      if (normYazimTaslari) normYazimTaslari.replaceChildren(oge("span", "terim-bos", "Denetlenecek sözcük yok."));
      if (normOneriListesi) normOneriListesi.replaceChildren(oge("span", "terim-bos", "Öneri yok."));
      return;
    }

    if (normSeciliYazimIndeks < 0 || normSeciliYazimIndeks >= eslesmeler.length) {
      const ilkHatali = eslesmeler.findIndex((e) => !e.dogru);
      normSeciliYazimIndeks = ilkHatali !== -1 ? ilkHatali : 0;
    }

    const secili = eslesmeler[normSeciliYazimIndeks];
    const oneriler = cozumleyici.suggestInContext(kelimeler, normSeciliYazimIndeks, 6);
    const sureMs = simdiMs() - t0;
    normSonCikti = ham;

    const hataliSayi = eslesmeler.filter((e) => !e.dogru).length;
    if (normSure) rozetMetniGuncelle(normSure, "", sureBicimle(sureMs));
    if (normOzet) {
      normOzet.textContent =
        hataliSayi > 0
          ? `${eslesmeler.length} sözcükte ${hataliSayi} yazım uyarısı.`
          : `${eslesmeler.length} sözcüğün tamamı geçerli.`;
    }
    if (normYazimOzet) {
      normYazimOzet.textContent = `${hataliSayi} uyarı · "${secili.sozcuk}"`;
    }

    if (normYazimTaslari) {
      const taslar = eslesmeler.map((kayit, idx) => {
        const tas = oge("button", `norm-yazim-tasi ${kayit.dogru ? "gecerli" : "gecersiz"}`);
        tas.type = "button";
        tas.dataset.yazimIndeks = String(idx);
        if (idx === normSeciliYazimIndeks) tas.classList.add("secili");
        tas.setAttribute("aria-pressed", idx === normSeciliYazimIndeks ? "true" : "false");
        tas.append(
          oge("span", "yuzey-metin", kayit.sozcuk),
          oge("span", "norm-yazim-durum", kayit.dogru ? "geçerli" : "uyarı")
        );
        tas.addEventListener("click", () => {
          normSeciliYazimIndeks = idx;
          normYenile();
        });
        return tas;
      });
      normYazimTaslari.replaceChildren(...taslar);
    }

    if (normOneriBaslik) {
      normOneriBaslik.textContent = `"${secili.sozcuk}" için öneriler`;
    }
    if (normOneriListesi) {
      if (oneriler.length === 0) {
        normOneriListesi.replaceChildren(
          oge("span", "terim-bos", `"${secili.sozcuk}" için öneri bulunamadı.`)
        );
      } else {
        const dugmeler = oneriler.map((o) => {
          const btn = oge("button", "norm-oneri-dugme");
          btn.type = "button";
          const puanStr = Number.isFinite(o.score)
            ? o.score.toLocaleString("tr-TR", { minimumFractionDigits: 2, maximumFractionDigits: 2 })
            : "0,00";
          const mesafeStr = Number.isFinite(o.distance)
            ? o.distance.toLocaleString("tr-TR", { minimumFractionDigits: 2, maximumFractionDigits: 2 })
            : "0,00";
          btn.append(
            oge("code", "norm-oneri-kelime", o.word),
            oge("span", "norm-oneri-meta", `mesafe ${mesafeStr} · puan ${puanStr}`)
          );
          btn.title = `"${secili.sozcuk}" yerine "${o.word}" uygula`;
          btn.addEventListener("click", () => {
            if (!normGirdi) return;
            normGirdi.value = ham.slice(0, secili.bas) + o.word + ham.slice(secili.son);
            normYenile();
          });
          return btn;
        });
        normOneriListesi.replaceChildren(...dugmeler);
      }
    }
  }

  async function normModeliTembeleYukle() {
    const hazirCozumleyici = await wasmHazirSoz;
    if (!hazirCozumleyici) {
      if (normYuklemeKutu) {
        normYuklemeKutu.hidden = false;
        normYuklemeKutu.dataset.durum = "hata";
      }
      if (normYuklemeMetin) {
        normYuklemeMetin.textContent = "WASM çekirdeği yüklenemediği için normalleştirme başlatılamadı.";
      }
      return false;
    }
    if (hazirCozumleyici.isNormalizerLoaded()) {
      if (normYuklemeKutu) normYuklemeKutu.hidden = true;
      normYenile();
      return true;
    }
    if (normYuklemeSoz) {
      return normYuklemeSoz;
    }

    normYuklemeSoz = (async () => {
      const t0 = simdiMs();
      let sonYuklenenBayt = 0;
      if (kokBelge.documentElement) {
        kokBelge.documentElement.dataset.normDurum = "yukleniyor";
      }
      if (normYuklemeKutu) {
        normYuklemeKutu.hidden = false;
        delete normYuklemeKutu.dataset.durum;
      }
      if (normTekrarDene) normTekrarDene.hidden = true;
      if (normIlerlemeDolgu) normIlerlemeDolgu.style.width = "4%";
      if (normIlerlemeCubuk) normIlerlemeCubuk.setAttribute("aria-valuenow", "0");
      if (normYuklemeMetin) normYuklemeMetin.textContent = "./norm.kkn1 indiriliyor…";
      if (normModelDurum) normModelDurum.textContent = "İndiriliyor…";

      try {
        const normUrl = new URL("./norm.kkn1", import.meta.url);
        await hazirCozumleyici.loadNormalizer(normUrl, {
          onProgress: ({ loaded, total }) => {
            sonYuklenenBayt = loaded;
            if (total && total > 0) {
              const yuzde = Math.min(100, Math.round((loaded / total) * 100));
              if (normIlerlemeDolgu) normIlerlemeDolgu.style.width = `${yuzde}%`;
              if (normIlerlemeCubuk) normIlerlemeCubuk.setAttribute("aria-valuenow", String(yuzde));
              if (normYuklemeMetin) {
                normYuklemeMetin.textContent = `./norm.kkn1 indiriliyor… ${baytBicimle(loaded)} / ${baytBicimle(total)} (%${yuzde})`;
              }
            } else {
              const tahminiYuzde = Math.min(92, Math.max(8, Math.round((loaded / 8_200_000) * 100)));
              if (normIlerlemeDolgu) normIlerlemeDolgu.style.width = `${tahminiYuzde}%`;
              if (normIlerlemeCubuk) normIlerlemeCubuk.removeAttribute("aria-valuenow");
              if (normYuklemeMetin) {
                normYuklemeMetin.textContent = `./norm.kkn1 indiriliyor… ${baytBicimle(loaded)}`;
              }
            }
          }
        });

        const yuklemeMs = Math.max(1, Math.round(simdiMs() - t0));
        if (normIlerlemeDolgu) normIlerlemeDolgu.style.width = "100%";
        if (normIlerlemeCubuk) normIlerlemeCubuk.setAttribute("aria-valuenow", "100");
        if (normYuklemeKutu) normYuklemeKutu.hidden = true;
        if (normModelDurum) {
          normModelDurum.textContent =
            sonYuklenenBayt > 0
              ? `KKN1 hazır · ${baytBicimle(sonYuklenenBayt)} (${yuklemeMs} ms)`
              : `KKN1 hazır (${yuklemeMs} ms)`;
        }
        if (kokBelge.documentElement) {
          kokBelge.documentElement.dataset.normDurum = "hazir";
        }
        normYenile();
        return true;
      } catch (hata) {
        normYuklemeSoz = null;
        if (kokBelge.documentElement) {
          kokBelge.documentElement.dataset.normDurum = "hata";
        }
        if (normYuklemeKutu) {
          normYuklemeKutu.hidden = false;
          normYuklemeKutu.dataset.durum = "hata";
        }
        if (normYuklemeMetin) {
          normYuklemeMetin.textContent = `./norm.kkn1 yüklenemedi (${hata.message}).`;
        }
        if (normTekrarDene) normTekrarDene.hidden = false;
        if (normModelDurum) normModelDurum.textContent = "Yüklenemedi";
        return false;
      }
    })();

    return normYuklemeSoz;
  }

  if (normSekme) {
    normSekme.addEventListener("kokek-sekme-acildi", () => {
      void normModeliTembeleYukle();
    });
  }

  if (normTekrarDene) {
    normTekrarDene.addEventListener("click", () => {
      void normModeliTembeleYukle();
    });
  }

  if (normKipSecici) {
    for (const dugme of normKipSecici.querySelectorAll("[data-norm-kip]")) {
      dugme.addEventListener("click", () => {
        const secilenKip = dugme.dataset.normKip || "normalize";
        // Girdi hâlâ hazır örneklerden biriyse, seçilen kipe uygun örneği getir.
        const hazirMi = NORM_ORNEKLER.some((o) => o.metin === (normGirdi ? normGirdi.value : ""));
        const kipOrnegi = NORM_ORNEKLER.find((o) => o.kip === secilenKip);
        if (normGirdi && hazirMi && kipOrnegi) {
          normGirdi.value = kipOrnegi.metin;
        }
        normKipAyarla(secilenKip, false);
        void normModeliTembeleYukle();
      });
    }
  }

  if (normSapkaSec) {
    normSapkaSec.addEventListener("change", () => {
      normSapka = normSapkaSec.value || "preserve";
      normYenile();
    });
  }

  if (normGirdi) {
    normGirdi.addEventListener("input", () => {
      normSeciliYazimIndeks = -1;
      normYenile();
    });
  }

  if (normTemizle && normGirdi) {
    normTemizle.addEventListener("click", () => {
      normGirdi.value = "";
      normSeciliYazimIndeks = -1;
      normYenile();
      normGirdi.focus();
    });
  }

  if (normTezgahaAktar) {
    normTezgahaAktar.addEventListener("click", () => {
      const hedef = normSonCikti || (normGirdi ? normGirdi.value : "");
      if (hedef.trim()) cumleyiTezgahtaAc(hedef, false);
    });
  }

  /* ==================== WASM YÜKLEME VE İLK ÇALIŞTIRMA ==================== */
  try {
    const yuklenen = await wasmYukle();
    cozumleyici = yuklenen.cozumleyici;
    yuklemeMsYuvarlak = yuklenen.yuklemeMs;
    wasmHazirCoz(cozumleyici);

    if (kokBelge.documentElement) {
      kokBelge.documentElement.dataset.wasmDurum = "hazir";
    }
    const wasmEtiketi = `WASM hazır (${yuklemeMsYuvarlak} ms)`;
    rozetMetniGuncelle(rozetWasm, "", wasmEtiketi);

    ozelSozluguUygula(false);
    heroYenile();
    canliAramayiYenile();
    gorunumuYenile(true);
    return { cozumleyici, yuklemeMs: yuklemeMsYuvarlak };
  } catch (hata) {
    wasmHazirCoz(null);
    if (kokBelge.documentElement) {
      kokBelge.documentElement.dataset.wasmDurum = "hata";
    }
    rozetMetniGuncelle(rozetWasm, "", "WASM yüklenemedi");
    if (metinOzet) {
      metinOzet.textContent = `kokek_wasm.wasm yüklenemedi (${hata.message}). Dizin bir HTTP sunucusu üzerinden sunulmalıdır.`;
    }
    return null;
  }
}

if (typeof document !== "undefined" && (!document.documentElement || document.documentElement.dataset.tezgahOtomatik !== "kapali")) {
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", () => {
      void baslatTezgah(document);
    }, { once: true });
  } else {
    void baslatTezgah(document);
  }
}
