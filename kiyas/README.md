# Rakip Kıyas Düzeneği (`kiyas/`)

`kokek` ile Rust, Java ve Python tabanlı Türkçe morfoloji / bölütleme / UPOS araçlarını aynı girdi üzerinde tek çekirdekte (`taskset`) karşılaştıran ikililer ve betikler.

## Ön Hazırlık

`kiyas/` bağımsız çalışır (ayrı makale deney deposunu gerektirmez), ancak yerel olarak indirilen değerlendirme verilerini (`veri/`) ve derlenmiş ikilileri ister. Depo kökünden:

```bash
./tools/veri-indir.sh                                    # veri/{trmor,ud} + ~/.cache/kokek-deney/zemberek-0.18.0/ (ve IR/TC)
cargo build --release --examples --features ud           # target/release/examples/{bolut,upos_cikti}
(cd kiyas && cargo build --release)                      # kiyas/target/release/{kiyas,akana_bolut,akana_upos}
```

Araç gereksinimleri: Rust, Python 3, `taskset` ve `/usr/bin/time`; Java rakipleri için `java`/`javac`, yalıtık Python rakipleri için `uv`. `./tools/veri-indir.sh` varsayılan olarak `~/.cache/kokek-deney/zemberek-0.18.0/` altındaki 9 Zemberek `0.18.0` JAR'ını SHA-256 doğrulamasıyla kurar ve betikler `0.18.0` kolunu otomatik ekler (yalnız `veri/` için `YALNIZ_ICSEL=1 ./tools/veri-indir.sh`). Eski Zemberek `0.17.1` kolu yalnızca `veri/lib/` altında `0.17.1` JAR'ları bulunuyorsa çalışır. Zemberek `0.20.1` altın kümeleri ise `./tools/altin-veri.sh` ile `veri/altin-0.20.1/` altına üretilir.

## Betikler ve Kullanım

- **`olc.py` — Kök aday kapsamı, belirsizlik giderme ve hız kıyası:**
  - `TrMor2018` (`veri/trmor/trmor2018.train`) üzerinde kapsam, aday kök isabeti, cümle içi seçim doğruluğu (`<DOC>` belge sırası `% 10 == 9`; `BOLME=cumle` ile cümle sırası `% 10 == 9`), tek çekirdek hızı ve doruk belleği (`BELLEK_KB`) ölçer. Yavaş Python araçları varsayılan olarak örneklemde (`2.000` kelime / `300` cümle), Rust ve Java araçları tam kümede koşar.
  - Kullanım:
    ```bash
    python3 kiyas/olc.py
    python3 kiyas/olc.py ud veri/ud/BOUN-test.conllu veri/ud/IMST-test.conllu
    ```
  - Ortam değişkenleri: `ARAC="kokek,akana-core 0.12"` (araç süzgeci), `BOLME=cumle`, `HEPSI_ORNEK=1` (hızlı araçları da aynı örneklemde ölçer), `CEKIRDEK=3`, `KOSU=ad` (paralel koşu dizini), `VEKTOR_NPZ=cikti.npz`.

- **`bolut_olc.py` — Kelime ve cümle bölütleme kıyası:**
  - UD CoNLL-U dosyalarındaki `# text` satırları üzerinde kelime ve cümle sınırlarını kesinlik, duyarlılık ve F1 ile karşılaştırır (`kokek`, `akana-core 0.12`, `Zemberek 0.17.1` / `0.18.0`).
  - Kullanım:
    ```bash
    python3 kiyas/bolut_olc.py veri/ud/BOUN-test.conllu veri/ud/IMST-test.conllu veri/ud/Kenet-test.conllu veri/ud/Penn-test.conllu
    ```

- **`upos_olc.py` — UPOS etiketleme kıyası:**
  - Verilen UD CoNLL-U dosyalarının ilk `300` cümlesinde noktalama dahil tüm tokenlar üzerinde UPOS doğruluğunu ve hızını ölçer (`kokek`, `akana-core 0.12`, `Zemberek`, `Stanza`, `spaCy`, `VNLP`, `Trankit`).
  - Kullanım:
    ```bash
    ARAC=kokek,stanza CEKIRDEK=5 python3 kiyas/upos_olc.py veri/ud/IMST-test.conllu
    ```

- **`python_hiz.py` — Python bağlaması hız kıyası (`kokek` vs `akana`):**
  - Yüklü Python ortamında `kokek` ve `akana` paketlerinin yükleme süresini, tekil kelime hızını ve cümle akış hızını ölçer:
    ```bash
    python3 kiyas/python_hiz.py kokek veri/kiyas/kelimeler_tam.txt veri/kiyas/cumleler_tam.txt
    python3 kiyas/python_hiz.py akana veri/kiyas/kelimeler_tam.txt veri/kiyas/cumleler_tam.txt
    ```

## Alt İkililer ve Yardımcılar (`olc.py` / `upos_olc.py` tarafından çağrılır)

- `src/main.rs` (`kiyas` ikilisi): `kiyas <aday|cumle> <kokek|kokek-acgozlu|kokek-lemma|kokek-ud-kok|akana> <girdi>`.
- `Zemberek.java`, `ZemberekBolut.java`, `ZemberekUpos.java`: Zemberek `0.17.1` / `0.18.0` için tek süreçli Java sarmalayıcıları (`cached` argümanıyla önbellekli kip).
- `python_arac.py`, `upos_arac.py`: `uv run --no-project --python 3.11` ile sabitlenmiş (`==`) paket sürümleriyle yalıtık çağrılan Python rakip sarmalayıcıları (`zemberek-python==0.2.3`, `zeyrek==0.1.3`, `stanza==1.15.0`, `spacy==3.8.18`, `snowballstemmer==3.1.1`, `vngrs-nlp==0.2.4`, `trankit==1.1.2`, `trnlp==0.2.3a0`, `lemmaturk==0.1.0`).
