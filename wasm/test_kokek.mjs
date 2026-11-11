import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import test from "node:test";
import Cozumleyici, { yukle } from "./kokek.js";

const wasmYolu = new URL("../demo/kokek_wasm.wasm", import.meta.url);

test("farklı kaynak türleriyle WASM yükleme (varsayılan, yol, Uint8Array, HTTP fetch)", async () => {
  const varsayilan = await yukle();
  assert.equal(varsayilan.kokSayisi, 66769);

  const yoldan = await Cozumleyici.yukle(wasmYolu);
  assert.equal(yoldan.kokSayisi, 66769);

  const baytlardan = await yukle(fs.readFileSync(wasmYolu));
  assert.equal(baytlardan.kokSayisi, 66769);

  const sunucu = http.createServer((_istek, yanit) => {
    yanit.writeHead(200, { "Content-Type": "application/wasm" });
    yanit.end(fs.readFileSync(wasmYolu));
  });
  await new Promise((coz) => sunucu.listen(0, "127.0.0.1", coz));
  const { port } = sunucu.address();
  try {
    const agdan = await yukle(`http://127.0.0.1:${port}/kokek_wasm.wasm`);
    assert.equal(agdan.kokSayisi, 66769);
    const yanittan = await yukle(fetch(`http://127.0.0.1:${port}/kokek_wasm.wasm`));
    assert.equal(yanittan.kokSayisi, 66769);
  } finally {
    sunucu.close();
  }
});

test("cozumle, cozumleToplu, metin, metinToplu ve kokler API doğrulaması", async () => {
  const c = await yukle(wasmYolu);

  const tek = c.cozumle("kitaplarımızdan");
  assert.equal(tek[0].bolutleme, "kitap+lar+ımız+dan");
  assert.equal(tek[0].kok, "kitap");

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
