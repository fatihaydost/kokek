"""kokek: Türkçe morfolojik çözümleyici, bölütleyici ve bağlamsal belirsizlik giderici."""

from .kokek import Analiz, Cozumleyici, Kelime, Parca, cumleler, parcalar

__all__ = [
    "Analiz",
    "Cozumleyici",
    "Kelime",
    "Parca",
    "cumleler",
    "parcalar",
]
