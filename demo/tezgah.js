/**
 * kokek etkileşimli vitrin motoru (sıfır bağımlılık, ES modülü).
 * Bileşenler:
 * 1. Hero canlı kelime kök+ek ayırıcı ("One live thing")
 * 2. Canlı 3'lü Türkçe belge araması (Düz vs. Snowball 3.1.1 vs. kokek Seçimli + ASCII Esnek)
 * 3. Cümle/parça morfoloji tezgâhı, bağlamsal seçim, esnek kip ve özel sözlük (.dict)
 * 4. Hızlı başlangıç kod sekmeleri (ARIA tablist, ok tuşları) ve panoya kopyalama
 *
 * Lisans: MIT OR Apache-2.0
 */

import { load, yukle } from "./kokek.js";

export const HERO_ORNEKLER = [
  "kitaplarımızdan",
  "kulaklığım",
  "okuyamadıklarımızdan",
  "gönlümüzden",
  "isiktan",
  "Dockerdan"
];

export const VARSAYILAN_OZEL_SOZLUK = "Docker [P:Prop]\nTogg [P:Prop]\nLabra [P:Prop]";

export const ORNEKLER = [
  {
    etiket: "Bağlamsal belirsizlik",
    metin: "Doğadan ilham alan bakanlık, 1923'te kurulan Cumhuriyet'in 100. yılını kutladı.",
    esnek: false
  },
  {
    etiket: "Yapım-koruyan gövde",
    metin: "Gözlükçüler yeni kulaklığımı ve kitaplığımızda biriken okuyucuların notlarını inceledi.",
    esnek: false,
    indeksBirimi: "govde"
  },
  {
    etiket: "Kök çakışmaları",
    metin: "Yüzü güldü ama yüz metre yüzdü; kazı alanında kazlar vardı.",
    esnek: false
  },
  {
    etiket: "Uzun türetim ve ses olayları",
    metin: "Kitaplarını okuyamadıklarımızdanmışsınız, gönlümüzdekileri bilemediniz.",
    esnek: false
  },
  {
    etiket: "Klavye / ASCII hoşgörüsü",
    metin: "Ogrencilerimiz sirketin yeni urun fiyatlari listesini inceledi, kitabini isikta okudu.",
    esnek: true
  },
  {
    etiket: "Özel sözlük + ASCII",
    metin: "Docker, Togg ve Labra ekipleri sirketin yanitlarini inceledi.",
    esnek: true,
    ozelAc: true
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
    etiket: "Sosyal medya + özel ad",
    kip: "normalize",
    metin: "iyi aksamlar ismail bugun umraniyede cok guzel kahve ictim ama yarin geliyom tabiki :)"
  },
  {
    etiket: "Konuşma & kısaltma",
    kip: "normalize",
    metin: "slm arkadaslar cokkk guzel olmus braz gec kaldim simdi gidiyom hersey harika #kokek"
  },
  {
    etiket: "ASCII diyakritik",
    kip: "deasciify",
    metin: "Ogrencilerimiz sirketin yeni urun fiyatlari listesini inceledi, kitabini isikta okudu."
  },
  {
    etiket: "Yazım & bağlam",
    kip: "spell",
    metin: "Bugun kutuphaneden yeni bir ktiap aldim ve aksam eve gidip okudum."
  },
  {
    etiket: "Marka, birleştirme & URL",
    kip: "normalize",
    metin: "openai ve tbmm aciklamasi hakkinda yardim sever arkadaslar https://kokek.dev paylasti"
  }
];

export const EK_AD = {
  A1sg: "1. tekil kişi", A2sg: "2. tekil kişi", A3sg: "3. tekil",
  A1pl: "1. çoğul kişi", A2pl: "2. çoğul kişi", A3pl: "çoğul (-lAr)",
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
  { no: "B11", metin: "Labra'nın araştırma ekibi Toggdan gelen batarya verilerini şirketin sunucusunda inceledi." },
  { no: "B12", metin: "Kahvaltıda petek bal vardı; tezgahtaki taze balıklar ise erkenden bitti." },
  { no: "B13", metin: "Soğuk rüzgârdan kulaklarımız üşüdü, atkıyı sıkıca sardık." },
  { no: "B14", metin: "Usta gözlükçüler ince camı onardı, kulaklığını masaya bıraktı." },
  { no: "B15", metin: "Mağazamızdaki yeni ürün fiyatları yarın güncellenecek." }
];

export const HAZIR_SORGULAR = [
  {
    sorgu: "isiktan",
    etiket: "ASCII + benzeşme",
    ilgili: ["B03"],
    not: "Türkçe klavyesiz ASCII sorgu: Snowball 'isiktan -> isikta' kesip 'ışıktan -> ışık' ile eşleştiremez (0 sonuç); kokek ses uyumu doğrulamasıyla 'ışık' kökünü bulur."
  },
  {
    sorgu: "kulakligim",
    etiket: "yapım-koruyan gövde",
    ilgili: ["B14"],
    onerilenKip: "govde",
    not: "Derin Kök (kok) kipinde 'kulakligim -> kulak' indiği için B14 ('kulaklığını') yanında B13'teki 'kulaklarımız' belgesini de çeker; Yapım-Koruyan Gövde (govde) kipine geçtiğinizde 'kulaklık' korunur ve yalnız B14 eşleşir.",
    notGovde: "Yapım-Koruyan Gövde (govde) + ASCII: Snowball 'kulakligim -> kulakligi' kesip 0 sonuç döner; Derin Kök 'kulak'a inip B13'ü ('kulaklarımız') yanlış çekerken, govde kipi yapım ekini ve k↔ğ ünsüzünü koruyarak ('kulaklık') yalnız B14'ü bulur."
  },
  {
    sorgu: "okuyamadim",
    etiket: "fiil çekimi + ASCII",
    ilgili: ["B01", "B02"],
    not: "Fiil yeterlik/olumsuzluk çekimi: Snowball fiil eklerini çözemediği için B02'deki 'okumayı -> okuma' çekimini kaçırır ('okumak' arandığında ise 0/2 bulur); kokek her ikisini 'oku' kökünde birleştirir."
  },
  {
    sorgu: "kitap",
    etiket: "yumuşama + yapım eki",
    ilgili: ["B01", "B02"],
    ilgiliGovde: ["B01"],
    onerilenKip: "kok",
    not: "Düz arama 'kitabı' ve 'kitaplıkta' biçimlerinin ikisini de kaçırır; Snowball yumuşamayı ('kitabı -> kitap') çözer ancak 'kitaplıkta -> kitaplık' türevini ayırır; kokek Derin Kök kipinde ikisini 'kitap'ta birleştirir, Gövde kipinde ise ayırır.",
    notGovde: "Yapım-Koruyan Gövde (govde) kipinde 'kitaplıkta -> kitaplık' korunduğu için 'kitap' sorgusu yalnız B01'deki 'kitabı -> kitap' çekimini getirir; tüm türev ailesi için Derin Kök (kok) kipini seçin."
  },
  {
    sorgu: "ırmak",
    etiket: "büyük I -> ı",
    ilgili: ["B05"],
    not: "Standart Unicode küçültme (LowerCaser) cümle başındaki 'Irmak' kelimesini 'irmak' yaptığı için Snowball 'ırmak' sorgusunda 0 sonuç döner; kokek Türkçe I/ı ve İ/i dönüşümünü doğru uygular."
  },
  {
    sorgu: "doğa",
    etiket: "eş sesli tuzağı",
    ilgili: ["B06"],
    not: "Snowball '-a' ekini soyup ğ->k sertleştirmesiyle hem 'doğa' sorgusunu hem 'doğdu' fiilini 'dok' terimine indirir: ilgili 'Doğadan' belgesini (B06) kaçırır ve ilgisiz 'güneş doğdu' belgesini (B07) yanlış getirir!"
  },
  {
    sorgu: "yeni gozluk",
    etiket: "çok kelimeli ASCII",
    ilgili: ["B09"],
    not: "Çok kelimeli ASCII sorgu: Snowball 'yeni -> ye' ve 'gozluk -> gozluk' üretip 'gözlük' ile eşleşemez (0 sonuç); kokek Türkçe yüzey bağlam onarımıyla 'yeni + gözlük' seçip B09'u bulur."
  },
  {
    sorgu: "gönül",
    etiket: "ünlü düşmesi",
    ilgili: ["B04"],
    not: "Ünlü düşmesi: B04'teki 'Gönlümüzden' kelimesini Snowball 'gönl' gövdesine keser ve 'gönül' sorgusuyla eşleştiremez; kokek düşen dar ünlüyü onararak 'gönül' kökünü üretir."
  },
  {
    sorgu: "bakanligin",
    etiket: "ASCII yumuşama",
    ilgili: ["B08"],
    not: "ASCII yumuşama sorgusu: Snowball 'bakanligin -> bakanligi' kesip 'Bakanlık' belgesini kaçırır; kokek esnek kipte 'bakanlık+ın -> bakanlık' çözümlemesiyle eşleştirir."
  },
  {
    sorgu: "docker",
    etiket: "kesmesiz OOV",
    ilgili: ["B10"],
    not: "Sözlük dışı (OOV) teknik terim: B10'daki kesmesiz 'Dockerdan' kelimesinde kokek Zemberek cozumle() davranışını bozmadan yüksek kesinlikli OOV yedek kökü ('docker') soyar."
  },
  {
    sorgu: "podcast",
    etiket: "OOV çoğul+hâl",
    ilgili: ["B10"],
    not: "Sözlük dışı çoğul + belirtme eki: B10'daki 'podcastleri' kelimesi kokek OOV yedek kök yardımcısıyla 'podcast' terimine indirgenir ('claude', 'sqlite', 'vscode' gibi yalın kelimeler ise bozulmaz)."
  },
  {
    sorgu: "togg",
    etiket: "OOV son ünsüz",
    ilgili: ["B11"],
    not: "B11'deki 'Toggdan' kelimesinde Snowball '-dan' ekini soyduktan sonra son 'g' harfini 'u'ya çevirip 'toggu' ürettiği için 'togg' sorgusunda 0 sonuç döner; kokek 'togg' kökünü korur."
  },
  {
    sorgu: "yeni urun fiyatlari",
    etiket: "kısa ASCII eş sesli",
    ilgili: ["B15"],
    not: "Kısa ve diyakritiksiz ASCII sorgu: Snowball 'yeni -> ye' ve 'urun -> ur' ürettiği için 'ürün -> ür' içeren B15'i kaçırır (0 sonuç); kokek bağlamsal ASCII onarımıyla ['yeni', 'ürün', 'fiyat'] seçip B15'i bulur."
  }
];

