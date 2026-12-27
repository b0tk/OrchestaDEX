// En Windows, WebView2 pinta la lista de los <select> con los estilos de cada
// <option>: debe seguir el tema de la app y no quedar blanca en modo oscuro.
// Uso: node scripts/windows-select-theme.test.mjs   (Edge, o CHROME_PATH)
import { chromium } from "playwright-core";
import { pathToFileURL, fileURLToPath } from "node:url";
import path from "node:path";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const browser = await chromium.launch(
  process.env.CHROME_PATH ? { executablePath: process.env.CHROME_PATH } : { channel: "msedge" }
);
let failed = 0;
const check = (ok, msg) => {
  if (!ok) failed++;
  console.log(`${ok ? "PASS" : "FAIL"} ${msg}`);
};

try {
  for (const theme of ["dark", "light"]) {
    const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
    await page.addInitScript((t) => localStorage.setItem("odx-appearance", t), theme);
    await page.goto(pathToFileURL(path.join(root, "ui/index.html")).href);
    await page.waitForTimeout(400);
    const rows = await page.evaluate(() => {
      document.documentElement.dataset.os = "windows";
      const lum = (c) => {
        const p = c.match(/[\d.]+/g).map(Number);
        const f = (v) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
        return { l: 0.2126 * f(p[0]) + 0.7152 * f(p[1]) + 0.0722 * f(p[2]), a: p[3] ?? 1 };
      };
      return [...document.querySelectorAll("select")].map((sel) => {
        const opt = sel.options[0] || sel.appendChild(new Option("prueba"));
        const cs = getComputedStyle(opt);
        const bg = lum(cs.backgroundColor);
        const fg = lum(cs.color);
        const [hi, lo] = [bg.l, fg.l].sort((a, b) => b - a);
        return {
          id: sel.id,
          scheme: getComputedStyle(sel).colorScheme,
          bg: cs.backgroundColor,
          alpha: bg.a,
          lum: bg.l,
          ratio: (hi + 0.05) / (lo + 0.05),
        };
      });
    });
    check(rows.length > 0, `[${theme}] hay selectores en la página`);
    for (const r of rows) {
      const okBg = r.alpha === 1 && (theme === "dark" ? r.lum < 0.1 : r.lum > 0.6);
      check(
        r.scheme === theme && okBg && r.ratio >= 4.5,
        `[${theme}] #${r.id} color-scheme=${r.scheme} fondo=${r.bg} contraste=${r.ratio.toFixed(2)}`
      );
    }
    await page.close();
  }
} finally {
  await browser.close();
}
if (failed) {
  console.error(`\n${failed} comprobaciones fallaron`);
  process.exit(1);
}
