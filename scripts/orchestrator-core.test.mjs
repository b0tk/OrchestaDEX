import test from "node:test";
import assert from "node:assert/strict";
import {
  formatDocBlock,
  buildMessageWithDocs,
  buildHistoryContents,
  providerSupportsImages,
  canAddAttachment,
  DEFAULT_LAYOUT,
  togglePanel,
  openBottomView,
  normalizeLayout,
  resolveScreenMode,
  filterQuickOpenFiles,
  DEFAULT_AG_LAYOUT,
  toggleAntigravityPanel,
  pickOrchestratorPreset,
  createOrchestratorMessage,
  reduceOrchestratorChunk,
  stripFileEditMarkers,
  getOrchestratorPrimaryResponse,
  extractCodeArtifacts,
  openRightPane,
  renderSafeMarkdown,
  deriveConversationTitle,
  partitionConversationsByProject,
  buildHistoryDigestForOrchestrator,
  classifyPrompt,
  modelTier,
  rankModelsForTask,
  pickAutoPipeline,
  fallbackModels,
  formatTokens,
  shouldHandleHeaderDblClickMaximize,
} from "../ui/src/orchestrator-core.js";

test("VS Code layout: togglePanel flips sidebar, chat and bottom panel without mutating input", () => {
  const base = { ...DEFAULT_LAYOUT };
  assert.equal(base.leftOpen, true);
  assert.equal(base.chatOpen, true);
  assert.equal(base.bottomOpen, false);

  const noLeft = togglePanel(base, "left");
  assert.equal(noLeft.leftOpen, false);
  assert.equal(base.leftOpen, true);

  const noChat = togglePanel(base, "chat");
  assert.equal(noChat.chatOpen, false);

  const withBottom = togglePanel(base, "bottom");
  assert.equal(withBottom.bottomOpen, true);
});

test("openBottomView opens the bottom panel on a valid view; invalid view falls back to terminal", () => {
  const logs = openBottomView(DEFAULT_LAYOUT, "logs");
  assert.equal(logs.bottomOpen, true);
  assert.equal(logs.bottomView, "logs");

  const invalid = openBottomView(DEFAULT_LAYOUT, "editor");
  assert.equal(invalid.bottomView, "terminal");
});

test("normalizeLayout clamps sizes and rejects garbage from storage", () => {
  const n = normalizeLayout({ leftWidth: 5, chatWidth: 9999, bottomHeight: -3, bottomView: 42, chatOpen: "yes" });
  assert.equal(n.leftWidth, 180);
  assert.equal(n.chatWidth, 760);
  assert.equal(n.bottomHeight, 120);
  assert.equal(n.bottomView, "terminal");
  assert.equal(n.chatOpen, true);
});

const SAMPLE_MODELS = [
  { id: "agy_cli:gemini-4-neon-low", provider: "agy_cli", model: "gemini-4-neon-low", label: "Gemini 4 Neon · Flash (Low)" },
  { id: "agy_cli:gemini-4-neon-medium", provider: "agy_cli", model: "gemini-4-neon-medium", label: "Gemini 4 Neon · Mid" },
  { id: "agy_cli:gemini-4-neon-high", provider: "agy_cli", model: "gemini-4-neon-high", label: "Gemini 4 Neon · High" },
  { id: "agy_cli:gemini-4-carbon-high", provider: "agy_cli", model: "gemini-4-carbon-high", label: "Gemini 4 Carbon · High" },
  { id: "claude_cli:sonnet", provider: "claude_cli", model: "sonnet", label: "Claude Sonnet (Sesión)" },
  { id: "claude_cli:opus", provider: "claude_cli", model: "opus", label: "Claude Opus (Sesión)" },
  { id: "ollama:127.0.0.1:11434:qwen2.5-coder:14b", provider: "ollama", model: "qwen2.5-coder:14b", label: "Ollama · qwen2.5-coder:14b" },
];

