"""kokek: Türkçe morfolojik çözümleyici, bölütleyici ve bağlamsal belirsizlik giderici."""

from .kokek import (
    Analiz,
    Cozumleyici,
    Kelime,
    Parca,
    cumleler,
    parcalar,
    yedek_arama_koku,
)

__all__ = [
    "Analiz",
    "Cozumleyici",
    "Kelime",
    "Parca",
    "cumleler",
    "parcalar",
    "yedek_arama_koku",
]
