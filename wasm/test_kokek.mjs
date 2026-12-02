import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import Cozumleyici, { Analyzer, NormalizerError, load, yukle } from "./kokek.js";

const fullWasmYolu = new URL("./kokek_wasm.wasm", import.meta.url);
const slimWasmYolu = new URL("./kokek_wasm_slim.wasm", import.meta.url);
const normModelYolu = new URL("./norm.kkn1", import.meta.url);

const profiller = [
  { ad: "full", yol: fullWasmYolu, varsayilanDene: true, minKok: 67465, tamKok: null, maxBayt: null },
  { ad: "slim", yol: slimWasmYolu, varsayilanDene: false, minKok: 40815, tamKok: 40815, maxBayt: 2_300_000 },
];

for (const profil of profiller) {
  const wasmYolu = profil.yol;
  const etiket = `[${profil.ad}]`;

  test(`${etiket} farklı kaynak türleriyle WASM yükleme (yol, Uint8Array, HTTP fetch)`, async () => {
    const hamBayt = fs.readFileSync(wasmYolu);
    if (profil.maxBayt !== null) {
      assert.ok(
        hamBayt.byteLength < profil.maxBayt,
        `${profil.ad} WASM boyutu ${hamBayt.byteLength} B >= ${profil.maxBayt} B limitini aştı`
      );
    }

    const yoldan = await Cozumleyici.yukle(wasmYolu);
    assert.ok(yoldan.kokSayisi >= profil.minKok);
    if (profil.tamKok !== null) {
      assert.equal(yoldan.kokSayisi, profil.tamKok);
    }

    if (profil.varsayilanDene) {
      const varsayilan = await yukle();
      assert.equal(varsayilan.kokSayisi, yoldan.kokSayisi);
    }

    const baytlardan = await yukle(hamBayt);
    assert.equal(baytlardan.kokSayisi, yoldan.kokSayisi);

    const sunucu = http.createServer((_istek, yanit) => {
      yanit.writeHead(200, { "Content-Type": "application/wasm" });
      yanit.end(hamBayt);
    });
    await new Promise((coz) => sunucu.listen(0, "127.0.0.1", coz));
    const { port } = sunucu.address();
    try {
      const agdan = await yukle(`http://127.0.0.1:${port}/kokek.wasm`);
      assert.equal(agdan.kokSayisi, yoldan.kokSayisi);
      const yanittan = await yukle(fetch(`http://127.0.0.1:${port}/kokek.wasm`));
      assert.equal(yanittan.kokSayisi, yoldan.kokSayisi);
    } finally {
      sunucu.close();
    }
  });

  test(`${etiket} cozumle, son_tur, cozumleToplu, metin, metinToplu ve kokler API doğrulaması`, async () => {
    const c = await yukle(wasmYolu);

    const tek = c.cozumle("kitaplarımızdan");
    assert.equal(tek[0].bolutleme, "kitap+lar+ımız+dan");
    assert.equal(tek[0].kok, "kitap");
    assert.equal(tek[0].tur, "Isim");
    assert.equal(tek[0].son_tur, "Isim");

    const onemli = c.cozumle("önemli").find((a) => a.kok === "önem");
    assert.ok(onemli);
    assert.equal(onemli.tur, "Isim");
    assert.equal(onemli.son_tur, "Sifat");

    const topluKelime = c.cozumleToplu(["evlerinde", "1923'te", "qwrtz"]);
    assert.equal(topluKelime.length, 3);
    assert.equal(topluKelime[0][0].kok, "ev");
    assert.equal(topluKelime[1][0].kok, "1923");
    assert.deepEqual(topluKelime[2], []);

    const ozelMetin =
      "Doğadan ilham alan bakanlık, 1923'te kuruldu.\n\"İğne\\iplik\"\tğüşöçıİ https://ornek.tr!";
    const sonuc = c.metin(ozelMetin);
    assert.equal(sonuc.cumleler.length, 2);
    for (const cumle of sonuc.cumleler) {
      assert.equal(ozelMetin.slice(cumle.bas, cumle.son), cumle.metin);
      for (const parca of cumle.parcalar) {
        assert.equal(ozelMetin.slice(parca.bas, parca.son), parca.metin);
      }
    }
    assert.deepEqual(c.metin("").cumleler, []);

    const topluMetin = c.metinToplu(["Doğadan ilham aldı.", "Ankara'ya gittik."]);
    assert.equal(topluMetin.length, 2);
    assert.equal(topluMetin[0].cumleler[0].parcalar[0].secim.kok, "doğa");

    const girisCumle = "Doğadan ilham alan bakanlık, 1923'te kuruldu.";
    const secimli = c.kokler(girisCumle, "secimli");
    const tumu = c.kokler(girisCumle, "tum_kokler");
    assert.ok(secimli.includes("doğa") && secimli.includes("1923"));
    assert.ok(tumu.length > secimli.length && tumu.includes("bak") && tumu.includes("al"));
    assert.deepEqual(c.kokler(girisCumle, { kip: "secimli" }), secimli);
    assert.deepEqual(c.kokler(girisCumle, { kip: "tum_kokler" }), tumu);

    assert.throws(() => c.kokler(girisCumle, "yanlis"), RangeError);
    assert.throws(() => c.kokler(girisCumle, { kip: "yanlis" }), RangeError);
  });

  test(`${etiket} cozumleAscii, metin({ esnek: true }), kokler seçenek nesnesi ve sozlukEkle / sozlukSifirla doğrulaması`, async () => {
    const c = await yukle(wasmYolu);
    const tabanSayi = c.kokSayisi;

    const asciiAday = c.cozumleAscii("gonlumuzden");
    assert.ok(asciiAday.some((a) => a.bolutleme === "gönül+ümüz+den" && a.kok === "gönül"));

    const asciiMetin =
      "Ogrencilerimiz sirketin e-postasina kisa yanit yazdi, kitabini isikta okudu.";
    const esnekSonuc = c.metin(asciiMetin, { esnek: true });
    assert.equal(esnekSonuc.cumleler.length, 1);
    for (const parca of esnekSonuc.cumleler[0].parcalar) {
      assert.equal(asciiMetin.slice(parca.bas, parca.son), parca.metin);
      if (parca.secim) {
        assert.ok(
          parca.adaylar.some((a) => a.bolutleme === parca.secim.bolutleme),
          `${parca.metin}: secim adaylar içinde olmalı`
        );
      }
    }

    const beklenenEsnekKokler = [
      "öğrenci",
      "şirket",
      "eposta",
      "kısa",
      "yanıt",
      "yaz",
      "kitap",
      "ışık",
      "oku",
    ];
    assert.deepEqual(c.kokler(asciiMetin, "secimli", { esnek: true }), beklenenEsnekKokler);
    assert.deepEqual(c.kokler(asciiMetin, { esnek: true }), beklenenEsnekKokler);

    const esnekTumKokler = c.kokler(asciiMetin, { kip: "tum_kokler", esnek: true });
    assert.deepEqual(esnekTumKokler, c.kokler(asciiMetin, "tum_kokler", { esnek: true }));
    assert.ok(esnekTumKokler.length > beklenenEsnekKokler.length);
    for (const kok of beklenenEsnekKokler) {
      assert.ok(esnekTumKokler.includes(kok), `eksik kök: ${kok}`);
    }

    assert.deepEqual(c.cozumle("Docker"), []);
    assert.deepEqual(c.cozumle("Groq"), []);
    assert.deepEqual(c.cozumle("Labra"), []);
    const eklenen = c.sozlukEkle(
      "Docker [P:Prop]\nGroq [P:Prop]\nLabra [P:Prop]\nkubek\nkokekle [P:Verb]\nşirketdaş"
    );
    assert.equal(eklenen, 6);
    assert.equal(c.kokSayisi, tabanSayi + 6);
    assert.equal(c.sozlukEkle("Docker [P:Prop]\nGroq [P:Prop]\nkubek"), 0);

    assert.ok(c.cozumle("Docker").some((a) => a.kok === "docker" && a.tur === "OzelIsim"));
    assert.ok(c.cozumle("Groq").some((a) => a.kok === "groq" && a.tur === "OzelIsim"));
    assert.ok(c.cozumle("Labra").some((a) => a.kok === "labra" && a.tur === "OzelIsim"));
    assert.ok(c.cozumle("kubeği").some((a) => a.bolutleme === "kubek+i"));
    assert.ok(c.cozumle("kokekledik").some((a) => a.bolutleme === "kokekle+di+k"));
    assert.ok(
      c.cozumleAscii("sirketdaslarimiz").some((a) => a.bolutleme === "şirketdaş+lar+ımız")
    );

    assert.equal(c.sozlukSifirla(), tabanSayi);
    assert.deepEqual(c.cozumle("Labra"), []);
    assert.deepEqual(c.cozumle("Docker"), []);
  });

  test(`${etiket} sözlük dışı (OOV) yedek arama kökleri ve esnek Türkçe yüzey bağlam onarımı`, async () => {
    const c = await yukle(wasmYolu);

    assert.deepEqual(c.cozumle("Dockerdan"), []);
    assert.deepEqual(c.cozumle("kubekleri"), []);
    assert.deepEqual(c.cozumle("Groqun"), []);

    const oovSonuc = c.metin("Dockerdan konteyner indirdik ve kubekleri dinledik.");
    const oovParcalar = oovSonuc.cumleler[0].parcalar;
    const dockerParca = oovParcalar.find((p) => p.metin === "Dockerdan");
    const kubekParca = oovParcalar.find((p) => p.metin === "kubekleri");
    const konteynerParca = oovParcalar.find((p) => p.metin === "konteyner");
    assert.equal(dockerParca.secim, null);
    assert.equal(dockerParca.yedek_kok, "docker");
    assert.ok(dockerParca.yedek_kokler.includes("dockerdan") && dockerParca.yedek_kokler.includes("docker"));
    assert.equal(kubekParca.secim, null);
    assert.equal(kubekParca.yedek_kok, "kubek");
    assert.equal(konteynerParca.yedek_kok, null);
    assert.deepEqual(konteynerParca.yedek_kokler, []);

    const oovSecimli = c.kokler("Dockerdan konteyner indirdik ve kubekleri dinledik.");
    assert.ok(oovSecimli.includes("docker"), `beklenen 'docker': ${oovSecimli}`);
    assert.ok(oovSecimli.includes("kubek"), `beklenen 'kubek': ${oovSecimli}`);

    const groqSecimli = c.kokler("Groqun hızı");
    assert.ok(groqSecimli.includes("groqun"), `secimli 'groqun' korumalı: ${groqSecimli}`);
    const groqTumu = c.kokler("Groqun hızı", { kip: "tum_kokler" });
    assert.ok(
      groqTumu.includes("groqun") && groqTumu.includes("groq"),
      `tum_kokler hem 'groqun' hem 'groq' içermeli: ${groqTumu}`
    );

    for (const yalin of ["claude", "sqlite", "vscode", "kotlin"]) {
      assert.deepEqual(c.kokler(yalin), [yalin], `${yalin} bozulmamalı`);
    }

    const gozlukMetin = c.metin("yeni gozluk aldi.", { esnek: true });
    const gozlukParca = gozlukMetin.cumleler[0].parcalar.find((p) => p.metin === "gozluk");
    const beklenenGozlukKok = profil.ad === "slim" ? "göz" : "gözlük";
    assert.equal(gozlukParca.secim.govde, "gözlük");
    assert.equal(gozlukParca.secim.kok, beklenenGozlukKok);
    assert.deepEqual(c.kokler("yeni gozluk aldi.", { esnek: true }), [
      "yeni",
      beklenenGozlukKok,
      "al",
    ]);
    assert.deepEqual(c.stems("yeni gozluk aldi.", { flexible: true }), ["yeni", "gözlük", "al"]);
  });

  test(`${etiket} kok() tek terimli arama kökü, aramaTerimleri() TF korunumu ve MiniSearch BM25 simülasyonu`, async () => {
    const c = await yukle(wasmYolu);

    assert.equal(c.kok("kitaplarımızdan"), "kitap");
    assert.equal(c.kok("Dockerdan"), "docker");
    assert.equal(c.kok("claude"), "claude");
    assert.equal(c.kok("1923'te"), "1923");
    assert.equal(c.kok("isiktan", { esnek: true }), "ışık");
    assert.equal(c.kok("gonlumuzden", { esnek: true }), "gönül");
    assert.equal(c.kok("..."), null);
    assert.equal(c.kok(""), null);
    assert.equal(c.kok("   "), null);
    assert.equal(c.kok("https://ornek.tr"), null);
    assert.equal(c.kok("iletisim@ornek.tr", { esnek: true }), null);

    const tekrarliMetin = "Kitap aldı, kitabı okudu.";
    assert.deepEqual(c.aramaTerimleri(tekrarliMetin), ["kitap", "al", "kitap", "oku"]);
    assert.deepEqual(c.kokler(tekrarliMetin), ["kitap", "al", "oku"]);

    const beklenenGozlukKok = profil.ad === "slim" ? "göz" : "gözlük";
    assert.deepEqual(c.aramaTerimleri("yeni gozluk aldi.", { esnek: true }), [
      "yeni",
      beklenenGozlukKok,
      "al",
    ]);
    assert.deepEqual(c.searchStems("yeni gozluk aldi.", { flexible: true }), [
      "yeni",
      "gözlük",
      "al",
    ]);
    assert.deepEqual(
      c.aramaTerimleri("Dockerdan 2 konteyner, Docker'dan 1 imaj https://ornek.tr..."),
      ["docker", "2", "konteyner", "docker", "1", "imaj"]
    );
    assert.deepEqual(c.aramaTerimleri("..."), []);
    assert.deepEqual(c.aramaTerimleri(""), []);

    function miniAramaKur({ tokenize, processTerm }) {
      const belgeler = new Map();
      const belgeSikligi = new Map();
      let toplamUzunluk = 0;

      function terimleriCikar(metin, secenekler = {}) {
        const etkinTokenize = secenekler.tokenize || tokenize || ((m) => m.split(/\s+/).filter(Boolean));
        const etkinProcess = secenekler.processTerm !== undefined ? secenekler.processTerm : processTerm;
        const ham = etkinTokenize(metin);
        if (!etkinProcess) return ham;
        const islenmis = [];
        for (const t of ham) {
          const sonuc = etkinProcess(t);
          if (sonuc) islenmis.push(sonuc);
        }
        return islenmis;
      }

      return {
        ekleAll(liste) {
          for (const belge of liste) {
            const terimler = terimleriCikar(belge.icerik);
            const tf = new Map();
            for (const t of terimler) tf.set(t, (tf.get(t) || 0) + 1);
            belgeler.set(belge.kimlik, { belge, tf, uzunluk: terimler.length });
            toplamUzunluk += terimler.length;
            for (const t of tf.keys()) belgeSikligi.set(t, (belgeSikligi.get(t) || 0) + 1);
          }
        },
        ara(sorgu, aramaSecenekleri = {}) {
          const sorguTerimleri = terimleriCikar(sorgu, aramaSecenekleri);
          if (sorguTerimleri.length === 0) return [];
          const n = belgeler.size;
          const ortUzunluk = toplamUzunluk / Math.max(1, n);
          const k1 = 1.2;
          const b = 0.75;
          const sonuclar = [];
          for (const [kimlik, kayit] of belgeler.entries()) {
            let puan = 0;
            for (const t of sorguTerimleri) {
              const f = kayit.tf.get(t) || 0;
              if (f === 0) continue;
              const df = belgeSikligi.get(t) || 0;
              const idf = Math.log(1 + (n - df + 0.5) / (df + 0.5));
              puan += (idf * f * (k1 + 1)) / (f + k1 * (1 - b + (b * kayit.uzunluk) / ortUzunluk));
            }
            if (puan > 0) sonuclar.push({ kimlik, puan });
          }
          return sonuclar.sort((a, d) => d.puan - a.puan);
        },
      };
    }

    const ornekBelgeler = [
      { kimlik: 1, icerik: "Kitap aldı, kitabı okudu ve kitapları rafa dizdi." },
      { kimlik: 2, icerik: "Kitap kulübünde çay içildi ve uzun sohbet edildi." },
      { kimlik: 3, icerik: "Yeni gözlüklerini masanın üstüne bıraktı." },
      { kimlik: 4, icerik: "Dockerdan konteyner imajı indirdik, ışıkları kapattık." },
    ];

    const baglamsalMotor = miniAramaKur({
      tokenize: (metin) => c.aramaTerimleri(metin),
    });
    baglamsalMotor.ekleAll(ornekBelgeler);

    const kitapSonuc = baglamsalMotor.ara("kitaplarimizdan", {
      tokenize: (sorgu) => c.aramaTerimleri(sorgu, { esnek: true }),
    });
    assert.equal(kitapSonuc.length, 2);
    assert.equal(kitapSonuc[0].kimlik, 1, "TF korunduğu için 3 kez 'kitap' geçen belge üstte olmalı");
    assert.ok(kitapSonuc[0].puan > kitapSonuc[1].puan);

    const gozlukSonuc = baglamsalMotor.ara("yeni gozluk", {
      tokenize: (sorgu) => c.aramaTerimleri(sorgu, { esnek: true }),
    });
    assert.equal(gozlukSonuc[0].kimlik, 3);

    const dockerSonuc = baglamsalMotor.ara("docker isiktan", {
      tokenize: (sorgu) => c.aramaTerimleri(sorgu, { esnek: true }),
    });
    assert.equal(dockerSonuc[0].kimlik, 4);

    assert.deepEqual(
      baglamsalMotor.ara("...", { tokenize: (sorgu) => c.aramaTerimleri(sorgu, { esnek: true }) }),
      []
    );

    const tekTerimMotor = miniAramaKur({
      processTerm: (terim) => c.kok(terim),
    });
    tekTerimMotor.ekleAll(ornekBelgeler);

    const tekTerimKitap = tekTerimMotor.ara("kitaplarimizdan", {
      processTerm: (terim) => c.kok(terim, { esnek: true }),
    });
    assert.equal(tekTerimKitap[0].kimlik, 1);
    assert.ok(tekTerimKitap[0].puan > tekTerimKitap[1].puan);

    const tekTerimIsik = tekTerimMotor.ara("isiktan ...", {
      processTerm: (terim) => c.kok(terim, { esnek: true }),
    });
    assert.equal(tekTerimIsik.length, 1);
    assert.equal(tekTerimIsik[0].kimlik, 4);
  });

  test(`${etiket} İngilizce birincil API (Analyzer, load, stem, searchStems) ve yapım-koruyan gövde (govde)`, async () => {
    assert.equal(Analyzer, Cozumleyici);
    assert.equal(load, yukle);

    const analyzer = await load(wasmYolu, { dictionary: "Labra [P:Prop]\nlogla [P:Verb]" });
    const tabanSayi = analyzer.resetDictionary();
    assert.equal(analyzer.rootCount, tabanSayi);
    assert.equal(analyzer.addDictionary("Labra [P:Prop]"), 1);
    assert.equal(analyzer.rootCount, tabanSayi + 1);
    assert.equal(analyzer.resetDictionary(), tabanSayi);

    const adaylar = analyzer.analyze("kulaklığım");
    const kulaklik = adaylar.find((a) => a.root === "kulak" && a.morphemes.some((m) => m.id === "P1sg"));
    assert.ok(kulaklik);
    assert.equal(kulaklik.stem, "kulaklık");
    assert.equal(kulaklik.govde, "kulaklık");
    assert.equal(kulaklik.pos, "Noun");
    assert.equal(kulaklik.derivedPos, "Noun");
    assert.equal(kulaklik.tur, "Isim");
    assert.equal(kulaklik.son_tur, "Isim");
    assert.equal(kulaklik.segmentation, "kulak+lığ+ım");
    assert.equal(kulaklik.morphemes[0].surface, "lığ");
    const rawKulaklik = JSON.parse(JSON.stringify(kulaklik));
    assert.equal(rawKulaklik.stem, "kulaklık");
    assert.equal(rawKulaklik.pos, "Noun");
    assert.equal(rawKulaklik.derivedPos, "Noun");
    assert.equal(rawKulaklik.govde, undefined);
    assert.equal(kulaklik.udFeats.Case, "Nom");
    assert.equal(kulaklik.udFeats["Person[psor]"], "1");
    assert.ok(kulaklik.udFeatsStr.includes("Person[psor]=1"));

    assert.equal(analyzer.root("başkanlıktan"), "başkan");
    assert.equal(analyzer.stem("başkanlıktan"), "başkanlık");
    assert.equal(analyzer.govde("başkanlıktan"), "başkanlık");
    assert.equal(analyzer.stem("okuyucular"), "okuyucu");
    assert.equal(analyzer.stem("önemlidir"), "önemli");
    assert.equal(analyzer.stem("temizleşti"), "temizleş");
    assert.equal(analyzer.stem("kitaplarımızdan"), "kitap");
    assert.equal(analyzer.stem("baskanligin", { flexible: true }), "başkanlık");
    assert.equal(analyzer.govde("gozlugum", { esnek: true }), "gözlük");
    assert.equal(analyzer.stem("Turkiye'den", true), "türkiye");
    assert.equal(analyzer.stem("Istanbul'dan", { flexible: true }), "istanbul");
    assert.equal(analyzer.stem("..."), null);

    const metinSonucu = analyzer.analyzeText("1. Dünya Savaşı sonrasında kulaklığımı başkanlıktan aldım.");
    assert.equal(metinSonucu.sentences.length, 1);
    const ilkToken = metinSonucu.sentences[0].tokens[0];
    assert.equal(ilkToken.text, "1.");
    assert.equal(ilkToken.kind, "number");
    assert.equal(ilkToken.tur, "sayi");
    const kulakToken = metinSonucu.sentences[0].tokens.find((t) => t.text === "kulaklığımı");
    assert.equal(kulakToken.selection.root, "kulak");
    assert.equal(kulakToken.selection.stem, "kulaklık");

    assert.deepEqual(analyzer.searchRoots("Yeni kulaklıklar başkanlıktan geldi."), [
      "yeni",
      "kulak",
      "başkan",
      "gel",
    ]);
    assert.deepEqual(analyzer.searchStems("Yeni kulaklıklar başkanlıktan geldi."), [
      "yeni",
      "kulaklık",
      "başkanlık",
      "gel",
    ]);
    assert.deepEqual(
      analyzer.aramaGovdeleri("yeni kulakliklar baskanliktan geldi.", { esnek: true }),
      ["yeni", "kulaklık", "başkanlık", "gel"]
    );
    assert.deepEqual(
      analyzer.stems("Yeni kulaklıklar ve kulaklığım.", { mode: "selective" }),
      ["yeni", "kulaklık", "ve"]
    );
    assert.ok(
      analyzer.govdeler("Başkanlık açıklama yaptı.", { kip: "tum_govdeler" }).includes("başkanlık")
    );
  });

  test(`${etiket} v0.3 WASM features (generate, attach, restoreDiacritics, syllabify, splitCompound, udFeats, ABI error safety)`, async () => {
    const analyzer = await load(wasmYolu);

    const kitap = analyzer.analyze("kitaplarımızdan")[0];
    assert.deepEqual(kitap.udFeats, {
      Case: "Abl",
      Number: "Plur",
      "Number[psor]": "Plur",
      Person: "3",
      "Person[psor]": "1",
    });
    assert.equal(
      kitap.udFeatsStr,
      "Case=Abl|Number=Plur|Number[psor]=Plur|Person=3|Person[psor]=1"
    );
    const onemli = analyzer.analyze("önemli").find((a) => a.root === "önem");
    assert.equal(onemli.pos, "Noun");
    assert.equal(onemli.derivedPos, "Adjective");
    assert.deepEqual(onemli.udFeats, {});
    assert.equal(onemli.udFeatsStr, "_");

    assert.deepEqual(analyzer.generate("kitap", "Noun", ["A3pl", "P1pl", "Abl"]), [
      "kitaplarımızdan",
    ]);
    assert.deepEqual(analyzer.generate("git", "Verb", ["Prog1", "A1sg"]), ["gidiyorum"]);
    assert.deepEqual(analyzer.generate("ben", "Pronoun", ["Dat"]), ["bana"]);
    assert.deepEqual(analyzer.uret("oku", "Fiil", ["Fut", "A1sg"]), ["okuyacağım"]);
    assert.throws(() => analyzer.generate("olmayankokxyz", "Noun", ["Loc"]), /unknown root/i);
    assert.throws(() => analyzer.generate("kitap", "Noun", ["Prog1"]), /invalid morpheme sequence/i);

    assert.equal(analyzer.attach("1923", "Loc"), "1923'te");
    assert.equal(analyzer.attach("TBMM", "Dat"), "TBMM'ye");
    assert.equal(analyzer.attach("Tokat", "a", { pos: "ProperNoun" }), "Tokat'a");
    assert.equal(analyzer.attach("saat", "da"), "saatte");
    assert.equal(analyzer.attach("ev", "da", { apostrophe: "always" }), "ev'de");
    assert.equal(analyzer.attach("Ankara", "da", { apostrophe: "never" }), "Ankarada");
    assert.equal(analyzer.ekle("kitap", ["A3pl", "P1pl", "Abl"]), "kitaplarımızdan");
    assert.throws(() => analyzer.attach("ev", "BogusSuffix"), /invalid morpheme/i);

    assert.equal(
      analyzer.restoreDiacritics("Ogrencilerimiz sirketin e-postasina kisa yanit yazdi."),
      "Öğrencilerimiz şirketin e-postasına kısa yanıt yazdı."
    );
    assert.equal(analyzer.turkcelestir("yeni gozluk aldi."), "yeni gözlük aldı.");
    assert.equal(analyzer.diyakritikOnar(""), "");

    assert.deepEqual(analyzer.syllabify("kitaplarımızdan"), [
      "ki",
      "tap",
      "la",
      "rı",
      "mız",
      "dan",
    ]);
    assert.deepEqual(analyzer.hecele("elektrik"), ["e", "lek", "trik"]);
    assert.equal(analyzer.syllabify("tren", { strict: true }), null);
    assert.deepEqual(analyzer.syllabify("kitap", { strict: true }), ["ki", "tap"]);

    assert.deepEqual(analyzer.splitCompound("zeytinyağından"), ["zeytin", "yağ"]);
    assert.deepEqual(analyzer.bilesikAyir("ayakkabı"), ["ayak", "kap"]);
    assert.equal(analyzer.splitCompound("kitap"), null);

    const beforeCount = analyzer.rootCount;
    assert.throws(() => analyzer.addDictionary("[P:Prop]"), /invalid dictionary line/i);
    assert.equal(analyzer.rootCount, beforeCount);

    const { instance } = await WebAssembly.instantiate(fs.readFileSync(wasmYolu), {});
    const exp = instance.exports;
    exp.kokek_init();
    const outPtr = exp.kokek_analyze(0, 5) >>> 0;
    const outLen = exp.kokek_result_len() >>> 0;
    assert.equal(exp.kokek_last_error_code() >>> 0, 1);
    const errPtr = exp.kokek_last_error_ptr() >>> 0;
    const errLen = exp.kokek_last_error_len() >>> 0;
    assert.ok(errLen > 0);
    const errText = new TextDecoder().decode(new Uint8Array(exp.memory.buffer, errPtr, errLen));
    assert.match(errText, /null/i);
    const fallbackJson = new TextDecoder().decode(new Uint8Array(exp.memory.buffer, outPtr, outLen));
    assert.equal(fallbackJson, "[]");
  });

  test(`${etiket} Informal kipi (analyze, analyzeInformal, analyzeText, root, stem, search*, roots, stems ve seçenek doğrulaması)`, async () => {
    const analyzer = await load(wasmYolu);

    // Tekil kelime çözümleme ve katı/esnek yalıtımı
    assert.deepEqual(analyzer.analyze("yapcam"), []);
    assert.deepEqual(analyzer.analyze("geliyom", { mode: "flexible" }), []);
    assert.ok(!analyzer.analyze("gidicem").some((a) => a.root === "git" && a.pos === "Verb"));
    assert.ok(!analyzer.analyze("slm").some((a) => a.root === "selam"));
    assert.ok(analyzer.analyze("gidicem", { mode: "informal" }).some((a) => a.root === "git" && a.pos === "Verb"));
    assert.ok(analyzer.cozumle("geliyom", { gunluk: true }).some((a) => a.root === "gel" && a.pos === "Verb"));
    assert.ok(analyzer.analyzeInformal("çooook").some((a) => a.root === "çok"));
    assert.ok(analyzer.cozumleGunluk("herşey").some((a) => a.root === "şey"));
    assert.ok(analyzer.analyze("slm", { informal: true }).some((a) => a.root === "selam"));
    assert.ok(analyzer.analyze("gidicem", { analysisMode: "informal" }).some((a) => a.root === "git"));

    // Resmi eşsesli koruması ve sosyal medya korunan belirteçleri
    assert.ok(analyzer.analyzeInformal("kitap").some((a) => a.root === "kitap" && a.pos === "Noun"));
    assert.ok(analyzer.analyzeInformal("giderim").some((a) => a.root === "git" && a.pos === "Verb"));
    assert.deepEqual(analyzer.analyzeInformal("#gidicem"), []);
    assert.deepEqual(analyzer.analyzeInformal("@kullanici"), []);
    assert.equal(analyzer.root("#gidicem", { mode: "informal" }), null);
    assert.equal(analyzer.stem("@kullanici", { mode: "informal" }), null);

    // Tek terimli root/stem + Türkçe takma adları
    assert.equal(analyzer.root("gidicem", { mode: "informal" }), "git");
    assert.equal(analyzer.kok("geliyom", { gunluk: true }), "gel");
    assert.equal(analyzer.stem("çooook", { informal: true }), "çok");
    assert.equal(analyzer.govde("slm", { analysisMode: "informal" }), "selam");
    assert.equal(analyzer.root("kitap", { mode: "informal" }), "kitap");
    assert.equal(analyzer.stem("giderim", { mode: "informal" }), "git");

    // Toplu kelime & metin çözümleme
    const batch = analyzer.analyzeBatch(["gidicem", "geliyom", "#gidicem"], { mode: "informal" });
    assert.equal(batch.length, 3);
    assert.ok(batch[0].some((a) => a.root === "git"));
    assert.ok(batch[1].some((a) => a.root === "gel"));
    assert.deepEqual(batch[2], []);

    const sosyalMetin = "Slm herşey çooook güzel gidicem #gidicem @kullanici!";
    const metinSonuc = analyzer.analyzeText(sosyalMetin, { mode: "informal" });
    assert.equal(metinSonuc.sentences.length, 1);
    const parcalar = Object.fromEntries(metinSonuc.sentences[0].tokens.map((t) => [t.text, t]));
    for (const tok of metinSonuc.sentences[0].tokens) {
      assert.equal(sosyalMetin.slice(tok.start, tok.end), tok.text);
    }
    assert.equal(parcalar["Slm"].selection.root, "selam");
    assert.equal(parcalar["herşey"].selection.root, "şey");
    assert.equal(parcalar["çooook"].selection.root, "çok");
    assert.equal(parcalar["gidicem"].selection.root, "git");
    assert.equal(parcalar["#gidicem"].kind, "address");
    assert.equal(parcalar["#gidicem"].selection, null);
    assert.equal(parcalar["@kullanici"].kind, "address");
    assert.equal(parcalar["@kullanici"].selection, null);

    const metinToplu = analyzer.analyzeTextBatch(["Slm geliyom.", "Çooook güzel!"], { informal: true });
    assert.equal(metinToplu[0].sentences[0].tokens[1].selection.root, "gel");
    assert.equal(metinToplu[1].sentences[0].tokens[0].selection.root, "çok");

    // searchRoots / searchStems / roots / stems (mevcut mode="selective"|"all_roots"|"all_stems" kırılmadan)
    assert.deepEqual(analyzer.searchRoots("Slm geliyom çooook!", { mode: "informal" }), [
      "selam",
      "gel",
      "çok",
    ]);
    assert.deepEqual(analyzer.searchStems("Slm geliyom çooook!", { gunluk: true }), [
      "selam",
      "gel",
      "çok",
    ]);
    assert.deepEqual(
      analyzer.roots("Slm geliyom geliyom!", { mode: "selective", analysisMode: "informal" }),
      ["selam", "gel"]
    );
    assert.deepEqual(analyzer.kokler("Slm geliyom!", { kip: "secimli", gunluk: true }), [
      "selam",
      "gel",
    ]);
    assert.deepEqual(analyzer.roots("Slm geliyom!", "selective", { mode: "informal" }), [
      "selam",
      "gel",
    ]);
    assert.ok(
      analyzer
        .roots("Slm gidicem!", { mode: "all_roots", informal: true })
        .includes("git")
    );
    assert.deepEqual(
      analyzer.stems("Slm geliyom!", { mode: "selective", analysisMode: "informal" }),
      ["selam", "gel"]
    );
    assert.ok(
      analyzer
        .stems("Slm gidicem!", { mode: "all_stems", informal: true })
        .includes("git")
    );

    // Çelişkili ve geçersiz seçenekler RangeError atmalı
    for (const kotuSecenek of [
      { mode: "bogus" },
      { analysisMode: "bogus" },
      { flexible: true, mode: "strict" },
      { flexible: true, mode: "informal" },
      { flexible: false, mode: "flexible" },
      { informal: true, mode: "strict" },
      { informal: true, mode: "flexible" },
      { informal: false, mode: "informal" },
      { flexible: true, informal: true },
      { esnek: true, gunluk: true },
      { flexible: true, esnek: false },
      { informal: true, gunluk: false },
      { mode: "strict", analysisMode: "informal" },
    ]) {
      assert.throws(() => analyzer.analyze("kitap", kotuSecenek), RangeError);
      assert.throws(() => analyzer.analyzeText("kitap", kotuSecenek), RangeError);
      assert.throws(() => analyzer.root("kitap", kotuSecenek), RangeError);
      assert.throws(() => analyzer.stem("kitap", kotuSecenek), RangeError);
    }
    assert.throws(
      () => analyzer.roots("kitap", { mode: "selective", analysisMode: "bogus" }),
      RangeError
    );
    assert.throws(
      () => analyzer.roots("kitap", { mode: "selective", flexible: true, informal: true }),
      RangeError
    );
    assert.throws(
      () => analyzer.stems("kitap", { mode: "all_stems", analysisMode: "bogus" }),
      RangeError
    );
  });

  test(`${etiket} suggest() / oner() yazım önerisi, özel sözlük ve kokek_suggest ABI hata güvenliği`, async () => {
    const analyzer = await load(wasmYolu);

    // Geçerli kelime hızlı yolu (distance === 0) ve Türkçe non-enumerable getter'lar
    const gecerli = analyzer.suggest("kitap");
    assert.equal(gecerli.length, 1);
    assert.equal(gecerli[0].word, "kitap");
    assert.equal(gecerli[0].distance, 0);
    assert.equal(gecerli[0].kelime, "kitap");
    assert.equal(gecerli[0].mesafe, 0);
    const hamJson = JSON.parse(JSON.stringify(gecerli[0]));
    assert.deepEqual(hamJson, { word: "kitap", distance: 0 });
    assert.equal(hamJson.kelime, undefined);
    assert.equal(hamJson.mesafe, undefined);

    // Yazım hatası kategorileri
    const ktiap = analyzer.suggest("ktiap");
    assert.equal(ktiap[0].word, "kitap");
    assert.ok(ktiap[0].distance > 0 && ktiap[0].distance <= 1.0);

    const gozlugum = analyzer.oner("gozlugum");
    assert.equal(gozlugum[0].kelime, "gözlüğüm");
    assert.ok(gozlugum[0].mesafe > 0 && gozlugum[0].mesafe <= 0.75);

    assert.equal(analyzer.suggest("türkiyr")[0].word, "türkiye");
    assert.equal(analyzer.suggest("Kitablar")[0].word, "Kitaplar");
    const ank = analyzer.suggest("Ankra'dan", 5);
    assert.ok(
      ank.slice(0, 2).some((s) => s.word === "Ankara'dan"),
      `Ankra'dan ilk-2 içinde Ankara'dan olmalı: ${JSON.stringify(ank)}`
    );
    assert.equal(analyzer.suggest("1923'ta")[0].word, "1923'te");

    // Sınır ve özel sözlük durumları
    assert.deepEqual(analyzer.suggest("ktiap", 0), []);
    assert.deepEqual(analyzer.oner("kitap", 0), []);
    assert.ok(analyzer.suggest("ktiap", 2).length <= 2);
    assert.deepEqual(analyzer.suggest(""), []);
    assert.deepEqual(analyzer.suggest("..."), []);
    assert.throws(() => analyzer.suggest("ktiap", -1), RangeError);
    assert.throws(() => analyzer.suggest("ktiap", 1.5), RangeError);
    assert.throws(() => analyzer.suggest("ktiap", NaN), RangeError);

    analyzer.addDictionary("Togg [P:Prop]\nfintek");
    try {
      assert.equal(analyzer.suggest("Togg")[0].distance, 0);
      assert.equal(analyzer.suggest("Toggg")[0].word, "Togg");
      assert.equal(analyzer.suggest("fintke")[0].word, "fintek");
      assert.equal(analyzer.suggest("finteklrden")[0].word, "finteklerden");
    } finally {
      analyzer.resetDictionary();
    }

    // Ham C ABI `kokek_suggest` + `kokek_*_informal` hata güvenliği (null ptr + geçersiz max_results)
    const { instance } = await WebAssembly.instantiate(fs.readFileSync(wasmYolu), {});
    const exp = instance.exports;
    exp.kokek_init();

    for (const [fnName, expectedFallback] of [
      ["kokek_analyze_informal", "[]"],
      ["kokek_analyze_text_informal", '{"sentences":[]}'],
      ["kokek_root_informal", ""],
      ["kokek_stem_informal", ""],
      ["kokek_suggest", "[]"],
    ]) {
      const nullPtr = exp[fnName](0, 5) >>> 0;
      const nullLen = exp.kokek_result_len() >>> 0;
      assert.equal(exp.kokek_last_error_code() >>> 0, 1, `${fnName} null ptr -> ERR_NULL_POINTER`);
      assert.equal(
        new TextDecoder().decode(new Uint8Array(exp.memory.buffer, nullPtr, nullLen)),
        expectedFallback
      );
    }

    const badPayload = new TextEncoder().encode("ktiap\0notanumber");
    const inPtr = exp.kokek_alloc(badPayload.length) >>> 0;
    new Uint8Array(exp.memory.buffer, inPtr, badPayload.length).set(badPayload);
    const badOutPtr = exp.kokek_suggest(inPtr, badPayload.length) >>> 0;
    const badOutLen = exp.kokek_result_len() >>> 0;
    exp.kokek_free(inPtr, badPayload.length);
    assert.equal(exp.kokek_last_error_code() >>> 0, 4);
    assert.equal(
      new TextDecoder().decode(new Uint8Array(exp.memory.buffer, badOutPtr, badOutLen)),
      "[]"
    );
    const errPtr = exp.kokek_last_error_ptr() >>> 0;
    const errLen = exp.kokek_last_error_len() >>> 0;
    const errMsg = new TextDecoder().decode(new Uint8Array(exp.memory.buffer, errPtr, errLen));
    assert.match(errMsg, /max_results/i);
  });

  test(`${etiket} v0.4 formatAnalysis, toConllu, OpenAI çoklu telaffuz ve UTF-8/hata sınırları`, async () => {
    const analyzer = await load(wasmYolu);

    // formatAnalysis: varsayılan (zemberek) + tüm 8 biçim
    const zemberek = analyzer.formatAnalysis("kitaplarımızdan");
    assert.ok(
      zemberek.includes("[kitap:Noun] kitap:Noun+lar:A3pl+ımız:P1pl+dan:Abl"),
      `zemberek bekleneni içermeli: ${JSON.stringify(zemberek)}`
    );
    assert.deepEqual(analyzer.formatAnalysis("kitaplarımızdan", "zemberek"), zemberek);

    assert.ok(analyzer.formatAnalysis("kitaplarımızdan", "oflazer").includes("kitap+Noun+A3pl+P1pl+Abl"));
    assert.ok(analyzer.formatAnalysis("kitaplarımızdan", "oflazer94").includes("kitap+Noun+A3pl+P1pl+Abl"));
    assert.ok(analyzer.formatAnalysis("kitaplarımızdan", "oflazer-sak").includes("kitap+Noun+A3pl+P1pl+Abl"));
    assert.ok(
      analyzer.formatAnalysis("kitaplarımızdan", "oflazer-starlang").includes("kitap+NOUN+A3PL+P1PL+ABL")
    );
    assert.ok(analyzer.formatAnalysis("kitaplarımızdan", "apertium").includes("kitap<n><pl><px1pl><abl>"));
    assert.ok(
      analyzer.formatAnalysis("kitaplarımızdan", "unimorph").includes("kitap\tkitaplarımızdan\tN;ABL;PL;PSS1P")
    );
    assert.ok(
      analyzer
        .formatAnalysis("kitaplarımızdan", "leipzig")
        .includes("kitap-lar-ımız-dan\tkitap-PL-POSS.1PL-ABL")
    );

    // Oflazer lehçe farkı: gelmeyecekmiş (METU/94 ^DB+Verb+Zero vs Sak/Starlang düz)
    assert.ok(
      analyzer.formatAnalysis("gelmeyecekmiş", "oflazer").includes("gel+Verb+Neg+Fut^DB+Verb+Zero+Narr+A3sg")
    );
    assert.ok(
      analyzer.formatAnalysis("gelmeyecekmiş", "oflazer-sak").includes("gel+Verb+Neg+Fut+Narr+A3sg")
    );

    // 2026 KKL2 çoklu telaffuz + LocaleEn (OpenAI: opınayi / opıneyay) hem full hem slim'de
    const openaiNin = analyzer.formatAnalysis("OpenAI'nin", "zemberek");
    assert.ok(
      openaiNin.length > 0 && openaiNin.some((s) => /OpenAI:Noun,Prop/i.test(s) || /openai/i.test(s)),
      `OpenAI'nin çözümlenmeli: ${JSON.stringify(openaiNin)}`
    );
    const openaiIn = analyzer.formatAnalysis("OpenAI'ın", "zemberek");
    assert.ok(
      openaiIn.length > 0 && openaiIn.some((s) => /openai/i.test(s)),
      `OpenAI'ın çözümlenmeli: ${JSON.stringify(openaiIn)}`
    );

    // AnalysisMode desteği: flexible ve informal
    assert.ok(
      analyzer.formatAnalysis("gonlumuzden", "oflazer", "flexible").includes("gönül+Noun+A3sg+P1pl+Abl")
    );
    assert.ok(
      analyzer.formatAnalysis("gidicem", "oflazer", "informal").some((s) => s.startsWith("git+Verb"))
    );

    // Boş ve çözümlenemeyen girdiler
    assert.deepEqual(analyzer.formatAnalysis("", "oflazer"), []);
    assert.deepEqual(analyzer.formatAnalysis("   ", "oflazer"), []);
    assert.deepEqual(analyzer.formatAnalysis("qwrtzxyz", "oflazer"), []);

    // toConllu: varsayılan (copula-and-ki), copula-only, none
    const conlluDefault = analyzer.toConllu("Evdeki kitaplar.");
    const conlluBoth = analyzer.toConllu("Evdeki kitaplar.", "copula-and-ki");
    assert.equal(conlluDefault, conlluBoth);
    assert.ok(conlluBoth.includes("# sent_id = 1\n"), conlluBoth);
    assert.ok(conlluBoth.includes("# text = Evdeki kitaplar.\n"), conlluBoth);
    assert.ok(conlluBoth.includes("1-2\tEvdeki\t_\t_\t_\t_\t_\t_\t_\t_\n"), conlluBoth);
    assert.ok(conlluBoth.includes("1\tEvde\tev\tNOUN\t"), conlluBoth);
    assert.ok(conlluBoth.includes("2\tki\tki\tPART\t"), conlluBoth);

    const conlluCopOnly = analyzer.toConllu("Evdeki kitaplar.", "copula-only");
    assert.ok(!conlluCopOnly.includes("1-2\tEvdeki"), conlluCopOnly);
    assert.ok(conlluCopOnly.includes("1\tEvdeki\t"), conlluCopOnly);

    const conlluVerbCop = analyzer.toConllu("Başlıyorlarmış.", "copula-only");
    assert.ok(conlluVerbCop.includes("1-2\tBaşlıyorlarmış\t"), conlluVerbCop);
    const conlluNone = analyzer.toConllu("Başlıyorlarmış.", "none");
    assert.ok(!conlluNone.includes("1-2\t"), conlluNone);

    // toConllu flexible & informal kipleri
    const conlluFlex = analyzer.toConllu("Ogrencilerimiz okudu.", "copula-and-ki", "flexible");
    assert.ok(conlluFlex.includes("\töğrenci\t"), conlluFlex);
    const conlluInf = analyzer.toConllu("Slm gidicem!", "none", "informal");
    assert.ok(conlluInf.includes("\tselam\t") && conlluInf.includes("\tgit\t"), conlluInf);

    // Boş, noktalama ve çok baytlı Türkçe UTF-8 + emoji sınır durumları
    assert.equal(analyzer.toConllu(""), "");
    assert.equal(analyzer.toConllu("   "), "");
    const puncConllu = analyzer.toConllu("...");
    assert.ok(puncConllu.includes("PUNCT"), puncConllu);
    const utf8Conllu = analyzer.toConllu("İğne ğüşöçıİ 🚀.");
    const dataRows = utf8Conllu.split("\n").filter((l) => l && !l.startsWith("#"));
    assert.ok(dataRows.length >= 3, utf8Conllu);
    for (const row of dataRows) {
      assert.equal(row.split("\t").length, 10, `CoNLL-U satırı 10 sütun olmalı: ${row}`);
    }

    // Geçersiz biçim / mwt / kip hata doğrulaması (Review Focus #5)
    assert.throws(() => analyzer.formatAnalysis("kitap", "bogus"), /style/i);
    assert.throws(() => analyzer.formatAnalysis("kitap", ""), /style/i);
    assert.throws(() => analyzer.formatAnalysis("kitap", "oflazer", "bogus"), /mode/i);
    assert.throws(() => analyzer.toConllu("Evdeki kitaplar.", "bogus"), /mwt/i);
    assert.throws(() => analyzer.toConllu("Evdeki kitaplar.", ""), /mwt/i);
    assert.throws(() => analyzer.toConllu("Evdeki kitaplar.", "none", "bogus"), /mode/i);

    // Ham C ABI null-pointer hata güvenliği (`kokek_format_analysis`, `kokek_to_conllu`)
    const { instance } = await WebAssembly.instantiate(fs.readFileSync(wasmYolu), {});
    const exp = instance.exports;
    exp.kokek_init();
    for (const [fnName, expectedFallback] of [
      ["kokek_format_analysis", "[]"],
      ["kokek_to_conllu", ""],
    ]) {
      const nullPtr = exp[fnName](0, 5) >>> 0;
      const nullLen = exp.kokek_result_len() >>> 0;
      assert.equal(exp.kokek_last_error_code() >>> 0, 1, `${fnName} null ptr -> ERR_NULL_POINTER`);
      assert.equal(
        new TextDecoder().decode(new Uint8Array(exp.memory.buffer, nullPtr, nullLen)),
        expectedFallback
      );
    }
  });
}

