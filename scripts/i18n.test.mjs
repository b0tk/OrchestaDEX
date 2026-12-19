// Prueba: los tres diccionarios tienen las mismas claves, y la extracción de la biblioteca funciona.
import { readFileSync } from "node:fs";
import vm from "node:vm";
import assert from "node:assert/strict";

const ctx = { window: {}, document: { readyState: "complete", documentElement: {}, querySelectorAll: () => [], dispatchEvent() {} },
  navigator: { language: "en-US" }, localStorage: { getItem: () => null, setItem() {} }, CustomEvent: class {}, console };
ctx.window = ctx; vm.createContext(ctx);
vm.runInContext(readFileSync("ui/i18n.js", "utf8") + "\nthis.__dict = I18N_DICT;", ctx);
const d = ctx.__dict;
const keys = (l) => Object.keys(d[l]).sort();
for (const l of ["en", "pt"]) {
  assert.deepEqual(keys(l), keys("es"), `claves de ${l} distintas de es`);
  for (const [k, v] of Object.entries(d[l])) assert.ok(String(v).trim(), `${l}.${k} vacío`);
}
// Sin claves usadas en el HTML que falten en el diccionario.
const html = readFileSync("ui/index.html", "utf8");
for (const m of html.matchAll(/data-i18n(?:-title|-placeholder)?="([^"]+)"/g)) assert.ok(d.es[m[1]], `falta la clave ${m[1]}`);

const lib = vm.createContext({ window: {}, console });
vm.runInContext(readFileSync("ui/library.js", "utf8").split("// ───────────────────────── Buscador")[0].replace(/^const /gm, "var ") + "\nthis.libExtract = libExtract;", lib);
const items = lib.libExtract({ id: "1", title: "T", project_path: "/p", updated_at: "x", messages: [
  { role: "user", content: "hola", attachments: [{ name: "a.pdf", kind: "pdf" }] },
  { role: "assistant", content: "mira:\n```js\nconsole.log(1)\n```\ny\n```\n\n```" },
] });
assert.equal(items.length, 2);
assert.equal(items[0].type, "file"); assert.equal(items[1].type, "code"); assert.equal(items[1].lang, "js");
console.log("i18n y biblioteca OK");
