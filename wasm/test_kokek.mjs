import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import test from "node:test";
import Cozumleyici, { yukle } from "./kokek.js";

const wasmYolu = new URL("../demo/kokek_wasm.wasm", import.meta.url);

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

  const secimli = c.kokler("Doğadan ilham alan bakanlık, 1923'te kuruldu.", "secimli");
  const tumu = c.kokler("Doğadan ilham alan bakanlık, 1923'te kuruldu.", "tum_kokler");
  assert.ok(secimli.includes("doğa") && secimli.includes("1923"));
  assert.ok(tumu.length > secimli.length && tumu.includes("bak") && tumu.includes("al"));
});

test("cozumleAscii, metin({ esnek: true }) ve sozlukEkle / sozlukSifirla doğrulaması", async () => {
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
  const esnekKokler = c.kokler(asciiMetin, "secimli", { esnek: true });
  assert.deepEqual(esnekKokler, [
    "öğrenci",
    "şirket",
    "eposta",
    "kısa",
    "yanıt",
    "yaz",
    "kitap",
    "ışık",
    "oku",
  ]);

  assert.deepEqual(c.cozumle("Togg"), []);
  assert.deepEqual(c.cozumle("Labra"), []);
  const eklenen = c.sozlukEkle(
    "Trendyol [P:Prop]\nTogg [P:Prop]\nLabra [P:Prop]\nfintek\nlogla [P:Verb]\nşirketdaş"
  );
  assert.equal(eklenen, 5);
  assert.equal(c.kokSayisi, tabanSayi + 5);
  assert.equal(c.sozlukEkle("Togg [P:Prop]\nfintek"), 0);

  assert.ok(c.cozumle("Togg").some((a) => a.kok === "togg" && a.tur === "OzelIsim"));
  assert.ok(c.cozumle("Labra").some((a) => a.kok === "labra" && a.tur === "OzelIsim"));
  assert.ok(c.cozumle("finteği").some((a) => a.bolutleme === "fintek+i"));
  assert.ok(c.cozumle("logladık").some((a) => a.bolutleme === "logla+dı+k"));
  assert.ok(
    c.cozumleAscii("sirketdaslarimiz").some((a) => a.bolutleme === "şirketdaş+lar+ımız")
  );

  assert.equal(c.sozlukSifirla(), tabanSayi);
  assert.deepEqual(c.cozumle("Labra"), []);
});
