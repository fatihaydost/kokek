# kokek (Python)

```python
import kokek

c = kokek.Cozumleyici()
for cumle in c.metin("Kitapları okuyamadım. Ankara'ya 1923'te gittik."):
    for k in cumle:
        print(k.metin, k.kok, k.lemma, k.upos, k.analiz.bolutleme if k.analiz else None)

c.cozumle("evlerinde")            # olası bütün çözümlemeler
kokek.cumleler("Dr. Ali geldi. Gitti.")
kokek.parcalar("Ankara'ya gittik.")
```

`kok` en derin sözlük kökü (arama için), `lemma` UD tarzı lemma, `upos` UD evrensel sözcük türüdür. Lemma ve UPOS modelleri CC BY-SA 4.0 (`NOTICE`).
