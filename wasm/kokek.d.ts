/**
 * kokek WebAssembly ES modülü için TypeScript tip bildirimleri.
 * Lisans: MIT OR Apache-2.0
 */

/** Bir ekin Zemberek kimliği ve kelimedeki yüzey biçimi. */
export interface Ek {
  readonly kimlik: string;
  readonly yuzey: string;
}

/** Tek bir morfolojik çözümleme adayı. */
export interface Analiz {
  /** 'kitap+lar+ımız+dan' biçiminde kök ve ek bölütlemesi. */
  readonly bolutleme: string;
  /** Şapkasız sözlük kökü (arama terimi). */
  readonly kok: string;
  /** Sözlükteki özgün madde başı yazımı (ör. 'kâğıt'). */
  readonly lemma: string;
  /** Kökün sözcük türü ('Isim', 'Fiil', 'Sifat', 'Sayi', 'OzelIsim'…). */
  readonly tur: string;
  /** Yapım ekleri izlendikten sonraki türemiş sözcük türü (ör. 'önem+li' için 'Sifat'). */
  readonly son_tur: string;
  /** Kökten sonra gelen ekler zinciri. */
  readonly ekler: readonly Ek[];
}

/** Bölütleyicinin ürettiği parça sınıfları. */
export type ParcaTuru = "kelime" | "sayi" | "noktalama" | "adres";

/** Cümle içindeki tek bir parça ve morfolojik çözümlemeleri. */
export interface Parca {
  /** Parçanın metin içindeki özgün dilimi. */
  readonly metin: string;
  /** Metin başlangıcından itibaren karakter (Unicode kod noktası) başlangıç konumu. */
  readonly bas: number;
  /** Metin başlangıcından itibaren karakter (Unicode kod noktası) bitiş konumu. */
  readonly son: number;
  /** Parçanın türü. */
  readonly tur: ParcaTuru;
  /** Cümle bağlamında seçilen en olası çözümleme; çözülemezse veya noktalamada `null`. */
  readonly secim: Analiz | null;
  /** Parçanın olası bütün morfolojik çözümlemeleri. */
  readonly adaylar: readonly Analiz[];
  /** Sözlük dışı kelime/sayı parçaları için yüksek kesinlikli yedek arama kökü; çözülen parçalarda ve noktalamada `null`. */
  readonly yedek_kok: string | null;
  /** Sözlük dışı kelime/sayı parçaları için iki aşamalı yedek arama kökleri; çözülen parçalarda ve noktalamada boş dizi. */
  readonly yedek_kokler: readonly string[];
}

/** Bölütlenmiş tek bir cümle ve parçaları. */
export interface Cumle {
  /** Cümlenin kırpılmış metni. */
  readonly metin: string;
  /** Metin başlangıcından itibaren cümlenin karakter başlangıç konumu. */
  readonly bas: number;
  /** Metin başlangıcından itibaren cümlenin karakter bitiş konumu. */
  readonly son: number;
  /** Cümleyi oluşturan parçalar dizisi. */
  readonly parcalar: readonly Parca[];
}

/** `Cozumleyici.metin` çağrısının JSON çıktısı. */
export interface MetinSonucu {
  readonly cumleler: readonly Cumle[];
}

/** Metin ve toplu çözümleme seçenekleri. */
export interface MetinSecenekleri {
  /** Türkçe harflerin ASCII karşılıklarıyla yazıldığı girdileri esnek çözümler (`varsayılan: false`). */
  readonly esnek?: boolean;
}

/** Çözümleyici yükleme seçenekleri. */
export interface YuklemeSecenekleri {
  /** Başlangıçta sözlüğe eklenecek Zemberek `.dict` biçimli özel kök satırları. */
  readonly sozluk?: string;
}

/** Arama kökü çıkarma kipi. */
export type AramaKipi = "secimli" | "tum_kokler";

/** `Cozumleyici.kokler` tek nesneli çağrı seçenekleri. */
export interface KoklerSecenekleri extends MetinSecenekleri {
  /** Arama kökü çıkarma kipi (`varsayılan: "secimli"`). */
  readonly kip?: AramaKipi;
}

/** `yukle` / `Cozumleyici.yukle` tarafından kabul edilen WASM ikili kaynak türleri. */
export type WasmKaynagi =
  | string
  | URL
  | ArrayBuffer
  | ArrayBufferView
  | Response
  | PromiseLike<Response>
  | WebAssembly.Module;

/** Tarayıcı ve Node.js üzerinde çalışan Türkçe morfolojik çözümleyici. */
export declare class Cozumleyici {
  private constructor();

  /** WASM ikilisini yükleyip sözlüğü ve seçim modelini hazırlar. */
  static yukle(kaynak?: WasmKaynagi, secenekler?: YuklemeSecenekleri): Promise<Cozumleyici>;

  /** Yüklü sözlükteki toplam kök sayısı. */
  readonly kokSayisi: number;

  /** Zemberek `.dict` biçimindeki satırları sözlüğe ekler; yeni eklenen kök sayısını döner. */
  sozlukEkle(satirlar: string): number;

  /** Kullanıcı sözlüğü eklemelerini temizleyip varsayılan sözlüğe döner; kök sayısını verir. */
  sozlukSifirla(): number;

  /** Tek bir kelimenin olası bütün morfolojik çözümlemelerini döndürür. */
  cozumle(kelime: string): Analiz[];

  /** Türkçe harflerin ASCII karşılıklarıyla yazıldığı kelimenin olası çözümlemelerini döndürür. */
  cozumleAscii(kelime: string): Analiz[];

  /** Kelime dizisini sırayla çözümleyip aday listelerini döndürür. */
  cozumleToplu(kelimeler: Iterable<string>, secenekler?: MetinSecenekleri): Analiz[][];

  /** Ham metni cümlelere ve bağlamsal olarak çözümlenmiş parçalara ayırır. */
  metin(girdi: string, secenekler?: MetinSecenekleri): MetinSonucu;

  /** Metin dizisini sırayla çözümleyip sonuç listesini döndürür. */
  metinToplu(metinler: Iterable<string>, secenekler?: MetinSecenekleri): MetinSonucu[];

  /** Tek kelimenin arama kökünü JSON ayrıştırma yükü olmadan döndürür; kelime veya sayı parçası yoksa `null`. */
  kok(kelime: string, secenekler?: MetinSecenekleri): string | null;

  /** Metindeki kelime ve sayıların bağlamsal arama köklerini sırasını ve tekrar sıklığını (TF) koruyarak döndürür. */
  aramaTerimleri(girdi: string, secenekler?: MetinSecenekleri): string[];

  /** Metindeki tekilleştirilmiş arama köklerini çıkarır (`"secimli"` veya `"tum_kokler"`). */
  kokler(girdi: string, secenekler?: KoklerSecenekleri): string[];
  kokler(girdi: string, kip?: AramaKipi, secenekler?: MetinSecenekleri): string[];
}

/** `Cozumleyici.yukle(kaynak, secenekler)` için kısa yardımcı kurucu. */
export declare function yukle(
  kaynak?: WasmKaynagi,
  secenekler?: YuklemeSecenekleri,
): Promise<Cozumleyici>;

export default Cozumleyici;