test("pickOrchestratorPreset selects neon-claude, full-neon, and hybrid-local pipelines", () => {
  const nc = pickOrchestratorPreset("neon-claude", SAMPLE_MODELS);
  assert.equal(nc.planner, "agy_cli:gemini-4-neon-high");
  assert.equal(nc.executor, "claude_cli:sonnet");
  assert.equal(nc.reviewer, "agy_cli:gemini-4-carbon-high");

  const fn = pickOrchestratorPreset("full-neon", SAMPLE_MODELS);
  assert.equal(fn.planner, "agy_cli:gemini-4-neon-high");
  assert.equal(fn.executor, "agy_cli:gemini-4-neon-medium");
  assert.equal(fn.reviewer, "agy_cli:gemini-4-neon-low");

  const hl = pickOrchestratorPreset("hybrid-local", SAMPLE_MODELS);
  assert.equal(hl.planner, "agy_cli:gemini-4-neon-high");
  assert.equal(hl.executor, "ollama:127.0.0.1:11434:qwen2.5-coder:14b");
});

test("createOrchestratorMessage & reduceOrchestratorChunk track running, done, and error per stage", () => {
  let msg = createOrchestratorMessage("run_1", {
    planner: "Gemini 4 Neon · High",
    executor: "Claude Sonnet",
    reviewer: "Gemini 4 Carbon · High",
  });
  assert.equal(msg.role, "orchestrator");
  assert.equal(msg.stages.planner.status, "pending");

  msg = reduceOrchestratorChunk(msg, { run_id: "run_1", stage: "planner", delta: "", done: false, error: null });
  assert.equal(msg.stages.planner.status, "running");

  msg = reduceOrchestratorChunk(msg, { run_id: "run_1", stage: "planner", delta: "1. Paso A\n", done: false, error: null });
  assert.equal(msg.stages.planner.content, "1. Paso A\n");

  msg = reduceOrchestratorChunk(msg, { run_id: "run_1", stage: "planner", delta: "", done: true, error: null });
  assert.equal(msg.stages.planner.status, "done");

  msg = reduceOrchestratorChunk(msg, { run_id: "run_1", stage: "executor", delta: "", done: true, error: "Timeout" });
  assert.equal(msg.stages.executor.status, "error");
  assert.equal(msg.stages.executor.error, "Timeout");
});

test("renderSafeMarkdown escapes raw HTML/XSS and formats code blocks, inline code, bold, and headings", () => {
  const md = [
    "### Plan <script>alert(1)</script>",
    "**Importante** usar `cargo test`:",
    "```rust",
    "fn main() { println!(\"<b>ok</b>\"); }",
    "```",
  ].join("\n");

  const html = renderSafeMarkdown(md);
  assert.equal(html.includes("<script>"), false);
  assert.equal(html.includes("&lt;script&gt;alert(1)&lt;/script&gt;"), true);
  assert.equal(html.includes('<h3 class="md-h3">'), true);
  assert.equal(html.includes("<strong>Importante</strong>"), true);
  assert.equal(html.includes('<code class="md-inline-code">cargo test</code>'), true);
  assert.equal(html.includes('<pre class="md-code"><code>'), true);
  assert.equal(html.includes("&lt;b&gt;ok&lt;/b&gt;"), true);

  const crlfCpp = "```c++\r\nint x = 1;\r\n```";
  const cppHtml = renderSafeMarkdown(crlfCpp);
  assert.equal(cppHtml.includes('<pre class="md-code"><code>int x = 1;\r\n</code></pre>'), true);
  assert.equal(cppHtml.includes('data-copy-code'), true);
});

test("renderSafeMarkdown protects inline code from bold parsing and renders lists and blockquotes", () => {
  const inline = renderSafeMarkdown("Usa `a**b**c` aquí");
  assert.equal(inline.includes('<code class="md-inline-code">a**b**c</code>'), true);
  assert.equal(inline.includes("<strong>"), false);

  const rich = renderSafeMarkdown("- uno\n- dos\n\n1. primero\n2. segundo\n\n> nota");
  assert.equal(rich.includes('<ul class="md-list md-ul">'), true);
  assert.equal(rich.includes('<ol class="md-list md-ol">'), true);
  assert.equal(rich.includes('<blockquote class="md-quote">'), true);
});

