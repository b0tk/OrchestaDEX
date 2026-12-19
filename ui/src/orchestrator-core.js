// VS Code-style workbench: sidebar (left) · editor (center) · bottom panel · chat (right)
export const LAYOUT_LIMITS = Object.freeze({
  leftWidth: [180, 460],
  chatWidth: [300, 760],
  bottomHeight: [120, 600],
});

export const DEFAULT_LAYOUT = Object.freeze({
  leftOpen: true,
  chatOpen: true,
  bottomOpen: false,
  bottomView: "terminal",
  leftWidth: 260,
  chatWidth: 400,
  bottomHeight: 240,
});

const BOTTOM_VIEWS = new Set(["terminal", "logs"]);
const PANELS = { left: "leftOpen", chat: "chatOpen", bottom: "bottomOpen" };

const clampNum = (value, [min, max], fallback) =>
  typeof value === "number" && Number.isFinite(value) ? Math.max(min, Math.min(max, value)) : fallback;

const pickBool = (value, fallback) => (typeof value === "boolean" ? value : fallback);

export function normalizeLayout(raw) {
  const src = raw && typeof raw === "object" ? raw : {};
  return {
    leftOpen: pickBool(src.leftOpen, DEFAULT_LAYOUT.leftOpen),
    chatOpen: pickBool(src.chatOpen, DEFAULT_LAYOUT.chatOpen),
    bottomOpen: pickBool(src.bottomOpen, DEFAULT_LAYOUT.bottomOpen),
    bottomView: BOTTOM_VIEWS.has(src.bottomView) ? src.bottomView : "terminal",
    leftWidth: clampNum(src.leftWidth, LAYOUT_LIMITS.leftWidth, DEFAULT_LAYOUT.leftWidth),
    chatWidth: clampNum(src.chatWidth, LAYOUT_LIMITS.chatWidth, DEFAULT_LAYOUT.chatWidth),
    bottomHeight: clampNum(src.bottomHeight, LAYOUT_LIMITS.bottomHeight, DEFAULT_LAYOUT.bottomHeight),
  };
}

export function togglePanel(layout, panel) {
  const cur = normalizeLayout(layout);
  const key = PANELS[panel];
  return key ? { ...cur, [key]: !cur[key] } : cur;
}

export function openBottomView(layout, view) {
  const cur = normalizeLayout(layout);
  return { ...cur, bottomOpen: true, bottomView: BOTTOM_VIEWS.has(view) ? view : "terminal" };
}

export function resolveScreenMode(search) {
  try {
    const params = new URLSearchParams(String(search || ""));
    return params.get("screen") === "antigravity" ? "antigravity" : "vscode";
  } catch {
    return "vscode";
  }
}

export function filterQuickOpenFiles(files, query, limit = 30) {
  const list = Array.isArray(files) ? files : [];
  const q = String(query || "").trim().toLowerCase();
  if (!q) return list.slice(0, limit);

  const scored = [];
  for (const item of list) {
    const name = String(item?.name || "").toLowerCase();
    const rel = String(item?.rel_path || item?.path || "").toLowerCase();
    if (name.includes(q)) {
      scored.push({ rank: name.startsWith(q) ? 0 : 1, item });
    } else if (rel.includes(q)) {
      scored.push({ rank: 2, item });
    }
  }
  scored.sort((a, b) => a.rank - b.rank || a.item.rel_path.length - b.item.rel_path.length);
  return scored.slice(0, limit).map((s) => s.item);
}

export const DEFAULT_AG_LAYOUT = Object.freeze({
  leftOpen: true,
  rightOpen: false,
  rightTab: "editor", // editor | terminal | logs
  leftWidth: 256,
  rightWidth: 480,
});

const RIGHT_TABS = new Set(["editor", "terminal", "logs"]);

export function openRightPane(agLayout, tab) {
  const cur = agLayout && typeof agLayout === "object" ? agLayout : DEFAULT_AG_LAYOUT;
  return {
    ...DEFAULT_AG_LAYOUT,
    ...cur,
    rightOpen: true,
    rightTab: RIGHT_TABS.has(tab) ? tab : "editor",
  };
}