test("[full + slim] norm-engine tembel yükleme, slim/yüksüz hata koruması, 5 yöntem, UTF-8 bayt ofsetleri ve < 40 MiB bellek", async () => {
  // 1. Slim profilde normalleştirici yoktur: isNormalizerLoaded() === false, tüm çağrılar tipli Error fırlatır.
  const slim = await Analyzer.load(slimWasmYolu);
  assert.equal(slim.isNormalizerLoaded(), false);
  await assert.rejects(() => slim.loadNormalizer(normModelYolu), (err) => {
    assert.ok(err instanceof Error);
    assert.ok(err instanceof NormalizerError);
    assert.equal(err.code, "NORM_UNAVAILABLE");
    return true;
  });
  for (const call of [
    () => slim.deasciify("iyi aksamlar"),
    () => slim.normalize("iyi aksamlar"),
    () => slim.normalizeDetailed("iyi aksamlar"),
    () => slim.checkSpelling("kitap"),
    () => slim.suggestInContext(["yeni", "ktiap"], 1),
  ]) {
    assert.throws(call, (err) => {
      assert.ok(err instanceof Error);
      assert.ok(err instanceof NormalizerError);
      assert.equal(err.code, "NORM_UNAVAILABLE");
      return true;
    });
  }
  // Mevcut kokek-core yöntemleri slim'de dokunulmamış biçimde çalışır.
  assert.equal(slim.restoreDiacritics("Ogrencilerimiz isikta okudu."), "Öğrencilerimiz ışıkta okudu.");
  assert.equal(slim.turkcelestir("Ogrencilerimiz isikta okudu."), "Öğrencilerimiz ışıkta okudu.");
  assert.equal(slim.suggest("ktiap")[0].word, "kitap");

  // 2. Full profilde model yüklenmeden önce tüm norm yöntemleri tipli Error (NORM_NOT_LOADED) fırlatır.
  const full = await Analyzer.load(fullWasmYolu);
  assert.equal(full.isNormalizerLoaded(), false);
  for (const call of [
    () => full.deasciify("iyi aksamlar"),
    () => full.normalize("iyi aksamlar"),
    () => full.normalizeDetailed("iyi aksamlar"),
    () => full.checkSpelling("kitap"),
    () => full.suggestInContext(["yeni", "ktiap"], 1),
  ]) {
    assert.throws(call, (err) => {
      assert.ok(err instanceof Error);
      assert.ok(err instanceof NormalizerError);
      assert.equal(err.code, "NORM_NOT_LOADED");
      return true;
    });
  }
  // Mevcut kokek-core yöntemleri model yüklenmeden de çalışır.
  assert.equal(full.restoreDiacritics("Ogrencilerimiz isikta okudu."), "Öğrencilerimiz ışıkta okudu.");
  assert.equal(full.suggest("ktiap")[0].word, "kitap");

  // 3. Varsayılan yoldan tembel yükleme (./norm.kkn1)
  await full.loadNormalizer();
  assert.equal(full.isNormalizerLoaded(), true);

  // 3a. deasciify
  assert.equal(
    full.deasciify("Ogrencilerimiz sirketin e-postasina kisa yanit yazdi."),
    "Öğrencilerimiz şirketin e-postasına kısa yanıt yazdı."
  );
  assert.equal(full.deasciify("ruzgar", { circumflex: "preserve" }), "rüzgar");
  assert.equal(full.deasciify("ruzgar", { circumflex: "restore" }), "rüzgâr");
  assert.equal(full.deasciify("kâğıt", { circumflex: "strip" }), "kağıt");
  assert.equal(full.deasciify("kagit", { knownWordsOnly: true, preserveForeign: true }), "kağıt");
  assert.throws(() => full.deasciify("test", { circumflex: "bogus" }), RangeError);

  // 3b. normalize + normalizeDetailed + UTF-8 bayt ofsetleri (çok baytlı Türkçe harflerle!)
  const noisy = "şekerli çooook güzel bir kahve ictim ismail bugun umraniyede geliyom tabiki :) https://kokek.dev #nlp";
  const normPlain = full.normalize(noisy);
  const normDetail = full.normalizeDetailed(noisy);
  assert.equal(normDetail.text, normPlain);
  assert.equal(normDetail.metin, normPlain);
  assert.equal(normDetail.duzenlemeler, normDetail.edits);
  assert.ok(normDetail.edits.length >= 3, `en az 3 düzenleme beklenir: ${JSON.stringify(normDetail)}`);
  assert.ok(normDetail.text.includes(":)"), `emotikon korunmalı: ${normDetail.text}`);
  assert.ok(normDetail.text.includes("https://kokek.dev"), `URL korunmalı: ${normDetail.text}`);
  assert.ok(normDetail.text.includes("#nlp"), `hashtag korunmalı: ${normDetail.text}`);

  const inputBytes = Buffer.from(noisy, "utf8");
  let cursor = 0;
  const splicedParts = [];
  for (const edit of normDetail.edits) {
    assert.ok(Number.isInteger(edit.sourceStart) && Number.isInteger(edit.sourceEnd));
    assert.ok(edit.sourceStart >= cursor, `ofsetler artan ve örtüşmesiz olmalı: ${JSON.stringify(edit)}`);
    assert.ok(edit.sourceEnd > edit.sourceStart && edit.sourceEnd <= inputBytes.length);
    const slicedUtf8 = inputBytes.subarray(edit.sourceStart, edit.sourceEnd).toString("utf8");
    assert.equal(slicedUtf8, edit.source, `UTF-8 bayt ofseti eşleşmeli: ${JSON.stringify(edit)}`);
    assert.notEqual(edit.target, edit.source);
    assert.equal(edit.kaynakBas, edit.sourceStart);
    assert.equal(edit.kaynakSon, edit.sourceEnd);
    assert.equal(edit.kaynak, edit.source);
    assert.equal(edit.hedef, edit.target);
    assert.equal(edit.islem, edit.op);
    splicedParts.push(inputBytes.subarray(cursor, edit.sourceStart).toString("utf8"));
    splicedParts.push(edit.target);
    cursor = edit.sourceEnd;
  }
  splicedParts.push(inputBytes.subarray(cursor).toString("utf8"));
  assert.equal(splicedParts.join(""), normDetail.text, "SpanEdit eklemesi çıktı metni birebir üretmeli");

  // 3b-ii. 2→1 birleştirme (yardim sever -> yardımsever) UTF-8 bayt ofseti doğrulaması
  const mergeInput = "Çok yardim sever bir insan.";
  const mergeDetail = full.normalizeDetailed(mergeInput);
  assert.equal(mergeDetail.text, "Çok yardımsever bir insan.");
  const mergeEdit = mergeDetail.edits.find((e) => e.op === "Merge");
  assert.ok(mergeEdit, `Merge düzenlemesi beklenir: ${JSON.stringify(mergeDetail)}`);
  assert.equal(mergeEdit.source, "yardim sever");
  assert.equal(mergeEdit.target, "yardımsever");
  const mergeBytes = Buffer.from(mergeInput, "utf8");
  assert.equal(
    mergeBytes.subarray(mergeEdit.sourceStart, mergeEdit.sourceEnd).toString("utf8"),
    mergeEdit.source
  );
  {
    let mCursor = 0;
    const mParts = [];
    for (const edit of mergeDetail.edits) {
      mParts.push(mergeBytes.subarray(mCursor, edit.sourceStart).toString("utf8"));
      mParts.push(edit.target);
      mCursor = edit.sourceEnd;
    }
    mParts.push(mergeBytes.subarray(mCursor).toString("utf8"));
    assert.equal(mParts.join(""), mergeDetail.text);
  }

  // Temiz formal cümlede edits boş olmalı
  const cleanDetail = full.normalizeDetailed("Kitaplarımızdan birini okuduk.");
  assert.equal(cleanDetail.text, "Kitaplarımızdan birini okuduk.");
  assert.deepEqual(cleanDetail.edits, []);

  // NormalizeOptions bayrakları
  const noCasing = full.normalize("iyi aksamlar ismail", { restoreCasing: false, restoreApostrophe: false });
  assert.ok(noCasing.includes("ismail"), `restoreCasing=false 'ismail'i korumalı: ${noCasing}`);

  // 3c. checkSpelling
  assert.equal(full.checkSpelling("kitap"), true);
  assert.equal(full.checkSpelling("kitaplarımızdan"), true);
  assert.equal(full.checkSpelling("2026"), true);
  assert.equal(full.checkSpelling("ktiap"), false);
  assert.equal(full.checkSpelling("qwrtzxyzplm"), false);
  assert.equal(full.checkSpelling(""), false);

  // 3d. suggestInContext
  const ctxSugs = full.suggestInContext(["yeni", "ktiap", "aldım"], 1, 5);
  assert.ok(ctxSugs.length >= 1 && ctxSugs.length <= 5, JSON.stringify(ctxSugs));
  assert.equal(ctxSugs[0].word, "kitap");
  assert.equal(ctxSugs[0].kelime, "kitap");
  assert.ok(typeof ctxSugs[0].distance === "number" && Number.isFinite(ctxSugs[0].distance));
  assert.ok(typeof ctxSugs[0].score === "number" && Number.isFinite(ctxSugs[0].score));
  assert.equal(ctxSugs[0].mesafe, ctxSugs[0].distance);
  assert.equal(ctxSugs[0].puan, ctxSugs[0].score);
  assert.deepEqual(full.suggestInContext(["kitap"], 5, 5), []);
  assert.deepEqual(full.suggestInContext(["ktiap"], 0, 0), []);
  // maxResults > 2^32-1 i32 taşma koruması (0'a sarılmamalı)
  const clampedCtxSugs = full.suggestInContext(["yeni", "ktiap", "aldım"], 1, 2 ** 32);
  assert.ok(clampedCtxSugs.length >= 1 && clampedCtxSugs[0].word === "kitap");
  assert.throws(() => full.suggestInContext(["ktiap"], -1, 5), RangeError);
  assert.throws(() => full.suggestInContext(["ktiap"], 0, -1), RangeError);
  assert.throws(() => full.suggestInContext(["bad\0word"], 0, 5), RangeError);

  // 4. Bozuk CRC, kırpık, aşırı boyutlu, kayıp dosya ve ağ hataları NormalizerError("NORM_LOAD_FAILED") fırlatır
  //    ve önceki geçerli modeli bozmaz.
  const assertLoadFailed = (err) => {
    assert.ok(err instanceof NormalizerError, `NormalizerError beklenir, gelen: ${err}`);
    assert.equal(err.code, "NORM_LOAD_FAILED");
    return true;
  };
  const modelBytes = fs.readFileSync(normModelYolu);
  const corrupt = new Uint8Array(modelBytes);
  corrupt[corrupt.length - 1] ^= 0xff;
  await assert.rejects(() => full.loadNormalizer(corrupt), assertLoadFailed);
  await assert.rejects(() => full.loadNormalizer(modelBytes.subarray(0, 64)), assertLoadFailed);
  await assert.rejects(() => full.loadNormalizer(new Uint8Array(16 * 1024 * 1024 + 1)), assertLoadFailed);
  await assert.rejects(
    () => full.loadNormalizer(path.join(os.tmpdir(), "kokek-nonexistent-norm-model-v05.kkn1")),
    assertLoadFailed
  );
  // Kapalı yerel port -> fetch() ağ hatası NormalizerError("NORM_LOAD_FAILED") olarak sarılır
  const kapaliSunucu = http.createServer();
  await new Promise((resolve) => kapaliSunucu.listen(0, "127.0.0.1", resolve));
  const kapaliPort = kapaliSunucu.address().port;
  await new Promise((resolve) => kapaliSunucu.close(resolve));
  await assert.rejects(
    () => full.loadNormalizer(`http://127.0.0.1:${kapaliPort}/norm.kkn1`),
    assertLoadFailed
  );
  assert.equal(full.isNormalizerLoaded(), true);
  assert.equal(full.checkSpelling("kitap"), true);

  // 5. HTTP akışlı yükleme + onProgress ilerleme bildirimi
  const sunucu = http.createServer((_req, res) => {
    res.writeHead(200, {
      "Content-Type": "application/octet-stream",
      "Content-Length": String(modelBytes.byteLength),
    });
    res.end(modelBytes);
  });
  await new Promise((resolve) => sunucu.listen(0, "127.0.0.1", resolve));
  const { port } = sunucu.address();
  const progressEvents = [];
  try {
    full.unloadNormalizer();
    assert.equal(full.isNormalizerLoaded(), false);
    assert.throws(() => full.deasciify("test"), NormalizerError);

    await full.loadNormalizer(`http://127.0.0.1:${port}/norm.kkn1`, {
      onProgress: (ev) => progressEvents.push(ev),
    });
    assert.equal(full.isNormalizerLoaded(), true);
    assert.ok(progressEvents.length >= 1, "onProgress en az bir kez çağrılmalı");
    assert.equal(progressEvents[progressEvents.length - 1].loaded, modelBytes.byteLength);
    assert.equal(progressEvents[progressEvents.length - 1].total, modelBytes.byteLength);
  } finally {
    sunucu.close();
  }

  // 6. WASM doğrusal bellek (linear memory) < 40 MiB doğrulaması (wrapper + ham C ABI)
  const MAX_LINEAR_MEM = 40 * 1024 * 1024;
  assert.ok(
    full.memoryBytes < MAX_LINEAR_MEM,
    `WASM linear memory ${full.memoryBytes} B >= ${MAX_LINEAR_MEM} B (40 MiB)`
  );

  // Ham WebAssembly.instantiate üzerinden doğrudan instance.exports.memory.buffer.byteLength ölçümü
  const { instance } = await WebAssembly.instantiate(fs.readFileSync(fullWasmYolu), {});
  const exp = instance.exports;
  exp.kokek_init();
  const allocPtr = exp.kokek_norm_alloc(modelBytes.byteLength) >>> 0;
  assert.notEqual(allocPtr, 0);
  new Uint8Array(exp.memory.buffer, allocPtr, modelBytes.byteLength).set(modelBytes);
  assert.equal(exp.kokek_norm_load_owned(allocPtr, modelBytes.byteLength), 0);
  assert.equal(exp.kokek_norm_is_loaded() >>> 0, 1);

  const enc = new TextEncoder();
  const runUtf8 = (fn, str, ...extra) => {
    const b = enc.encode(str);
    const p = exp.kokek_alloc(b.byteLength) >>> 0;
    new Uint8Array(exp.memory.buffer, p, b.byteLength).set(b);
    try {
      return fn(p, b.byteLength, ...extra);
    } finally {
      exp.kokek_free(p, b.byteLength);
    }
  };
  runUtf8(exp.kokek_norm_deasciify, "iyi aksamlar", 0);
  assert.equal(exp.kokek_last_error_code() >>> 0, 0);
  runUtf8(exp.kokek_norm_normalize, noisy, 0);
  assert.equal(exp.kokek_last_error_code() >>> 0, 0);
  runUtf8(exp.kokek_norm_normalize, noisy, 1 << 8);
  assert.equal(exp.kokek_last_error_code() >>> 0, 0);
  assert.equal(runUtf8(exp.kokek_norm_check_spelling, "kitap"), 1);
  runUtf8(exp.kokek_norm_spell_suggest_context, "yeni\0ktiap\0aldım", 1, 5);
  assert.equal(exp.kokek_last_error_code() >>> 0, 0);

  const rawMemBytes = exp.memory.buffer.byteLength;
  assert.ok(
    rawMemBytes < MAX_LINEAR_MEM,
    `Ham WASM instance.exports.memory.buffer.byteLength (${rawMemBytes} B) >= 40 MiB!`
  );
  exp.kokek_norm_unload();
  assert.equal(exp.kokek_norm_is_loaded() >>> 0, 0);
});

