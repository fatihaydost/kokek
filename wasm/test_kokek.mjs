import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import Cozumleyici, { yukle } from "./kokek.js";

const wasmYolu = new URL("./kokek_wasm.wasm", import.meta.url);

test("farklı kaynak türleriyle WASM yükleme (varsayılan, yol, Uint8Array, HTTP fetch)", async () => {
  const varsayilan = await yukle();
  assert.ok(varsayilan.kokSayisi >= 66769);

  const yoldan = await Cozumleyici.yukle(wasmYolu);
  assert.equal(yoldan.kokSayisi, varsayilan.kokSayisi);

  const baytlardan = await yukle(fs.readFileSync(wasmYolu));
  assert.equal(baytlardan.kokSayisi, varsayilan.kokSayisi);

  const sunucu = http.createServer((_istek, yanit) => {
    yanit.writeHead(200, { "Content-Type": "application/wasm" });
    yanit.end(fs.readFileSync(wasmYolu));
  });
  await new Promise((coz) => sunucu.listen(0, "127.0.0.1", coz));
  const { port } = sunucu.address();
  try {
    const agdan = await yukle(`http://127.0.0.1:${port}/kokek_wasm.wasm`);
    assert.equal(agdan.kokSayisi, varsayilan.kokSayisi);
    const yanittan = await yukle(fetch(`http://127.0.0.1:${port}/kokek_wasm.wasm`));
    assert.equal(yanittan.kokSayisi, varsayilan.kokSayisi);
  } finally {
    sunucu.close();
  }
});

test("cozumle, son_tur, cozumleToplu, metin, metinToplu ve kokler API doğrulaması", async () => {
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

test("cozumleAscii, metin({ esnek: true }), kokler seçenek nesnesi ve sozlukEkle / sozlukSifirla doğrulaması", async () => {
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
  assert.deepEqual(c.cozumle("Togg"), []);
  assert.deepEqual(c.cozumle("Labra"), []);
  const eklenen = c.sozlukEkle(
    "Docker [P:Prop]\nTogg [P:Prop]\nLabra [P:Prop]\nfintek\nlogla [P:Verb]\nşirketdaş"
  );
  assert.equal(eklenen, 6);
  assert.equal(c.kokSayisi, tabanSayi + 6);
  assert.equal(c.sozlukEkle("Docker [P:Prop]\nTogg [P:Prop]\nfintek"), 0);

  assert.ok(c.cozumle("Docker").some((a) => a.kok === "docker" && a.tur === "OzelIsim"));
  assert.ok(c.cozumle("Togg").some((a) => a.kok === "togg" && a.tur === "OzelIsim"));
  assert.ok(c.cozumle("Labra").some((a) => a.kok === "labra" && a.tur === "OzelIsim"));
  assert.ok(c.cozumle("finteği").some((a) => a.bolutleme === "fintek+i"));
  assert.ok(c.cozumle("logladık").some((a) => a.bolutleme === "logla+dı+k"));
  assert.ok(
    c.cozumleAscii("sirketdaslarimiz").some((a) => a.bolutleme === "şirketdaş+lar+ımız")
  );

  assert.equal(c.sozlukSifirla(), tabanSayi);
  assert.deepEqual(c.cozumle("Labra"), []);
  assert.deepEqual(c.cozumle("Docker"), []);
});

test("sözlük dışı (OOV) yedek arama kökleri ve esnek Türkçe yüzey bağlam onarımı", async () => {
  const c = await yukle(wasmYolu);

  // Kesmesiz OOV çekim ekleri: Zemberek cozumle() boş kalırken arama kökleri yüksek kesinlikle soyulur
  assert.deepEqual(c.cozumle("Dockerdan"), []);
  assert.deepEqual(c.cozumle("podcastleri"), []);
  assert.deepEqual(c.cozumle("Toggun"), []);

  const oovSonuc = c.metin("Dockerdan konteyner indirdik ve podcastleri dinledik.");
  const oovParcalar = oovSonuc.cumleler[0].parcalar;
  const dockerParca = oovParcalar.find((p) => p.metin === "Dockerdan");
  const podcastParca = oovParcalar.find((p) => p.metin === "podcastleri");
  const konteynerParca = oovParcalar.find((p) => p.metin === "konteyner");
  assert.equal(dockerParca.secim, null);
  assert.equal(dockerParca.yedek_kok, "docker");
  assert.ok(dockerParca.yedek_kokler.includes("dockerdan") && dockerParca.yedek_kokler.includes("docker"));
  assert.equal(podcastParca.secim, null);
  assert.equal(podcastParca.yedek_kok, "podcast");
  assert.equal(konteynerParca.yedek_kok, null);
  assert.deepEqual(konteynerParca.yedek_kokler, []);

  const oovSecimli = c.kokler("Dockerdan konteyner indirdik ve podcastleri dinledik.");
  assert.ok(oovSecimli.includes("docker"), `beklenen 'docker': ${oovSecimli}`);
  assert.ok(oovSecimli.includes("podcast"), `beklenen 'podcast': ${oovSecimli}`);

  // İki aşamalı (tum_kokler) kipte kısa 2 harfli çekim sonekleri ("Toggun" -> ["toggun", "togg"])
  const toggSecimli = c.kokler("Toggun bataryası");
  assert.ok(toggSecimli.includes("toggun"), `secimli 'toggun' korumalı: ${toggSecimli}`);
  const toggTumu = c.kokler("Toggun bataryası", { kip: "tum_kokler" });
  assert.ok(
    toggTumu.includes("toggun") && toggTumu.includes("togg"),
    `tum_kokler hem 'toggun' hem 'togg' içermeli: ${toggTumu}`
  );

  // Yalın teknik kelimelerin bozulmama garantisi
  for (const yalin of ["claude", "sqlite", "vscode", "kotlin"]) {
    assert.deepEqual(c.kokler(yalin), [yalin], `${yalin} bozulmamalı`);
  }

  // Esnek cümlede Türkçe yüzey bağlam onarımı ("yeni gozluk aldi." -> 'gözlük')
  const gozlukMetin = c.metin("yeni gozluk aldi.", { esnek: true });
  const gozlukParca = gozlukMetin.cumleler[0].parcalar.find((p) => p.metin === "gozluk");
  assert.equal(gozlukParca.secim.kok, "gözlük");
  assert.deepEqual(c.kokler("yeni gozluk aldi.", { esnek: true }), ["yeni", "gözlük", "al"]);
});

test("npm pack arşivi depo dışında izole dizinde ../demo erişimi olmadan çalışır", async () => {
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

    // ../demo/kokek_wasm.wasm yedek yolunun kesinlikle mevcut olmadığını doğrula
    assert.equal(fs.existsSync(path.join(kurulumDizini, "demo")), false);

    for (const zorunluDosya of [
      "kokek.js",
      "kokek.d.ts",
      "kokek_wasm.wasm",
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
    const c = await izoleModul.yukle();
    assert.ok(c.kokSayisi >= 66769);
    assert.deepEqual(c.kokler("Ogrencilerimiz kitabini okudu.", { esnek: true }), [
      "öğrenci",
      "kitap",
      "oku",
    ]);
  } finally {
    fs.rmSync(geciciKok, { recursive: true, force: true });
  }
});