test("renderSafeMarkdown keeps numbering when an ordered list is split by bullets", () => {
  const html = renderSafeMarkdown("1. Causa\n- detalle\n\n2. Puerta\n- detalle\n\n3. Blur");
  assert.equal(html.includes('<ol class="md-list md-ol" start="2">'), true);
  assert.equal(html.includes('<ol class="md-list md-ol" start="3">'), true);
  assert.equal(html.includes('<ol class="md-list md-ol">'), true);
});

test("stripFileEditMarkers removes FILE blocks while preserving prose", () => {
  const raw = "Aquí tienes el cambio:\n<<<FILE:src/a.rs>>>\nfn main() {}\n<<<END>>>\nListo.";
  assert.equal(stripFileEditMarkers(raw), "Aquí tienes el cambio:\n\nListo.");
});

test("getOrchestratorPrimaryResponse extracts live status and primary prose", () => {
  let msg = createOrchestratorMessage("r1", { planner: "Neon", executor: "Claude", reviewer: "Carbon" });
  msg = reduceOrchestratorChunk(msg, { stage: "planner", delta: "1. Leer archivo", done: false });
  let res = getOrchestratorPrimaryResponse(msg);
  assert.equal(res.isRunning, true);
  assert.equal(res.statusLabel, "Planificando…");
  assert.equal(res.primaryText, "1. Leer archivo");

  msg = reduceOrchestratorChunk(msg, { stage: "planner", delta: "", done: true });
  msg = reduceOrchestratorChunk(msg, { stage: "executor", delta: "Implementado.\n<<<FILE:a.js>>>\ncode\n<<<END>>>", done: true });
  res = getOrchestratorPrimaryResponse(msg);
  assert.equal(res.completedSteps, 2);
  assert.equal(res.totalSteps, 3);
  assert.equal(res.primaryText, "Implementado.");
});

test("extractCodeArtifacts extracts FILE edits and fenced extension snippets", () => {
  const txt = [
    "Aquí tienes los cambios:",
    "<<<FILE:src/main.rs>>>",
    "fn main() {}",
    "<<<END>>>",
    "Y un snippet:",
    "```lua",
    "print(1)",
    "```",
    "Y un archivo nombrado:",
    "```script.py",
    "print('hi')",
    "```",
  ].join("\n");

  const items = extractCodeArtifacts(txt);
  assert.equal(items.length, 3);
  assert.equal(items[0].filename, "src/main.rs");
  assert.equal(items[0].ext, "rs");
  assert.equal(items[0].isFileEdit, true);
  assert.equal(items[1].filename, "snippet-1.lua");
  assert.equal(items[1].ext, "lua");
  assert.equal(items[1].isFileEdit, false);
  assert.equal(items[2].filename, "script.py");
  assert.equal(items[2].ext, "py");

  assert.deepEqual(extractCodeArtifacts("Solo texto normal sin código."), []);
});

test("renderSafeMarkdown renders tables, alerts, distinct headings, italic, and open/copy code buttons", () => {
  const md = [
    "## Título H2",
    "### Subtítulo H3",
    "*énfasis* y **negrita**",
    "",
    "> [!NOTE]",
    "> Info importante",
    "",
    "> [!WARNING]",
    "> Cuidado <script>alert(1)</script>",
    "",
    "| Col A | Col B |",
    "| --- | --- |",
    "| 1 | 2 |",
    "",
    "```ts",
    "const x = 1;",
    "```",
  ].join("\n");

  const html = renderSafeMarkdown(md);
  assert.equal(html.includes('<h2 class="md-h2">'), true);
  assert.equal(html.includes('<h3 class="md-h3">'), true);
  assert.equal(html.includes("<em>énfasis</em>"), true);
  assert.equal(html.includes("<strong>negrita</strong>"), true);
  assert.equal(html.includes('class="md-alert md-alert--note"'), true);
  assert.equal(html.includes('class="md-alert md-alert--warning"'), true);
  assert.equal(html.includes("<script>"), false);
  assert.equal(html.includes('<table class="md-table">'), true);
  assert.equal(html.includes("data-copy-code"), true);
  assert.equal(html.includes("data-open-code"), true);
});

