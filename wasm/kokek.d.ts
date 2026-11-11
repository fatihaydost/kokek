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

/** Arama kökü çıkarma kipi. */
export type AramaKipi = "secimli" | "tum_kokler";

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
  static yukle(kaynak?: WasmKaynagi): Promise<Cozumleyici>;

  /** Yüklü sözlükteki toplam kök sayısı. */
  readonly kokSayisi: number;

  /** Tek bir kelimenin olası bütün morfolojik çözümlemelerini döndürür. */
  cozumle(kelime: string): Analiz[];

  /** Kelime dizisini sırayla çözümleyip aday listelerini döndürür. */
  cozumleToplu(kelimeler: Iterable<string>): Analiz[][];

  /** Ham metni cümlelere ve bağlamsal olarak çözümlenmiş parçalara ayırır. */
  metin(girdi: string): MetinSonucu;

  /** Metin dizisini sırayla çözümleyip sonuç listesini döndürür. */
  metinToplu(metinler: Iterable<string>): MetinSonucu[];

  /** Metindeki tekilleştirilmiş arama köklerini çıkarır (`"secimli"` veya `"tum_kokler"`). */
  kokler(girdi: string, kip?: AramaKipi): string[];
}

/** `Cozumleyici.yukle(kaynak)` için kısa yardımcı kurucu. */
export declare function yukle(kaynak?: WasmKaynagi): Promise<Cozumleyici>;

export default Cozumleyici;
