"""`uv run ... python kiyas/upos_arac.py <araç> <dosya>`: dosyada satır başına boşlukla ayrılmış tokenlar;
stdout'a satır başına boşlukla ayrılmış UPOS, stderr'e `sure_s=... kelime=...` (yükleme hariç).
Araçlar: stanza, spacy, trankit, vnlp. Pinler kiyas/upos_olc.py içinde."""
import sys, time

arac, yol = sys.argv[1:3]
# Kütüphanelerin stdout'a bastığı mesajlar sonuç satırlarını kaydırmasın.
_sonuc = sys.stdout
sys.stdout = sys.stderr

if arac == "stanza":
    import stanza
    stanza.download("tr", processors="tokenize,pos", verbose=False)
    nlp = stanza.Pipeline("tr", processors="tokenize,pos", tokenize_pretokenized=True,
                          use_gpu=False, verbose=False)

    def etiketle(toklar):
        return [w.upos for w in nlp([toklar]).sentences[0].words]

elif arac == "spacy":
    import spacy
    from spacy.tokens import Doc
    nlp = spacy.load("tr_core_news_md")

    def etiketle(toklar):
        return [t.pos_ for t in nlp(Doc(nlp.vocab, words=toklar))]

elif arac == "trankit":
    import trankit
    p = trankit.Pipeline("turkish", gpu=False, cache_dir="veri/trankit")

    def etiketle(toklar):
        return [(t.get("expanded") or [t])[0].get("upos") for t in p.posdep([toklar])["sentences"][0]["tokens"]]

elif arac == "vnlp":
    # AGPL; yalnız yerel ölçüm. evaluate=True: test setleri görülmemiş ağırlıklar.
    import vnlp.part_of_speech_tagger.spu_context_pos as vp
    from vnlp import PoSTagger
    vp.TreebankWordTokenize = lambda s: s.split(" ")  # bizim tokenlarımızla
    pos = PoSTagger(evaluate=True)

    def etiketle(toklar):
        return [e for _, e in pos.predict(" ".join(toklar))]

else:
    sys.exit(f"bilinmeyen araç {arac}")

etiketle(["ev"])
out, n = [], 0
satirlar = open(yol, encoding="utf-8").read().splitlines()
t = time.perf_counter()
for s in satirlar:
    toklar = s.split(" ")
    n += len(toklar)
    out.append(" ".join(e or "X" for e in etiketle(toklar)))
sure = time.perf_counter() - t
_sonuc.write("\n".join(out) + "\n")
_sonuc.flush()
print(f"sure_s={sure:.3f} kelime={n}", file=sys.stderr)