test("openRightPane opens right drawer on valid tab without mutating input", () => {
  const base = { leftOpen: true, rightOpen: false, rightTab: "editor" };
  const opened = openRightPane(base, "terminal");
  assert.equal(opened.rightOpen, true);
  assert.equal(opened.rightTab, "terminal");
  assert.equal(base.rightOpen, false);

  const fallback = openRightPane(base, "invalid");
  assert.equal(fallback.rightOpen, true);
  assert.equal(fallback.rightTab, "editor");
});

test("resolveScreenMode detects antigravity query param and defaults to vscode", () => {
  assert.equal(resolveScreenMode("?screen=antigravity"), "antigravity");
  assert.equal(resolveScreenMode("?foo=1&screen=antigravity"), "antigravity");
  assert.equal(resolveScreenMode(""), "vscode");
  assert.equal(resolveScreenMode("?screen=other"), "vscode");
});

test("filterQuickOpenFiles matches rel_path and prioritizes basename matches", () => {
  const files = [
    { name: "lib.rs", rel_path: "src-tauri/src/lib.rs", path: "/p/src-tauri/src/lib.rs" },
    { name: "app.js", rel_path: "main/app.js", path: "/p/main/app.js" },
    { name: "main.rs", rel_path: "src-tauri/src/main.rs", path: "/p/src-tauri/src/main.rs" },
  ];
  const res = filterQuickOpenFiles(files, "main");
  assert.equal(res.length, 2);
  assert.equal(res[0].name, "main.rs");
  assert.equal(res[1].rel_path, "main/app.js");
});

test("toggleAntigravityPanel toggles left and right drawers cleanly", () => {
  const base = { ...DEFAULT_AG_LAYOUT };
  const closedLeft = toggleAntigravityPanel(base, "left");
  assert.equal(closedLeft.leftOpen, false);
  assert.equal(base.leftOpen, true);

  const openRight = toggleAntigravityPanel(closedLeft, "right");
  assert.equal(openRight.rightOpen, true);
});

test("deriveConversationTitle cleans markdown prefixes and truncates long prompts", () => {
  assert.equal(deriveConversationTitle("  #   Arreglar   login en macOS  "), "Arreglar login en macOS");
  assert.equal(deriveConversationTitle("   "), "Nueva conversación");
  const long = "a".repeat(80);
  const res = deriveConversationTitle(long, 20);
  assert.equal(res.length, 21);
  assert.equal(res.endsWith("…"), true);
});

test("partitionConversationsByProject separates active project chats and sorts descending", () => {
  const convs = [
    { id: "1", project_path: "/p/a", updated_at: "2026-12-15T10:00:00Z" },
    { id: "2", project_path: "/p/b", updated_at: "2026-12-15T12:00:00Z" },
    { id: "3", project_path: "/p/a", updated_at: "2026-12-15T13:00:00Z" },
  ];
  const { projectConvs, otherConvs } = partitionConversationsByProject(convs, "/p/a");
  assert.deepEqual(projectConvs.map((c) => c.id), ["3", "1"]);
  assert.deepEqual(otherConvs.map((c) => c.id), ["2"]);

  const globalOnly = partitionConversationsByProject(convs, null);
  assert.equal(globalOnly.projectConvs.length, 0);
  assert.deepEqual(globalOnly.otherConvs.map((c) => c.id), ["3", "2", "1"]);
});

test("buildHistoryDigestForOrchestrator extracts user, assistant, and orchestrator turns", () => {
  const orch = createOrchestratorMessage("r1", { planner: "P", executor: "E" });
  orch.stages.executor.content = "Código listo <<<FILE:a.js>>>\nconsole.log(1)\n<<<END>>>";
  orch.stages.executor.status = "done";
  const digest = buildHistoryDigestForOrchestrator([
    { role: "user", content: "Crea a.js" },
    orch,
    { role: "assistant", content: "Todo verificado" },
  ]);
  assert.equal(digest.includes("Historial reciente de esta conversación:"), true);
  assert.equal(digest.includes("Usuario: Crea a.js"), true);
  assert.equal(digest.includes("Asistente: Código listo"), true);
  assert.equal(digest.includes("<<<FILE:"), false);
  assert.equal(digest.includes("Asistente: Todo verificado"), true);
  assert.equal(buildHistoryDigestForOrchestrator([]), "");
});