export function toggleAntigravityPanel(agLayout, side) {
  const cur = agLayout && typeof agLayout === "object" ? agLayout : DEFAULT_AG_LAYOUT;
  if (side === "left") return { ...DEFAULT_AG_LAYOUT, ...cur, leftOpen: !cur.leftOpen };
  if (side === "right") return { ...DEFAULT_AG_LAYOUT, ...cur, rightOpen: !cur.rightOpen };
  return { ...DEFAULT_AG_LAYOUT, ...cur };
}

function firstMatch(models, predicates) {
  for (const pred of predicates) {
    const found = models.find(pred);
    if (found) return found.id;
  }
  return models[0]?.id || "";
}

export function pickOrchestratorPreset(presetId, models) {
  const list = Array.isArray(models) ? models : [];
  if (!list.length) return { planner: "", executor: "", reviewer: "" };

  const isLocal = (m) => m.provider === "ollama" || m.provider === "local_openai";
  const isCloud = (m) => !isLocal(m);

  if (presetId === "full-neon") {
    return {
      planner: firstMatch(list, [
        (m) => m.model === "gemini-4-neon-high",
        (m) => m.model === "gemini-4-neon-xhigh",
        (m) => m.model.includes("neon"),
        isCloud,
      ]),
      executor: firstMatch(list, [
        (m) => m.model === "gemini-4-neon-medium",
        (m) => m.model === "gemini-4-neon-high",
        (m) => m.model.includes("neon"),
        isCloud,
      ]),
      reviewer: firstMatch(list, [
        (m) => m.model === "gemini-4-neon-low",
        (m) => m.model === "gemini-4-carbon-high",
        (m) => m.model.includes("neon"),
        isCloud,
      ]),
    };
  }

  if (presetId === "hybrid-local") {
    return {
      planner: firstMatch(list, [
        (m) => m.model === "gemini-4-neon-high",
        (m) => m.model.includes("neon"),
        isCloud,
      ]),
      executor: firstMatch(list, [
        isLocal,
        (m) => m.provider === "claude_cli",
      ]),
      reviewer: firstMatch(list, [
        (m) => m.model === "gemini-4-carbon-high",
        (m) => m.model === "claude_cli:opus" || m.model === "opus",
        isCloud,
      ]),
    };
  }

  // Default: "neon-claude"
  return {
    planner: firstMatch(list, [
      (m) => m.model === "gemini-4-neon-high",
      (m) => m.model.includes("neon"),
      (m) => m.model.includes("hydrogen"),
      isCloud,
    ]),
    executor: firstMatch(list, [
      (m) => m.id === "claude_cli:sonnet",
      (m) => m.provider === "claude_cli",
      (m) => m.provider === "codex_cli",
      (m) => m.model === "gemini-4-hydrogen-high",
    ]),
    reviewer: firstMatch(list, [
      (m) => m.model === "gemini-4-carbon-high",
      (m) => m.id === "claude_cli:opus",
      (m) => m.model.includes("carbon"),
      isCloud,
    ]),
  };
}

export function createOrchestratorMessage(runId, stageLabels = {}) {
  const makeStage = (label) => ({
    label: label || "",
    status: "pending", // pending | running | done | error
    content: "",
    error: null,
  });

  return {
    role: "orchestrator",
    label: "Orquestador Multi-IA",
    runId,
    edits: [],
    stages: {
      planner: makeStage(stageLabels.planner),
      executor: makeStage(stageLabels.executor),
      reviewer: stageLabels.reviewer ? makeStage(stageLabels.reviewer) : null,
    },
  };
}

export function reduceOrchestratorChunk(msg, payload) {
  if (!msg || msg.role !== "orchestrator" || !payload) return msg;
  const stageKey = payload.stage;
  if (!msg.stages || !msg.stages[stageKey]) return msg;

  const prev = msg.stages[stageKey];
  const nextStatus = payload.error
    ? "error"
    : payload.done
      ? "done"
      : "running";

  return {
    ...msg,
    stages: {
      ...msg.stages,
      [stageKey]: {
        ...prev,
        status: nextStatus,
        content: payload.delta ? prev.content + payload.delta : prev.content,
        error: payload.error || prev.error,
      },
    },
  };
}

