"""kokek için PEP 561 statik tip bildirimleri."""

from collections.abc import Sequence
from typing import Literal, final

ParcaTuru = Literal["kelime", "sayi", "noktalama", "adres"]

@final
class Analiz:
    """Bir kelimenin tekil morfolojik çözümlemesi."""

    @property
    def kok(self) -> str:
        """Şapkasız sözlük kökü (ör. 'kağıt')."""
        ...

    @property
    def sozluk(self) -> str:
        """Sözlükteki özgün madde başı yazımı (ör. 'kâğıt')."""
        ...

    @property
    def tur(self) -> str:
        """Kökün sözcük türü (ör. 'Isim', 'Fiil', 'Sifat', 'Sayi')."""
        ...

    @property
    def son_tur(self) -> str:
        """Yapım ekleri izlendikten sonraki türemiş sözcük türü (ör. 'önem+li' için 'Sifat')."""
        ...

    @property
    def ekler(self) -> list[tuple[str, str]]:
        """(ek kimliği, yüzey biçimi) çiftleri listesi."""
        ...

    @property
    def bolutleme(self) -> str:
        """'kitap+lar+ımız+dan' biçiminde kök ve ek bölütlemesi."""
        ...

    def __repr__(self) -> str: ...

@final
class Parca:
    """Metinden ayrılan sözcük, sayı, noktalama veya adres parçası (karakter konumlarıyla)."""

    @property
    def metin(self) -> str: ...
    @property
    def bas(self) -> int: ...
    @property
    def son(self) -> int: ...
    @property
    def tur(self) -> ParcaTuru: ...
    def __repr__(self) -> str: ...

@final
class Kelime:
    """Cümle bağlamında belirsizliği giderilmiş parça ve morfolojik okuması."""

    @property
    def metin(self) -> str: ...
    @property
    def bas(self) -> int: ...
    @property
    def son(self) -> int: ...
    @property
    def tur(self) -> ParcaTuru: ...
    @property
    def kok(self) -> str | None: ...
    @property
    def lemma(self) -> str | None: ...
    @property
    def upos(self) -> str: ...
    @property
    def analiz(self) -> Analiz | None: ...
    def __repr__(self) -> str: ...

@final
class Cozumleyici:
    """Türkçe morfolojik çözümleyici (iş parçacığı güvenli, çalışma sırasında GIL bırakır)."""

    def __init__(self, sozluk: str | None = None) -> None:
        """Çözümleyiciyi başlatır; isteğe bağlı Zemberek `.dict` satırlarını sözlüğe ekler."""
        ...

    @property
    def kok_sayisi(self) -> int:
        """Yüklü sözlükteki toplam kök sayısı."""
        ...

    def sozluk_ekle(self, satirlar: str) -> int:
        """Zemberek `.dict` biçimindeki satırları sözlüğe ekler; yeni eklenen kök sayısını döner."""
        ...

    def cozumle(self, kelime: str) -> list[Analiz]:
        """Tek bir kelimenin olası bütün morfolojik çözümlemelerini döndürür."""
        ...

    def cozumle_ascii(self, kelime: str) -> list[Analiz]:
        """Türkçe harflerin ASCII karşılıklarıyla yazıldığı kelimenin olası çözümlemelerini döndürür."""
        ...

    def cozumle_toplu(
        self, kelimeler: Sequence[str], esnek: bool = False
    ) -> list[list[Analiz]]:
        """Kelime listesini tek GIL bırakma geçişiyle topluca çözümler."""
        ...

    def metin(self, metin: str, esnek: bool = False) -> list[list[Kelime]]:
        """Ham metni cümlelere ve bağlamsal olarak çözümlenmiş parçalara ayırır."""
        ...

    def metin_toplu(
        self, metinler: Sequence[str], esnek: bool = False
    ) -> list[list[list[Kelime]]]:
        """Metin listesini tek GIL bırakma geçişiyle topluca çözümler."""
        ...

    def kok(self, kelime: str, esnek: bool = False) -> str | None:
        """Tek bir kelimenin veya sayının arama kökünü döndürür; kelime/sayı parçası yoksa `None`."""
        ...

    def arama_kokleri(self, metin: str, esnek: bool = False) -> list[str]:
        """Metindeki kelime ve sayıların bağlamsal arama köklerini sırasını ve tekrar sıklığını (TF) koruyarak döndürür."""
        ...

    def arama_kokleri_toplu(
        self, metinler: Sequence[str], esnek: bool = False
    ) -> list[list[str]]:
        """Belge listesini tek GIL bırakma geçişiyle BM25 arama kökü dizilerine çevirir."""
        ...

def parcalar(metin: str) -> list[Parca]:
    """Metni karakter konumlarıyla (`metin[p.bas:p.son] == p.metin`) parçalara böler."""
    ...

def cumleler(metin: str) -> list[str]:
    """Metni cümle dilimlerine böler."""
    ...

def yedek_arama_koku(kelime: str) -> str:
    """Sözlük dışı kelimeler için yüksek kesinlikli yedek arama kökü üretir."""
    ...

__all__: list[str]