test("classifyPrompt separa preguntas rápidas, de código y complejas", () => {
  assert.equal(classifyPrompt("¿qué hora es en Chile?"), "rapida");
  assert.equal(classifyPrompt("arregla el error en client.lua"), "codigo");
  assert.equal(classifyPrompt("diseña la arquitectura del sistema de inventario"), "compleja");
  assert.equal(classifyPrompt("x".repeat(1500)), "compleja");
});

test("modelTier reconoce modelos rápidos, balanceados y profundos", () => {
  assert.equal(modelTier({ id: "claude_cli:haiku", model: "haiku" }), "fast");
  assert.equal(modelTier({ id: "claude_cli:sonnet", model: "sonnet" }), "balanced");
  assert.equal(modelTier({ id: "claude_cli:opus", model: "opus" }), "deep");
  assert.equal(modelTier({ id: "gemini_cli:gemini-2.5-flash", model: "gemini-2.5-flash" }), "fast");
  assert.equal(modelTier({ id: "gemini_cli:gemini-2.5-pro", model: "gemini-2.5-pro" }), "deep");
  assert.equal(modelTier({ id: "openai:o3-mini", model: "o3-mini" }), "fast");
});

const AUTO_MODELS = [
  { id: "claude_cli:sonnet", provider: "claude_cli", model: "sonnet" },
  { id: "claude_cli:opus", provider: "claude_cli", model: "opus" },
  { id: "claude_cli:haiku", provider: "claude_cli", model: "haiku" },
  { id: "codex_cli:default", provider: "codex_cli", model: "default" },
  { id: "gemini_cli:gemini-2.5-flash", provider: "gemini_cli", model: "gemini-2.5-flash" },
];

test("rankModelsForTask prefiere la IA con más tokens y deja las agotadas al final", () => {
  const usage = [
    { key: "claude", remaining_ratio: 0.05, exhausted: false },
    { key: "chatgpt", remaining_ratio: 0.9, exhausted: false },
    { key: "google", remaining_ratio: 0, exhausted: true },
  ];
  const ranked = rankModelsForTask(AUTO_MODELS, usage, "codigo").map((m) => m.id);
  assert.equal(ranked[0], "codex_cli:default");
  assert.equal(ranked.at(-1), "gemini_cli:gemini-2.5-flash");
  const fb = fallbackModels(AUTO_MODELS, usage, "codigo", ["codex_cli:default"]).map((m) => m.id);
  assert.equal(fb.includes("gemini_cli:gemini-2.5-flash"), false);
  assert.equal(fb.includes("codex_cli:default"), false);
});

test("pickAutoPipeline ahorra tokens: sin reviewer en preguntas rápidas y modelo profundo para planificar", () => {
  const usage = [{ key: "claude", remaining_ratio: 1 }, { key: "chatgpt", remaining_ratio: 1 }, { key: "google", remaining_ratio: 1 }];
  const quick = pickAutoPipeline(AUTO_MODELS, usage, "¿qué es un CT en Proxmox?");
  assert.equal(quick.task, "rapida");
  assert.equal(quick.reviewer, "");
  const big = pickAutoPipeline(AUTO_MODELS, usage, "diseña la arquitectura completa del launcher");
  assert.equal(big.planner, "claude_cli:opus");
  assert.notEqual(big.reviewer, "");
});

test("formatTokens abrevia", () => {
  assert.equal(formatTokens(950), "950");
  assert.equal(formatTokens(299000), "299k");
  assert.equal(formatTokens(1200000), "1.2M");
});