test("npm pack arşivi depo dışında izole dizinde ../demo erişimi olmadan full ve slim ile çalışır", async () => {
  const paketKoku = path.dirname(fileURLToPath(import.meta.url));
  const geciciKok = fs.mkdtempSync(path.join(os.tmpdir(), "kokek-npm-test-"));
  const arsivDizini = path.join(geciciKok, "arsiv");
  const kurulumDizini = path.join(geciciKok, "kurulum");
  fs.mkdirSync(arsivDizini);
  fs.mkdirSync(kurulumDizini);

  try {
    execFileSync("npm", ["pack", "--pack-destination", arsivDizini], {
      cwd: paketKoku,
      stdio: "pipe",
    });
    const tgzAdi = fs.readdirSync(arsivDizini).find((ad) => ad.endsWith(".tgz"));
    assert.ok(tgzAdi, "npm pack arşivi oluşturulmalı");
    const tgzYolu = path.join(arsivDizini, tgzAdi);

    execFileSync("tar", ["-xzf", tgzYolu, "-C", kurulumDizini]);
    const acilanPaket = path.join(kurulumDizini, "package");

    assert.equal(fs.existsSync(path.join(kurulumDizini, "demo")), false);

    for (const zorunluDosya of [
      "kokek.js",
      "kokek.d.ts",
      "kokek_wasm.wasm",
      "kokek_wasm_slim.wasm",
      "norm.kkn1",
      "README.md",
      "LICENSE-MIT",
      "LICENSE-APACHE",
      "NOTICE",
      "package.json",
    ]) {
      assert.ok(
        fs.existsSync(path.join(acilanPaket, zorunluDosya)),
        `pakette eksik dosya: ${zorunluDosya}`
      );
    }

    const izoleModul = await import(pathToFileURL(path.join(acilanPaket, "kokek.js")).href);
    const cFull = await izoleModul.yukle();
    assert.ok(cFull.kokSayisi >= 66769);
    assert.equal(cFull.kok("kitaplarımızdan"), "kitap");
    assert.deepEqual(cFull.aramaTerimleri("Kitap aldı, kitabı okudu."), [
      "kitap",
      "al",
      "kitap",
      "oku",
    ]);
    assert.deepEqual(cFull.kokler("Ogrencilerimiz kitabini okudu.", { esnek: true }), [
      "öğrenci",
      "kitap",
      "oku",
    ]);
    assert.equal(cFull.root("gidicem", { mode: "informal" }), "git");
    assert.equal(cFull.suggest("ktiap")[0].word, "kitap");
    assert.ok(cFull.formatAnalysis("kitaplarımızdan", "oflazer").includes("kitap+Noun+A3pl+P1pl+Abl"));
    assert.ok(cFull.toConllu("Evdeki kitaplar.").includes("1-2\tEvdeki\t"));
    await cFull.loadNormalizer();
    assert.equal(cFull.isNormalizerLoaded(), true);
    assert.equal(cFull.deasciify("iyi aksamlar"), "iyi akşamlar");
    assert.equal(cFull.checkSpelling("kitap"), true);
    cFull.unloadNormalizer();
    assert.equal(cFull.isNormalizerLoaded(), false);

    const cSlim = await izoleModul.yukle(path.join(acilanPaket, "kokek_wasm_slim.wasm"));
    assert.equal(cSlim.isNormalizerLoaded(), false);
    await assert.rejects(() => cSlim.loadNormalizer(), /slim|unavailable|not available/i);
    assert.equal(cSlim.kokSayisi, 40815);
    assert.equal(cSlim.kok("kitaplarımızdan"), "kitap");
    assert.deepEqual(cSlim.aramaTerimleri("Kitap aldı, kitabı okudu."), [
      "kitap",
      "al",
      "kitap",
      "oku",
    ]);
    assert.deepEqual(cSlim.kokler("Ogrencilerimiz kitabini okudu.", { esnek: true }), [
      "öğrenci",
      "kitap",
      "oku",
    ]);
    assert.equal(cSlim.root("gidicem", { mode: "informal" }), "git");
    assert.equal(cSlim.suggest("ktiap")[0].word, "kitap");
    assert.ok(cSlim.formatAnalysis("kitaplarımızdan", "oflazer").includes("kitap+Noun+A3pl+P1pl+Abl"));
    assert.ok(cSlim.toConllu("Evdeki kitaplar.").includes("1-2\tEvdeki\t"));
  } finally {
    fs.rmSync(geciciKok, { recursive: true, force: true });
  }
});
