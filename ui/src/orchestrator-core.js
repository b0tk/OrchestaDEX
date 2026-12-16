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