test("shouldHandleHeaderDblClickMaximize evita doble toggle con data-tauri-drag-region y controles interactivos", () => {
  const makeTarget = ({ dragRegion = false, interactiveMatch = false } = {}) => ({
    hasAttribute: (attr) => attr === "data-tauri-drag-region" && dragRegion,
    closest: (_selector) => (interactiveMatch ? {} : null),
  });

  // Elementos con data-tauri-drag-region ya son manejados nativamente por Tauri v2 en mousedown (detail === 2)
  assert.equal(shouldHandleHeaderDblClickMaximize(makeTarget({ dragRegion: true })), false);
  // Botones, chips y controles de ventana nunca deben disparar maximize al hacer doble clic
  assert.equal(shouldHandleHeaderDblClickMaximize(makeTarget({ dragRegion: false, interactiveMatch: true })), false);
  // Hijos visuales sin data-tauri-drag-region propio (.brand-nv, .brand-logo, hueco de .header-right) sí deben alternar una sola vez
  assert.equal(shouldHandleHeaderDblClickMaximize(makeTarget({ dragRegion: false, interactiveMatch: false })), true);
  // Entradas nulas o sin API DOM
  assert.equal(shouldHandleHeaderDblClickMaximize(null), false);
  assert.equal(shouldHandleHeaderDblClickMaximize({}), false);
});

// ───────────── Adjuntos del chat (0.4.2) ─────────────

const doc = (name, md, extra = {}) => ({ name, markdown: md, ...extra });

test("formatDocBlock marca nombre, formato y recorte, y escapa comillas", () => {
  const b = formatDocBlock(doc('a"b.pdf', "# Hola", { pages: 3, truncated: true }));
  assert.match(b, /^<documento nombre="a&quot;b\.pdf" formato="markdown" paginas="3" recortado="true">/);
  assert.match(b, /# Hola\n<\/documento>$/);
});

test("buildMessageWithDocs sin documentos devuelve el texto intacto", () => {
  assert.equal(buildMessageWithDocs("hola", []), "hola");
  assert.equal(buildMessageWithDocs("hola", undefined), "hola");
});

test("buildMessageWithDocs antepone los documentos al texto", () => {
  const out = buildMessageWithDocs("resume", [doc("n.md", "contenido")]);
  assert.ok(out.indexOf("contenido") < out.indexOf("resume"));
  assert.match(out, /Markdown/);
});

test("buildHistoryContents incluye documentos del historial dentro del presupuesto", () => {
  const msgs = [
    { role: "user", content: "mira", docs: [doc("viejo.md", "x".repeat(100))] },
    { role: "assistant", content: "ok" },
    { role: "user", content: "y ahora", docs: [doc("nuevo.md", "y".repeat(100))] },
  ];
  const out = buildHistoryContents(msgs, { budget: 150 });
  assert.match(out[2].content, /nuevo\.md/);
  assert.match(out[2].content, /y{100}/);
  assert.doesNotMatch(out[0].content, /x{100}/);
  assert.match(out[0].content, /omitido.*viejo\.md/s);
});

test("buildHistoryContents deja pasar mensajes sin documentos y respeta el límite", () => {
  const msgs = [
    { role: "user", content: "1" },
    { role: "assistant", content: "2" },
    { role: "user", content: "3" },
  ];
  const out = buildHistoryContents(msgs, { limit: 2 });
  assert.deepEqual(out, [
    { role: "assistant", content: "2" },
    { role: "user", content: "3" },
  ]);
});

test("providerSupportsImages acepta APIs directas y cuentas con sesión (sin API key)", () => {
  for (const p of ["anthropic", "openai", "gemini", "ollama", "local_openai", "claude_cli", "codex_cli", "gemini_cli"]) assert.equal(providerSupportsImages(p), true, p);
  for (const p of ["agy_cli", "", undefined]) assert.equal(providerSupportsImages(p), false, String(p));
});

test("canAddAttachment limita cantidad total e imágenes", () => {
  const imgs = (n) => Array.from({ length: n }, (_, i) => ({ kind: "image", name: `i${i}` }));
  assert.equal(canAddAttachment([], { kind: "pdf", name: "a.pdf" }).ok, true);
  assert.equal(canAddAttachment(imgs(4), { kind: "image", name: "x" }).ok, false);
  const many = Array.from({ length: 6 }, (_, i) => ({ kind: "markdown", name: `m${i}` }));
  assert.equal(canAddAttachment(many, { kind: "markdown", name: "z" }).ok, false);
  assert.equal(canAddAttachment([{ kind: "pdf", name: "a.pdf" }], { kind: "pdf", name: "a.pdf" }).ok, false);
});
