// Prueba visual: el tema claro/oscuro debe tener contraste legible (WCAG >= 4.5:1).
// Uso: node scripts/theme-contrast.test.mjs   (guarda capturas en scripts/.shots/)
import { chromium } from "playwright-core";
import { pathToFileURL, fileURLToPath } from "node:url";
import { mkdirSync, readdirSync, existsSync } from "node:fs";
import path from "node:path";
import os from "node:os";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const shots = path.join(root, "scripts", ".shots");
mkdirSync(shots, { recursive: true });

function findChrome() {
  if (process.env.CHROME_PATH) return process.env.CHROME_PATH;
  const base = path.join(os.homedir(), "Library/Caches/ms-playwright");
  if (!existsSync(base)) return undefined;
  const dirs = readdirSync(base).filter((d) => d.startsWith("chromium_headless_shell")).sort().reverse();
  for (const d of dirs) {
    for (const sub of readdirSync(path.join(base, d))) {
      const p = path.join(base, d, sub, "chrome-headless-shell");
      if (existsSync(p)) return p;
    }
  }
}

// Selectores a revisar: [selector, descripción]
const TARGETS = [
  [".app", "texto general"],
  [".header .brand-name", "marca"],
  [".btn-chip", "botón chip"],
  ["#chat-input", "campo de mensaje"],
  ["#panel-left", "barra lateral"],
  ["#panel-center", "panel central"],
  [".seg-btn", "selector de modo"],
  [".chip", "chip"],
];

const evalFn = (targets) => {
  const parse = (c) => {
    const m = c.match(/rgba?\(([^)]+)\)/);
    if (!m) return null;
    const p = m[1].split(/[ ,\/]+/).filter(Boolean).map(Number);
    return { r: p[0], g: p[1], b: p[2], a: p[3] === undefined ? 1 : p[3] };
  };
  const over = (top, bottom) => {
    const a = top.a + bottom.a * (1 - top.a);
    if (a === 0) return { r: 0, g: 0, b: 0, a: 0 };
    const mix = (t, b) => (t * top.a + b * bottom.a * (1 - top.a)) / a;
    return { r: mix(top.r, bottom.r), g: mix(top.g, bottom.g), b: mix(top.b, bottom.b), a };
  };
  const lum = ({ r, g, b }) => {
    const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
    return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
  };
  // Fondo real: compone todos los ancestros sobre un escritorio supuesto (peor caso del lado opuesto).
  const theme = document.documentElement.getAttribute("data-theme");
  const desktop = theme === "light" ? { r: 20, g: 20, b: 24, a: 1 } : { r: 245, g: 245, b: 245, a: 1 };
  const out = [];
  for (const [sel, name] of targets) {
    const el = document.querySelector(sel);
    if (!el) { out.push({ sel, name, missing: true }); continue; }
    const chain = [];
    for (let n = el; n; n = n.parentElement) chain.push(n);
    let bg = desktop;
    for (const n of chain.reverse()) {
      const c = parse(getComputedStyle(n).backgroundColor);
      if (c && c.a > 0) bg = over(c, bg);
    }
    const fg = parse(getComputedStyle(el).color);
    const fgc = over(fg, bg);
    const [l1, l2] = [lum(fgc), lum(bg)].sort((a, b) => b - a);
    out.push({ sel, name, ratio: (l1 + 0.05) / (l2 + 0.05) });
  }
  return out;
};

const exe = findChrome();
const browser = await chromium.launch({ executablePath: exe });
let failed = 0;
for (const theme of ["dark", "light"]) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  await page.addInitScript((t) => localStorage.setItem("odx-appearance", t), theme);
  await page.goto(pathToFileURL(path.join(root, "ui/index.html")).href);
  await page.waitForTimeout(400);
  const res = await page.evaluate(evalFn, TARGETS);
  await page.screenshot({ path: path.join(shots, `${theme}.png`) });
  for (const r of res) {
    if (r.missing) continue;
    const ok = r.ratio >= 4.5;
    if (!ok) failed++;
    console.log(`${ok ? "PASS" : "FAIL"} [${theme}] ${r.name} (${r.sel}) ratio=${r.ratio.toFixed(2)}`);
  }
  await page.close();
}
await browser.close();
if (failed) { console.error(`\n${failed} comprobaciones de contraste fallaron`); process.exit(1); }
console.log("\nContraste OK en claro y oscuro");
