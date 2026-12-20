// Prueba de humo de la UI con un puente Tauri simulado (sin compilar la app).
import { chromium } from "playwright-core";
import { pathToFileURL, fileURLToPath } from "node:url";
import { readdirSync, existsSync, mkdirSync } from "node:fs";
import path from "node:path";
import os from "node:os";
import assert from "node:assert/strict";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
mkdirSync(path.join(root, "scripts/.shots"), { recursive: true });
const base = path.join(os.homedir(), "Library/Caches/ms-playwright");
const exe = process.env.CHROME_PATH || readdirSync(base).filter((d) => d.startsWith("chromium_headless_shell")).sort().reverse()
  .flatMap((d) => readdirSync(path.join(base, d)).map((s) => path.join(base, d, s, "chrome-headless-shell"))).find(existsSync);

const MOCK = () => {
  window.__calls = [];
  const convs = [
    { id: "c1", title: "Chat de prueba", project_path: "/p/uno", updated_at: "2026-01-01", message_count: 2 },
    { id: "c2", title: "Otro asunto", project_path: null, updated_at: "2026-01-02", message_count: 1 },
  ];
  const full = {
    c1: { ...convs[0], messages: [
      { role: "user", content: "hola", attachments: [{ name: "informe.pdf", kind: "pdf" }] },
      { role: "assistant", content: "```rust\nfn main() {}\n```" } ] },
    c2: { ...convs[1], messages: [] },
  };
  const png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
  window.__TAURI__ = { core: { invoke: async (cmd, args) => {
    window.__calls.push([cmd, args]);
    switch (cmd) {
      case "list_conversations": return convs;
      case "load_conversation": return full[args.id];
      case "get_prefs": return { keep_awake: false, keep_awake_supported: true, profile: { name: "", field: "", notes: "" }, language: "" };
      case "attach_bytes": return { name: args.name, attachment: { name: args.name, kind: "image", mime: "image/png", size: 70, image_b64: png, markdown: null, truncated: false }, error: null };
      case "set_language": case "set_window_theme": return null;
      default: return Array.isArray([]) && /^(list_|get_)/.test(cmd) ? [] : null;
    }
  } }, event: { listen: async () => () => {} }, window: { getCurrentWindow: () => ({}) } };
};

const browser = await chromium.launch({ executablePath: exe });
const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
const errors = [];
page.on("pageerror", (e) => errors.push(String(e)));
await page.addInitScript(MOCK);
await page.goto(pathToFileURL(path.join(root, "ui/index.html")).href);
await page.waitForTimeout(600);

// 1) Menú «+»
await page.click("#btn-attach");
assert.equal(await page.locator(".plus-item").count(), 6, "el menú «+» debe tener 6 opciones");
await page.screenshot({ path: path.join(root, "scripts/.shots/menu.png") });
await page.keyboard.press("Escape");
assert.equal(await page.locator(".plus-menu").count(), 0, "Escape cierra el menú");

// 2) Pegar una imagen en el campo de mensaje
await page.evaluate(() => {
  const bin = atob("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==");
  const f = new File([Uint8Array.from(bin, (c) => c.charCodeAt(0))], "x.png", { type: "image/png" });
  const dt = new DataTransfer(); dt.items.add(f);
  document.getElementById("chat-input").dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true }));
});
await page.waitForSelector(".attach-chip");
assert.ok((await page.evaluate(() => window.__calls)).some(([c]) => c === "attach_bytes"), "pegar debe llamar attach_bytes");

// 3) Biblioteca
await page.click('[data-side="library"]');
await page.waitForSelector(".lib-item");
assert.equal(await page.locator(".lib-item").count(), 2, "1 archivo + 1 bloque de código");
await page.click('[data-lib-filter="code"]');
assert.equal(await page.locator(".lib-item").count(), 1);
await page.screenshot({ path: path.join(root, "scripts/.shots/library.png") });

// 4) Buscador de chats
await page.click('[data-side="home"]');
await page.fill("#side-search-input", "otro");
await page.waitForTimeout(100);
const visible = await page.locator(".conv-row:not(.hidden)").count();
assert.equal(visible, 1, "el buscador filtra los chats");

// 5) Idioma
await page.evaluate(() => window.OdxI18n.set("en"));
assert.equal(await page.textContent("#btn-header-settings"), "Settings");
assert.equal(await page.getAttribute("#chat-input", "placeholder"), "How can I help today?");
await page.screenshot({ path: path.join(root, "scripts/.shots/en.png") });

await browser.close();
if (errors.length) { console.error("Errores de página:\n" + errors.join("\n")); process.exit(1); }
console.log("UI smoke OK");