export function stripFileEditMarkers(text) {
  return String(text ?? "")
    .replace(/<<<FILE:[^>]+>>>[\s\S]*?<<<END>>>/g, "")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

export function getOrchestratorPrimaryResponse(msg) {
  const stages = msg?.stages || {};
  const list = [
    { key: "planner", label: "Planificando…", doneLabel: "Planificado", data: stages.planner },
    { key: "executor", label: "Ejecutando…", doneLabel: "Ejecutado", data: stages.executor },
    { key: "reviewer", label: "Revisando…", doneLabel: "Revisado", data: stages.reviewer },
  ].filter((s) => Boolean(s.data));

  const totalSteps = list.length;
  const completedSteps = list.filter((s) => s.data.status === "done").length;
  const running = list.find((s) => s.data.status === "running");
  const errored = list.find((s) => s.data.status === "error");

  const statusLabel = errored
    ? `Error en ${errored.key}`
    : running
      ? running.label
      : completedSteps === totalSteps && totalSteps > 0
        ? "Completado"
        : "En cola…";

  const execText = stripFileEditMarkers(stages.executor?.content || "");
  const planText = stripFileEditMarkers(stages.planner?.content || "");
  const primaryText = execText || planText;
  const reviewText = stripFileEditMarkers(stages.reviewer?.content || "");

  return {
    isRunning: Boolean(running),
    statusLabel,
    completedSteps,
    totalSteps,
    primaryText,
    reviewText,
    steps: list,
  };
}

const LANG_TO_EXT = {
  rust: "rs",
  rs: "rs",
  lua: "lua",
  javascript: "js",
  js: "js",
  typescript: "ts",
  ts: "ts",
  jsx: "jsx",
  tsx: "tsx",
  python: "py",
  py: "py",
  html: "html",
  css: "css",
  scss: "scss",
  json: "json",
  sql: "sql",
  markdown: "md",
  md: "md",
  bash: "sh",
  sh: "sh",
  zsh: "sh",
  shell: "sh",
  toml: "toml",
  yaml: "yml",
  yml: "yml",
  cpp: "cpp",
  "c++": "cpp",
  c: "c",
  go: "go",
  java: "java",
};

export function extractCodeArtifacts(text) {
  const src = String(text ?? "");
  if (!src) return [];
  const artifacts = [];

  const fileRe = /<<<FILE:([^>\n]+)>>>\r?\n([\s\S]*?)<<<END>>>/g;
  let m;
  while ((m = fileRe.exec(src)) !== null) {
    const filename = m[1].trim();
    if (!filename) continue;
    const ext = filename.includes(".") ? filename.split(".").pop().toLowerCase() : "";
    artifacts.push({
      filename,
      ext,
      lang: ext || "text",
      content: m[2],
      isFileEdit: true,
    });
  }

  const fenceRe = /```([^\n`]*)\r?\n([\s\S]*?)```/g;
  let snippetIdx = 0;
  while ((m = fenceRe.exec(src)) !== null) {
    const tag = (m[1] || "").trim();
    if (!tag) continue;
    const cleanTag = tag.split(/\s+/)[0];
    if (cleanTag.includes(".")) {
      const ext = cleanTag.split(".").pop().toLowerCase();
      artifacts.push({
        filename: cleanTag,
        ext,
        lang: ext,
        content: m[2],
        isFileEdit: false,
      });
    } else {
      const key = cleanTag.toLowerCase();
      const ext = LANG_TO_EXT[key];
      if (!ext) continue;
      snippetIdx += 1;
      artifacts.push({
        filename: `snippet-${snippetIdx}.${ext}`,
        ext,
        lang: key,
        content: m[2],
        isFileEdit: false,
      });
    }
  }

  return artifacts;
}

function escapeHtml(s) {
  return String(s ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function renderInlineMarkdown(escapedLine) {
  const codeTokens = [];
  const withPlaceholders = escapedLine.replace(/`([^`]+)`/g, (_, code) => {
    const idx = codeTokens.length;
    codeTokens.push(`<code class="md-inline-code">${code}</code>`);
    return `\u0000CODE${idx}\u0000`;
  });
  const withBold = withPlaceholders
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/\*([^*]+)\*/g, "<em>$1</em>");
  return withBold.replace(/\u0000CODE(\d+)\u0000/g, (_, idx) => codeTokens[Number(idx)] || "");
}