export const KOD_SEKMELERI = [
  {
    anahtar: "rust",
    etiket: "Rust",
    kod: `// Cargo.toml -> kokek = "0.1" (varsayılan saf MIT OR Apache-2.0, < 1 ms soğuk açılış)
use kokek::{AnalysisMode, Analyzer, MorphemeId::*, Pos, SuffixSpec};

let mut analyzer = Analyzer::new();
analyzer.add_dictionary("Docker [P:Prop]\\nTogg [P:Prop]\\nLabra [P:Prop]")?;

for a in analyzer.analyze("kulaklığım") {
    println!("{} | stem: {} | feats: {}", a.segmentation(), a.stem(), a.to_ud_feats());
}
assert_eq!(analyzer.generate("kitap", Pos::Noun, &[A3pl, P1pl, Abl])?, vec!["kitaplarımızdan"]);
assert_eq!(analyzer.attach("1923", &SuffixSpec::parse("Loc")?), "1923'te");
assert_eq!(analyzer.with_mode(AnalysisMode::Flexible).stem("kulakligim"), "kulaklık");`
  },
  {
    anahtar: "tantivy",
    etiket: "Tantivy",
    kod: `// Cargo.toml -> kokek-tantivy = "0.1"
// Derin kök için: kokek_tantivy::register(&index);
// Yapım-koruyan gövde (kulaklığım -> kulaklık) için:
kokek_tantivy::register_stem(&index); // şemada: .set_tokenizer(kokek_tantivy::TOKENIZER_NAME)

let parser = kokek_tantivy::query_parser_stem_flexible(
    &index,
    vec![title_field, body_field],
);
let query = parser.parse_query("kulakligim yeni gozluk")?;`
  },
  {
    anahtar: "python",
    etiket: "Python",
    kod: `# maturin build --release --manifest-path python/Cargo.toml
from kokek import Analyzer
from kokek.compat import zeyrek, TurkishStemmer  # 1 satırda geçiş katmanı

a = Analyzer(dictionary="Docker [P:Prop]\\nTogg [P:Prop]\\nLabra [P:Prop]")
print(a.generate("kitap", "Noun", ["A3pl", "P1pl", "Abl"]))  # ['kitaplarımızdan']
print(a.attach("TBMM", "Dat"))                               # "TBMM'ye"
print(a.restore_diacritics("Ogrencilerimiz isikta okudu."))  # "Öğrencilerimiz ışıkta okudu."
print(a.split_compound("zeytinyağından"))                    # ['zeytin', 'yağ']`
  },
  {
    anahtar: "wasm",
    etiket: "WASM / JS",
    kod: `import { load } from "./kokek.js"; // Türkçe takma adlar: yukle, metin, kok, govde, uret, ekle

const a = await load("./kokek_wasm.wasm", {
  dictionary: "Docker [P:Prop]\\nTogg [P:Prop]\\nLabra [P:Prop]",
});

console.log(a.generate("kitap", "Noun", ["A3pl", "P1pl", "Abl"])); // ["kitaplarımızdan"]
console.log(a.attach("1923", "Loc"));                              // "1923'te"
console.log(a.restoreDiacritics("Ogrencilerimiz isikta okudu."));  // "Öğrencilerimiz ışıkta okudu."
console.log(a.syllabify("kitaplarımızdan"));                       // ["ki","tap","la","rı","mız","dan"]
console.log(a.splitCompound("zeytinyağından"));                    // ["zeytin", "yağ"]`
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
  if (!analiz) return "Sözlük Dışı (OOV)";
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

export function parcaTumKokler(p) {
  if (!parcaCozumlenebilirMi(p)) return [];
  const adaylar = parcaAdaylari(p);
  if (adaylar.length === 0) {
    const yedekler = parcaYedekKokleri(p);
    return yedekler.length > 0
      ? [...yedekler]
      : [parcaYedekKoku(p) || yedekAramaTerimi(parcaMetni(p))];
  }
  const kume = new Set();
  for (const a of adaylar) kume.add(analizKoku(a));
  return [...kume];
}

export function parcaTumGovdeler(p) {
  if (!parcaCozumlenebilirMi(p)) return [];
  const adaylar = parcaAdaylari(p);
  if (adaylar.length === 0) {
    const yedekler = parcaYedekKokleri(p);
    return yedekler.length > 0
      ? [...yedekler]
      : [parcaYedekKoku(p) || yedekAramaTerimi(parcaMetni(p))];
  }
  const kume = new Set();
  for (const a of adaylar) kume.add(analizGovdesi(a));
  return [...kume];
}

export function sureBicimle(ms) {
  if (ms < 1) return `${Math.max(1, Math.round(ms * 1000))} µs`;
  return `${ms.toLocaleString("tr-TR", { minimumFractionDigits: 2, maximumFractionDigits: 2 })} ms`;
}

export function baytBicimle(bayt) {
  const mb = bayt / (1024 * 1024);
  if (mb >= 1) return `${mb.toLocaleString("tr-TR", { minimumFractionDigits: 2, maximumFractionDigits: 2 })} MB`;
  return `${Math.round(bayt / 1024)} KB`;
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
      udFeatsStr: "",
      notMetni: "Ayırmak için Türkçe bir kelime veya kısa ifade yazın."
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
      udFeatsStr: "",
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
      const adayKokleri = new Set(adaylar.map((a) => analizKoku(a)));
      const adayGovdeleri = new Set(adaylar.map((a) => analizGovdesi(a)));

      let notMetni = adaylar.length > 1
        ? `${adaylar.length} olası okumadan bağlamsal seçim`
        : "Zemberek 0.17.1 uyumlu tek morfolojik okuma";
      if (!turkceHarfVarMi && cozumdeTurkceVarMi) {
        notMetni = govdeFarkliMi
          ? `ASCII girdi onarıldı · kök: ${kok}`
          : "ASCII klavye girdisinden ses uyumu doğrulamasıyla çözümlendi";
      } else if (govdeFarkliMi) {
        notMetni = `Yapım-koruyan gövde ayrıldı · derin kök: ${kok}`;
      } else if (adayKokleri.size > 1 && adayGovdeleri.size === 1) {
        notMetni = `${adaylar.length} olası okuma · tüm adaylarda gövde: ${govde}`;
      } else if (!yuzey.toLocaleLowerCase("tr-TR").startsWith(kok)) {
        notMetni = `Ses olayı onarıldı · sözlük kökü: ${kok}`;
      }
      return {
        kelimeler,
        sureMs,
        ozetTur,
        bolutlemeMetni: bolutleme,
        govdeMetni: govdeFarkliMi ? govde : "",
        udFeatsStr: secim.udFeatsStr && secim.udFeatsStr !== "_" ? secim.udFeatsStr : "",
        notMetni
      };
    }
    const oov = oovParcala(p);
    return {
      kelimeler,
      sureMs,
      ozetTur: "Sözlük Dışı (OOV) → Yedek Kök",
      bolutlemeMetni: oov.kalanEk ? `${oov.kok}+${oov.kalanEk}` : oov.kok,
      govdeMetni: "",
      udFeatsStr: "",
      notMetni: "Sözlük dışı terim; yüksek kesinlikli OOV arama kökü korundu"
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
    ozetTur: `${kelimeler.length} sözcük · bağlamsal seçim`,
    bolutlemeMetni: bolutlemeler.join(" · "),
    govdeMetni: "",
    udFeatsStr: "",
    notMetni: "Cümle bağlamında kesin Viterbi okumaları seçildi"
  };
}

export function v03EkleVerisi(cozumleyici, kelime, ek, secenekler = {}) {
  const temizKelime = String(kelime || "").trim();
  const temizEk = String(ek || "").trim();
  if (!temizKelime) {
    return { ok: false, hata: "Ek eklenecek bir sözcük, sayı veya kısaltma girin.", sureMs: 0 };
  }
  if (!temizEk) {
    return { ok: false, hata: "Bir ek kimliği (Loc, Dat, Acc) veya kısayol (da, a, ın) girin.", sureMs: 0 };
  }
  const t0 = simdiMs();
  try {
    const sec = {};
    if (secenekler.apostrophe) sec.apostrophe = secenekler.apostrophe;
    if (secenekler.pos) sec.pos = secenekler.pos;
    const sonuc = cozumleyici.attach(temizKelime, temizEk, sec);
    let sureMs = simdiMs() - t0;
    if (sureMs < 1) {
      let tekrar = 0;
      const tOlc = simdiMs();
      while (tekrar < 32 && simdiMs() - tOlc < 1.5) {
        cozumleyici.attach(temizKelime, temizEk, sec);
        tekrar++;
      }
      const gecen = simdiMs() - tOlc;
      if (gecen > 0 && tekrar > 0) sureMs = gecen / tekrar;
    }
    const dogrulama = cozumleyici.analyze(sonuc);
    return {
      ok: true,
      sonuc,
      dogrulamaSayisi: dogrulama.length,
      ilkBolutleme: dogrulama[0] ? analizBolutlemesi(dogrulama[0]) : "",
      sureMs
    };
  } catch (err) {
    return { ok: false, hata: err instanceof Error ? err.message : String(err), sureMs: simdiMs() - t0 };
  }
}

export function v03UretVerisi(cozumleyici, kok, tur, eklerMetni) {
  const temizKok = String(kok || "").trim();
  const temizTur = String(tur || "Noun").trim();
  const ekListesi = String(eklerMetni || "")
    .split(/[,+]/)
    .map((s) => s.trim())
    .filter(Boolean);
  if (!temizKok) {
    return { ok: false, hata: "Üretim için sözlük kökü girin (ör. kitap, git, burun).", sureMs: 0 };
  }
  const t0 = simdiMs();
  try {
    const bicimler = cozumleyici.generate(temizKok, temizTur, ekListesi);
    let sureMs = simdiMs() - t0;
    if (sureMs < 1) {
      let tekrar = 0;
      const tOlc = simdiMs();
      while (tekrar < 32 && simdiMs() - tOlc < 1.5) {
        cozumleyici.generate(temizKok, temizTur, ekListesi);
        tekrar++;
      }
      const gecen = simdiMs() - tOlc;
      if (gecen > 0 && tekrar > 0) sureMs = gecen / tekrar;
    }
    const gidisDonus = bicimler.length > 0 && cozumleyici.analyze(bicimler[0]).length > 0;
    return { ok: true, bicimler, gidisDonus, sureMs };
  } catch (err) {
    return { ok: false, hata: err instanceof Error ? err.message : String(err), sureMs: simdiMs() - t0 };
  }
}

export function v03DiyakritikVerisi(cozumleyici, metin) {
  const ham = String(metin || "");
  if (!ham.trim()) {
    return { onarilan: "", degisenSayi: 0, sureMs: 0, farkParcalari: [] };
  }
  const t0 = simdiMs();
  const onarilan = cozumleyici.restoreDiacritics(ham);
  let sureMs = simdiMs() - t0;
  if (sureMs < 1 && ham.length <= 400) {
    let tekrar = 0;
    const tOlc = simdiMs();
    while (tekrar < 16 && simdiMs() - tOlc < 2) {
      cozumleyici.restoreDiacritics(ham);
      tekrar++;
    }
    const gecen = simdiMs() - tOlc;
    if (gecen > 0 && tekrar > 0) sureMs = gecen / tekrar;
  }
  const hamParcalar = ham.split(/(\s+)/);
  const yeniParcalar = onarilan.split(/(\s+)/);
  const farkParcalari = [];
  let degisenSayi = 0;
  const maxLen = Math.max(hamParcalar.length, yeniParcalar.length);
  for (let i = 0; i < maxLen; i++) {
    const eski = hamParcalar[i] ?? "";
    const yeni = yeniParcalar[i] ?? "";
    const degisti = yeni.trim().length > 0 && eski !== yeni;
    if (degisti) degisenSayi++;
    farkParcalari.push({ metin: yeni, degisti });
  }
  return { onarilan, degisenSayi, sureMs, farkParcalari };
}

export function v03HeceBilesikVerisi(cozumleyici, kelime, kati = false) {
  const temiz = String(kelime || "").trim();
  if (!temiz) {
    return { heceler: [], bilesik: null, sureMs: 0 };
  }
  const t0 = simdiMs();
  const heceler = cozumleyici.syllabify(temiz, { strict: Boolean(kati) });
  const bilesik = cozumleyici.splitCompound(temiz);
  let sureMs = simdiMs() - t0;
  if (sureMs < 1) {
    let tekrar = 0;
    const tOlc = simdiMs();
    while (tekrar < 32 && simdiMs() - tOlc < 1.5) {
      cozumleyici.syllabify(temiz, { strict: Boolean(kati) });
      cozumleyici.splitCompound(temiz);
      tekrar++;
    }
    const gecen = simdiMs() - tOlc;
    if (gecen > 0 && tekrar > 0) sureMs = gecen / tekrar;
  }
  return { heceler, bilesik, sureMs };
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
      ? `Özel sorgu: Düz kelime eşleşmesi, Tantivy Snowball 3.1.1 ve kokek (${govdeMi ? "yapım-koruyan gövde" : "derin kök"} + ASCII esnek) canlı karşılaştırılıyor.`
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
  const altVurgu = hedef.querySelector("strong, [data-deger]");
  if (altVurgu) {
    altVurgu.textContent = deger;
    return;
  }
  const dogrudanDegerMi =
    hedef.dataset.yalnizDeger !== undefined ||
    hedef.tagName === "STRONG" ||
    hedef.tagName === "CODE" ||
    hedef.tagName === "OUTPUT";
  hedef.textContent = dogrudanDegerMi || !onEk ? deger : `${onEk}: ${deger}`;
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

  /* Ortak telemetri kancaları */
  const rozetWasm = $("#wasm-durum") || $("#rozet-wasm");
  const rozetSozluk = $("#sozluk-toplam-kok") || $("#rozet-sozluk");
  const rozetSure = $("#tezgah-sure") || $("#rozet-sure");
  const temaDugme = $("#tema-dugme");

  /* Bileşen 1: Hero canlı kelime kök+ek ayırıcı */
  const heroGirdi = $("#hero-girdi");
  const heroOrneklerKutu = $("#hero-ornekler");
  const heroZincir = $("#hero-zincir");
  const heroTur = $("#hero-tur");
  const heroBolutleme = $("#hero-bolutleme");
  const heroGovde = $("#hero-govde");
  const heroUdFeats = $("#hero-ud-feats");
  const heroSure = $("#hero-sure");
  const heroNot = $("#hero-not");
  const heroTezgahaAktar = $("#hero-tezgaha-aktar");

  /* Bileşen 2: Canlı 3'lü Türkçe belge araması */
  const aramaGirdi = $("#arama-girdi");
  const hazirSorgularKutu = $("#hazir-sorgular");
  const aramaKipSecici = $("#arama-kip-secici");
  const kokekSutunAd = $("#kokek-sutun-ad");
  const aramaNotu = $("#arama-notu");
  const aramaSure = $("#arama-sure") || $("#rozet-arama-sure");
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

  /* Bileşen 3: Cümle/parça morfoloji tezgâhı + özel sözlük */
  const tezgahBolumu = $("#morfoloji-tezgahi");
  const girdi = $("#girdi");
  const orneklerKutu = $("#ornekler");
  const metinOzet = $("#metin-ozet");
  const cumleListesi = $("#cumle-listesi");
  const tezgahIndeksSecici = $("#tezgah-indeks-secici");
  const secimliBaslik = $("#secimli-baslik");
  const cokluBaslik = $("#coklu-baslik");
  const secimliTerimler = $("#secimli-terimler");
  const cokluTerimler = $("#coklu-terimler");
  const secimliSayac = $("#secimli-sayac");
  const cokluSayac = $("#coklu-sayac");
  const filtreDurum = $("#filtre-durum");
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

  /* Bileşen 4: Hızlı başlangıç kod sekmeleri ve kopyalama */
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
  let indeksBirimi = "kok";
  let esnekKip = esnekAnahtar ? esnekAnahtar.getAttribute("aria-checked") === "true" : false;
  let yuklemeMsYuvarlak = 0;
  let sozlukZamanlayici = null;
  let sonVeri = { cumleler: [] };
  let seciliAnahtar = null;
  let aktifTerimFiltresi = null;

  if (kokBelge.documentElement) {
    kokBelge.documentElement.dataset.wasmDurum = "yukleniyor";
  }

  /* Yardımcı: tek kelimenin kök + ek zinciri DOM üretimi (Hero ve İnceleme Paneli ortak) */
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
        oge("span", "bicim-ad", "soyulan çekim eki")
      );
      zincir.append(ekKutu);
    }

    return zincir;
  }

  /* ==================== BİLEŞEN 1: HERO CANLI AYIRICI ==================== */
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

    /* WASM henüz yüklenmediyse HTML içindeki statik başlangıç verisini koru */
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
    if (heroUdFeats) {
      if (sonuc.udFeatsStr) {
        heroUdFeats.textContent = sonuc.udFeatsStr;
        heroUdFeats.hidden = false;
      } else {
        heroUdFeats.textContent = "";
        heroUdFeats.hidden = true;
      }
    }
    if (heroSure) {
      rozetMetniGuncelle(
        heroSure,
        "Süre",
        sonuc.kelimeler.length > 0 ? sureBicimle(sonuc.sureMs) : "Hazır"
      );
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
          secim ? turDonusumEtiketi(secim).replace(" -> ", " → ") : "Sözlük Dışı (OOV)"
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
    const mevcutCipler = heroOrneklerKutu.querySelectorAll("[data-hero-ornek]");
    if (mevcutCipler.length === 0) {
      for (const ornekKelime of HERO_ORNEKLER) {
        const cip = oge("button", "hero-cip");
        cip.type = "button";
        cip.dataset.heroOrnek = ornekKelime;
        cip.append(oge("code", "hero-cip-kod", ornekKelime));
        heroOrneklerKutu.append(cip);
      }
    }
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

  /* ==================== BİLEŞEN 3: CÜMLE / PARÇA TEZGÂHI ==================== */
  function esnekKipAyarla(yeniDeger) {
    esnekKip = Boolean(yeniDeger);
    if (!esnekAnahtar) return;
    esnekAnahtar.setAttribute("aria-checked", esnekKip ? "true" : "false");
    esnekAnahtar.dataset.acik = esnekKip ? "true" : "false";
    esnekAnahtar.classList.toggle("aktif", esnekKip);
  }

  function indeksBiriminiAyarla(yeniBirim) {
    indeksBirimi = yeniBirim === "govde" ? "govde" : "kok";
    if (!tezgahIndeksSecici) return;
    for (const dugme of tezgahIndeksSecici.querySelectorAll("[data-indeks-birimi]")) {
      const seciliMi = dugme.dataset.indeksBirimi === indeksBirimi;
      dugme.setAttribute("aria-pressed", seciliMi ? "true" : "false");
      dugme.classList.toggle("aktif", seciliMi);
    }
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
      ust.append(oge("span", "secim-etiketi", "Kesin Viterbi seçimi"));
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
      panelIcerik.replaceChildren(oge("p", "panel-not", "Henüz çözümlenecek parça yok."));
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
      panelKonum.textContent = `${PARCA_TUR_AD[tur] || tur} · karakter [${bas}..${son}] · ${adaylar.length} aday`;
    }

    const parcalar = [];
    if (parcaNoktalamaMi(parca) || parcaAdresMi(parca)) {
      const bilgi = parcaAdresMi(parca)
        ? "Bağlantı, e-posta veya etiket parçası bölütleyici tarafından bütün olarak korunur; morfolojik ek çözümlemesine sokulmaz."
        : "Noktalama işareti cümle sınırını ve bağlamsal komşuluk penceresini belirler; arama indeksine eklenmez.";
      parcalar.push(oge("p", "panel-not", bilgi));
    } else if (adaylar.length === 0) {
      const yedek = parcaYedekKoku(parca) || yedekAramaTerimi(metin);
      const yedekler = parcaYedekKokleri(parca);
      const ekYedekler = yedekler.length > 1
        ? ` (iki aşamalı indeks adayları: ${yedekler.map((k) => `"${k}"`).join(", ")})`
        : "";
      parcalar.push(oovZincirDugumuOlustur(parca));
      parcalar.push(
        oge(
          "p",
          "panel-not",
          `Bu biçim sözlükte veya Zemberek 0.17.1 morfotaktik geçişlerinde yer almıyor. Arama indeksinde veri kaybı olmaması için yüksek kesinlikli OOV yedek kökü ("${yedek}")${ekYedekler} terim olarak korunur.`
        )
      );
    } else {
      if (secim) {
        parcalar.push(oge("div", "okuma-grup-baslik", "Seçilen çözümleme"));
        parcalar.push(okumaKartiOlustur(secim, true));
      }
      const digerler = adaylar.filter((a) => !analizEsitMi(a, secim));
      if (digerler.length > 0) {
        parcalar.push(oge("div", "okuma-grup-baslik", `Diğer olası okumalar (${digerler.length})`));
        for (const aday of digerler) {
          parcalar.push(okumaKartiOlustur(aday, false));
        }
      } else {
        parcalar.push(oge("p", "panel-not", "Bu parça için tek morfolojik okuma üretildi (belirsizlik yok)."));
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

  function indeksSeridiniCiz(tumParcalar) {
    const govdeMi = indeksBirimi === "govde";
    const secimliKume = new Set();
    const tumKume = new Set();

    for (const p of tumParcalar) {
      const sk = govdeMi ? parcaSecimliGovde(p) : parcaSecimliKok(p);
      if (sk) secimliKume.add(sk);
      const tumListe = govdeMi ? parcaTumGovdeler(p) : parcaTumKokler(p);
      for (const k of tumListe) tumKume.add(k);
    }

    const secimliDizi = [...secimliKume];
    const ekAdayDizi = [...tumKume].filter((k) => !secimliKume.has(k));

    if (aktifTerimFiltresi && !tumKume.has(aktifTerimFiltresi)) {
      aktifTerimFiltresi = null;
    }

    if (secimliBaslik) {
      secimliBaslik.textContent = govdeMi ? "Seçimli Gövdeler" : "Seçimli Kökler";
    }
    if (cokluBaslik) {
      cokluBaslik.textContent = govdeMi ? "Çoklu Gövde Ek Adayları" : "Çoklu Kök Ek Adayları";
    }
    if (secimliSayac) {
      secimliSayac.textContent = `${secimliDizi.length} tekil ${govdeMi ? "gövde" : "kök"}`;
    }
    if (cokluSayac) {
      cokluSayac.textContent = ekAdayDizi.length
        ? `+${ekAdayDizi.length} elenen aday ${govdeMi ? "gövde" : "kök"}`
        : "ek aday yok";
    }
    if (filtreDurum) {
      filtreDurum.textContent = aktifTerimFiltresi
        ? `Filtre: "${aktifTerimFiltresi}" (kaldırmak için tekrar tıklayın)`
        : "Terime tıklayarak eşleşen kelimeleri vurgulayın";
    }

    if (secimliTerimler) {
      if (secimliDizi.length === 0) {
        secimliTerimler.replaceChildren(oge("span", "terim-bos", "Arama terimi yok"));
      } else {
        secimliTerimler.replaceChildren(...secimliDizi.map((terim) => {
          const b = oge("button", "terim-etiketi");
          b.type = "button";
          b.dataset.terim = terim;
          const aktifMi = aktifTerimFiltresi === terim;
          b.classList.toggle("aktif", aktifMi);
          b.setAttribute("aria-pressed", aktifMi ? "true" : "false");
          b.append(oge("code", "terim-etiketi-kod", terim));
          b.addEventListener("click", () => {
            aktifTerimFiltresi = aktifTerimFiltresi === terim ? null : terim;
            gorunumuYenile(false);
          });
          return b;
        }));
      }
    }

    if (cokluTerimler) {
      if (ekAdayDizi.length === 0) {
        cokluTerimler.replaceChildren(
          oge("span", "terim-bos", govdeMi ? "Tüm adaylar seçilen gövdelerle örtüşüyor" : "Tüm adaylar seçilen köklerle örtüşüyor")
        );
      } else {
        cokluTerimler.replaceChildren(...ekAdayDizi.map((terim) => {
          const b = oge("button", "terim-etiketi fazla-kok");
          b.type = "button";
          b.dataset.terim = terim;
          const aktifMi = aktifTerimFiltresi === terim;
          b.classList.toggle("aktif", aktifMi);
          b.setAttribute("aria-pressed", aktifMi ? "true" : "false");
          b.append(oge("code", "terim-etiketi-kod", `+${terim}`));
          b.addEventListener("click", () => {
            aktifTerimFiltresi = aktifTerimFiltresi === terim ? null : terim;
            gorunumuYenile(false);
          });
          return b;
        }));
      }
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
      rozetMetniGuncelle(rozetSure, "Çözümleme", metin.trim() ? sureBicimle(sureMs) : "Hazır");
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
    const kipEtiket = esnekKip ? " · ASCII esnek kip açık" : "";
    if (metinOzet) {
      metinOzet.textContent = `${cumleDizisi.length} cümle · ${kelimeSayisi} sözcük/sayı · ${belirsizSayisi} çok adaylı sözcük${kipEtiket}`;
    }

    indeksSeridiniCiz(tumParcalar);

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

    const govdeMi = indeksBirimi === "govde";
    const cumleDugumleri = cumleDizisi.map((cumle, ci) => {
      const kutu = oge("div", "cumle-kutu");
      if (cumleDizisi.length > 1) {
        const cBas = cumle.start ?? cumle.bas ?? 0;
        const cSon = cumle.end ?? cumle.son ?? 0;
        kutu.append(oge("div", "cumle-meta", `Cümle ${ci + 1} · karakter [${cBas}..${cSon}]`));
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
        const parcaTerimleri = govdeMi ? parcaTumGovdeler(p) : parcaTumKokler(p);
        if (aktifTerimFiltresi && parcaTerimleri.includes(aktifTerimFiltresi)) {
          tas.classList.add("terim-eslesti");
        }

        const ustSatir = oge("span", "yuzey-satir");
        ustSatir.append(oge("span", "yuzey-metin", pMetin));
        if (pAdaylar.length > 1) {
          const adayRozet = oge("span", "aday-sayisi", `${pAdaylar.length}`);
          adayRozet.title = `${pAdaylar.length} aday çözümleme`;
          ustSatir.append(adayRozet);
        }
        tas.append(ustSatir);

        const altSatir = oge("code", "alt-cozum");
        if (parcaAdresMi(p)) {
          altSatir.append(oge("span", "alt-yok", "adres"));
        } else if (pSecim) {
          const sKok = analizKoku(pSecim);
          const sGovde = analizGovdesi(pSecim);
          altSatir.append(oge("span", "alt-kok", sKok));
          for (const ek of analizEkleri(pSecim)) {
            const ekYuzey = ek.surface ?? ek.yuzey;
            if (!ekYuzey) continue;
            altSatir.append(oge("span", "alt-arti", "+"), oge("span", "alt-ek", ekYuzey));
          }
          if (govdeMi && sGovde && sGovde !== sKok) {
            altSatir.append(oge("span", "alt-arti", " → "), oge("span", "alt-kok", sGovde));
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

  function cumleyiTezgahtaAc(metin, esnek = false, belgeNo = "", hedefBirim = "") {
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
    if (hedefBirim) {
      indeksBiriminiAyarla(hedefBirim);
    }
    esnekKipAyarla(esnek);
    seciliAnahtar = null;
    aktifTerimFiltresi = null;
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

  if (tezgahIndeksSecici) {
    for (const dugme of tezgahIndeksSecici.querySelectorAll("[data-indeks-birimi]")) {
      dugme.addEventListener("click", () => {
        indeksBiriminiAyarla(dugme.dataset.indeksBirimi || "kok");
        aktifTerimFiltresi = null;
        gorunumuYenile(false);
      });
    }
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
        ? "kokek (Yapım-Koruyan Gövde + ASCII)"
        : "kokek (Derin Kök + ASCII Esnek)";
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
      listeHedef.replaceChildren(oge("div", "arama-bos", "Eşleşen belge bulunamadı."));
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
      const dugme = oge("button", "tezgaha-gonder", "Tezgâhta incele");
      dugme.type = "button";
      dugme.dataset.tezgahBelge = belge.no;
      dugme.addEventListener("click", (olay) => {
        olay.stopPropagation();
        cumleyiTezgahtaAc(belge.metin, false, belge.no, aramaKokekKipi);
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
        cumleyiTezgahtaAc(belge.metin, false, belge.no, aramaKokekKipi);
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
      const dugme = oge("button", "tezgaha-gonder", "Tezgâhta aç");
      dugme.type = "button";
      dugme.dataset.tezgahBelge = b.no;
      dugme.addEventListener("click", (olay) => {
        olay.stopPropagation();
        cumleyiTezgahtaAc(b.metin, false, b.no, aramaKokekKipi);
      });
      satir.addEventListener("click", () => {
        if (
          typeof window !== "undefined" &&
          typeof window.getSelection === "function" &&
          String(window.getSelection()).length > 0
        ) {
          return;
        }
        cumleyiTezgahtaAc(b.metin, false, b.no, aramaKokekKipi);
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
      "Sorgu",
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
        ozelSozlukDurum.textContent = `özel kök yok · O(1) sıfırlama ${sureBicimle(sifirlamaMs)}`;
      } else if (eklenen > 0) {
        ozelSozlukDurum.textContent = `${doluSatirlar.length} satır · +${eklenen} yeni kök etkin (${sureBicimle(toplamMs)})`;
      } else {
        ozelSozlukDurum.textContent = `${doluSatirlar.length} satır (yerleşik sözlükte mevcut · ${sureBicimle(toplamMs)})`;
      }
    }

    const sozlukMetni = eklenen > 0
      ? `${toplam.toLocaleString("tr-TR")} kök (+${eklenen} özel)`
      : `${toplam.toLocaleString("tr-TR")} kök`;
    rozetMetniGuncelle(rozetSozluk, "Sözlük", sozlukMetni);

    aramaIndeksiniKur();
    if (yenile) {
      heroYenile();
      canliAramayiYenile();
      gorunumuYenile(true);
      v03AraclariYenile();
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
        indeksBiriminiAyarla(ornek.indeksBirimi || "kok");
        if (ornek.ozelAc) {
          if (ozelSozlukBolumu && "open" in ozelSozlukBolumu) {
            ozelSozlukBolumu.open = true;
          }
          if (ozelSozlukGirdi && !ozelSozlukGirdi.value.trim()) {
            ozelSozlukGirdi.value = VARSAYILAN_OZEL_SOZLUK;
            ozelSozluguUygula(false);
          }
        }
        seciliAnahtar = null;
        aktifTerimFiltresi = null;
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
      aktifTerimFiltresi = null;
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

  if (temaDugme && kokBelge.documentElement) {
    temaDugme.addEventListener("click", () => {
      const kok = kokBelge.documentElement;
      const sistemKoyu =
        typeof window !== "undefined" &&
        window.matchMedia &&
        window.matchMedia("(prefers-color-scheme: dark)").matches;
      const mevcut = kok.getAttribute("data-tema");
      const simdiKoyu = mevcut ? mevcut === "koyu" : sistemKoyu;
      kok.setAttribute("data-tema", simdiKoyu ? "acik" : "koyu");
    });
  }

  /* ==================== BİLEŞEN 4: KOD SEKMELERİ VE KOPYALAMA ==================== */
  if (kodSekmeleriKutu && kodSekmeleriKutu.querySelectorAll('[role="tab"]').length === 0) {
    kodSekmeleriKutu.setAttribute("role", "tablist");
    if (!kodSekmeleriKutu.getAttribute("aria-label")) {
      kodSekmeleriKutu.setAttribute("aria-label", "Hızlı başlangıç kod örnekleri");
    }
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
        const kopyaDugme = oge("button", "kod-kopyala", "Kodu kopyala");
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
      for (const kopyaDugme of kapsayiciBolum.querySelectorAll("[data-kopyala], #kod-kopyala")) {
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
    if (dugme.dataset.kopyalaHedef) {
      const hedef = kokBelge.getElementById(dugme.dataset.kopyalaHedef);
      if (hedef) return hedef.textContent || "";
    }
    if (dugme.dataset.kopyalaMetin) {
      return dugme.dataset.kopyalaMetin;
    }
    const kodKutu = dugme.closest("[data-kod-kutu]");
    if (kodKutu) {
      const kod = kodKutu.querySelector("pre code, pre, code");
      if (kod) return kod.textContent || "";
    }
    const panel = dugme.closest('[role="tabpanel"]');
    if (panel) {
      const anaKod = panel.querySelector("[data-ana-kod] code, [data-ana-kod]");
      if (anaKod) return anaKod.textContent || "";
      const bloklar = [...panel.querySelectorAll("pre code, pre")];
      const tekilBloklar = bloklar.filter((b) => !bloklar.some((ebeveyn) => ebeveyn !== b && ebeveyn.contains(b)));
      if (tekilBloklar.length > 0) {
        return tekilBloklar.map((b) => (b.textContent || "").trim()).filter(Boolean).join("\n\n");
      }
    }
    const bolum = dugme.closest("[data-kod-bolumu], #hizli-baslangic, section") || kokBelge;
    const aktifPanel = bolum.querySelector('[role="tabpanel"]:not([hidden])');
    if (aktifPanel) {
      const bloklar = [...aktifPanel.querySelectorAll("pre code, pre")];
      const tekilBloklar = bloklar.filter((b) => !bloklar.some((ebeveyn) => ebeveyn !== b && ebeveyn.contains(b)));
      if (tekilBloklar.length > 0) {
        return tekilBloklar.map((b) => (b.textContent || "").trim()).filter(Boolean).join("\n\n");
      }
    }
    return "";
  }

  const kopyaDugmeleri = new Set([
    ...kokBelge.querySelectorAll("[data-kopyala]"),
    ...(kokBelge.getElementById("kod-kopyala") ? [kokBelge.getElementById("kod-kopyala")] : [])
  ]);

  for (const dugme of kopyaDugmeleri) {
    dugme.addEventListener("click", async () => {
      const metin = kopyalanacakMetniCikar(dugme).trim();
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
      const onayEtiketi = dugme.dataset.kopyalandiMetin || "Kopyalandı";
      dugme.textContent = onayEtiketi;
      dugme.dataset.durum = "kopyalandi";
      dugme.dataset.sonKopyaUzunluk = String(metin.length);
      dugme.classList.add("kopyalandi");
      if (kopyaBildirim) {
        kopyaBildirim.textContent = kopyalandiMi ? "Kod panoya kopyalandı." : "Kod seçildi.";
      }

      if (dugme._kopyaZamanlayici) clearTimeout(dugme._kopyaZamanlayici);
      dugme._kopyaZamanlayici = setTimeout(() => kopyaDugmesiniSifirla(dugme), 1800);
    });
  }

  /* ==================== BİLEŞEN 5: v0.3 DİL ARAÇLARI TEZGÂHI ==================== */
  const v03UretimKipKutu = $("#v03-uretim-kip");
  const v03UretimSure = $("#v03-uretim-sure");
  const v03AttachPanel = $("#v03-attach-paneli");
  const v03GeneratePanel = $("#v03-generate-paneli");
  const v03AttachOrnekler = $("#v03-attach-ornekler");
  const v03AttachKelime = $("#v03-attach-kelime");
  const v03AttachEk = $("#v03-attach-ek");
  const v03AttachKesme = $("#v03-attach-kesme");
  const v03AttachTur = $("#v03-attach-tur");
  const v03GenerateOrnekler = $("#v03-generate-ornekler");
  const v03GenKok = $("#v03-gen-kok");
  const v03GenTur = $("#v03-gen-tur");
  const v03GenEkler = $("#v03-gen-ekler");
  const v03UretimCikti = $("#v03-uretim-cikti");

  const v03DiyakritikOrnekler = $("#v03-diyakritik-ornekler");
  const v03DiyakritikGirdi = $("#v03-diyakritik-girdi");
  const v03DiyakritikCikti = $("#v03-diyakritik-cikti");
  const v03DiyakritikSure = $("#v03-diyakritik-sure");
  const v03DiyakritikOzet = $("#v03-diyakritik-ozet");
  const v03DiyakritikTezgaha = $("#v03-diyakritik-tezgaha");

  const v03HeceOrnekler = $("#v03-hece-ornekler");
  const v03HeceGirdi = $("#v03-hece-girdi");
  const v03HeceKati = $("#v03-hece-kati");
  const v03HeceSure = $("#v03-hece-sure");
  const v03HeceListesi = $("#v03-hece-listesi");
  const v03BilesikListesi = $("#v03-bilesik-listesi");

  let v03UretimKip = "attach";
  let v03HeceKatiAcik = false;
  let v03SonOnarilanMetin = "";

  function v03UretimYenile() {
    if (!cozumleyici || !v03UretimCikti) return;

    if (v03UretimKip === "attach") {
      const kelime = v03AttachKelime ? v03AttachKelime.value : "1923";
      const ek = v03AttachEk ? v03AttachEk.value : "Loc";
      const apostrophe = v03AttachKesme ? v03AttachKesme.value : "auto";
      const pos = v03AttachTur ? v03AttachTur.value : "";

      if (v03AttachOrnekler) {
        for (const cip of v03AttachOrnekler.querySelectorAll("[data-attach-kelime]")) {
          const aktifMi =
            cip.dataset.attachKelime === kelime.trim() &&
            cip.dataset.attachEk === ek.trim() &&
            (cip.dataset.attachKesme || "auto") === apostrophe &&
            (cip.dataset.attachTur || "") === pos;
          cip.classList.toggle("aktif", aktifMi);
          cip.setAttribute("aria-pressed", aktifMi ? "true" : "false");
        }
      }

      const veri = v03EkleVerisi(cozumleyici, kelime, ek, { apostrophe, pos });
      if (v03UretimSure) {
        rozetMetniGuncelle(v03UretimSure, "Süre", veri.sureMs > 0 ? sureBicimle(veri.sureMs) : "Hazır");
      }
      if (!veri.ok) {
        v03UretimCikti.dataset.durum = "hata";
        const satir = oge("div", "v03-cikti-deger");
        satir.append(oge("code", "v03-buyuk-kod", veri.hata));
        v03UretimCikti.replaceChildren(
          satir,
          oge("span", "v03-cikti-not", "Geçerli ek kimlikleri: Loc, Dat, Acc, Abl, Gen, A3pl, P1sg veya da, a, ın, ler+imiz+den.")
        );
        return;
      }
      v03UretimCikti.dataset.durum = "tamam";
      const satir = oge("div", "v03-cikti-deger");
      satir.append(oge("code", "v03-buyuk-kod", veri.sonuc));
      const not = veri.ilkBolutleme
        ? `Gidiş-dönüş doğrulama: ${veri.ilkBolutleme} (${veri.dogrulamaSayisi} okuma)`
        : "Sözlük dışı / özel kesme biçimi üretildi (ses uyumu ve TDK kesme kuralları uygulandı).";
      v03UretimCikti.replaceChildren(satir, oge("span", "v03-cikti-not", not));
      return;
    }

    const kok = v03GenKok ? v03GenKok.value : "kitap";
    const tur = v03GenTur ? v03GenTur.value : "Noun";
    const ekler = v03GenEkler ? v03GenEkler.value : "A3pl,P1pl,Abl";

    if (v03GenerateOrnekler) {
      for (const cip of v03GenerateOrnekler.querySelectorAll("[data-gen-kok]")) {
        const aktifMi =
          cip.dataset.genKok === kok.trim() &&
          cip.dataset.genTur === tur &&
          cip.dataset.genEkler === ekler.trim();
        cip.classList.toggle("aktif", aktifMi);
        cip.setAttribute("aria-pressed", aktifMi ? "true" : "false");
      }
    }

    const veri = v03UretVerisi(cozumleyici, kok, tur, ekler);
    if (v03UretimSure) {
      rozetMetniGuncelle(v03UretimSure, "Süre", veri.sureMs > 0 ? sureBicimle(veri.sureMs) : "Hazır");
    }
    if (!veri.ok) {
      v03UretimCikti.dataset.durum = "hata";
      const satir = oge("div", "v03-cikti-deger");
      satir.append(oge("code", "v03-buyuk-kod", veri.hata));
      v03UretimCikti.replaceChildren(
        satir,
        oge("span", "v03-cikti-not", "Morfotaktik otomat yalnız dilbilgisel olarak geçerli ek dizilerini kabul eder.")
      );
      return;
    }
    v03UretimCikti.dataset.durum = "tamam";
    const satir = oge("div", "v03-cikti-deger");
    for (const bicim of veri.bicimler) {
      satir.append(oge("code", "v03-buyuk-kod", bicim));
    }
    const not = veri.gidisDonus
      ? `${veri.bicimler.length} geçerli yüzey biçimi · analyze() gidiş-dönüş doğrulaması geçti`
      : `${veri.bicimler.length} geçerli yüzey biçimi üretildi`;
    v03UretimCikti.replaceChildren(satir, oge("span", "v03-cikti-not", not));
  }

  function v03DiyakritikYenile() {
    if (!cozumleyici || !v03DiyakritikGirdi || !v03DiyakritikCikti) return;
    const metin = v03DiyakritikGirdi.value;

    if (v03DiyakritikOrnekler) {
      for (const cip of v03DiyakritikOrnekler.querySelectorAll("[data-diyakritik-ornek]")) {
        const aktifMi = cip.dataset.diyakritikOrnek === metin.trim();
        cip.classList.toggle("aktif", aktifMi);
        cip.setAttribute("aria-pressed", aktifMi ? "true" : "false");
      }
    }

    const veri = v03DiyakritikVerisi(cozumleyici, metin);
    v03SonOnarilanMetin = veri.onarilan;
    if (v03DiyakritikSure) {
      rozetMetniGuncelle(v03DiyakritikSure, "Süre", metin.trim() ? sureBicimle(veri.sureMs) : "Hazır");
    }

    const paragraf = v03DiyakritikCikti.querySelector(".v03-onarilan-metin") || oge("p", "v03-onarilan-metin");
    if (!metin.trim()) {
      paragraf.textContent = "Onarmak için yukarıya Türkçe karaktersiz bir cümle yazın.";
    } else {
      const dugumler = veri.farkParcalari.map((parca) => (
        parca.degisti ? oge("mark", "", parca.metin) : kokBelge.createTextNode(parca.metin)
      ));
      paragraf.replaceChildren(...dugumler);
    }
    if (v03DiyakritikOzet) {
      v03DiyakritikOzet.textContent = metin.trim()
        ? (veri.degisenSayi > 0
          ? `${veri.degisenSayi} sözcükte Türkçe harf onarıldı`
          : "Değişiklik gerekmedi (metin zaten Türkçe harfli)")
        : "İki geçişli Viterbi yüzey onarımı";
    }
  }

  function v03HeceYenile() {
    if (!cozumleyici || !v03HeceGirdi) return;
    const kelime = v03HeceGirdi.value;

    if (v03HeceOrnekler) {
      for (const cip of v03HeceOrnekler.querySelectorAll("[data-hece-ornek]")) {
        const aktifMi = cip.dataset.heceOrnek === kelime.trim();
        cip.classList.toggle("aktif", aktifMi);
        cip.setAttribute("aria-pressed", aktifMi ? "true" : "false");
      }
    }

    const veri = v03HeceBilesikVerisi(cozumleyici, kelime, v03HeceKatiAcik);
    if (v03HeceSure) {
      rozetMetniGuncelle(v03HeceSure, "Süre", kelime.trim() ? sureBicimle(veri.sureMs) : "Hazır");
    }

    if (v03HeceListesi) {
      if (!kelime.trim()) {
        v03HeceListesi.replaceChildren(oge("span", "v03-cikti-not", "Sözcük girin"));
      } else if (veri.heceler === null) {
        v03HeceListesi.replaceChildren(
          oge("span", "v03-cikti-not", "Katı Zemberek kuralı bu ünsüz öbeğini reddetti (null).")
        );
      } else if (veri.heceler.length === 0) {
        v03HeceListesi.replaceChildren(oge("span", "v03-cikti-not", "Hece bulunamadı"));
      } else {
        v03HeceListesi.replaceChildren(...veri.heceler.map((h) => oge("code", "v03-hece-kutusu", h)));
      }
    }

    if (v03BilesikListesi) {
      if (!kelime.trim()) {
        v03BilesikListesi.replaceChildren(oge("span", "v03-cikti-not", "Sözcük girin"));
      } else if (Array.isArray(veri.bilesik) && veri.bilesik.length > 0) {
        const dugumler = [];
        veri.bilesik.forEach((kok, idx) => {
          if (idx > 0) {
            const arti = oge("span", "zincir-arti", "+");
            arti.setAttribute("aria-hidden", "true");
            dugumler.push(arti);
          }
          dugumler.push(oge("code", "v03-bilesik-kutusu", kok));
        });
        v03BilesikListesi.replaceChildren(...dugumler);
      } else {
        v03BilesikListesi.replaceChildren(oge("span", "v03-cikti-not", "Bileşik sözcük değil (null)"));
      }
    }
  }

  function v03AraclariYenile() {
    v03UretimYenile();
    v03DiyakritikYenile();
    v03HeceYenile();
  }

  if (v03UretimKipKutu) {
    for (const dugme of v03UretimKipKutu.querySelectorAll("[data-uretim-kip]")) {
      dugme.addEventListener("click", () => {
        v03UretimKip = dugme.dataset.uretimKip === "generate" ? "generate" : "attach";
        for (const b of v03UretimKipKutu.querySelectorAll("[data-uretim-kip]")) {
          const aktifMi = b.dataset.uretimKip === v03UretimKip;
          b.classList.toggle("aktif", aktifMi);
          b.setAttribute("aria-pressed", aktifMi ? "true" : "false");
        }
        if (v03AttachPanel) v03AttachPanel.hidden = v03UretimKip !== "attach";
        if (v03GeneratePanel) v03GeneratePanel.hidden = v03UretimKip !== "generate";
        v03UretimYenile();
      });
    }
  }

  if (v03AttachOrnekler) {
    for (const cip of v03AttachOrnekler.querySelectorAll("[data-attach-kelime]")) {
      cip.addEventListener("click", () => {
        if (v03AttachKelime) v03AttachKelime.value = cip.dataset.attachKelime || "";
        if (v03AttachEk) v03AttachEk.value = cip.dataset.attachEk || "";
        if (v03AttachKesme) v03AttachKesme.value = cip.dataset.attachKesme || "auto";
        if (v03AttachTur) v03AttachTur.value = cip.dataset.attachTur || "";
        v03UretimYenile();
      });
    }
  }

  for (const el of [v03AttachKelime, v03AttachEk, v03AttachKesme, v03AttachTur]) {
    if (!el) continue;
    el.addEventListener("input", v03UretimYenile);
    el.addEventListener("change", v03UretimYenile);
  }

  if (v03GenerateOrnekler) {
    for (const cip of v03GenerateOrnekler.querySelectorAll("[data-gen-kok]")) {
      cip.addEventListener("click", () => {
        if (v03GenKok) v03GenKok.value = cip.dataset.genKok || "";
        if (v03GenTur) v03GenTur.value = cip.dataset.genTur || "Noun";
        if (v03GenEkler) v03GenEkler.value = cip.dataset.genEkler || "";
        v03UretimYenile();
      });
    }
  }

  for (const el of [v03GenKok, v03GenTur, v03GenEkler]) {
    if (!el) continue;
    el.addEventListener("input", v03UretimYenile);
    el.addEventListener("change", v03UretimYenile);
  }

  if (v03DiyakritikOrnekler) {
    for (const cip of v03DiyakritikOrnekler.querySelectorAll("[data-diyakritik-ornek]")) {
      cip.addEventListener("click", () => {
        if (v03DiyakritikGirdi) v03DiyakritikGirdi.value = cip.dataset.diyakritikOrnek || "";
        v03DiyakritikYenile();
      });
    }
  }

  if (v03DiyakritikGirdi) {
    v03DiyakritikGirdi.addEventListener("input", v03DiyakritikYenile);
  }

  if (v03DiyakritikTezgaha) {
    v03DiyakritikTezgaha.addEventListener("click", () => {
      const hedef = v03SonOnarilanMetin || (v03DiyakritikGirdi ? v03DiyakritikGirdi.value : "");
      if (hedef.trim()) cumleyiTezgahtaAc(hedef, false);
    });
  }

  if (v03HeceOrnekler) {
    for (const cip of v03HeceOrnekler.querySelectorAll("[data-hece-ornek]")) {
      cip.addEventListener("click", () => {
        if (v03HeceGirdi) v03HeceGirdi.value = cip.dataset.heceOrnek || "";
        v03HeceYenile();
      });
    }
  }

  if (v03HeceGirdi) {
    v03HeceGirdi.addEventListener("input", v03HeceYenile);
  }

  if (v03HeceKati) {
    v03HeceKati.addEventListener("click", () => {
      v03HeceKatiAcik = !v03HeceKatiAcik;
      v03HeceKati.setAttribute("aria-checked", v03HeceKatiAcik ? "true" : "false");
      v03HeceKati.classList.toggle("aktif", v03HeceKatiAcik);
      v03HeceYenile();
    });
  }

  /* ==================== BİLEŞEN 6: TEMBEL YÜKLÜ NORMALLEŞTİRME SEKMESİ (v0.5) ==================== */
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
        void normModeliTembeleYukle().then(() => normYenile());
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
      if (normSure) rozetMetniGuncelle(normSure, "Süre", "Hazır");
      if (normOzet) normOzet.textContent = "Denemek için yukarıya bir cümle yazın veya hazır örnek seçin.";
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

      if (normSure) rozetMetniGuncelle(normSure, "Süre", sureBicimle(sureMs));
      if (normSonucEtiket) normSonucEtiket.textContent = "Normalleştirilmiş metin";
      if (normFarkEtiket) normFarkEtiket.textContent = "Aralık düzenlemeleri (SpanEdit)";
      const sayi = sonuc.edits.length;
      if (normDegisimSayac) normDegisimSayac.textContent = `${sayi} düzenleme`;
      if (normOzet) {
        normOzet.textContent =
          sayi > 0
            ? `Tam normalleştirme: ${sayi} aralık düzenlemesi uygulandı.`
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
          normFarkListesi.replaceChildren(oge("span", "terim-bos", "Değişiklik gerekmedi (kimlik geçişi)."));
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

      if (normSure) rozetMetniGuncelle(normSure, "Süre", sureBicimle(sureMs));
      if (normSonucEtiket) normSonucEtiket.textContent = "Diyakritik onarılmış metin (Deasciifier)";
      if (normFarkEtiket) normFarkEtiket.textContent = "Diyakritik farkları";
      if (normDegisimSayac) normDegisimSayac.textContent = `${farklar.length} sözcük`;
      if (normOzet) {
        normOzet.textContent =
          farklar.length > 0
            ? `Bağlamsal Deasciifier: ${farklar.length} sözcükte Türkçe harf onarıldı.`
            : "Değişiklik gerekmedi (metin zaten Türkçe harfli).";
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

    // Bağlamsal Yazım (spell) kipi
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
      if (normSure) rozetMetniGuncelle(normSure, "Süre", sureBicimle(simdiMs() - t0));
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
    if (normSure) rozetMetniGuncelle(normSure, "Süre", sureBicimle(sureMs));
    if (normOzet) {
      normOzet.textContent =
        hataliSayi > 0
          ? `Bağlamsal yazım denetimi: ${eslesmeler.length} sözcükte ${hataliSayi} yazım uyarısı.`
          : `Bağlamsal yazım denetimi: ${eslesmeler.length} sözcüğün tamamı geçerli.`;
    }
    if (normYazimOzet) {
      normYazimOzet.textContent = `${hataliSayi} uyarı · seçili: "${secili.sozcuk}"`;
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
          oge("span", "norm-yazim-durum", kayit.dogru ? "geçerli" : "yazım uyarısı")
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
      normOneriBaslik.textContent = `"${secili.sozcuk}" için bağlamsal öneriler`;
    }
    if (normOneriListesi) {
      if (oneriler.length === 0) {
        normOneriListesi.replaceChildren(
          oge("span", "terim-bos", `"${secili.sozcuk}" için bağlamsal aday bulunamadı.`)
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
      if (normYuklemeMetin) normYuklemeMetin.textContent = "./norm.kkn1 modeli indiriliyor…";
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
        normKipAyarla(dugme.dataset.normKip || "normalize", false);
        void normModeliTembeleYukle().then(() => normYenile());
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
    const wasmEtiketi = yuklenen.baytUzunlugu > 0
      ? `${baytBicimle(yuklenen.baytUzunlugu)} (${yuklemeMsYuvarlak} ms)`
      : `hazır (${yuklemeMsYuvarlak} ms)`;
    rozetMetniGuncelle(rozetWasm, "WASM", wasmEtiketi);

    ozelSozluguUygula(false);
    heroYenile();
    canliAramayiYenile();
    gorunumuYenile(true);
    v03AraclariYenile();
    return { cozumleyici, yuklemeMs: yuklemeMsYuvarlak };
  } catch (hata) {
    wasmHazirCoz(null);
    if (kokBelge.documentElement) {
      kokBelge.documentElement.dataset.wasmDurum = "hata";
    }
    rozetMetniGuncelle(rozetWasm, "WASM", "yüklenemedi");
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