function renderHeading(trimmed) {
  const match = trimmed.match(/^(#{1,4})\s+(.+)$/);
  if (!match) return null;
  const level = match[1].length;
  const inner = renderInlineMarkdown(escapeHtml(match[2]));
  if (level <= 2) return `<h2 class="md-h2">${inner}</h2>`;
  if (level === 3) return `<h3 class="md-h3">${inner}</h3>`;
  return `<h4 class="md-h">${inner}</h4>`;
}

function parseTableCells(line) {
  return line
    .trim()
    .replace(/^\|/, "")
    .replace(/\|$/, "")
    .split("|")
    .map((c) => renderInlineMarkdown(escapeHtml(c.trim())));
}

function renderTextSegment(raw) {
  const lines = raw.split(/\r?\n/);
  const out = [];
  let i = 0;

  while (i < lines.length) {
    const trimmed = lines[i].trim();
    if (!trimmed) {
      i++;
      continue;
    }

    if (/^---+$/.test(trimmed)) {
      out.push('<hr class="md-hr" />');
      i++;
      continue;
    }

    const heading = renderHeading(trimmed);
    if (heading) {
      out.push(heading);
      i++;
      continue;
    }

    // Markdown table: header row + separator row (|---|---|)
    if (
      trimmed.includes("|") &&
      i + 1 < lines.length &&
      /^\|?[\s:-]+\|[\s|:-]*$/.test(lines[i + 1].trim())
    ) {
      const headers = parseTableCells(lines[i]);
      i += 2;
      const rows = [];
      while (i < lines.length && lines[i].includes("|") && lines[i].trim()) {
        rows.push(parseTableCells(lines[i]));
        i++;
      }
      const thead = `<thead><tr>${headers.map((h) => `<th>${h}</th>`).join("")}</tr></thead>`;
      const tbody = `<tbody>${rows.map((r) => `<tr>${r.map((c) => `<td>${c}</td>`).join("")}</tr>`).join("")}</tbody>`;
      out.push(`<div class="md-table-wrap"><table class="md-table">${thead}${tbody}</table></div>`);
      continue;
    }

    if (/^>\s?/.test(trimmed)) {
      const quoteLines = [];
      while (i < lines.length && /^>\s?/.test(lines[i].trim())) {
        quoteLines.push(lines[i].trim().replace(/^>\s?/, ""));
        i++;
      }
      const alertMatch = quoteLines[0]?.match(/^\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]$/i);
      if (alertMatch) {
        const kind = alertMatch[1].toLowerCase();
        const body = quoteLines
          .slice(1)
          .map((l) => renderInlineMarkdown(escapeHtml(l)))
          .join("<br>");
        out.push(
          `<div class="md-alert md-alert--${kind}"><div class="md-alert-title">${kind.toUpperCase()}</div><div>${body}</div></div>`
        );
      } else {
        const body = quoteLines.map((l) => renderInlineMarkdown(escapeHtml(l))).join("<br>");
        out.push(`<blockquote class="md-quote">${body}</blockquote>`);
      }
      continue;
    }

    if (/^[-*]\s+/.test(trimmed)) {
      const items = [];
      while (i < lines.length && /^[-*]\s+/.test(lines[i].trim())) {
        items.push(`<li>${renderInlineMarkdown(escapeHtml(lines[i].trim().replace(/^[-*]\s+/, "")))}</li>`);
        i++;
      }
      out.push(`<ul class="md-list md-ul">${items.join("")}</ul>`);
      continue;
    }

    if (/^\d+\.\s+/.test(trimmed)) {
      const start = Number(trimmed.match(/^(\d+)\./)[1]) || 1;
      const items = [];
      while (i < lines.length && /^\d+\.\s+/.test(lines[i].trim())) {
        items.push(`<li>${renderInlineMarkdown(escapeHtml(lines[i].trim().replace(/^\d+\.\s+/, "")))}</li>`);
        i++;
      }
      out.push(`<ol class="md-list md-ol"${start > 1 ? ` start="${start}"` : ""}>${items.join("")}</ol>`);
      continue;
    }

    const paraLines = [];
    while (
      i < lines.length &&
      lines[i].trim() &&
      !/^(#{1,4}\s+|>\s?|[-*]\s+|\d+\.\s+|---+$)/.test(lines[i].trim())
    ) {
      paraLines.push(renderInlineMarkdown(escapeHtml(lines[i])));
      i++;
    }
    out.push(`<p class="md-p">${paraLines.join("<br>")}</p>`);
  }

  return out.join("");
}

export function renderSafeMarkdown(text) {
  const src = String(text ?? "");
  if (!src) return "";

  const fenceRe = /```([^\n`]*)\r?\n([\s\S]*?)```/g;
  let out = "";
  let lastIndex = 0;
  let match;

  while ((match = fenceRe.exec(src)) !== null) {
    if (match.index > lastIndex) {
      out += renderTextSegment(src.slice(lastIndex, match.index));
    }
    const rawTag = (match[1] || "").trim();
    const lang = escapeHtml(rawTag || "código");
    const code = escapeHtml(match[2]);
    out += `<div class="md-code-wrap"><div class="md-code-head"><span>${lang}</span><div class="row-gap"><button class="btn-xs md-copy-btn" data-open-code="${lang}" type="button">Abrir</button><button class="btn-xs md-copy-btn" data-copy-code="1" type="button">Copiar</button></div></div><pre class="md-code"><code>${code}</code></pre></div>`;
    lastIndex = fenceRe.lastIndex;
  }

  if (lastIndex < src.length) {
    out += renderTextSegment(src.slice(lastIndex));
  }
  return out;
}

export function deriveConversationTitle(text, maxLen = 54) {
  const cleaned = String(text ?? "")
    .replace(/\s+/g, " ")
    .replace(/^[\s#\-*>]+/, "")
    .trim();
  if (!cleaned) return "Nueva conversación";
  if (cleaned.length <= maxLen) return cleaned;
  return `${cleaned.slice(0, maxLen).trimEnd()}…`;
}

export function partitionConversationsByProject(conversations = [], workspaceRoot = null) {
  const list = Array.isArray(conversations) ? [...conversations] : [];
  list.sort((a, b) => String(b?.updated_at || "").localeCompare(String(a?.updated_at || "")));

  if (!workspaceRoot) {
    return { projectConvs: [], otherConvs: list };
  }
  const projectConvs = [];
  const otherConvs = [];
  for (const c of list) {
    if (c?.project_path === workspaceRoot) {
      projectConvs.push(c);
    } else {
      otherConvs.push(c);
    }
  }
  return { projectConvs, otherConvs };
}

export function buildHistoryDigestForOrchestrator(messages = [], maxTurns = 6) {
  if (!Array.isArray(messages) || !messages.length) return "";
  const lines = [];
  const recent = messages.slice(-Math.max(1, maxTurns));
  for (const m of recent) {
    if (!m) continue;
    let body = "";
    if (m.role === "orchestrator") {
      body = getOrchestratorPrimaryResponse(m).primaryText || "";
    } else {
      body = stripFileEditMarkers(m.content || "");
    }
    const clean = body.trim();
    if (!clean) continue;
    const roleLabel = m.role === "user" ? "Usuario" : "Asistente";
    lines.push(`${roleLabel}: ${clean.slice(0, 1200)}`);
  }
  if (!lines.length) return "";
  return `Historial reciente de esta conversación:\n${lines.join("\n\n")}`;
}

// ==================== v0.3.1 · Ruteo automático por pregunta y tokens ====================

const USAGE_KEY_BY_PROVIDER = {
  claude_cli: "claude",
  codex_cli: "chatgpt",
  gemini_cli: "google",
  agy_cli: "google",
  anthropic: "anthropic_api",
  openai: "openai_api",
  gemini: "gemini_api",
  ollama: "local",
  local_openai: "local",
};

export function usageKeyForProvider(provider) {
  return USAGE_KEY_BY_PROVIDER[provider] || "otros";
}

/** rapida = pregunta corta / prosa · codigo = cambios o dudas de código · compleja = diseño, varios pasos o mucho texto */
export function classifyPrompt(text) {
  const t = String(text || "");
  const complex =
    /(arquitectura|diseñ[ae]|planific|migra|refactoriz|audita|analiza (el|todo|la)|varios archivos|paso a paso|estrategia|compar[ae]|optimiza todo|desde cero)/i;
  const code =
    /```|\b(function|func|class|def|error|bug|fix|arregla|corrige|implementa|compila|test|script|código|codigo|code|stack ?trace|exception|lua|javascript|js|c#|java|sql|api|endpoint|regex|nginx|systemctl|bash)\b|[{};]\s*$|\w+\.(js|ts|lua|cs|java|rs|py|json|cfg|yml|yaml|sh)\b/im;
  if (t.length > 1200 || complex.test(t)) return "compleja";
  if (code.test(t)) return "codigo";
  return t.length <= 400 ? "rapida" : "codigo";
}

/** fast (barato/rápido) · balanced · deep (más capaz y más caro en tokens) */
export function modelTier(m) {
  const s = `${m?.id || ""} ${m?.model || ""} ${m?.label || ""}`.toLowerCase();
  if (/(haiku|flash|-low\b|\blow\b|[-\s]mini\b|nano|small|\b[1-8]b\b|:[1-8]b)/.test(s)) return "fast";
  if (/(opus|\bpro\b|-pro\b|xhigh|-high\b|\bhigh\b|\bo3\b(?!-mini)|\bo1\b)/.test(s)) return "deep";
  return "balanced";
}

const TIER_FIT = {
  rapida: { fast: 1, balanced: 0.6, deep: 0.25 },
  codigo: { balanced: 1, deep: 0.75, fast: 0.45 },
  compleja: { deep: 1, balanced: 0.7, fast: 0.2 },
};

function usageFor(model, usageList) {
  const key = usageKeyForProvider(model?.provider);
  const u = (Array.isArray(usageList) ? usageList : []).find((x) => x.key === key);
  if (key === "local") return { ratio: 0.85, exhausted: false }; // ilimitada, pero suele ser menos capaz
  if (!u) return { ratio: 1, exhausted: false };
  return { ratio: Number(u.remaining_ratio) || 0, exhausted: Boolean(u.exhausted) };
}

/** Ordena modelos del más conveniente al menos conveniente para la tarea. Los agotados van al final. */
export function rankModelsForTask(models, usageList, task = "codigo") {
  const fit = TIER_FIT[task] || TIER_FIT.codigo;
  return (Array.isArray(models) ? models : [])
    .map((m, idx) => {
      const u = usageFor(m, usageList);
      const score = u.exhausted ? -1 : 0.6 * (fit[modelTier(m)] ?? 0.5) + 0.4 * u.ratio;
      return { m, score, idx };
    })
    .sort((a, b) => b.score - a.score || a.idx - b.idx)
    .map((x) => x.m);
}

/** Pipeline Auto: planner capaz, executor según la tarea, reviewer barato (o ninguno en preguntas rápidas). */
export function pickAutoPipeline(models, usageList, prompt) {
  const task = classifyPrompt(prompt);
  const first = (t) => rankModelsForTask(models, usageList, t)[0]?.id || "";
  return {
    task,
    planner: first(task === "rapida" ? "codigo" : "compleja"),
    executor: first(task === "rapida" ? "rapida" : task),
    reviewer: task === "rapida" ? "" : first("rapida"),
  };
}

/** Alternativas para cambiar solas si la IA principal se queda sin tokens. */
export function fallbackModels(models, usageList, task, excludeIds = [], limit = 4) {
  const skip = new Set(excludeIds.filter(Boolean));
  return rankModelsForTask(models, usageList, task)
    .filter((m) => !skip.has(m.id) && !usageFor(m, usageList).exhausted)
    .slice(0, limit);
}

export function formatTokens(n) {
  const v = Number(n) || 0;
  if (v >= 1_000_000) return `${(v / 1_000_000).toFixed(v >= 10_000_000 ? 0 : 1)}M`;
  if (v >= 1_000) return `${Math.round(v / 1_000)}k`;
  return String(v);
}

/**
 * Determina si el listener `dblclick` manual del header debe alternar maximizado.
 * En Tauri v2, cualquier elemento con `data-tauri-drag-region` propio ya dispara
 * `toggleMaximize` en el segundo `mousedown` (`e.detail === 2`); volver a invocarlo
 * en `dblclick` revierte inmediatamente la acción.
 */
export function shouldHandleHeaderDblClickMaximize(target) {
  if (!target || typeof target.hasAttribute !== "function") return false;
  if (target.hasAttribute("data-tauri-drag-region")) return false;
  if (
    typeof target.closest === "function" &&
    target.closest("button, input, select, textarea, a, .chip-btn, .win-controls")
  ) {
    return false;
  }
  return true;
}

// ───────────── Adjuntos del chat (0.4.2) ─────────────
// Los PDF llegan ya convertidos a Markdown desde Rust; aquí solo se arma el texto
// que ve la IA. Las imágenes viajan aparte (base64) y no pasan por estas funciones.

export const MAX_ATTACHMENTS = 6;
export const MAX_IMAGE_ATTACHMENTS = 4;
/** Caracteres de Markdown que se reenvían en total al reconstruir el historial. */
export const DOC_HISTORY_CHAR_BUDGET = 150_000;

const attr = (s) => String(s ?? "").replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;");

export function formatDocBlock(doc) {
  const pages = doc.pages ? ` paginas="${Number(doc.pages)}"` : "";
  const cut = doc.truncated ? ` recortado="true"` : "";
  return `<documento nombre="${attr(doc.name)}" formato="markdown"${pages}${cut}>\n${doc.markdown ?? ""}\n</documento>`;
}

export function buildMessageWithDocs(text, docs) {
  if (!Array.isArray(docs) || docs.length === 0) return text;
  const blocks = docs.map(formatDocBlock).join("\n\n");
  return `Documentos adjuntos (convertidos a Markdown):\n\n${blocks}\n\n${text}`;
}

/**
 * Historial para el modelo. Los documentos se reenvían de los mensajes más
 * recientes a los más antiguos hasta agotar el presupuesto; el resto se
 * sustituye por una nota para no desbordar el contexto.
 */
export function buildHistoryContents(messages, { limit = 10, budget = DOC_HISTORY_CHAR_BUDGET } = {}) {
  const recent = messages.filter((m) => m.role === "user" || m.role === "assistant").slice(-limit);
  let left = budget;
  const out = new Array(recent.length);
  for (let i = recent.length - 1; i >= 0; i--) {
    const m = recent[i];
    const docs = Array.isArray(m.docs) ? m.docs : [];
    const kept = [];
    const dropped = [];
    for (const d of docs) {
      const size = (d.markdown ?? "").length;
      if (size <= left) {
        kept.push(d);
        left -= size;
      } else {
        dropped.push(d.name);
      }
    }
    let content = buildMessageWithDocs(m.content, kept);
    if (dropped.length) {
      content = `[Adjunto omitido por límite de contexto: ${dropped.join(", ")}]\n\n${content}`;
    }
    out[i] = { role: m.role, content };
  }
  return out;
}

/** Espejo de `provider_supports_images` (Rust): APIs directas y cuentas con sesión (sin API key). */
export function providerSupportsImages(provider) {
  return ["anthropic", "openai", "gemini", "ollama", "local_openai", "claude_cli", "codex_cli", "gemini_cli"].includes(provider);
}

export function canAddAttachment(current, next) {
  if (current.length >= MAX_ATTACHMENTS) {
    return { ok: false, reason: `Máximo ${MAX_ATTACHMENTS} adjuntos por mensaje.` };
  }
  if (next.kind === "image" && current.filter((a) => a.kind === "image").length >= MAX_IMAGE_ATTACHMENTS) {
    return { ok: false, reason: `Máximo ${MAX_IMAGE_ATTACHMENTS} imágenes por mensaje.` };
  }
  if (current.some((a) => a.name === next.name && a.kind === next.kind)) {
    return { ok: false, reason: `«${next.name}» ya está adjunto.` };
  }
  return { ok: true };
}
