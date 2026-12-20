let invoke;
let listen;

function pathBaseName(p) {
  return String(p || "")
    .replace(/[\\/]+$/, "")
    .split(/[\\/]/)
    .pop() || "";
}

function isAbsolutePath(p) {
  const s = String(p || "");
  return s.startsWith("/") || /^[A-Za-z]:[\\/]/.test(s) || s.startsWith("\\\\");
}

function joinFsPath(root, rel) {
  const cleanRoot = String(root || "").replace(/[\\/]+$/, "");
  const cleanRel = String(rel || "").replace(/^[\\/]+/, "");
  if (!cleanRoot) return cleanRel;
  const sep = cleanRoot.includes("\\") && !cleanRoot.includes("/") ? "\\" : "/";
  const normalizedRel = sep === "\\" ? cleanRel.replaceAll("/", "\\") : cleanRel;
  return `${cleanRoot}${sep}${normalizedRel}`;
}

const state = {
  sideTab: "home", // home | gentle | migrate | git_ssh | skills | accounts
  platformOs: "macos",
  shellName: "zsh",
  orchTuneOpen: false,
  workspaceRoot: null,
  workspaceFiles: [],
  gitFiles: [],
  recentProjects: [],
  dirEntries: [],
  currentDir: null,
  sshHosts: [],
  activeSsh: null, // { alias, home_dir }
  remoteEntries: [],
  remoteDir: "/",
  tabs: [], // { id, name, path, content, dirty, isRemote, sshTarget, isPreview }
  activeTabId: null,
  cmInstance: null,
  ptyId: null,
  mainTerm: null,
  logs: [],
  models: [],
  discovery: null,
  auth: null,
  skills: [],
  githubSkillResults: [],
  plugins: [],
  chatMode: "orchestrator", // chat | orchestrator
  loopMode: false, // bucle de IA (0.5.1); solo en IA directa con carpeta abierta
  orchPresetApplied: false,
  orchManualOverride: false,
  usage: [], // tokens restantes por IA (usage://update)
  usageEditKey: null,
  layout: { leftOpen: true, rightOpen: false, rightTab: "editor", leftWidth: 256, rightWidth: 480 },
  projectTreeExpanded: false,
  expandedDirs: {},
  projectGit: null,
  projectConfig: null,
  projectLocalSkills: [],
  messages: [],
  savedConversations: [],
  activeConversationId: null,
  activeConversationTitle: "",
  activeConversationCreatedAt: null,
  activeConversationProject: null,
  activeRunId: null,
  streamingMsgIndex: null,
  searchResults: [],
  gentle: null,
  migrationScan: null,
  migrationFilter: "all",
  activeMigratedContext: null,
  authErrors: {},
  authStatusText: {},
  authBusy: {},
  authUrl: {},
  updateInfo: null,
};

function escapeHtml(s) {
  return String(s ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function showToast(msg, isError = false) {
  const root = document.getElementById("toast-root");
  const el = document.createElement("div");
  el.className = `toast${isError ? " toast--danger" : ""}`;
  el.textContent = msg;
  root.appendChild(el);
  setTimeout(() => el.remove(), isError ? 8000 : 4000);
}

function addWorkLog(entry) {
  state.logs.push(entry);
  if (state.logs.length > 400) state.logs.shift();
  renderLogs();
}

function renderLogs() {
  const html = state.logs
    .map(
      (l) => `
    <div class="log-row">
      <span class="log-ts">${escapeHtml(l.ts)}</span>
      <span class="log-src">[${escapeHtml(l.source)}]</span>
      <span class="log-lvl--${escapeHtml(l.level)}">${escapeHtml(l.message)}</span>
    </div>
  `
    )
    .join("");

  const mainLogs = document.getElementById("logs-list");
  if (mainLogs) {
    mainLogs.innerHTML = html || `<span class="muted-xs">Sin logs todavía…</span>`;
    mainLogs.scrollTop = mainLogs.scrollHeight;
  }
}

function allSelectableModels() {
  const list = [];
  const seen = new Set();
  const pushUnique = (m) => {
    if (!m?.id || seen.has(m.id)) return;
    seen.add(m.id);
    list.push(m);
  };

  // 1. Browser-authenticated sessions (normal email/password login, zero API keys)
  if (state.auth?.claude?.connected) {
    pushUnique({ id: "claude_cli:sonnet", label: "Claude Sonnet (Sesión)", provider: "claude_cli", model: "sonnet", endpoint: null });
    pushUnique({ id: "claude_cli:opus", label: "Claude Opus (Sesión)", provider: "claude_cli", model: "opus", endpoint: null });
    pushUnique({ id: "claude_cli:haiku", label: "Claude Haiku (Sesión)", provider: "claude_cli", model: "haiku", endpoint: null });
  }
  if (state.auth?.chatgpt?.connected) {
    pushUnique({ id: "codex_cli:default", label: "ChatGPT / Codex (Sesión)", provider: "codex_cli", model: "default", endpoint: null });
  }
  if (state.auth?.gemini?.connected) {
    const liveAgy = (state.discovery?.models || []).filter((m) => m.provider === "agy_cli");
    if (liveAgy.length) {
      for (const m of liveAgy) pushUnique(m);
    } else if (state.discovery?.agy_cli_path) {
      const fallbackAgy = [
        ["gemini-4-neon-low", "Gemini 4 Neon · Flash (Low)"],
        ["gemini-4-neon-medium", "Gemini 4 Neon · Mid"],
        ["gemini-4-neon-high", "Gemini 4 Neon · High"],
        ["gemini-4-neon-xhigh", "Gemini 4 Neon · XHigh"],
        ["gemini-4-hydrogen-low", "Gemini 4 Hydrogen · Flash (Low)"],
        ["gemini-4-hydrogen-medium", "Gemini 4 Hydrogen · Mid"],
        ["gemini-4-hydrogen-high", "Gemini 4 Hydrogen · High"],
        ["gemini-4-hydrogen-xhigh", "Gemini 4 Hydrogen · XHigh"],
        ["gemini-4-carbon-low", "Gemini 4 Carbon · Flash (Low)"],
        ["gemini-4-carbon-medium", "Gemini 4 Carbon · Mid"],
        ["gemini-4-carbon-high", "Gemini 4 Carbon · High"],
      ];
      for (const [model, label] of fallbackAgy) {
        pushUnique({ id: `agy_cli:${model}`, label, provider: "agy_cli", model, endpoint: "cli://agy" });
      }
    }
    pushUnique({ id: "gemini_cli:gemini-2.5-flash", label: "Gemini 2.5 Flash (Sesión Google)", provider: "gemini_cli", model: "gemini-2.5-flash", endpoint: null });
    pushUnique({ id: "gemini_cli:gemini-2.5-pro", label: "Gemini 2.5 Pro (Sesión Google)", provider: "gemini_cli", model: "gemini-2.5-pro", endpoint: null });
  }

  // 2. Local & LAN discovered models (Ollama / LM Studio / vLLM)
  if (state.discovery?.models) {
    for (const m of state.discovery.models) {
      if (m.provider !== "agy_cli") pushUnique(m);
    }
  }

  // 3. Optional API Keys (only if user configured them in Avanzado)
  if (state.auth?.has_anthropic_key) {
    pushUnique({ id: "anthropic:claude-sonnet-4-20250514", label: "Claude Sonnet 4 (API)", provider: "anthropic", model: "claude-sonnet-4-20250514", endpoint: null });
  }
  if (state.auth?.has_gemini_key) {
    pushUnique({ id: "gemini:gemini-2.5-flash", label: "Gemini 2.5 Flash (API)", provider: "gemini", model: "gemini-2.5-flash", endpoint: null });
    pushUnique({ id: "gemini:gemini-2.5-pro", label: "Gemini 2.5 Pro (API)", provider: "gemini", model: "gemini-2.5-pro", endpoint: null });
  }
  if (state.auth?.has_openai_key) {
    pushUnique({ id: "openai:gpt-4o", label: "ChatGPT GPT-4o (API)", provider: "openai", model: "gpt-4o", endpoint: null });
    pushUnique({ id: "openai:o3-mini", label: "ChatGPT o3-mini (API)", provider: "openai", model: "o3-mini", endpoint: null });
  }
  return list;
}

function renderModelSelects() {
  const models = allSelectableModels();
  const sb = document.getElementById("sb-models");
  if (sb) sb.textContent = `${models.length} modelos listos`;

  const optionsHtml = models.length
    ? models.map((m) => `<option value="${escapeHtml(m.id)}">${escapeHtml(m.label)}</option>`).join("")
    : `<option value="">Configura una IA o inicia Ollama</option>`;

  for (const id of ["select-chat-model", "select-planner", "select-executor", "select-reviewer"]) {
    const sel = document.getElementById(id);
    if (!sel) continue;
    const prev = sel.value;
    if (id === "select-reviewer") {
      sel.innerHTML = `<option value="">(Sin reviewer)</option>${optionsHtml}`;
    } else if (id === "select-chat-model" && models.length) {
      sel.innerHTML = `<option value="auto">✨ Auto · según pregunta y tokens</option>${optionsHtml}`;
    } else {
      sel.innerHTML = optionsHtml;
    }
    if (prev && [...sel.options].some((o) => o.value === prev)) sel.value = prev;
  }

  if (!state.orchManualOverride && !state.orchPresetApplied && models.length && window.OrchestaCore) {
    const presetSel = document.getElementById("select-orch-preset");
    applyOrchestratorPreset(presetSel?.value || "auto", true);
    state.orchPresetApplied = true;
  }
}

function applyOrchestratorPreset(presetId, silent = false) {
  if (!window.OrchestaCore) return;
  const models = allSelectableModels();
  const pick =
    presetId === "auto"
      ? window.OrchestaCore.pickAutoPipeline(models, state.usage, "implementa el cambio")
      : window.OrchestaCore.pickOrchestratorPreset(presetId, models);
  const pEl = document.getElementById("select-planner");
  const eEl = document.getElementById("select-executor");
  const rEl = document.getElementById("select-reviewer");
  if (pEl && pick.planner) pEl.value = pick.planner;
  if (eEl && pick.executor) eEl.value = pick.executor;
  if (rEl && pick.reviewer) rEl.value = pick.reviewer;

  document.querySelectorAll("[data-orch-preset]").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.orchPreset === presetId);
  });

  if (!silent && pick.planner) {
    const labelOf = (id) => models.find((m) => m.id === id)?.label || id || "—";
    showToast(`Pipeline: ${labelOf(pick.planner)} → ${labelOf(pick.executor)} → ${labelOf(pick.reviewer)}`);
  }
}

function findModelTargetById(id) {
  const m = allSelectableModels().find((x) => x.id === id);
  if (!m) return null;
  return toModelTarget(m);
}

function toModelTarget(m) {
  return { provider: m.provider, model: m.model, endpoint: m.endpoint || null, label: m.label || m.model };
}

/** Elige IA principal + alternativas para cambiar solas si se quedan sin tokens. */
function resolveDirectTarget(selValue, promptText) {
  const core = window.OrchestaCore;
  const models = allSelectableModels();
  if (!core || !models.length) return { primary: findModelTargetById(selValue), fallbacks: [], task: "codigo" };
  const task = core.classifyPrompt(promptText);
  const primaryModel =
    selValue === "auto" || !models.some((m) => m.id === selValue)
      ? core.rankModelsForTask(models, state.usage, task)[0]
      : models.find((m) => m.id === selValue);
  const fallbacks = core.fallbackModels(models, state.usage, task, [primaryModel?.id]).map(toModelTarget);
  return { primary: primaryModel ? toModelTarget(primaryModel) : null, fallbacks, task };
}

function usageKeysInUse() {
  const core = window.OrchestaCore;
  const keys = new Set(allSelectableModels().map((m) => core?.usageKeyForProvider(m.provider)));
  for (const u of state.usage) if (u.used_tokens > 0 || u.exhausted) keys.add(u.key);
  return state.usage.filter((u) => keys.has(u.key));
}

function renderUsagePanel() {
  const box = document.getElementById("usage-panel");
  if (!box || !window.OrchestaCore) return;
  const fmt = window.OrchestaCore.formatTokens;
  const hhmm = (secs) => new Date(secs * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  const rows = usageKeysInUse();
  if (!rows.length) {
    box.innerHTML = `<span class="muted-xs">Conecta una IA en Cuentas para ver sus tokens.</span>`;
    return;
  }
  box.innerHTML = rows
    .map((u) => {
      const pct = Math.round((u.unlimited ? 1 : u.remaining_ratio) * 100);
      const level = u.unlimited ? "ok" : u.exhausted ? "out" : pct < 20 ? "low" : pct < 50 ? "mid" : "ok";
      const right = u.unlimited
        ? "∞ local"
        : u.exhausted
          ? `Sin tokens · ${hhmm(u.exhausted_until || u.resets_at)}`
          : `${u.source === "api" ? "" : "~"}${fmt(u.remaining_tokens)} / ${fmt(u.budget_tokens)}`;
      const editing = state.usageEditKey === u.key && !u.unlimited;
      return `
        <div class="usage-row usage-row--${level}">
          <button class="usage-head" data-usage-key="${escapeHtml(u.key)}" type="button" title="${
            u.unlimited ? "Modelo local: sin límite" : `Reinicia ${hhmm(u.resets_at)} · ${u.source === "api" ? "dato real de la API" : "estimado"}`
          }">
            <span class="usage-name">${escapeHtml(u.label)}</span>
            <span class="usage-val">${escapeHtml(right)}</span>
          </button>
          <div class="usage-bar"><span style="width:${pct}%"></span></div>
          ${
            editing
              ? `<div class="usage-edit">
                   <label>Tokens <input id="usage-budget" class="input" type="number" min="1" step="10" value="${Math.round(u.budget_tokens / 1000)}" />k</label>
                   <label>cada <input id="usage-hours" class="input" type="number" min="1" max="744" value="${u.window_hours}" />h</label>
                   <button class="btn-xs" data-usage-save="${escapeHtml(u.key)}" type="button">Guardar</button>
                   <button class="btn-xs" data-usage-reset="${escapeHtml(u.key)}" type="button">Reiniciar</button>
                 </div>`
              : ""
          }
        </div>`;
    })
    .join("");

  box.querySelectorAll("[data-usage-key]").forEach((b) =>
    b.addEventListener("click", () => {
      state.usageEditKey = state.usageEditKey === b.dataset.usageKey ? null : b.dataset.usageKey;
      renderUsagePanel();
    })
  );
  box.querySelector("[data-usage-save]")?.addEventListener("click", async (e) => {
    const key = e.currentTarget.dataset.usageSave;
    const budgetK = Number(document.getElementById("usage-budget")?.value) || 0;
    const hours = Number(document.getElementById("usage-hours")?.value) || 5;
    state.usage = await invoke("set_usage_budget", { key, budgetTokens: Math.round(budgetK * 1000), windowHours: hours });
    state.usageEditKey = null;
    renderUsagePanel();
  });
  box.querySelector("[data-usage-reset]")?.addEventListener("click", async (e) => {
    state.usage = await invoke("reset_usage", { key: e.currentTarget.dataset.usageReset });
    state.usageEditKey = null;
    renderUsagePanel();
  });
}

async function refreshDiscoveryAndAuth() {
  const [disc, auth, skills, plugins, sshHosts, recents, gentle, migrationScan, savedConvs] = await Promise.all([
    invoke("discover_models"),
    invoke("get_auth_status"),
    invoke("list_skills"),
    invoke("list_plugins"),
    invoke("list_ssh_hosts"),
    invoke("list_recent_projects"),
    invoke("get_gentle_state"),
    invoke("scan_migration_sources"),
    invoke("list_conversations", { projectPath: null }),
  ]);
  state.discovery = disc;
  state.auth = auth;
  state.usage = await invoke("get_usage").catch(() => state.usage);
  state.skills = skills;
  state.plugins = plugins;
  state.sshHosts = sshHosts;
  state.recentProjects = recents;
  state.gentle = gentle;
  state.migrationScan = migrationScan;
  state.savedConversations = Array.isArray(savedConvs) ? savedConvs : [];

  const activeSkills = skills.filter((s) => s.enabled).length;
  const ctxSkills = document.getElementById("ctx-skills-count");
  if (ctxSkills) ctxSkills.textContent = `${activeSkills} skills activas`;

  const gentlePill = document.getElementById("ctx-gentle-pill");
  if (gentle?.config && gentlePill) {
    const count = gentle.config.enabled_skills?.length || 0;
    gentlePill.textContent = gentle.config.enabled ? `Gentle · ON (${count})` : "Gentle · OFF";
    gentlePill.classList.toggle("chip--ssh", gentle.config.enabled);
    gentlePill.classList.toggle("chip--muted", !gentle.config.enabled);
  }

  const connectedCount = [
    auth?.claude?.connected,
    auth?.chatgpt?.connected,
    auth?.gemini?.connected,
    auth?.github?.connected,
  ].filter(Boolean).length;
  const accBtn = document.getElementById("btn-header-accounts");
  if (accBtn) {
    accBtn.textContent = connectedCount > 0 ? `${connectedCount} ${connectedCount === 1 ? "cuenta" : "cuentas"}` : "Iniciar sesión";
    accBtn.classList.toggle("chip--ssh", connectedCount > 0);
  }

  renderModelSelects();
  renderLeftSidebar();
}

function applyChatModeUi() {
  const isOrch = state.chatMode !== "chat";
  document.getElementById("mode-chat")?.classList.toggle("active", !isOrch);
  document.getElementById("mode-orch")?.classList.toggle("active", isOrch);
  document.getElementById("select-orch-preset")?.classList.toggle("hidden", !isOrch);
  document.getElementById("btn-orch-tune")?.classList.toggle("hidden", !isOrch);
  document.getElementById("select-chat-model")?.classList.toggle("hidden", isOrch);
  document.getElementById("ctx-fast-toggle")?.classList.toggle("hidden", isOrch);
  if (!isOrch) document.getElementById("orch-bar")?.classList.add("hidden");
  const fast = !isOrch && isFastDirect();
  // En modo rápido no se envían Gentle ni el árbol del proyecto: ocultamos esos controles.
  document.getElementById("ctx-gentle-pill")?.classList.toggle("hidden", fast);
  document.getElementById("ctx-tree")?.closest("label")?.classList.toggle("hidden", fast);
  const input = document.getElementById("chat-input");
  if (input) input.placeholder = isOrch ? t("composer.placeholder") : fast ? t("composer.placeholder.fast") : t("composer.placeholder.direct");
}

function isFastDirect() {
  const el = document.getElementById("ctx-fast");
  return el ? el.checked : true;
}

function syncProjectOrchestratorToUi() {
  const orch = state.projectConfig?.orchestrator;
  if (!orch) return;

  const isOrch = orch.mode !== "chat";
  state.chatMode = isOrch ? "orchestrator" : "chat";
  applyChatModeUi();

  const pEl = document.getElementById("select-planner");
  const eEl = document.getElementById("select-executor");
  const rEl = document.getElementById("select-reviewer");
  const cEl = document.getElementById("select-chat-model");
  if (pEl && orch.planner_model && [...pEl.options].some((o) => o.value === orch.planner_model)) pEl.value = orch.planner_model;
  if (eEl && orch.executor_model && [...eEl.options].some((o) => o.value === orch.executor_model)) eEl.value = orch.executor_model;
  if (rEl && orch.reviewer_model && [...rEl.options].some((o) => o.value === orch.reviewer_model)) rEl.value = orch.reviewer_model;
  if (cEl && orch.chat_model && [...cEl.options].some((o) => o.value === orch.chat_model)) cEl.value = orch.chat_model;

  document.querySelectorAll("[data-orch-preset]").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.orchPreset === orch.preset);
  });
  const presetSel = document.getElementById("select-orch-preset");
  if (presetSel && [...presetSel.options].some((o) => o.value === orch.preset)) presetSel.value = orch.preset;
}

async function persistCurrentProjectOrchestrator() {
  if (!state.workspaceRoot || !state.projectConfig) return;
  state.projectConfig.orchestrator = {
    mode: state.chatMode,
    preset:
      (state.orchManualOverride ? "custom" : document.getElementById("select-orch-preset")?.value || "auto"),
    planner_model: document.getElementById("select-planner")?.value || "",
    executor_model: document.getElementById("select-executor")?.value || "",
    reviewer_model: document.getElementById("select-reviewer")?.value || "",
    chat_model: document.getElementById("select-chat-model")?.value || "",
  };
  try {
    const payload = await invoke("save_project_config", { config: state.projectConfig });
    state.projectConfig = payload.config;
    state.projectLocalSkills = payload.local_skills || [];
  } catch {
    // ignore read-only project dirs
  }
}

async function persistActiveConversation() {
  if (!state.messages.length || !invoke) return;
  if (!state.activeConversationId) {
    state.activeConversationId = `conv_${Date.now()}_${Math.random().toString(36).slice(2, 8)}`;
  }
  if (!state.activeConversationCreatedAt) {
    state.activeConversationCreatedAt = new Date().toISOString();
  }
  if (!state.activeConversationTitle) {
    const firstUser = state.messages.find((m) => m.role === "user" && m.content);
    state.activeConversationTitle = window.OrchestaCore
      ? window.OrchestaCore.deriveConversationTitle(firstUser?.content || "Nueva conversación")
      : (firstUser?.content || "Nueva conversación").slice(0, 54);
  }
  if (!state.activeConversationProject && state.workspaceRoot) {
    state.activeConversationProject = state.workspaceRoot;
  }

  const conversation = {
    id: state.activeConversationId,
    title: state.activeConversationTitle,
    project_path: state.activeConversationProject || null,
    created_at: state.activeConversationCreatedAt,
    updated_at: new Date().toISOString(),
    messages: state.messages,
  };
  await invoke("save_conversation", { conversation });
  state.savedConversations = await invoke("list_conversations", { projectPath: null });
  renderLeftSidebar();
}

async function openSavedConversation(id) {
  const conv = await invoke("load_conversation", { id });
  state.activeConversationId = conv.id;
  state.activeConversationTitle = conv.title || "Conversación";
  state.activeConversationCreatedAt = conv.created_at || null;
  state.activeConversationProject = conv.project_path || null;
  state.activeMigratedContext = null;
  state.messages = Array.isArray(conv.messages) ? conv.messages : [];

  if (conv.project_path && conv.project_path !== state.workspaceRoot) {
    try {
      await openProjectFolder(conv.project_path, { preserveConversation: true });
    } catch {
      // ignore if project directory no longer exists
    }
  }
  renderChatMessages();
  renderLeftSidebar();
}

async function openProjectFolder(folderPath, opts = {}) {
  const { preserveConversation = false } = opts;
  const target = folderPath || (await invoke("pick_folder"));
  if (!target) return;
  if (
    !preserveConversation &&
    state.activeConversationId &&
    state.activeConversationProject &&
    state.activeConversationProject !== target
  ) {
    state.activeConversationId = null;
    state.activeConversationTitle = "";
    state.activeConversationCreatedAt = null;
    state.activeConversationProject = null;
    state.messages = [];
    state.activeMigratedContext = null;
    renderChatMessages();
  }
  state.workspaceRoot = target;
  state.currentDir = target;
  state.activeSsh = null;
  state.projectTreeExpanded = false;
  state.expandedDirs = {};
  state.recentProjects = await invoke("add_recent_project", { path: target });

  const projName = target.split(/[\\/]/).pop() || target;
  const wsPill = document.getElementById("workspace-pill");
  if (wsPill) {
    wsPill.textContent = projName;
    wsPill.classList.remove("chip--muted");
    wsPill.classList.add("chip--ssh");
  }
  const badge = document.getElementById("orch-project-badge");
  if (badge) {
    badge.textContent = `Proyecto: ${projName}`;
    badge.classList.remove("chip--muted");
    badge.classList.add("chip--ssh");
  }

  const [entries, git, projState, gitFiles, wsFiles] = await Promise.all([
    invoke("list_dir", { path: target }),
    invoke("git_info", { root: target }),
    invoke("get_project_config", { projectPath: target }),
    invoke("git_status_files", { root: target }),
    invoke("list_workspace_files", { root: target }),
  ]);
  state.dirEntries = entries;
  state.projectGit = git;
  state.projectConfig = projState?.config || null;
  state.projectLocalSkills = projState?.local_skills || [];
  state.gitFiles = gitFiles || [];
  state.workspaceFiles = wsFiles || [];

  syncProjectOrchestratorToUi();
  const activeCount = state.projectConfig?.override_skills
    ? (state.projectConfig.enabled_skills?.length || 0)
    : state.skills.filter((s) => s.enabled).length + state.projectLocalSkills.length;
  const ctxSkills = document.getElementById("ctx-skills-count");
  if (ctxSkills) ctxSkills.textContent = `${activeCount} skills`;

  renderLeftSidebar();
  state.savedConversations = await invoke("list_conversations", { projectPath: null }).catch(() => state.savedConversations);
  renderLeftSidebar();
  restartPty(target, null);
}

async function openFileInTab(filePath, name, isRemote = false, sshTarget = null) {
  const existing = state.tabs.find((t) => t.path === filePath && t.sshTarget === sshTarget && !t.isPreview);
  if (existing) {
    state.activeTabId = existing.id;
    renderEditorTabs();
    loadTabIntoCodeMirror(existing);
    openRightPane("editor");
    return;
  }

  try {
    const content = isRemote
      ? await invoke("ssh_read_file", { target: sshTarget, remotePath: filePath })
      : await invoke("read_text_file", { path: filePath });

    const tab = {
      id: `${sshTarget || "local"}:${filePath}`,
      name,
      path: filePath,
      content,
      dirty: false,
      isRemote,
      sshTarget,
      isPreview: false,
    };
    state.tabs.push(tab);
    state.activeTabId = tab.id;
    renderEditorTabs();
    loadTabIntoCodeMirror(tab);
    openRightPane("editor");
  } catch (err) {
    showToast(String(err), true);
  }
}

function openGeneratedArtifactInEditor(artifact) {
  if (!artifact || !artifact.content) return;
  const name = artifact.filename.split(/[\\/]/).pop() || artifact.filename;
  const id = `preview:${artifact.filename}`;
  const existing = state.tabs.find((t) => t.id === id);
  if (existing) {
    existing.content = artifact.content;
    state.activeTabId = existing.id;
  } else {
    state.tabs.push({
      id,
      name,
      path: artifact.filename,
      content: artifact.content,
      dirty: false,
      isRemote: false,
      sshTarget: null,
      isPreview: true,
    });
    state.activeTabId = id;
  }
  renderEditorTabs();
  loadTabIntoCodeMirror(state.tabs.find((t) => t.id === state.activeTabId));
  openRightPane("editor");
}

function loadTabIntoCodeMirror(tab) {
  const empty = document.getElementById("editor-empty");
  const host = document.getElementById("cm-host");
  const crumb = document.getElementById("editor-breadcrumb");
  const applyBtn = document.getElementById("btn-apply-snippet");
  if (!tab) {
    empty.classList.remove("hidden");
    host.classList.add("hidden");
    crumb?.classList.add("hidden");
    applyBtn?.classList.add("hidden");
    return;
  }
  empty.classList.add("hidden");
  host.classList.remove("hidden");
  applyBtn?.classList.toggle("hidden", !tab.isPreview);
  if (crumb) {
    const rel =
      state.workspaceRoot && tab.path.startsWith(state.workspaceRoot + "/")
        ? tab.path.slice(state.workspaceRoot.length + 1)
        : tab.path;
    crumb.textContent = `${tab.isPreview ? "Vista previa · " : tab.isRemote ? `ssh:${tab.sshTarget} · ` : ""}${rel}`;
    crumb.classList.remove("hidden");
  }

  if (!state.cmInstance) {
    state.cmInstance = window.NVEditor.create(host, {
      content: tab.content,
      filename: tab.name,
      onChange: (val) => {
        const cur = state.tabs.find((t) => t.id === state.activeTabId);
        if (cur && cur.content !== val) {
          cur.content = val;
          cur.dirty = true;
          renderEditorTabs();
        }
      },
      onSave: saveActiveTab,
    });
  } else {
    state.cmInstance.setDoc(tab.content, tab.name);
  }
}

async function saveActiveTab() {
  const tab = state.tabs.find((t) => t.id === state.activeTabId);
  if (!tab) return;
  try {
    if (tab.isRemote) {
      await invoke("ssh_write_file", {
        target: tab.sshTarget,
        remotePath: tab.path,
        content: tab.content,
      });
    } else {
      await invoke("write_text_file", { path: tab.path, content: tab.content });
    }
    tab.dirty = false;
    renderEditorTabs();
    showToast(`Guardado: ${tab.name}`);
  } catch (err) {
    showToast(String(err), true);
  }
}

function renderEditorTabs() {
  const el = document.getElementById("editor-tabs");
  el.innerHTML = state.tabs
    .map(
      (t) => `
    <button class="editor-tab ${t.id === state.activeTabId ? "active" : ""}" data-tab-id="${escapeHtml(t.id)}" type="button">
      <span>${t.isRemote ? "ssh:" : ""}${escapeHtml(t.name)}${t.dirty ? " ●" : ""}</span>
      <span class="tab-close" data-close-id="${escapeHtml(t.id)}">✕</span>
    </button>
  `
    )
    .join("");

  el.querySelectorAll("[data-tab-id]").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      if (e.target.dataset.closeId) return;
      const tab = state.tabs.find((t) => t.id === btn.dataset.tabId);
      if (tab) {
        state.activeTabId = tab.id;
        renderEditorTabs();
        loadTabIntoCodeMirror(tab);
      }
    });
  });

  el.querySelectorAll("[data-close-id]").forEach((x) => {
    x.addEventListener("click", (e) => {
      e.stopPropagation();
      const cid = x.dataset.closeId;
      state.tabs = state.tabs.filter((t) => t.id !== cid);
      if (state.activeTabId === cid) {
        state.activeTabId = state.tabs[0]?.id || null;
        loadTabIntoCodeMirror(state.tabs.find((t) => t.id === state.activeTabId) || null);
      }
      renderEditorTabs();
    });
  });
}

function loadSavedLayout() {
  try {
    const raw = localStorage.getItem("orchestadex.layout.v3");
    if (raw) {
      const parsed = JSON.parse(raw);
      state.layout = {
        leftOpen: typeof parsed.leftOpen === "boolean" ? parsed.leftOpen : true,
        rightOpen: typeof parsed.rightOpen === "boolean" ? parsed.rightOpen : false,
        rightTab: ["editor", "terminal", "logs"].includes(parsed.rightTab) ? parsed.rightTab : "editor",
        leftWidth: typeof parsed.leftWidth === "number" ? Math.max(190, Math.min(440, parsed.leftWidth)) : 256,
        rightWidth: typeof parsed.rightWidth === "number" ? Math.max(300, Math.min(820, parsed.rightWidth)) : 480,
      };
    }
  } catch {
    // ignore invalid storage
  }
}

function clampPanelWidthsForWindow(layout) {
  const shell = document.querySelector(".ag-shell");
  if (!shell) return layout;
  const totalW = shell.getBoundingClientRect().width;
  if (!totalW) return layout;

  const fixed = 16 + (layout.leftOpen ? 6 : 0) + (layout.rightOpen ? 6 : 0) + 340;
  const budget = Math.max(190, totalW - fixed);
  let leftWidth = layout.leftWidth;
  let rightWidth = layout.rightWidth;

  if (layout.leftOpen && layout.rightOpen) {
    leftWidth = Math.max(190, Math.min(leftWidth, Math.max(190, budget - 300)));
    rightWidth = Math.max(300, Math.min(rightWidth, Math.max(300, budget - leftWidth)));
  } else if (layout.leftOpen) {
    leftWidth = Math.max(190, Math.min(leftWidth, budget));
  } else if (layout.rightOpen) {
    rightWidth = Math.max(300, Math.min(rightWidth, budget));
  }
  return { ...layout, leftWidth, rightWidth };
}

function applyLayout() {
  const layout = clampPanelWidthsForWindow(state.layout);
  state.layout = layout;

  const leftPanel = document.getElementById("panel-left");
  const leftSplit = document.getElementById("splitter-left");
  const rightPanel = document.getElementById("panel-right");
  const rightSplit = document.getElementById("splitter-right");

  leftPanel?.classList.toggle("hidden", !layout.leftOpen);
  leftSplit?.classList.toggle("hidden", !layout.leftOpen);
  if (leftPanel && layout.leftWidth) leftPanel.style.width = `${layout.leftWidth}px`;

  rightPanel?.classList.toggle("hidden", !layout.rightOpen);
  rightSplit?.classList.toggle("hidden", !layout.rightOpen);
  if (rightPanel && layout.rightWidth) rightPanel.style.width = `${layout.rightWidth}px`;

  document.getElementById("btn-toggle-left")?.setAttribute("aria-pressed", String(layout.leftOpen));
  document.getElementById("btn-toggle-right")?.setAttribute("aria-pressed", String(layout.rightOpen));
  document.getElementById("btn-toggle-term")?.setAttribute(
    "aria-pressed",
    String(layout.rightOpen && layout.rightTab === "terminal")
  );

  const tab = layout.rightTab || "editor";
  const isEd = tab === "editor";
  const isTerm = tab === "terminal";
  const isLogs = tab === "logs";

  document.getElementById("right-tab-editor")?.classList.toggle("active", isEd);
  document.getElementById("right-tab-term")?.classList.toggle("active", isTerm);
  document.getElementById("right-tab-logs")?.classList.toggle("active", isLogs);
  document.getElementById("stage-editor")?.classList.toggle("hidden", !isEd);
  document.getElementById("stage-terminal")?.classList.toggle("hidden", !isTerm);
  document.getElementById("stage-logs")?.classList.toggle("hidden", !isLogs);

  if (layout.rightOpen && isTerm) {
    ensureTerminalMounted();
  }
  if (layout.rightOpen) {
    setTimeout(() => state.mainTerm?.fitAddon.fit(), 0);
  }

  try {
    localStorage.setItem("orchestadex.layout.v3", JSON.stringify(layout));
  } catch {
    // ignore storage quota errors
  }
}

function openRightPane(tab = "editor") {
  state.layout = window.OrchestaCore
    ? window.OrchestaCore.openRightPane(state.layout, tab)
    : { ...state.layout, rightOpen: true, rightTab: tab };
  applyLayout();
}

async function ensureTerminalMounted() {
  const container = document.getElementById("xterm-host");
  if (!container) return;

  if (!state.mainTerm) {
    state.mainTerm = window.NVTerm.create(container);
    state.mainTerm.term.onData((data) => {
      if (state.ptyId) invoke("pty_write", { id: state.ptyId, data });
    });
  }

  state.mainTerm?.fitAddon.fit();

  if (!state.ptyId) {
    await restartPty(state.workspaceRoot, state.activeSsh?.alias || null);
  }
}

async function restartPty(cwd, sshTarget) {
  if (state.ptyId) {
    await invoke("pty_kill", { id: state.ptyId });
    state.ptyId = null;
  }
  const cols = state.mainTerm?.term?.cols || 90;
  const rows = state.mainTerm?.term?.rows || 26;
  state.ptyId = await invoke("pty_spawn", { cwd, sshTarget, cols, rows });
  document.getElementById("term-label").textContent = sshTarget
    ? `ssh ${sshTarget}`
    : cwd
      ? `${state.shellName} · ${pathBaseName(cwd) || cwd}`
      : `${state.shellName} local`;
}

function setSidebarTab(tab) {
  state.sideTab = tab;
  state.layout.leftOpen = true;
  document.querySelectorAll(".dock-btn").forEach((b) => {
    b.classList.toggle("active", b.dataset.side === tab);
  });
  applyLayout();
  renderLeftSidebar();
}

function renderLeftSidebar() {
  const body = document.getElementById("left-body");
  if (!body) return;

  if (state.sideTab === "home") {
    const renderTreeEntries = (entries) =>
      entries
        .map((e) => {
          const isOpen = e.is_dir && Boolean(state.expandedDirs[e.path]);
          const children = isOpen ? state.expandedDirs[e.path] || [] : [];
          return `
            <div>
              <button class="tree-item" data-entry-path="${escapeHtml(e.path)}" data-entry-dir="${e.is_dir}" data-entry-name="${escapeHtml(e.name)}" type="button">
                <span>${e.is_dir ? (isOpen ? "▾" : "▸") : "•"}</span>
                <span class="tree-name">${escapeHtml(e.name)}</span>
              </button>
              ${isOpen ? `<div class="tree-children">${renderTreeEntries(children)}</div>` : ""}
            </div>
          `;
        })
        .join("");

    const projName = state.workspaceRoot ? state.workspaceRoot.split(/[\\/]/).pop() || state.workspaceRoot : null;
    const extConvs = state.migrationScan?.conversations || [];
    const partitioned = window.OrchestaCore
      ? window.OrchestaCore.partitionConversationsByProject(state.savedConversations, state.workspaceRoot)
      : { projectConvs: [], otherConvs: state.savedConversations };

    const renderConvRow = (c, showProjectTag) => {
      const tag = showProjectTag && c.project_path ? c.project_path.split(/[\\/]/).pop() : "";
      const isAct = c.id === state.activeConversationId;
      return `
        <div class="conv-row${isAct ? " active" : ""}">
          <button class="conv-main-btn" data-saved-conv="${escapeHtml(c.id)}" type="button">
            <span class="tree-name">${escapeHtml(c.title)}</span>
            ${tag ? `<span class="conv-meta">${escapeHtml(tag)} · ${c.message_count}</span>` : `<span class="conv-meta">${c.message_count}</span>`}
          </button>
          <div class="conv-actions">
            <button class="conv-act-btn" data-rename-conv="${escapeHtml(c.id)}" title="Renombrar" type="button">✎</button>
            <button class="conv-act-btn" data-del-conv="${escapeHtml(c.id)}" title="Eliminar" type="button">✕</button>
          </div>
        </div>
      `;
    };

    const nativeHtml = state.workspaceRoot
      ? `
        <div class="conv-group-label">Este proyecto (${partitioned.projectConvs.length})</div>
        ${
          partitioned.projectConvs.length
            ? partitioned.projectConvs.slice(0, 20).map((c) => renderConvRow(c, false)).join("")
            : `<span class="muted-xs" style="padding:2px 6px">Sin conversaciones aún en este proyecto.</span>`
        }
        ${
          partitioned.otherConvs.length
            ? `<div class="conv-group-label">Recientes</div>
               ${partitioned.otherConvs.slice(0, 12).map((c) => renderConvRow(c, true)).join("")}`
            : ""
        }
      `
      : state.savedConversations.length
        ? state.savedConversations.slice(0, 24).map((c) => renderConvRow(c, true)).join("")
        : `<span class="muted-xs">Envía un mensaje para guardar tu historial automáticamente.</span>`;

    body.innerHTML = `
      <div class="side-title-row">
        <span class="side-label">Proyecto activo</span>
        <button id="btn-open-folder" class="btn-xs" type="button">${projName ? "Cambiar" : "Abrir"}</button>
      </div>
      ${
        projName
          ? `<div class="side-card project-card">
               <div class="side-title-row">
                 <strong class="tree-name">${escapeHtml(projName)}</strong>
                 <div class="row-gap">
                   ${state.projectGit?.is_repo ? `<span class="chip chip--ssh">${escapeHtml(state.projectGit.branch)}</span>` : ""}
                   <button id="btn-proj-config" class="btn-xs" type="button" title="Skills y Orquestador de este proyecto">Config</button>
                 </div>
               </div>
               <button id="btn-toggle-proj-tree" class="tree-item project-explorer-toggle" type="button">
                 <span>${state.projectTreeExpanded ? "▾ Ocultar archivos" : `▸ Explorar archivos (${state.dirEntries.length})`}</span>
               </button>
               ${
                 state.projectTreeExpanded
                   ? `<div class="row-gap">
                        <input id="input-ws-search" class="input" type="text" placeholder="Buscar en proyecto…" />
                        <button id="btn-new-file" class="btn-xs" type="button">+</button>
                      </div>
                      <div id="ws-search-list" class="tree-list"></div>
                      <div class="tree-list">${renderTreeEntries(state.dirEntries)}</div>`
                   : ""
               }
             </div>`
          : `<div class="side-card">
               <span class="muted-xs">Opcional: abre una carpeta si quieres trabajar sobre un proyecto local.</span>
             </div>`
      }
      <div class="side-title-row">
        <span class="side-label">Tokens por IA</span>
        <span class="muted-xs" title="Clic en una IA para ajustar su presupuesto">Auto</span>
      </div>
      <div id="usage-panel" class="usage-panel"></div>
      <div class="side-title-row">
        <span class="side-label">Conversaciones</span>
      </div>
      <div class="tree-list">
        ${nativeHtml}
      </div>
      ${
        extConvs.length
          ? `<details class="side-card">
               <summary class="muted-xs" style="cursor:pointer">Importadas (Antigravity / Claude · ${extConvs.length})</summary>
               <div class="tree-list" style="margin-top:6px">
                 ${extConvs
                   .slice(0, 14)
                   .map(
                     (c) => `
                   <button class="tree-item" data-ag-conv="${escapeHtml(c.id)}" data-ag-src="${escapeHtml(c.source)}" type="button">
                     <span class="chip ${c.source === "claude" ? "badge--claude" : "badge--agy"}">${c.source === "claude" ? "C" : "A"}</span>
                     <span class="tree-name">${escapeHtml(c.title)}</span>
                   </button>
                 `
                   )
                   .join("")}
               </div>
             </details>`
          : ""
      }
      ${
        state.recentProjects.length
          ? `<section class="recent-panel" aria-labelledby="recent-panel-title">
               <header class="recent-panel-head">
                 <span id="recent-panel-title" class="recent-panel-title">Proyectos recientes</span>
                 <span class="recent-panel-count">${Math.min(state.recentProjects.length, 5)}</span>
               </header>
               <div class="recent-panel-list">
                 ${state.recentProjects
                   .slice(0, 5)
                   .map((p) => {
                     const parts = p.split(/[\\/]/).filter(Boolean);
                     const name = parts.pop() || p;
                     const where = parts.slice(-2).join("/");
                     return `<button class="recent-item ${p === state.workspaceRoot ? "active" : ""}" data-recent="${escapeHtml(p)}" type="button" title="${escapeHtml(p)}">
                       <span class="recent-ico" aria-hidden="true">▸</span>
                       <span class="recent-text"><span class="recent-name">${escapeHtml(name)}</span>${where ? `<span class="recent-path">${escapeHtml(where)}</span>` : ""}</span>
                     </button>`;
                   })
                   .join("")}
               </div>
             </section>`
          : ""
      }
    `;

    renderUsagePanel();
    document.getElementById("btn-open-folder")?.addEventListener("click", () => openProjectFolder());
    document.getElementById("btn-proj-config")?.addEventListener("click", openProjectConfigModal);
    document.getElementById("btn-toggle-proj-tree")?.addEventListener("click", () => {
      state.projectTreeExpanded = !state.projectTreeExpanded;
      renderLeftSidebar();
    });
    document.getElementById("btn-new-file")?.addEventListener("click", async () => {
      const name = prompt("Nombre del archivo nuevo:");
      if (!name || !state.workspaceRoot) return;
      const full = `${state.workspaceRoot}/${name}`;
      await invoke("create_entry", { path: full, isDir: false });
      state.dirEntries = await invoke("list_dir", { path: state.workspaceRoot });
      state.projectTreeExpanded = true;
      renderLeftSidebar();
      openFileInTab(full, name);
    });
    body.querySelectorAll("[data-saved-conv]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        try {
          await openSavedConversation(btn.dataset.savedConv);
        } catch (err) {
          showToast(String(err), true);
        }
      });
    });
    body.querySelectorAll("[data-rename-conv]").forEach((btn) => {
      btn.addEventListener("click", async (e) => {
        e.stopPropagation();
        const id = btn.dataset.renameConv;
        const curr = state.savedConversations.find((c) => c.id === id)?.title || "";
        const nextTitle = prompt("Nuevo nombre de la conversación:", curr);
        if (!nextTitle || !nextTitle.trim()) return;
        try {
          await invoke("rename_conversation", { id, title: nextTitle.trim() });
          if (state.activeConversationId === id) {
            state.activeConversationTitle = nextTitle.trim();
          }
          state.savedConversations = await invoke("list_conversations", { projectPath: null });
          renderLeftSidebar();
        } catch (err) {
          showToast(String(err), true);
        }
      });
    });
    body.querySelectorAll("[data-del-conv]").forEach((btn) => {
      btn.addEventListener("click", async (e) => {
        e.stopPropagation();
        const id = btn.dataset.delConv;
        try {
          await invoke("delete_conversation", { id });
          if (state.activeConversationId === id) {
            state.activeConversationId = null;
            state.activeConversationTitle = "";
            state.activeConversationCreatedAt = null;
            state.activeConversationProject = null;
            state.messages = [];
            renderChatMessages();
          }
          state.savedConversations = await invoke("list_conversations", { projectPath: null });
          renderLeftSidebar();
        } catch (err) {
          showToast(String(err), true);
        }
      });
    });
    body.querySelectorAll("[data-ag-conv]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        try {
          const loaded = await invoke("load_external_conversation", {
            source: btn.dataset.agSrc,
            conversationId: btn.dataset.agConv,
          });
          await applyLoadedConversation(loaded, true);
          showToast(`Conversación cargada: ${loaded.title}`);
        } catch (err) {
          showToast(String(err), true);
        }
      });
    });
    body.querySelectorAll("[data-recent]").forEach((b) => {
      b.addEventListener("click", () => openProjectFolder(b.dataset.recent));
    });
    body.querySelectorAll("[data-entry-path]").forEach((b) => {
      b.addEventListener("click", async () => {
        const p = b.dataset.entryPath;
        if (b.dataset.entryDir === "true") {
          if (state.expandedDirs[p]) {
            delete state.expandedDirs[p];
          } else {
            state.expandedDirs[p] = await invoke("list_dir", { path: p });
          }
          renderLeftSidebar();
        } else {
          openFileInTab(p, b.dataset.entryName);
        }
      });
    });
    document.getElementById("input-ws-search")?.addEventListener("keydown", async (e) => {
      if (e.key !== "Enter" || !state.workspaceRoot) return;
      const q = e.target.value.trim();
      const listEl = document.getElementById("ws-search-list");
      const matches = await invoke("search_workspace", { root: state.workspaceRoot, query: q });
      listEl.innerHTML = matches
        .slice(0, 15)
        .map(
          (m) => `<button class="tree-item" data-sm-path="${escapeHtml(m.path)}" data-sm-name="${escapeHtml(m.rel_path.split(/[\\/]/).pop())}" type="button"><span class="tree-name">${escapeHtml(m.rel_path)}:${m.line}</span></button>`
        )
        .join("");
      listEl.querySelectorAll("[data-sm-path]").forEach((btn) => {
        btn.addEventListener("click", () => openFileInTab(btn.dataset.smPath, btn.dataset.smName));
      });
    });
  } else if (state.sideTab === "git_ssh") {
    const git = state.projectGit;
    body.innerHTML = `
      <div class="side-title-row">
        <span class="side-label">Git</span>
        <button id="btn-git-refresh" class="btn-xs" type="button" ${!state.workspaceRoot ? "disabled" : ""}>↻</button>
      </div>
      ${
        state.workspaceRoot && git?.is_repo
          ? `<div class="side-card">
               <div class="side-title-row">
                 <span class="chip chip--ssh">${escapeHtml(git.branch)}</span>
                 <span class="muted-xs">${state.gitFiles.length} cambios</span>
               </div>
               <input id="git-commit-msg" class="input" placeholder="Mensaje de commit…" />
               <button id="btn-git-commit" class="btn-primary-sm" type="button">Commit All</button>
               <div class="tree-list">
                 ${state.gitFiles
                   .slice(0, 12)
                   .map(
                     (f) => `<div class="side-title-row"><button class="tree-item" data-git-diff="${escapeHtml(f.rel_path)}" type="button"><span class="chip chip--muted">${escapeHtml(f.status)}</span><span class="tree-name">${escapeHtml(f.rel_path)}</span></button><button class="btn-xs" data-git-open="${escapeHtml(f.path)}" data-git-name="${escapeHtml(f.rel_path.split(/[\\/]/).pop())}" type="button">Ver</button></div>`
                   )
                   .join("") || `<span class="muted-xs">Working tree limpio.</span>`}
               </div>
             </div>`
          : `<div class="side-card"><span class="muted-xs">Abre un proyecto Git para ver cambios y hacer commit.</span></div>`
      }
      <div class="side-title-row">
        <span class="side-label">SSH Remotos</span>
        <button id="btn-ssh-add-toggle" class="btn-xs" type="button">+ Nuevo</button>
      </div>
      <div id="ssh-add-form" class="side-card hidden">
        <input id="ssh-alias" class="input" placeholder="Alias (ej: MiVPS)" />
        <input id="ssh-host" class="input" placeholder="IP / Hostname" />
        <input id="ssh-user" class="input" placeholder="Usuario (ej: root)" value="root" />
        <button id="btn-ssh-save" class="btn-primary-sm" type="button">Guardar host</button>
      </div>
      <div class="side-card">
        <div class="tree-list">
          ${state.sshHosts
            .map(
              (h) => `<button class="tree-item ${state.activeSsh?.alias === h.alias ? "active" : ""}" data-ssh-connect="${escapeHtml(h.alias)}" type="button"><span class="tree-name">${escapeHtml(h.alias)} (${escapeHtml(h.hostname)})</span></button>`
            )
            .join("")}
        </div>
      </div>
      ${
        state.activeSsh
          ? `<div class="side-card">
               <div class="side-title-row">
                 <span class="mono-xs">${escapeHtml(state.activeSsh.alias)}:${escapeHtml(state.remoteDir)}</span>
                 <button id="btn-remote-up" class="btn-xs" type="button">..</button>
               </div>
               <div class="tree-list">
                 ${state.remoteEntries
                   .map(
                     (e) => `<button class="tree-item" data-r-path="${escapeHtml(e.path)}" data-r-dir="${e.is_dir}" data-r-name="${escapeHtml(e.name)}" type="button"><span>${e.is_dir ? "▸" : "•"}</span><span class="tree-name">${escapeHtml(e.name)}</span></button>`
                   )
                   .join("")}
               </div>
             </div>`
          : ""
      }
    `;

    const refreshGit = async () => {
      if (!state.workspaceRoot) return;
      state.projectGit = await invoke("git_info", { root: state.workspaceRoot });
      state.gitFiles = await invoke("git_status_files", { root: state.workspaceRoot });
      renderLeftSidebar();
    };
    document.getElementById("btn-git-refresh")?.addEventListener("click", refreshGit);
    document.getElementById("btn-git-commit")?.addEventListener("click", async () => {
      const msg = document.getElementById("git-commit-msg")?.value.trim();
      if (!msg) return showToast("Escribe un mensaje de commit", true);
      try {
        await invoke("git_commit_all", { root: state.workspaceRoot, message: msg });
        await refreshGit();
        showToast("Commit realizado");
      } catch (err) {
        showToast(String(err), true);
      }
    });
    body.querySelectorAll("[data-git-diff]").forEach((b) => {
      b.addEventListener("click", async () => {
        try {
          const diff = await invoke("git_diff_file", { root: state.workspaceRoot, relPath: b.dataset.gitDiff });
          openSkillModal(`Diff: ${b.dataset.gitDiff}`, diff);
        } catch (err) {
          showToast(String(err), true);
        }
      });
    });
    body.querySelectorAll("[data-git-open]").forEach((b) => {
      b.addEventListener("click", () => openFileInTab(b.dataset.gitOpen, b.dataset.gitName));
    });
    document.getElementById("btn-ssh-add-toggle")?.addEventListener("click", () => {
      document.getElementById("ssh-add-form")?.classList.toggle("hidden");
    });
    document.getElementById("btn-ssh-save")?.addEventListener("click", async () => {
      const alias = document.getElementById("ssh-alias").value.trim();
      const hostname = document.getElementById("ssh-host").value.trim();
      const user = document.getElementById("ssh-user").value.trim() || "root";
      if (!alias || !hostname) return showToast("Completa alias y hostname", true);
      state.sshHosts = await invoke("save_custom_ssh_host", {
        host: { alias, hostname, user, port: 22, identity_file: null, source: "custom" },
      });
      renderLeftSidebar();
      showToast(`Host SSH guardado: ${alias}`);
    });
    body.querySelectorAll("[data-ssh-connect]").forEach((b) => {
      b.addEventListener("click", async () => {
        const alias = b.dataset.sshConnect;
        showToast(`Conectando SSH a ${alias}…`);
        const res = await invoke("ssh_test_connection", { target: alias });
        if (!res.ok) return showToast(res.remote_info, true);
        state.activeSsh = { alias, home_dir: res.home_dir || "/" };
        state.remoteDir = res.home_dir || "/";
        state.remoteEntries = await invoke("ssh_list_dir", {
          target: alias,
          remotePath: state.remoteDir,
        });
        const pill = document.getElementById("ssh-pill");
        if (pill) {
          pill.textContent = `SSH: ${alias} (${res.latency_ms}ms)`;
          pill.classList.remove("hidden");
        }
        renderLeftSidebar();
        restartPty(null, alias);
      });
    });
    document.getElementById("btn-remote-up")?.addEventListener("click", async () => {
      if (!state.activeSsh) return;
      const up = state.remoteDir.split("/").slice(0, -1).join("/") || "/";
      state.remoteDir = up;
      state.remoteEntries = await invoke("ssh_list_dir", {
        target: state.activeSsh.alias,
        remotePath: up,
      });
      renderLeftSidebar();
    });
    body.querySelectorAll("[data-r-path]").forEach((b) => {
      b.addEventListener("click", async () => {
        if (!state.activeSsh) return;
        if (b.dataset.rDir === "true") {
          state.remoteDir = b.dataset.rPath;
          state.remoteEntries = await invoke("ssh_list_dir", {
            target: state.activeSsh.alias,
            remotePath: state.remoteDir,
          });
          renderLeftSidebar();
        } else {
          openFileInTab(b.dataset.rPath, b.dataset.rName, true, state.activeSsh.alias);
        }
      });
    });
  } else if (state.sideTab === "plugins") {
    body.innerHTML = `
      <div class="side-title-row">
        <span class="side-label">Plugins</span>
      </div>
      <div class="side-card">
        <input id="pl-name" class="input" placeholder="Nombre del plugin" />
        <input id="pl-url" class="input" placeholder="URL repo GitHub" />
        <button id="btn-pl-install" class="btn-primary-sm" type="button">Instalar desde GitHub</button>
      </div>
      ${state.plugins
        .map(
          (p) => `
        <div class="side-card">
          <div class="side-title-row">
            <strong>${escapeHtml(p.name)}</strong>
            <button class="btn-xs" data-pl-toggle="${escapeHtml(p.id)}" data-pl-inst="${p.installed}" data-pl-en="${p.enabled}" type="button">
              ${p.installed ? (p.enabled ? "Activo" : "Activar") : "Instalar"}
            </button>
          </div>
          <span class="muted-xs">${escapeHtml(p.description)}</span>
        </div>
      `
        )
        .join("")}
    `;
    document.getElementById("btn-pl-install")?.addEventListener("click", async () => {
      const name = document.getElementById("pl-name").value.trim();
      const repoUrl = document.getElementById("pl-url").value.trim();
      if (!name || !repoUrl) return showToast("Completa nombre y URL", true);
      state.plugins = await invoke("install_custom_plugin", { name, repoUrl });
      renderLeftSidebar();
      showToast(`Plugin instalado: ${name}`);
    });
    body.querySelectorAll("[data-pl-toggle]").forEach((b) => {
      b.addEventListener("click", async () => {
        const id = b.dataset.plToggle;
        const inst = b.dataset.plInst === "true";
        const en = b.dataset.plEn === "true";
        state.plugins = await invoke("toggle_plugin", {
          id,
          installed: true,
          enabled: inst ? !en : true,
        });
        renderLeftSidebar();
      });
    });
  } else if (state.sideTab === "skills") {
    body.innerHTML = `
      <div class="side-title-row">
        <span class="side-label">Skills · GitHub</span>
      </div>
      <div class="side-card">
        <div class="row-gap">
          <input id="skill-q" class="input" placeholder="Buscar skills (ej: rust, fivem, react)…" />
          <button id="btn-skill-search" class="btn-primary-sm" type="button">Buscar</button>
        </div>
        <div id="skill-gh-results" class="tree-list">
          ${state.githubSkillResults
            .map(
              (r) => `
            <div class="side-card">
              <div class="side-title-row">
                <strong class="tree-name">${escapeHtml(r.full_name)}</strong>
                <span class="chip chip--muted">★ ${r.stars}</span>
              </div>
              <span class="muted-xs">${escapeHtml(r.description)}</span>
              <div class="row-gap">
                <button class="btn-xs" data-sk-preview="${escapeHtml(r.full_name)}" data-sk-br="${escapeHtml(r.default_branch)}" type="button">Ver e Instalar</button>
              </div>
            </div>
          `
            )
            .join("")}
        </div>
      </div>
      <span class="side-label">Instaladas (${state.skills.length})</span>
      ${state.skills
        .map(
          (s) => `
        <div class="side-card">
          <div class="side-title-row">
            <strong class="tree-name">${escapeHtml(s.name)}</strong>
            <div class="row-gap">
              <button class="btn-xs" data-sk-tog="${escapeHtml(s.name)}" data-sk-en="${s.enabled}" type="button">${s.enabled ? "Activa" : "Inactiva"}</button>
              <button class="btn-xs" data-sk-del="${escapeHtml(s.name)}" type="button">✕</button>
            </div>
          </div>
          <span class="muted-xs">${escapeHtml(s.source_repo)}</span>
        </div>
      `
        )
        .join("")}
    `;

    const doSearch = async () => {
      const q = document.getElementById("skill-q").value.trim();
      try {
        state.githubSkillResults = await invoke("search_github_skills", { query: q });
        renderLeftSidebar();
      } catch (err) {
        showToast(String(err), true);
      }
    };
    document.getElementById("btn-skill-search")?.addEventListener("click", doSearch);
    document.getElementById("skill-q")?.addEventListener("keydown", (e) => {
      if (e.key === "Enter") doSearch();
    });
    body.querySelectorAll("[data-sk-preview]").forEach((b) => {
      b.addEventListener("click", async () => {
        const repo = b.dataset.skPreview;
        const br = b.dataset.skBr;
        try {
          const content = await invoke("preview_github_skill", { fullName: repo, branch: br });
          openSkillModal(repo, content);
        } catch (err) {
          showToast(String(err), true);
        }
      });
    });
    body.querySelectorAll("[data-sk-tog]").forEach((b) => {
      b.addEventListener("click", async () => {
        state.skills = await invoke("toggle_skill", {
          name: b.dataset.skTog,
          enabled: b.dataset.skEn !== "true",
        });
        document.getElementById("ctx-skills-count").textContent = `${state.skills.filter((s) => s.enabled).length} skills activas`;
        renderLeftSidebar();
      });
    });
    body.querySelectorAll("[data-sk-del]").forEach((b) => {
      b.addEventListener("click", async () => {
        state.skills = await invoke("remove_skill", { name: b.dataset.skDel });
        renderLeftSidebar();
      });
    });
  } else if (state.sideTab === "gentle") {
    const cfg = state.gentle?.config || {
      enabled: true,
      persona: "gentleman",
      work_mode: "auto",
      clarify_first: true,
      test_first: true,
      evidence_budget: "strict",
      dangerous_cmd_safety: true,
      review_lenses: ["review-risk", "review-reliability", "review-resilience", "review-readability"],
      enabled_skills: ["gentle-ai", "gentle-sdd", "gentle-tdd", "gentle-review", "gentle-orchestrator"],
      project_description: "",
    };
    const catalog = state.gentle?.catalog || [];
    const allLenses = ["review-risk", "review-reliability", "review-resilience", "review-readability"];

    body.innerHTML = `
      <div class="side-title-row">
        <span class="side-label">Gentle Skills · Nativo</span>
      </div>
      <span class="muted-xs">Parametriza el harness el Gentleman / ODD integrado en OrchestaDex.</span>

      <div class="side-card">
        <label class="check-row">
          <input id="g-enabled" type="checkbox" ${cfg.enabled ? "checked" : ""} />
          <span><strong>Gentle AI Harness activo</strong></span>
        </label>

        <div class="field-stack">
          <label for="g-persona">Persona</label>
          <select id="g-persona" class="model-select select-full">
            <option value="gentleman" ${cfg.persona === "gentleman" ? "selected" : ""}>el Gentleman · Senior Architect</option>
            <option value="direct" ${cfg.persona === "direct" ? "selected" : ""}>Directo / Minimalista</option>
            <option value="mentor" ${cfg.persona === "mentor" ? "selected" : ""}>Mentor (explica trade-offs)</option>
          </select>
        </div>

        <div class="field-stack">
          <label for="g-work-mode">Modo de trabajo</label>
          <select id="g-work-mode" class="model-select select-full">
            <option value="auto" ${cfg.work_mode === "auto" ? "selected" : ""}>Auto (Small → Inline / Large → ODD)</option>
            <option value="strict_odd" ${cfg.work_mode === "strict_odd" ? "selected" : ""}>Estricto ODD (Spec → Plan → Exec → Verify)</option>
            <option value="fast_inline" ${cfg.work_mode === "fast_inline" ? "selected" : ""}>Rápido Inline</option>
          </select>
        </div>

        <div class="field-stack">
          <label for="g-budget">Evidence Budget</label>
          <select id="g-budget" class="model-select select-full">
            <option value="strict" ${cfg.evidence_budget === "strict" ? "selected" : ""}>Estricto (~3 lookups / path:line)</option>
            <option value="balanced" ${cfg.evidence_budget === "balanced" ? "selected" : ""}>Balanceado</option>
            <option value="unbounded" ${cfg.evidence_budget === "unbounded" ? "selected" : ""}>Sin límite</option>
          </select>
        </div>

        <label class="check-row">
          <input id="g-clarify" type="checkbox" ${cfg.clarify_first ? "checked" : ""} />
          <span>Clarify First (aclarar alcance antes de ejecutar)</span>
        </label>
        <label class="check-row">
          <input id="g-tdd" type="checkbox" ${cfg.test_first ? "checked" : ""} />
          <span>Test-First TDD (RED → GREEN → REFACTOR)</span>
        </label>
        <label class="check-row">
          <input id="g-safety" type="checkbox" ${cfg.dangerous_cmd_safety ? "checked" : ""} />
          <span>Seguridad de comandos peligrosos</span>
        </label>
      </div>

      <div class="side-card">
        <span class="side-label">Review Lenses</span>
        <div class="lens-grid">
          ${allLenses
            .map(
              (l) => `<button class="lens-chip ${cfg.review_lenses?.includes(l) ? "active" : ""}" data-g-lens="${escapeHtml(l)}" type="button">${escapeHtml(l)}</button>`
            )
            .join("")}
        </div>
      </div>

      <div class="side-card">
        <span class="side-label">Skills Nativas (${catalog.length})</span>
        ${catalog
          .map(
            (sk) => `
          <label class="check-row">
            <input type="checkbox" data-g-skill="${escapeHtml(sk.id)}" ${cfg.enabled_skills?.includes(sk.id) ? "checked" : ""} />
            <div>
              <div><strong>${escapeHtml(sk.name)}</strong></div>
              <div class="muted-xs">${escapeHtml(sk.summary)}</div>
            </div>
          </label>
        `
          )
          .join("")}
      </div>

      <div class="side-card">
        <span class="side-label">Descripción / Contexto del Proyecto</span>
        <textarea id="g-desc" class="textarea-sm" placeholder="Describe arquitectura, reglas del proyecto o contexto migrado…">${escapeHtml(cfg.project_description || "")}</textarea>
        <button id="btn-gentle-save" class="btn-primary-sm" type="button">Guardar parámetros Gentle</button>
      </div>
    `;

    body.querySelectorAll("[data-g-lens]").forEach((btn) => {
      btn.addEventListener("click", () => btn.classList.toggle("active"));
    });

    document.getElementById("btn-gentle-save")?.addEventListener("click", async () => {
      const review_lenses = [...body.querySelectorAll("[data-g-lens].active")].map((b) => b.dataset.gLens);
      const enabled_skills = [...body.querySelectorAll("[data-g-skill]:checked")].map((i) => i.dataset.gSkill);
      const nextCfg = {
        enabled: document.getElementById("g-enabled").checked,
        persona: document.getElementById("g-persona").value,
        work_mode: document.getElementById("g-work-mode").value,
        clarify_first: document.getElementById("g-clarify").checked,
        test_first: document.getElementById("g-tdd").checked,
        evidence_budget: document.getElementById("g-budget").value,
        dangerous_cmd_safety: document.getElementById("g-safety").checked,
        review_lenses,
        enabled_skills,
        project_description: document.getElementById("g-desc").value,
      };
      try {
        state.gentle = await invoke("save_gentle_config", { config: nextCfg });
        const gp = document.getElementById("ctx-gentle-pill");
        if (gp) {
          gp.textContent = nextCfg.enabled ? `Gentle · ON (${enabled_skills.length})` : "Gentle · OFF";
          gp.classList.toggle("chip--ssh", nextCfg.enabled);
          gp.classList.toggle("chip--muted", !nextCfg.enabled);
        }
        showToast("Parámetros Gentle guardados");
      } catch (err) {
        showToast(String(err), true);
      }
    });
  } else if (state.sideTab === "migrate") {
    const scan = state.migrationScan;
    const cl = scan?.claude;
    const ag = scan?.antigravity;
    const convs = (scan?.conversations || []).filter(
      (c) => state.migrationFilter === "all" || c.source === state.migrationFilter
    );

    body.innerHTML = `
      <div class="side-title-row">
        <span class="side-label">Migrar / Exportar</span>
        <button id="btn-mig-refresh" class="btn-xs" type="button">Actualizar</button>
      </div>
      <div class="row-gap">
        <button id="btn-mig-export" class="btn-primary-sm" type="button">Exportar…</button>
        <button id="btn-mig-import" class="btn" type="button">Importar .json</button>
      </div>

      <div class="side-card">
        <div class="account-row">
          <div class="account-id">
            <span class="dot ${cl?.detected ? "dot--ok" : "dot--off"}"></span>
            <strong>Claude Code</strong>
          </div>
          <span class="chip chip--muted">${cl?.conversation_count || 0} chats</span>
        </div>
        <span class="muted-xs">${cl?.projects?.length || 0} proyectos · ${cl?.skill_count || 0} skills · ${(cl?.config_files || []).join(", ") || "sin config"}</span>
        <button class="btn-primary-sm" data-mig-source="claude" type="button" ${!cl?.detected ? "disabled" : ""}>Migrar Claude → OrchestaDex</button>
      </div>

      <div class="side-card">
        <div class="account-row">
          <div class="account-id">
            <span class="dot ${ag?.detected ? "dot--ok" : "dot--off"}"></span>
            <strong>Antigravity</strong>
          </div>
          <span class="chip chip--muted">${ag?.conversation_count || 0} chats</span>
        </div>
        <span class="muted-xs">${ag?.projects?.length || 0} proyectos · ${ag?.skill_count || 0} skills · ${(ag?.config_files || []).join(", ") || "sin config"}</span>
        <button class="btn-primary-sm" data-mig-source="antigravity" type="button" ${!ag?.detected ? "disabled" : ""}>Migrar Antigravity → OrchestaDex</button>
      </div>

      <div class="side-title-row">
        <span class="side-label">Conversaciones (${convs.length})</span>
      </div>
      <div class="seg-group">
        <button class="seg-btn ${state.migrationFilter === "all" ? "active" : ""}" data-mig-filter="all" type="button">Todas</button>
        <button class="seg-btn ${state.migrationFilter === "claude" ? "active" : ""}" data-mig-filter="claude" type="button">Claude</button>
        <button class="seg-btn ${state.migrationFilter === "antigravity" ? "active" : ""}" data-mig-filter="antigravity" type="button">Antigravity</button>
      </div>

      <div class="tree-list">
        ${
          convs.length
            ? convs
                .slice(0, 25)
                .map(
                  (c) => `
              <div class="conv-item">
                <div class="side-title-row">
                  <span class="chip ${c.source === "claude" ? "badge--claude" : "badge--agy"}">${c.source === "claude" ? "Claude" : "Antigravity"}</span>
                  <span class="muted-xs">${c.message_count} msgs</span>
                </div>
                <div class="conv-title">${escapeHtml(c.title)}</div>
                <span class="muted-xs">${escapeHtml(c.project_path ? pathBaseName(c.project_path) || c.project_path : "Sin proyecto")}</span>
                <div class="row-gap">
                  <button class="btn-xs" data-load-conv="${escapeHtml(c.id)}" data-load-src="${escapeHtml(c.source)}" type="button">Cargar contexto</button>
                  <button class="btn-xs" data-exp-conv="${escapeHtml(c.id)}" data-exp-src="${escapeHtml(c.source)}" data-exp-title="${escapeHtml(c.title)}" type="button">Exportar</button>
                </div>
              </div>
            `
                )
                .join("")
            : `<span class="muted-xs">No se encontraron conversaciones locales.</span>`
        }
      </div>
    `;

    document.getElementById("btn-mig-refresh")?.addEventListener("click", refreshDiscoveryAndAuth);
    document.getElementById("btn-mig-export")?.addEventListener("click", () => openExportModal("both", null, ""));
    document.getElementById("btn-mig-import")?.addEventListener("click", async () => {
      try {
        const res = await invoke("import_migration_bundle");
        if (!res) return;
        await refreshDiscoveryAndAuth();
        if (res.loaded_conversation) {
          await applyLoadedConversation(res.loaded_conversation, true);
        } else if (res.primary_project_path) {
          await openProjectFolder(res.primary_project_path);
        }
        showToast(res.summary);
      } catch (err) {
        showToast(String(err), true);
      }
    });

    body.querySelectorAll("[data-mig-filter]").forEach((btn) => {
      btn.addEventListener("click", () => {
        state.migrationFilter = btn.dataset.migFilter;
        renderLeftSidebar();
      });
    });

    body.querySelectorAll("[data-mig-source]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const source = btn.dataset.migSource;
        const prev = btn.textContent;
        btn.disabled = true;
        btn.textContent = "Migrando…";
        try {
          const res = await invoke("migrate_from_source", {
            source,
            conversationId: null,
            importProjects: true,
            importSkills: true,
            importConfig: true,
          });
          await refreshDiscoveryAndAuth();
          if (res.loaded_conversation) {
            await applyLoadedConversation(res.loaded_conversation, true);
          } else if (res.primary_project_path) {
            await openProjectFolder(res.primary_project_path);
          }
          showToast(res.summary);
        } catch (err) {
          showToast(String(err), true);
        } finally {
          btn.disabled = false;
          btn.textContent = prev;
        }
      });
    });

    body.querySelectorAll("[data-load-conv]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        try {
          const loaded = await invoke("load_external_conversation", {
            source: btn.dataset.loadSrc,
            conversationId: btn.dataset.loadConv,
          });
          await applyLoadedConversation(loaded, true);
          showToast(`Contexto cargado: ${loaded.title}`);
        } catch (err) {
          showToast(String(err), true);
        }
      });
    });

    body.querySelectorAll("[data-exp-conv]").forEach((btn) => {
      btn.addEventListener("click", () => {
        openExportModal(btn.dataset.expSrc, btn.dataset.expConv, btn.dataset.expTitle);
      });
    });
  } else if (state.sideTab === "xtool") {
    renderXtoolSide(body);
  } else if (state.sideTab === "devices") {
    renderDevicesSide(body);
  } else if (state.sideTab === "accounts") {
    const cl = state.auth?.claude;
    const cg = state.auth?.chatgpt;
    const gm = state.auth?.gemini;
    const gh = state.auth?.github;

    const renderProviderCard = (id, title, connected, account, badge, extraNote = "") => {
      const errInfo = state.authErrors?.[id];
      const busy = Boolean(state.authBusy?.[id]);
      const liveStatus = state.authStatusText?.[id];
      const url = state.authUrl?.[id];
      const sub = connected
        ? account || "Conectado"
        : busy
          ? liveStatus || "Esperando al navegador…"
          : "No conectado";
      let actions;
      if (connected) {
        actions = `<button class="btn-ghost" data-logout-provider="${escapeHtml(id)}" type="button">Salir</button>`;
      } else if (busy) {
        actions = `<button class="btn-ghost" data-cancel-login="${escapeHtml(id)}" type="button">Cancelar</button>`;
      } else {
        actions = `<button class="btn-primary-sm" data-login-provider="${escapeHtml(id)}" type="button">Conectar</button>`;
      }
      return `
      <div class="acct" data-provider-card="${escapeHtml(id)}">
        <div class="acct-row">
          <span class="dot ${connected ? "dot--ok" : busy ? "dot--busy" : "dot--off"}"></span>
          <div class="acct-text">
            <strong>${escapeHtml(title)}</strong>
            <span class="muted-xs">${escapeHtml(sub)}</span>
          </div>
          ${actions}
        </div>
        ${extraNote && !busy ? `<span class="muted-xs">${escapeHtml(extraNote)}</span>` : ""}
        ${
          busy
            ? `<div class="acct-extra">
                 ${url ? `<button class="btn-link" data-copy-login-url="${escapeHtml(id)}" type="button">¿No se abrió? Copiar enlace</button>` : ""}
                 ${
                   id === "claude"
                     ? `<div class="row-gap">
                          <input class="input input--sm" data-login-code-input="${escapeHtml(id)}" placeholder="Pega el código si te lo pide" />
                          <button class="btn-ghost" data-login-code-send="${escapeHtml(id)}" type="button">Enviar</button>
                        </div>`
                     : ""
                 }
               </div>`
            : ""
        }
        ${
          errInfo && !busy
            ? `<div class="auth-error-box">
                 <div class="auth-error-text">${escapeHtml(errInfo.message)}</div>
                 <div class="row-gap">
                   <button class="btn-link" data-copy-auth-err="${escapeHtml(id)}" type="button">Copiar</button>
                   <button class="btn-link" data-open-auth-logs="1" type="button">Logs</button>
                   ${errInfo.cmd ? `<button class="btn-link" data-term-auth="${escapeHtml(id)}" type="button">Usar terminal</button>` : ""}
                 </div>
               </div>`
            : ""
        }
      </div>
    `;
    };

    const missingNpmNotice = "";

    const geminiNote =
      gm?.connected && !state.discovery?.agy_cli_path
        ? "Carbon/Hydrogen/Neon requieren Antigravity CLI."
        : "";

    body.innerHTML = `
      <div class="side-title-row">
        <span class="side-label">Cuentas</span>
      </div>

      ${missingNpmNotice}
      ${renderProviderCard("claude", "Claude", cl?.connected, cl?.account, cl?.detail)}
      ${renderProviderCard("chatgpt", "ChatGPT", cg?.connected, cg?.account, cg?.detail)}
      ${renderProviderCard("gemini", "Google / Gemini", gm?.connected, gm?.account, gm?.detail, geminiNote)}
      ${renderProviderCard("github", "GitHub", gh?.connected, gh?.login ? `@${gh.login}` : "", gh?.auth_source === "browser" ? "Navegador" : gh?.auth_source === "pat" ? "Token" : "")}

      <div class="side-title-row">
        <span class="side-label">Modelos Locales / Red LAN</span>
        <button id="btn-lan-scan" class="btn-xs" type="button">Escanear</button>
      </div>
      <div class="side-card">
        <div class="row-gap">
          <input id="lan-ip" class="input" placeholder="IP LAN (ej: 192.168.1.50)" />
          <button id="btn-lan-add" class="btn-xs" type="button">Agregar</button>
        </div>
        <span class="muted-xs">${state.discovery?.models?.length || 0} modelos detectados en ${escapeHtml((state.discovery?.scanned_hosts || []).join(", "))}</span>
      </div>

      <details class="side-card optional-api-card">
        <summary>API keys (opcional)</summary>
        <input id="key-anthropic" class="input" type="password" placeholder="${state.auth?.has_anthropic_key ? "Anthropic Key guardada" : "Anthropic API Key (opcional)"}" />
        <input id="key-openai" class="input" type="password" placeholder="${state.auth?.has_openai_key ? "OpenAI Key guardada" : "OpenAI API Key (opcional)"}" />
        <input id="key-gemini" class="input" type="password" placeholder="${state.auth?.has_gemini_key ? "Gemini API Key guardada" : "Gemini API Key (opcional)"}" />
        <input id="gh-pat" class="input" type="password" placeholder="${state.auth?.has_github_token ? "GitHub PAT guardado" : "GitHub Token PAT (opcional)"}" />
        <button id="btn-save-keys" class="btn-xs" type="button">Guardar llaves opcionales</button>
      </details>
    `;

    body.querySelectorAll("[data-login-provider]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const provider = btn.dataset.loginProvider;
        if (state.authBusy[provider]) return;
        delete state.authErrors[provider];
        delete state.authUrl[provider];
        state.authBusy[provider] = true;
        state.authStatusText[provider] = "Abriendo navegador…";
        renderLeftSidebar();
        try {
          const res = await invoke("provider_browser_login", { provider });
          if (res && res.ok === false) {
            state.authErrors[provider] = {
              message: res.message || "No se pudo completar el inicio de sesión.",
              cmd: res.needs_terminal_cmd || null,
            };
            showToast("No se pudo iniciar sesión", true);
          } else {
            showToast(res?.message || "Sesión iniciada");
          }
        } catch (err) {
          state.authErrors[provider] = { message: String(err), cmd: null };
        } finally {
          delete state.authBusy[provider];
          delete state.authStatusText[provider];
          delete state.authUrl[provider];
          await refreshDiscoveryAndAuth().catch(() => {});
          renderLeftSidebar();
        }
      });
    });

    body.querySelectorAll("[data-cancel-login]").forEach((btn) => {
      btn.addEventListener("click", () => {
        invoke("provider_login_cancel", { provider: btn.dataset.cancelLogin }).catch(() => {});
      });
    });

    body.querySelectorAll("[data-copy-login-url]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const url = state.authUrl?.[btn.dataset.copyLoginUrl];
        if (!url) return;
        try {
          await navigator.clipboard.writeText(url);
          showToast("Enlace copiado");
        } catch {
          showToast(url);
        }
      });
    });

    body.querySelectorAll("[data-login-code-send]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const provider = btn.dataset.loginCodeSend;
        const input = body.querySelector(`[data-login-code-input="${provider}"]`);
        const code = input?.value.trim();
        if (!code) return;
        try {
          await invoke("provider_login_input", { provider, text: code });
          input.value = "";
          showToast("Código enviado");
        } catch (err) {
          showToast(String(err), true);
        }
      });
    });

    body.querySelectorAll("[data-copy-auth-err]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const msg = state.authErrors?.[btn.dataset.copyAuthErr]?.message || "";
        if (!msg) return;
        try {
          await navigator.clipboard.writeText(msg);
          showToast("Error copiado al portapapeles");
        } catch {
          showToast("No se pudo copiar el error", true);
        }
      });
    });

    body.querySelectorAll("[data-open-auth-logs]").forEach((btn) => {
      btn.addEventListener("click", () => openRightPane("logs"));
    });

    body.querySelectorAll("[data-term-auth]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const cmd = state.authErrors?.[btn.dataset.termAuth]?.cmd;
        if (!cmd) return;
        await openRightPane("terminal");
        if (state.ptyId) {
          setTimeout(() => {
            const eol = state.platformOs === "windows" ? "\r\n" : "\n";
            invoke("pty_write", { id: state.ptyId, data: `${cmd}${eol}` });
          }, 250);
        }
      });
    });

    body.querySelectorAll("[data-logout-provider]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const provider = btn.dataset.logoutProvider;
        try {
          await invoke("provider_logout", { provider });
          await refreshDiscoveryAndAuth();
          showToast("Sesión cerrada");
        } catch (err) {
          showToast(String(err), true);
        }
      });
    });

    body.querySelectorAll("[data-web-provider]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        try {
          await invoke("open_provider_web", { provider: btn.dataset.webProvider });
        } catch (err) {
          showToast(String(err), true);
        }
      });
    });

    document.getElementById("btn-save-keys")?.addEventListener("click", async () => {
      const ant = document.getElementById("key-anthropic")?.value.trim();
      const oai = document.getElementById("key-openai")?.value.trim();
      const gem = document.getElementById("key-gemini")?.value.trim();
      const ghPat = document.getElementById("gh-pat")?.value.trim();
      try {
        if (ant) await invoke("save_provider_key", { provider: "anthropic", key: ant });
        if (oai) await invoke("save_provider_key", { provider: "openai", key: oai });
        if (gem) await invoke("save_provider_key", { provider: "gemini", key: gem });
        if (ghPat) await invoke("github_token_login", { token: ghPat });
        await refreshDiscoveryAndAuth();
        showToast(
          state.platformOs === "macos"
            ? "Llaves opcionales guardadas en Keychain"
            : state.platformOs === "windows"
              ? "Llaves opcionales cifradas con Windows DPAPI"
              : "Llaves opcionales guardadas"
        );
      } catch (err) {
        showToast(String(err), true);
      }
    });

    document.getElementById("btn-lan-add")?.addEventListener("click", async () => {
      const host = document.getElementById("lan-ip").value.trim();
      if (!host) return;
      await invoke("add_lan_host", { host });
      await refreshDiscoveryAndAuth();
      showToast(`Host LAN agregado: ${host}`);
    });
    document.getElementById("btn-lan-scan")?.addEventListener("click", refreshDiscoveryAndAuth);
  }
}

async function applyLoadedConversation(loaded, openProject = true) {
  state.activeMigratedContext = loaded;
  const tail = (loaded.messages || []).slice(-16);
  const srcLabel = loaded.source === "claude" ? "Claude Code" : "Antigravity";
  state.messages = [
    {
      role: "assistant",
      label: `Contexto migrado · ${srcLabel}`,
      time: nowTime(),
      content: `**${loaded.title}**\n\n> Proyecto: \`${loaded.project_path || "Sin proyecto"}\`\n\n${loaded.last_context_summary || ""}`.trim(),
    },
    ...tail.map((m) => ({
      role: m.role === "user" ? "user" : "assistant",
      label: m.role === "user" ? "Tú" : srcLabel,
      time: nowTime(),
      content: m.content,
    })),
  ];
  renderChatMessages();
  state.activeConversationId = null;
  state.activeConversationTitle = loaded.title || "";
  state.activeConversationCreatedAt = null;
  state.activeConversationProject = loaded.project_path || state.workspaceRoot || null;
  if (openProject && loaded.project_path) {
    try {
      await openProjectFolder(loaded.project_path, { preserveConversation: true });
    } catch {
      // Ignore if project directory is no longer on disk
    }
  }
  await persistActiveConversation().catch(() => {});
}

function openProjectConfigModal() {
  if (!state.workspaceRoot) return showToast("Abre un proyecto primero", true);
  const backdrop = document.getElementById("modal-backdrop");
  const dialog = document.getElementById("modal-dialog");
  const cfg = state.projectConfig || {
    project_path: state.workspaceRoot,
    description: "",
    orchestrator: { mode: state.chatMode, preset: "neon-claude", planner_model: "", executor_model: "", reviewer_model: "", chat_model: "" },
    override_skills: false,
    enabled_skills: [],
    gentle_enabled: null,
  };
  const allSkills = [...state.skills, ...state.projectLocalSkills];

  dialog.innerHTML = `
    <div class="modal-head">
      <strong>Proyecto: ${escapeHtml(pathBaseName(state.workspaceRoot) || state.workspaceRoot)}</strong>
      <button id="pc-close" class="icon-btn" type="button">✕</button>
    </div>
    <div class="modal-body">
      <div class="field-stack">
        <label for="pc-desc">Descripción / reglas del proyecto</label>
        <textarea id="pc-desc" class="textarea-sm">${escapeHtml(cfg.description || "")}</textarea>
      </div>
      <div class="field-stack" style="margin-top:10px">
        <label for="pc-gentle">Gentle Skills en este proyecto</label>
        <select id="pc-gentle" class="model-select select-full">
          <option value="inherit" ${cfg.gentle_enabled === null ? "selected" : ""}>Heredar configuración global</option>
          <option value="on" ${cfg.gentle_enabled === true ? "selected" : ""}>Siempre activo en este proyecto</option>
          <option value="off" ${cfg.gentle_enabled === false ? "selected" : ""}>Desactivado en este proyecto</option>
        </select>
      </div>
      <label class="check-row" style="margin-top:10px">
        <input id="pc-override" type="checkbox" ${cfg.override_skills ? "checked" : ""} />
        <span>Seleccionar skills específicas para este proyecto</span>
      </label>
      <div id="pc-skills-box" class="side-card" style="margin-top:8px">
        <span class="side-label">Skills disponibles (${allSkills.length})</span>
        ${
          allSkills.length
            ? allSkills
                .map(
                  (s) => `
              <label class="check-row">
                <input type="checkbox" data-pc-skill="${escapeHtml(s.name)}" ${
                    cfg.override_skills ? (cfg.enabled_skills?.includes(s.name) ? "checked" : "") : s.enabled ? "checked" : ""
                  } />
                <span>${escapeHtml(s.name)} <span class="muted-xs">(${escapeHtml(s.source_repo)})</span></span>
              </label>
            `
                )
                .join("")
            : `<span class="muted-xs">Sin skills instaladas todavía.</span>`
        }
      </div>
      <div class="side-card" style="margin-top:8px">
        <span class="side-label">+ Nueva Skill local (.orchestadex/skills)</span>
        <input id="pc-new-skill-name" class="input" placeholder="Nombre (ej: fivem-rules)" />
        <textarea id="pc-new-skill-body" class="textarea-sm" placeholder="Instrucciones SKILL.md para este proyecto…"></textarea>
        <button id="pc-add-skill" class="btn-xs" type="button">Guardar skill local</button>
      </div>
    </div>
    <div class="modal-foot">
      <button id="pc-cancel" class="btn" type="button">Cancelar</button>
      <button id="pc-save" class="btn-primary-sm" type="button">Guardar proyecto</button>
    </div>
  `;
  backdrop.classList.remove("hidden");
  document.getElementById("pc-close")?.addEventListener("click", () => backdrop.classList.add("hidden"));
  document.getElementById("pc-cancel")?.addEventListener("click", () => backdrop.classList.add("hidden"));

  document.getElementById("pc-add-skill")?.addEventListener("click", async () => {
    const name = document.getElementById("pc-new-skill-name").value.trim();
    const content = document.getElementById("pc-new-skill-body").value.trim();
    if (!name || !content) return showToast("Completa nombre e instrucciones de la skill", true);
    try {
      const res = await invoke("save_project_skill", { projectPath: state.workspaceRoot, name, content });
      state.projectConfig = res.config;
      state.projectLocalSkills = res.local_skills || [];
      openProjectConfigModal();
      renderLeftSidebar();
      showToast(`Skill local guardada: ${name}`);
    } catch (err) {
      showToast(String(err), true);
    }
  });

  document.getElementById("pc-save")?.addEventListener("click", async () => {
    const gentleVal = document.getElementById("pc-gentle").value;
    const override = document.getElementById("pc-override").checked;
    const enabledSkills = [...dialog.querySelectorAll("[data-pc-skill]:checked")].map((i) => i.dataset.pcSkill);
    const next = {
      ...cfg,
      project_path: state.workspaceRoot,
      description: document.getElementById("pc-desc").value,
      gentle_enabled: gentleVal === "inherit" ? null : gentleVal === "on",
      override_skills: override,
      enabled_skills: enabledSkills,
      orchestrator: {
        mode: state.chatMode,
        preset: document.getElementById("select-orch-preset")?.value || "auto",
        planner_model: document.getElementById("select-planner")?.value || "",
        executor_model: document.getElementById("select-executor")?.value || "",
        reviewer_model: document.getElementById("select-reviewer")?.value || "",
        chat_model: document.getElementById("select-chat-model")?.value || "",
      },
    };
    try {
      const res = await invoke("save_project_config", { config: next });
      state.projectConfig = res.config;
      state.projectLocalSkills = res.local_skills || [];
      backdrop.classList.add("hidden");
      renderLeftSidebar();
      showToast("Configuración de proyecto guardada");
    } catch (err) {
      showToast(String(err), true);
    }
  });
}

function openExportModal(defaultSource = "both", conversationId = null, defaultTitle = "") {
  const backdrop = document.getElementById("modal-backdrop");
  const dialog = document.getElementById("modal-dialog");
  const baseDesc =
    state.gentle?.config?.project_description ||
    (defaultTitle ? `Exportación de conversación: ${defaultTitle}` : "");

  dialog.innerHTML = `
    <div class="modal-head">
      <strong>Exportar conversaciones, proyectos y configuración</strong>
      <button id="exp-close" class="icon-btn" type="button">✕</button>
    </div>
    <div class="modal-body">
      <div class="field-stack">
        <label for="exp-source">Origen a exportar</label>
        <select id="exp-source" class="model-select select-full">
          <option value="both" ${defaultSource === "both" ? "selected" : ""}>Ambos (Claude + Antigravity)</option>
          <option value="claude" ${defaultSource === "claude" ? "selected" : ""}>Claude Code (~/.claude)</option>
          <option value="antigravity" ${defaultSource === "antigravity" ? "selected" : ""}>Antigravity (~/.gemini)</option>
        </select>
      </div>
      <div class="field-stack" style="margin-top:10px">
        <label for="exp-format">Formato</label>
        <select id="exp-format" class="model-select select-full">
          <option value="json">Paquete portátil OrchestaDex (.json)</option>
          <option value="md">Reporte / Handoff legible (.md)</option>
        </select>
      </div>
      <div class="field-stack" style="margin-top:10px">
        <label for="exp-desc">Descripción de la migración / proyecto</label>
        <textarea id="exp-desc" class="textarea-sm" placeholder="Describe el propósito del proyecto, configuración o último contexto…">${escapeHtml(baseDesc)}</textarea>
      </div>
    </div>
    <div class="modal-foot">
      <button id="exp-cancel" class="btn" type="button">Cancelar</button>
      <button id="exp-run" class="btn-primary-sm" type="button">Exportar ahora</button>
    </div>
  `;
  backdrop.classList.remove("hidden");
  document.getElementById("exp-close")?.addEventListener("click", () => backdrop.classList.add("hidden"));
  document.getElementById("exp-cancel")?.addEventListener("click", () => backdrop.classList.add("hidden"));
  document.getElementById("exp-run")?.addEventListener("click", async () => {
    const source = document.getElementById("exp-source").value;
    const format = document.getElementById("exp-format").value;
    const description = document.getElementById("exp-desc").value;
    try {
      const saved = await invoke("export_migration_bundle", {
        source,
        format,
        conversationId,
        description,
      });
      backdrop.classList.add("hidden");
      if (saved) showToast(`Exportado en ${saved}`);
    } catch (err) {
      showToast(String(err), true);
    }
  });
}

function openSkillModal(repo, content) {
  const backdrop = document.getElementById("modal-backdrop");
  const dialog = document.getElementById("modal-dialog");
  dialog.innerHTML = `
    <div class="modal-head">
      <strong>${escapeHtml(repo)}</strong>
      <button id="m-close" class="icon-btn" type="button">✕</button>
    </div>
    <div class="modal-body">${escapeHtml(content.slice(0, 8000))}</div>
    <div class="modal-foot">
      <button id="m-cancel" class="btn" type="button">Cancelar</button>
      <button id="m-install" class="btn-primary-sm" type="button">Instalar Skill</button>
    </div>
  `;
  backdrop.classList.remove("hidden");
  document.getElementById("m-close")?.addEventListener("click", () => backdrop.classList.add("hidden"));
  document.getElementById("m-cancel")?.addEventListener("click", () => backdrop.classList.add("hidden"));
  document.getElementById("m-install")?.addEventListener("click", async () => {
    const name = repo.split("/").pop() || repo;
    state.skills = await invoke("install_skill", { name, sourceRepo: repo, content });
    backdrop.classList.add("hidden");
    document.getElementById("ctx-skills-count").textContent = `${state.skills.filter((s) => s.enabled).length} skills activas`;
    renderLeftSidebar();
    showToast(`Skill instalada: ${name}`);
  });
}

function nowTime() {
  return new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}

function renderMarkdownHtml(text) {
  if (window.OrchestaCore) return window.OrchestaCore.renderSafeMarkdown(text);
  return escapeHtml(text).replaceAll("\n", "<br>");
}

function stripMarkers(text) {
  return window.OrchestaCore ? window.OrchestaCore.stripFileEditMarkers(text) : String(text || "");
}

function renderFileEditCards(edits, msgIdx) {
  if (!edits || !edits.length) return "";
  return `
    <div class="file-edit-list">
      ${edits
        .map(
          (ed, ei) => `
        <div class="file-edit-card">
          <span class="mono-xs">${escapeHtml(ed.path)}</span>
          <button class="btn-xs" data-apply-msg="${msgIdx}" data-apply-idx="${ei}" type="button">Aplicar cambio</button>
        </div>
      `
        )
        .join("")}
    </div>
  `;
}

function renderTurnHtml(m, idx) {
  if (m.role === "user") {
    return `
      <div class="turn--user">
        <div class="user-bubble">${typeof v042AttachmentBadges === "function" ? v042AttachmentBadges(m) : ""}${escapeHtml(m.content)}</div>
      </div>
    `;
  }

  const timeHtml = m.time ? `<span class="muted-xs">${escapeHtml(m.time)}</span>` : "";

  if (m.role === "orchestrator") {
    const info = window.OrchestaCore
      ? window.OrchestaCore.getOrchestratorPrimaryResponse(m)
      : { isRunning: false, statusLabel: "Completado", completedSteps: 0, totalSteps: 0, primaryText: m.content || "", reviewText: "", steps: [] };

    const stepsDetail = info.steps
      .map((s) => {
        const st = s.data;
        const stText =
          st.status === "running"
            ? "Ejecutando…"
            : st.status === "done"
              ? "Listo"
              : st.status === "error"
                ? "Error"
                : "En cola";
        const body = st.error
          ? `<span class="log-lvl--error">${escapeHtml(st.error)}</span>`
          : st.content
            ? renderMarkdownHtml(stripMarkers(st.content).slice(0, 1200))
            : `<span class="muted-xs">Esperando…</span>`;
        return `
          <div class="ag-step-item">
            <div class="ag-step-title">
              <span>${escapeHtml(s.key.toUpperCase())}${st.label ? ` · ${escapeHtml(st.label)}` : ""}</span>
              <span class="muted-xs">${stText}</span>
            </div>
            <div>${body}</div>
          </div>
        `;
      })
      .join("");

    const proseHtml = info.primaryText
      ? renderMarkdownHtml(info.primaryText)
      : info.isRunning
        ? `<div class="typing-dots"><span></span><span></span><span></span></div>`
        : `<span class="muted-xs">Sin respuesta todavía.</span>`;

    const reviewHtml = info.reviewText
      ? `<details class="ag-review-note" data-phase-key="${escapeHtml(m.runId)}:review-note">
           <summary>Revisión de calidad (${escapeHtml(m.stages?.reviewer?.label || "Reviewer")})</summary>
           <div style="margin-top:6px">${renderMarkdownHtml(info.reviewText)}</div>
         </details>`
      : "";

    return `
      <div class="turn--ai">
        <div class="ai-head">
          <img class="ai-avatar logo-live${info.isRunning ? " logo-live--thinking" : ""}" src="./assets/logo-live.gif" alt="OrchestaDex" />
          <span class="ai-name">OrchestaDex</span>
          <span class="chip chip--muted">${escapeHtml(info.statusLabel)}</span>
          ${timeHtml}
        </div>
        <details class="ag-steps" data-phase-key="${escapeHtml(m.runId)}:steps">
          <summary class="ag-steps-pill">
            ${info.isRunning ? '<span class="pulse-dot"></span>' : '<span>✓</span>'}
            <span>${escapeHtml(info.statusLabel)} · ${info.completedSteps}/${info.totalSteps} pasos</span>
            <span>▾</span>
          </summary>
          <div class="ag-steps-body">${stepsDetail}</div>
        </details>
        <div class="ai-prose">${proseHtml}</div>
        ${reviewHtml}
        ${renderFileEditCards(m.edits, idx)}${typeof renderRunSummary === "function" ? renderRunSummary(m) : ""}
        ${
          info.primaryText
            ? `<div class="ai-foot"><button class="btn-xs" data-copy-msg="${idx}" type="button">Copiar respuesta</button></div>`
            : ""
        }
      </div>
    `;
  }

  const cleanText = stripMarkers(m.content);
  const isStreaming = state.activeRunId && m.runId === state.activeRunId;
  const proseHtml = cleanText
    ? renderMarkdownHtml(cleanText)
    : isStreaming
      ? `<div class="typing-dots"><span></span><span></span><span></span></div>`
      : "";

  return `
    <div class="turn--ai">
      <div class="ai-head">
        <img class="ai-avatar logo-live${isStreaming ? " logo-live--thinking" : ""}" src="./assets/logo-live.gif" alt="OrchestaDex" />
        <span class="ai-name">${escapeHtml(m.label || "OrchestaDex")}</span>
        ${timeHtml}
      </div>
      <div class="ai-prose">${proseHtml}</div>
      ${renderFileEditCards(m.edits, idx)}${typeof renderRunSummary === "function" ? renderRunSummary(m) : ""}
      ${
        cleanText
          ? `<div class="ai-foot"><button class="btn-xs" data-copy-msg="${idx}" type="button">Copiar</button></div>`
          : ""
      }
    </div>
  `;
}

function renderMessagesIntoContainer(box, emptyHtml) {
  if (!box) return;
  if (!state.messages.length) {
    box.innerHTML = emptyHtml;
    return;
  }

  const wasNearBottom = box.scrollHeight - box.scrollTop - box.clientHeight < 60;
  const phaseState = new Map();
  box.querySelectorAll("details[data-phase-key]").forEach((el) => {
    phaseState.set(el.dataset.phaseKey, el.open);
  });

  box.innerHTML = state.messages.map((m, i) => renderTurnHtml(m, i)).join("");

  box.querySelectorAll("[data-apply-msg]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const m = state.messages[Number(btn.dataset.applyMsg)];
      const ed = m?.edits?.[Number(btn.dataset.applyIdx)];
      if (!ed) return;
      const targetPath =
        isAbsolutePath(ed.path) || !state.workspaceRoot
          ? ed.path
          : joinFsPath(state.workspaceRoot, ed.path);
      await invoke("write_text_file", { path: targetPath, content: ed.content });
      await openFileInTab(targetPath, pathBaseName(targetPath));
      showToast(`Aplicado en ${ed.path}`);
    });
  });

  box.querySelectorAll("[data-copy-code]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const code = btn.closest(".md-code-wrap")?.querySelector("code")?.textContent || "";
      try {
        await navigator.clipboard.writeText(code);
        showToast("Código copiado");
      } catch {
        // ignore clipboard error
      }
    });
  });

  box.querySelectorAll("[data-open-code]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const wrap = btn.closest(".md-code-wrap");
      const code = wrap?.querySelector("code")?.textContent || "";
      const lang = wrap?.querySelector(".md-code-lang")?.textContent?.trim() || "txt";
      const file = btn.dataset.openCode || `snippet.${lang}`;
      openGeneratedArtifactInEditor({ name: file, lang, content: code });
    });
  });

  box.querySelectorAll("[data-copy-msg]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const m = state.messages[Number(btn.dataset.copyMsg)];
      if (!m) return;
      const raw =
        m.role === "orchestrator" && window.OrchestaCore
          ? window.OrchestaCore.getOrchestratorPrimaryResponse(m).primaryText
          : stripMarkers(m.content);
      try {
        await navigator.clipboard.writeText(raw);
        showToast("Respuesta copiada");
      } catch {
        // ignore clipboard error
      }
    });
  });

  box.querySelectorAll("details[data-phase-key]").forEach((el) => {
    const k = el.dataset.phaseKey;
    if (phaseState.has(k)) el.open = phaseState.get(k);
  });

  if (wasNearBottom) {
    box.scrollTop = box.scrollHeight;
  }
}

function renderChatMessages() {
  const emptyHero = `
    <div class="ag-hero">
      <img class="hero-logo logo-live" src="./assets/logo-live.gif" alt="" />
      <h2 class="hero-title">${t("composer.placeholder")}</h2>
      <div class="ag-starter-grid">
        <button class="ag-starter" data-ag-prompt="${escapeHtml(t('starter.analyze.prompt'))}" type="button">${t("starter.analyze")}</button>
        <button class="ag-starter" data-ag-prompt="${escapeHtml(t('starter.bugs.prompt'))}" type="button">${t("starter.bugs")}</button>
        <button class="ag-starter" data-ag-prompt="${escapeHtml(t('starter.feature.prompt'))}" type="button">${t("starter.feature")}</button>
        <button class="ag-starter" data-ag-prompt="${escapeHtml(t('starter.review.prompt'))}" type="button">${t("starter.review")}</button>
      </div>
    </div>
  `;
  const box = document.getElementById("chat-messages");
  renderMessagesIntoContainer(box, emptyHero);
  box?.querySelectorAll("[data-ag-prompt]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const inp = document.getElementById("chat-input");
      if (inp) {
        inp.value = btn.dataset.agPrompt;
        inp.style.height = "auto";
        inp.style.height = `${Math.min(180, inp.scrollHeight)}px`;
        inp.focus();
      }
    });
  });
}

function buildSystemContext({ lite = false } = {}) {
  const parts = ["Eres OrchestaDex, un asistente experto de programación."];
  if (lite) {
    parts.push("Responde directo y conciso, en el idioma del usuario.");
    if (state.workspaceRoot) parts.push(`Proyecto activo: ${state.workspaceRoot}`);
    if (state.activeSsh) parts.push(`SSH conectado: ${state.activeSsh.alias} (${state.remoteDir})`);
    if (document.getElementById("ctx-active-file")?.checked) {
      const tab = state.tabs.find((t) => t.id === state.activeTabId);
      if (tab) parts.push(`Archivo abierto (${tab.path}):\n\`\`\`\n${tab.content.slice(0, 4000)}\n\`\`\``);
    }
    return parts.join("\n\n");
  }
  if (state.workspaceRoot && document.getElementById("ctx-tree")?.checked) {
    const names = state.dirEntries.slice(0, 40).map((e) => `${e.is_dir ? "[DIR]" : "[FILE]"} ${e.name}`);
    parts.push(`Proyecto activo: ${state.workspaceRoot}\nArchivos:\n${names.join("\n")}`);
  }
  if (state.activeSsh && document.getElementById("ctx-tree")?.checked) {
    parts.push(`SSH conectado: ${state.activeSsh.alias} (${state.remoteDir})`);
  }
  if (document.getElementById("ctx-active-file")?.checked) {
    const tab = state.tabs.find((t) => t.id === state.activeTabId);
    if (tab) {
      parts.push(`Archivo abierto (${tab.path}):\n\`\`\`\n${tab.content.slice(0, 8000)}\n\`\`\``);
    }
  }
  if (state.activeMigratedContext?.last_context_summary) {
    parts.push(`Último contexto migrado (${state.activeMigratedContext.title}):\n${state.activeMigratedContext.last_context_summary}`);
  }
  if (state.chatMode === "orchestrator" && window.OrchestaCore) {
    const digest = window.OrchestaCore.buildHistoryDigestForOrchestrator(state.messages.slice(0, -1), 6);
    if (digest) parts.push(digest);
  }
  return parts.join("\n\n");
}

function loopMaxIters() {
  const n = Math.round(Number(document.getElementById("loop-iters")?.value));
  return Math.min(20, Math.max(1, Number.isFinite(n) ? n : 5));
}

function renderLoopControls() {
  const btn = document.getElementById("btn-loop-toggle");
  btn?.classList.toggle("chip--loop-on", !!state.loopMode);
  btn?.setAttribute("aria-pressed", state.loopMode ? "true" : "false");
  document.getElementById("loop-iters")?.classList.toggle("hidden", !state.loopMode);
}

async function loopToggle() {
  if (state.loopMode) {
    state.loopMode = false;
    renderLoopControls();
    return;
  }
  if (state.chatMode !== "chat") {
    showToast(t("loop.onlyChat"), true);
    return;
  }
  if (!state.workspaceRoot) {
    showToast(t("loop.needsProject"), true);
    return;
  }
  // Aviso de riesgo una sola vez: el bucle puede escribir archivos sin confirmación por vuelta.
  const prefs = await invoke("get_prefs").catch(() => null);
  if (!prefs?.loop_confirmed) {
    if (!window.confirm(t("loop.confirm"))) return;
    await invoke("save_loop_prefs", { maxIters: loopMaxIters(), confirmed: true }).catch(() => {});
  }
  state.loopMode = true;
  renderLoopControls();
}

async function sendChatOrOrchestrate(inputId = "chat-input") {
  const input = document.getElementById(inputId);
  const promptText = input?.value.trim();
  const att = inputId === "chat-input" && typeof v042Collect === "function" ? v042Collect() : { docs: [], images: [], meta: [], count: 0 };
  if (!promptText) {
    if (att.count) showToast("Escribe qué quieres hacer con los archivos adjuntos.", true);
    return;
  }
  if (state.loopMode && inputId === "chat-input") {
    if (state.chatMode !== "chat") {
      showToast(t("loop.onlyChat"), true);
      return;
    }
    if (att.images.length) {
      showToast(t("loop.noImages"), true);
      return;
    }
  }
  // Las imágenes viajan con la sesión de cada cuenta (Claude, ChatGPT, Gemini) o con
  // una API/modelo local; no hace falta API key. Se valida antes de vaciar el cuadro.
  if (att.images.length) {
    const core = window.OrchestaCore;
    const targets =
      state.chatMode === "chat"
        ? [resolveDirectTarget(document.getElementById("select-chat-model")?.value, promptText).primary]
        : ["select-planner", "select-executor"].map((id) => findModelTargetById(document.getElementById(id)?.value));
    const bad = targets.find((tg) => !tg || !core.providerSupportsImages(tg.provider));
    if (bad !== undefined) {
      showToast(
        `${bad?.label || "Esta IA"} no puede leer imágenes. Elige Claude, ChatGPT, Gemini u Ollama (con tu sesión iniciada) o quita la imagen.`,
        true
      );
      return;
    }
  }

  const runId = `run_${Date.now()}`;
  state.activeRunId = runId;
  document.body.classList.add("ai-busy");
  input.value = "";
  state.messages.push({
    role: "user",
    content: promptText,
    label: "Tú",
    time: nowTime(),
    ...(att.count ? { docs: att.docs, attachments: att.meta } : {}),
  });
  if (att.count) v042ClearAttachments();
  persistActiveConversation().catch(() => {});

  document.getElementById("btn-ai-stop")?.classList.remove("hidden");
  document.getElementById("btn-ag-stop")?.classList.remove("hidden");
  const sendBtn = document.getElementById("btn-ai-send");
  const agSendBtn = document.getElementById("btn-ag-send");
  if (sendBtn) sendBtn.disabled = true;
  if (agSendBtn) agSendBtn.disabled = true;
  const hint = document.getElementById("chat-status-hint");
  const agHint = document.getElementById("ag-status-hint");
  if (hint) hint.textContent = "Generando…";
  if (agHint) agHint.textContent = "Ejecutando…";

  const loopOn = state.loopMode && inputId === "chat-input";
  const lite = state.chatMode === "chat" && isFastDirect() && !loopOn;
  const sysCtx = buildSystemContext({ lite });
  if (typeof v040BeforeRun === "function") await v040BeforeRun(runId);

  try {
    if (state.chatMode === "chat") {
      const selId = inputId === "ag-input" ? "ag-select-model" : "select-chat-model";
      const { primary: target, fallbacks } = resolveDirectTarget(document.getElementById(selId)?.value, promptText);
      if (!target) throw new Error("Selecciona un modelo disponible.");
      state.messages.push({ role: "assistant", content: "", label: lite ? `${target.label} · ⚡` : target.label, time: nowTime(), runId, stage: "chat", edits: [] });
      state.streamingMsgIndex = state.messages.length - 1;
      renderChatMessages();

      const history = window.OrchestaCore.buildHistoryContents(state.messages.slice(0, -1), { limit: lite ? 6 : 10 });
      if (att.images.length && history.length) {
        history[history.length - 1].images = att.images.map((i) => ({ mime: i.mime, data: i.data }));
      }

      if (loopOn) {
        // Bucle: cada vuelta recibe el objetivo y la salida anterior, no el historial del chat.
        await invoke("ai_loop", {
          runId,
          goal: window.OrchestaCore.buildMessageWithDocs(promptText, att.docs),
          target,
          systemContext: sysCtx,
          projectRoot: state.workspaceRoot,
          fallbacks,
          maxIters: loopMaxIters(),
        });
      } else {
        await invoke("ai_chat_stream", {
          runId,
          target,
          messages: history,
          systemContext: sysCtx,
          projectRoot: state.workspaceRoot,
          lite,
          fallbacks,
        });
      }
    } else {
      const plannerSel = document.getElementById("select-planner");
      const executorSel = document.getElementById("select-executor");
      const reviewerSel = document.getElementById("select-reviewer");
      const core = window.OrchestaCore;
      const allModels = allSelectableModels();
      const task = core ? core.classifyPrompt(promptText) : "codigo";
      const presetVal = document.getElementById("select-orch-preset")?.value;
      if (core && presetVal === "auto" && !state.orchManualOverride) {
        // Auto: elige por pregunta + tokens restantes en cada envío.
        const auto = core.pickAutoPipeline(allModels, state.usage, promptText);
        if (auto.planner) plannerSel.value = auto.planner;
        if (auto.executor) executorSel.value = auto.executor;
        reviewerSel.value = auto.reviewer;
      }
      const orchFallbacks = core ? core.fallbackModels(allModels, state.usage, task, [], 5).map(toModelTarget) : [];
      const planner = findModelTargetById(plannerSel.value);
      const executor = findModelTargetById(executorSel.value);
      const revId = reviewerSel.value;
      const reviewer = revId ? findModelTargetById(revId) : null;
      if (!planner || !executor) throw new Error("Selecciona modelos para Planner y Executor.");

      const selectedText = (sel) => sel?.options?.[sel.selectedIndex]?.text || "";
      const orchMsg = window.OrchestaCore
        ? {
            ...window.OrchestaCore.createOrchestratorMessage(runId, {
              planner: selectedText(plannerSel),
              executor: selectedText(executorSel),
              reviewer: reviewer ? selectedText(reviewerSel) : "",
            }),
            time: nowTime(),
          }
        : { role: "assistant", content: "", label: "Orquestador (Planner → Exec → Review)", time: nowTime(), runId, stage: "orch", edits: [] };

      state.messages.push(orchMsg);
      state.streamingMsgIndex = state.messages.length - 1;
      renderChatMessages();

      await invoke("ai_orchestrate", {
        runId,
        prompt: window.OrchestaCore.buildMessageWithDocs(promptText, att.docs),
        planner,
        executor,
        reviewer,
        systemContext: sysCtx,
        projectRoot: state.workspaceRoot,
        fallbacks: orchFallbacks,
        images: att.images.map((i) => ({ mime: i.mime, data: i.data })),
      });
    }
  } catch (err) {
    showToast(String(err), true);
  } finally {
    if (typeof v040AfterRun === "function") await v040AfterRun(runId).catch(() => {});
    state.activeRunId = null;
    document.body.classList.remove("ai-busy");
    document.getElementById("btn-ai-stop")?.classList.add("hidden");
    document.getElementById("btn-ag-stop")?.classList.add("hidden");
    if (sendBtn) sendBtn.disabled = false;
    if (agSendBtn) agSendBtn.disabled = false;
    if (hint) hint.textContent = "Listo";
    if (agHint) agHint.textContent = "Listo";
    await persistActiveConversation().catch(() => {});
  }
}



function openCommandPalette(initialPrefix = "") {
  const backdrop = document.getElementById("palette-backdrop");
  const input = document.getElementById("palette-input");
  const listEl = document.getElementById("palette-list");
  if (!backdrop || !input || !listEl) return;

  const commands = [
    { label: "> Abrir proyecto local", run: () => openProjectFolder() },
    { label: "> Abrir Terminal en panel derecho", run: () => openRightPane("terminal") },
    { label: "> Abrir Editor en panel derecho", run: () => openRightPane("editor") },
    { label: "> Configurar Proyecto (Skills y Orquestador)", run: () => openProjectConfigModal() },
    { label: "> Migrar / Exportar Claude o Antigravity", run: () => setSidebarTab("migrate") },
    { label: "> Iniciar sesión (Navegador)", run: () => setSidebarTab("accounts") },
    { label: "> Equipos enlazados y teléfono", run: () => setSidebarTab("devices") },
    { label: "> Apps para iPhone (xtool)", run: () => setSidebarTab("xtool") },
    { label: "> Ajustes (mantener despierto, perfil, conexiones)", run: () => openSettingsModal() },
    { label: "> Cambiar modo Turbo / Cauteloso", run: () => setAccessMode(v040.mode === "turbo" ? "cauteloso" : "turbo") },
  ];

  const renderPalette = () => {
    const q = input.value.trim();
    if (q.startsWith(">")) {
      const sub = q.slice(1).trim().toLowerCase();
      const matched = commands.filter((c) => c.label.toLowerCase().includes(sub));
      listEl.innerHTML = matched
        .map((c, idx) => `<button class="palette-item" data-pal-cmd="${idx}" type="button"><span>${escapeHtml(c.label)}</span></button>`)
        .join("");
      listEl.querySelectorAll("[data-pal-cmd]").forEach((btn) => {
        btn.addEventListener("click", () => {
          backdrop.classList.add("hidden");
          matched[Number(btn.dataset.palCmd)]?.run();
        });
      });
    } else {
      const files = window.OrchestaCore
        ? window.OrchestaCore.filterQuickOpenFiles(state.workspaceFiles, q, 25)
        : state.workspaceFiles.slice(0, 25);
      listEl.innerHTML = files.length
        ? files
            .map(
              (f, idx) => `<button class="palette-item" data-pal-file="${idx}" type="button"><span>${escapeHtml(f.name)}</span><span class="muted-xs">${escapeHtml(f.rel_path)}</span></button>`
            )
            .join("")
        : `<span class="muted-xs" style="padding:8px">${state.workspaceRoot ? "Sin coincidencias." : "Abre un proyecto o escribe > para comandos."}</span>`;
      listEl.querySelectorAll("[data-pal-file]").forEach((btn) => {
        btn.addEventListener("click", () => {
          backdrop.classList.add("hidden");
          const f = files[Number(btn.dataset.palFile)];
          if (f) openFileInTab(f.path, f.name);
        });
      });
    }
  };

  input.value = initialPrefix;
  backdrop.classList.remove("hidden");
  renderPalette();
  input.focus();
  input.oninput = renderPalette;
  input.onkeydown = (e) => {
    if (e.key === "Escape") backdrop.classList.add("hidden");
    if (e.key === "Enter") {
      e.preventDefault();
      listEl.querySelector(".palette-item")?.click();
    }
  };
  backdrop.onclick = (e) => {
    if (e.target === backdrop) backdrop.classList.add("hidden");
  };
}

function bindSplitters() {
  document.querySelectorAll(".splitter").forEach((sp) => {
    sp.addEventListener("mousedown", (e) => {
      e.preventDefault();
      const side = sp.dataset.split;
      const startX = e.clientX;
      const leftEl = document.getElementById("panel-left");
      const rightEl = document.getElementById("panel-right");
      const startLeft = leftEl.getBoundingClientRect().width;
      const startRight = rightEl.getBoundingClientRect().width;

      const onMove = (ev) => {
        const dx = ev.clientX - startX;
        const next = { ...state.layout };
        if (side === "left") {
          next.leftWidth = Math.max(190, Math.min(460, startLeft + dx));
        } else if (side === "right") {
          next.rightWidth = Math.max(300, Math.min(820, startRight - dx));
        }
        const clamped = clampPanelWidthsForWindow(next);
        state.layout = clamped;
        leftEl.style.width = `${clamped.leftWidth}px`;
        rightEl.style.width = `${clamped.rightWidth}px`;
        state.mainTerm?.fitAddon.fit();
      };
      const onUp = () => {
        window.removeEventListener("mousemove", onMove);
        window.removeEventListener("mouseup", onUp);
        applyLayout();
      };
      window.addEventListener("mousemove", onMove);
      window.addEventListener("mouseup", onUp);
    });
  });
}

async function init() {
  const tauri = window.__TAURI__;
  invoke = tauri?.core?.invoke;
  listen = tauri?.event?.listen;
  if (!invoke) {
    showToast("Error: puente Tauri no disponible", true);
    return;
  }

  try {
    state.platformOs = await invoke("get_platform_os");
    document.documentElement.dataset.os = state.platformOs;
  } catch {
    document.documentElement.dataset.os = "macos";
  }

  try {
    state.shellName = await invoke("get_default_shell_name");
  } catch {
    state.shellName =
      state.platformOs === "windows" ? "PowerShell" : state.platformOs === "macos" ? "zsh" : "bash";
  }

  if (state.platformOs !== "macos") {
    document.querySelectorAll("[title]").forEach((el) => {
      const t = el.getAttribute("title");
      if (t && t.includes("⌘")) {
        el.setAttribute("title", t.replaceAll("⌘", "Ctrl+"));
      }
    });
    const termLabelEl = document.getElementById("term-label");
    if (termLabelEl && termLabelEl.textContent === "shell local") {
      termLabelEl.textContent = `${state.shellName} local`;
    }
  }

  const syncMaxState = (isMax) => {
    const maximized = Boolean(isMax);
    document.documentElement.classList.toggle("is-maximized", maximized);
    const maxBtn = document.querySelector('[data-win-act="max"]');
    if (maxBtn) {
      maxBtn.textContent = maximized ? "❐" : "□";
      maxBtn.setAttribute("title", maximized ? "Restaurar" : "Maximizar");
    }
  };

  if (state.platformOs !== "macos") {
    invoke("win_is_maximized").then(syncMaxState).catch(() => {});
    let maxSyncTimer = null;
    window.addEventListener("resize", () => {
      clearTimeout(maxSyncTimer);
      maxSyncTimer = setTimeout(() => {
        invoke("win_is_maximized").then(syncMaxState).catch(() => {});
      }, 120);
    });
    document.querySelector(".header[data-tauri-drag-region]")?.addEventListener("dblclick", (e) => {
      const shouldToggle = window.OrchestaCore?.shouldHandleHeaderDblClickMaximize
        ? window.OrchestaCore.shouldHandleHeaderDblClickMaximize(e.target)
        : Boolean(
            e.target &&
              typeof e.target.hasAttribute === "function" &&
              !e.target.hasAttribute("data-tauri-drag-region") &&
              !e.target.closest("button, input, select, textarea, a, .chip-btn, .win-controls")
          );
      if (!shouldToggle) return;
      invoke("win_toggle_maximize").then(syncMaxState).catch(() => {});
    });
  }

  document.querySelectorAll("[data-win-act]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const act = btn.dataset.winAct;
      if (act === "min") invoke("win_minimize");
      else if (act === "max") invoke("win_toggle_maximize").then(syncMaxState).catch(() => {});
      else if (act === "close") invoke("win_close");
    });
  });

  document.getElementById("btn-command-center")?.addEventListener("click", () => openCommandPalette(""));
  document.getElementById("workspace-pill")?.addEventListener("click", () => openProjectFolder());
  document.getElementById("ssh-pill")?.addEventListener("click", () => setSidebarTab("git_ssh"));

  document.querySelectorAll(".dock-btn[data-side]").forEach((btn) => {
    btn.addEventListener("click", () => setSidebarTab(btn.dataset.side));
  });

  const toggleLeftPanel = () => {
    state.layout = window.OrchestaCore
      ? window.OrchestaCore.togglePanel(state.layout, "left")
      : { ...state.layout, leftOpen: !state.layout.leftOpen };
    applyLayout();
  };
  const toggleRightPanel = () => {
    state.layout = window.OrchestaCore
      ? window.OrchestaCore.togglePanel(state.layout, "right")
      : { ...state.layout, rightOpen: !state.layout.rightOpen };
    applyLayout();
  };
  document.getElementById("btn-toggle-left")?.addEventListener("click", toggleLeftPanel);
  document.getElementById("btn-toggle-right")?.addEventListener("click", toggleRightPanel);
  document.getElementById("btn-close-right")?.addEventListener("click", () => {
    state.layout.rightOpen = false;
    applyLayout();
  });
  document.getElementById("btn-toggle-term")?.addEventListener("click", () => {
    if (state.layout.rightOpen && state.layout.rightTab === "terminal") {
      state.layout.rightOpen = false;
      applyLayout();
    } else {
      openRightPane("terminal");
    }
  });
  document.getElementById("right-tab-editor")?.addEventListener("click", () => openRightPane("editor"));
  document.getElementById("right-tab-term")?.addEventListener("click", () => openRightPane("terminal"));
  document.getElementById("right-tab-logs")?.addEventListener("click", () => openRightPane("logs"));

  document.getElementById("btn-editor-save")?.addEventListener("click", saveActiveTab);
  document.getElementById("btn-apply-snippet")?.addEventListener("click", async () => {
    const tab = state.tabs.find((t) => t.id === state.activeTabId);
    if (!tab) return;
    const rawRel = tab.name || "snippet.txt";
    const targetPath = isAbsolutePath(rawRel)
      ? rawRel
      : state.workspaceRoot
        ? joinFsPath(state.workspaceRoot, rawRel)
        : rawRel;
    if (!isAbsolutePath(targetPath)) {
      showToast("Abre una carpeta de proyecto primero para guardar el archivo.", true);
      return;
    }
    try {
      await invoke("write_text_file", { path: targetPath, content: tab.content });
      await openFileInTab(targetPath, pathBaseName(rawRel));
      showToast(`Guardado en ${rawRel}`);
    } catch (err) {
      showToast(String(err), true);
    }
  });

  const resetConversation = () => {
    state.activeConversationId = null;
    state.activeConversationTitle = "";
    state.activeConversationCreatedAt = null;
    state.activeConversationProject = null;
    state.messages = [];
    state.activeMigratedContext = null;
    renderChatMessages();
    renderLeftSidebar();
  };
  document.getElementById("btn-new-chat")?.addEventListener("click", resetConversation);
  document.getElementById("btn-side-new")?.addEventListener("click", resetConversation);

  document.getElementById("ctx-gentle-pill")?.addEventListener("click", () => setSidebarTab("gentle"));
  document.getElementById("btn-header-accounts")?.addEventListener("click", () => setSidebarTab("accounts"));
  document.getElementById("btn-check-update")?.addEventListener("click", () => checkForUpdates(true));
  document.getElementById("btn-rescan-ai")?.addEventListener("click", refreshDiscoveryAndAuth);

  const setChatMode = (mode) => {
    state.chatMode = mode;
    applyChatModeUi();
    persistCurrentProjectOrchestrator();
  };
  const fastEl = document.getElementById("ctx-fast");
  if (fastEl) {
    fastEl.checked = localStorage.getItem("orchestadex.fastDirect") !== "0";
    fastEl.addEventListener("change", () => {
      localStorage.setItem("orchestadex.fastDirect", fastEl.checked ? "1" : "0");
      applyChatModeUi();
    });
  }
  setChatMode(state.chatMode);

  document.getElementById("mode-chat")?.addEventListener("click", () => setChatMode("chat"));
  document.getElementById("mode-orch")?.addEventListener("click", () => setChatMode("orchestrator"));
  document.getElementById("btn-orch-tune")?.addEventListener("click", () => {
    state.orchTuneOpen = !state.orchTuneOpen;
    document.getElementById("orch-bar")?.classList.toggle("hidden", !state.orchTuneOpen);
    document.getElementById("btn-orch-tune")?.setAttribute("aria-pressed", String(state.orchTuneOpen));
  });
  document.getElementById("select-orch-preset")?.addEventListener("change", (e) => {
    state.orchManualOverride = false;
    applyOrchestratorPreset(e.target.value, false);
    persistCurrentProjectOrchestrator();
  });

  for (const id of ["select-planner", "select-executor", "select-reviewer", "select-chat-model"]) {
    document.getElementById(id)?.addEventListener("change", () => {
      if (id !== "select-chat-model") {
        state.orchManualOverride = true;
      }
      persistCurrentProjectOrchestrator();
    });
  }

  document.getElementById("btn-term-restart")?.addEventListener("click", () => {
    restartPty(state.workspaceRoot, state.activeSsh?.alias || null);
  });
  document.getElementById("btn-clear-logs")?.addEventListener("click", () => {
    state.logs = [];
    renderLogs();
  });

  document.getElementById("btn-ai-send")?.addEventListener("click", () => sendChatOrOrchestrate("chat-input"));
  document.getElementById("btn-loop-toggle")?.addEventListener("click", () => loopToggle());
  document.getElementById("loop-iters")?.addEventListener("change", (e) => {
    e.target.value = loopMaxIters();
    invoke("save_loop_prefs", { maxIters: loopMaxIters(), confirmed: false }).catch(() => {});
  });
  invoke("get_prefs")
    .then((p) => {
      const el = document.getElementById("loop-iters");
      if (el && p?.loop_max_iters) el.value = p.loop_max_iters;
    })
    .catch(() => {});
  document.getElementById("btn-ai-stop")?.addEventListener("click", () => {
    if (state.activeRunId) invoke("ai_cancel", { runId: state.activeRunId });
  });
  const chatInput = document.getElementById("chat-input");
  chatInput?.addEventListener("input", () => {
    chatInput.style.height = "auto";
    chatInput.style.height = `${Math.min(180, chatInput.scrollHeight)}px`;
  });
  chatInput?.addEventListener("keydown", (e) => {
    if (e.isComposing) return;
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      sendChatOrOrchestrate("chat-input");
      chatInput.style.height = "auto";
    }
  });

  window.addEventListener("resize", () => applyLayout());

  window.addEventListener("keydown", (e) => {
    const mod = e.metaKey || e.ctrlKey;
    const key = e.key.toLowerCase();
    if (mod && key === "p") {
      e.preventDefault();
      openCommandPalette(e.shiftKey ? ">" : "");
    } else if (mod && key === "j") {
      e.preventDefault();
      openRightPane("terminal");
    } else if (mod && key === "b") {
      e.preventDefault();
      toggleLeftPanel();
    } else if (mod && (e.key === "\\" || key === "e")) {
      e.preventDefault();
      toggleRightPanel();
    } else if (mod && e.key === "1") {
      e.preventDefault();
      openRightPane("editor");
      state.cmInstance?.focus();
    } else if (mod && e.key === "2") {
      e.preventDefault();
      openRightPane("terminal");
    } else if (mod && e.key === "3") {
      e.preventDefault();
      openRightPane("logs");
    } else if (mod && key === "s") {
      e.preventDefault();
      saveActiveTab();
    }
  });

  if (listen) {
    await listen("logs://event", (ev) => addWorkLog(ev.payload));
    await listen("pty://data", (ev) => {
      if (ev.payload?.id === state.ptyId) {
        state.mainTerm?.term?.write(ev.payload.data);
      }
    });
    await listen("ai://chunk", (ev) => {
      const p = ev.payload;
      const evRunId = p?.run_id || p?.runId;
      const msg = state.messages[state.streamingMsgIndex];
      if (!msg || msg.runId !== evRunId) return;
      if (msg.role === "orchestrator" && window.OrchestaCore) {
        state.messages[state.streamingMsgIndex] = window.OrchestaCore.reduceOrchestratorChunk(msg, p);
      } else {
        if (p.delta) msg.content += p.delta;
        if (p.error) msg.content += `\n[ERROR] ${p.error}`;
      }
      renderChatMessages();

      if (p.done && (p.stage === "chat" || p.stage === "executor") && window.OrchestaCore) {
        const text =
          msg.role === "orchestrator"
            ? window.OrchestaCore.getOrchestratorPrimaryResponse(msg).primaryText
            : msg.content || "";
        const arts = window.OrchestaCore.extractCodeArtifacts(text);
        if (arts.length) {
          openGeneratedArtifactInEditor(arts[0]);
        }
      }
    });
    await listen("ai://switch", (ev) => {
      const p = ev.payload || {};
      const msg = state.messages[state.streamingMsgIndex];
      showToast(`${p.from} sin tokens → sigue ${p.to}`);
      if (!msg || msg.runId !== p.run_id) return;
      if (msg.role === "orchestrator" && msg.stages?.[p.stage]) {
        msg.stages[p.stage] = { ...msg.stages[p.stage], label: p.to, content: "", status: "running", error: null };
      } else {
        msg.label = `${p.to}${msg.label?.endsWith("⚡") ? " · ⚡" : ""}`;
        msg.content = "";
      }
      renderChatMessages();
    });
    await listen("ai://loop", (ev) => {
      const p = ev.payload || {};
      const hint = document.getElementById("chat-status-hint");
      if (!p.reason) {
        if (hint) hint.textContent = t("loop.status", { i: p.iter, max: p.max });
        return;
      }
      const keys = { done: "loop.done", max_iters: "loop.max_iters", no_change: "loop.no_change", budget: "loop.budget", cancelled: "loop.cancelled", error: "loop.error" };
      showToast(t(keys[p.reason] || "loop.done", { max: p.max, detail: p.detail || "" }), p.reason === "error");
    });
    await listen("usage://update", (ev) => {
      if (Array.isArray(ev.payload)) state.usage = ev.payload;
      renderUsagePanel();
    });
    await listen("ai://edits", (ev) => {
      const evRunId = ev.payload?.run_id || ev.payload?.runId;
      const msg = state.messages[state.streamingMsgIndex];
      if (msg && msg.runId === evRunId) {
        msg.edits = ev.payload.edits;
        renderChatMessages();
        persistActiveConversation().catch(() => {});
        // 0.4: Turbo aplica todo; Cauteloso pregunta cambio por cambio.
        if (typeof v040HandleEdits === "function") v040HandleEdits(msg, ev.payload.edits);
        if (ev.payload.edits?.length) {
          const first = ev.payload.edits[0];
          openGeneratedArtifactInEditor({
            name: first.path,
            lang: (first.path.split(".").pop() || "txt").toLowerCase(),
            content: first.content,
          });
        }
      }
    });
    await listen("auth://device-code", (ev) => {
      const { user_code, verification_uri } = ev.payload || {};
      if (!user_code) return;
      const backdrop = document.getElementById("modal-backdrop");
      const dialog = document.getElementById("modal-dialog");
      dialog.innerHTML = `
        <div class="modal-head">
          <strong>Iniciar sesión en GitHub</strong>
          <button id="dc-close" class="icon-btn" type="button">✕</button>
        </div>
        <div class="modal-body">
          <p>Copia este código e ingrésalo en la pestaña de GitHub que se abrió en tu navegador:</p>
          <div class="device-code-box">${escapeHtml(user_code)}</div>
          <span class="muted-xs">${escapeHtml(verification_uri || "https://github.com/login/device")}</span>
        </div>
        <div class="modal-foot">
          <button id="dc-open" class="btn-xs" type="button">Abrir GitHub</button>
          <button id="dc-copy" class="btn-primary-sm" type="button">Copiar código</button>
        </div>
      `;
      backdrop.classList.remove("hidden");
      document.getElementById("dc-close")?.addEventListener("click", () => backdrop.classList.add("hidden"));
      document.getElementById("dc-open")?.addEventListener("click", () => {
        invoke("open_provider_web", { provider: "github-device" }).catch((err) => showToast(String(err), true));
      });
      document.getElementById("dc-copy")?.addEventListener("click", async () => {
        try {
          await navigator.clipboard.writeText(user_code);
          showToast("Código copiado al portapapeles");
        } catch {
          showToast(`Código: ${user_code}`);
        }
      });
    });
    await listen("auth://status", (ev) => {
      const { provider, message } = ev.payload || {};
      if (!provider || !message) return;
      state.authStatusText[provider] = message;
      if (state.authBusy[provider] && !state.authUrl[provider]) renderLeftSidebar();
    });
    await listen("auth://login-url", (ev) => {
      const { provider, url } = ev.payload || {};
      if (!provider || !url) return;
      state.authUrl[provider] = url;
      state.authStatusText[provider] = "Completa el inicio de sesión en el navegador…";
      if (state.authBusy[provider]) renderLeftSidebar();
    });
    await listen("update://progress", (ev) => {
      const { stage, percent } = ev.payload || {};
      const btn = document.getElementById("btn-check-update");
      if (btn) btn.textContent = `${stage || "Actualizando"} ${percent ?? 0}%`;
      const bar = document.getElementById("upd-progress");
      if (bar) bar.style.width = `${percent ?? 0}%`;
    });
  }

  loadSavedLayout();
  applyLayout();
  bindSplitters();
  renderChatMessages();
  renderLogs();
  invoke("app_version")
    .then((v) => {
      state.appVersion = v;
      const btn = document.getElementById("btn-check-update");
      if (btn && !state.updateInfo) btn.textContent = `v${v}`;
    })
    .catch(() => {});
  checkForUpdates(false).catch(() => {});
  if (typeof v040Init === "function") v040Init().catch(() => {});
  await refreshDiscoveryAndAuth();
}

async function checkForUpdates(openModal = false) {
  const btn = document.getElementById("btn-check-update");
  if (state.updating) return;
  if (openModal && btn) btn.textContent = "Buscando…";
  let info;
  try {
    info = await invoke("check_github_update");
    state.updateInfo = info;
  } catch (err) {
    if (btn) btn.textContent = `v${state.updateInfo?.current_version || state.appVersion || ""}`;
    if (openModal) showToast(String(err), true);
    return;
  }
  if (btn) {
    btn.textContent = info.update_available ? `Actualizar a v${info.latest_version}` : `v${info.current_version}`;
    btn.classList.toggle("chip--update", Boolean(info.update_available));
    btn.title = info.status_message;
  }
  if (!openModal) return;
  if (!info.update_available) {
    showToast(info.status_message);
    return;
  }

  const backdrop = document.getElementById("modal-backdrop");
  const dialog = document.getElementById("modal-dialog");
  dialog.innerHTML = `
    <div class="modal-head">
      <strong>Actualización disponible</strong>
      <button id="upd-close" class="icon-btn" type="button">✕</button>
    </div>
    <div class="modal-body">
      <p class="upd-versions">v${escapeHtml(info.current_version)} <span class="muted-xs">→</span> <strong class="accent">v${escapeHtml(info.latest_version)}</strong></p>
      ${info.release_notes ? `<pre class="upd-notes">${escapeHtml(info.release_notes)}</pre>` : ""}
      <div class="upd-track"><div id="upd-progress" class="upd-bar"></div></div>
    </div>
    <div class="modal-foot">
      <button id="upd-repo" class="btn-ghost" type="button">Ver en GitHub</button>
      ${
        info.download_url
          ? `<button id="upd-install" class="btn-primary-sm" type="button">Actualizar ahora</button>`
          : ""
      }
    </div>
  `;
  backdrop.classList.remove("hidden");
  const close = () => {
    if (!state.updating) backdrop.classList.add("hidden");
  };
  document.getElementById("upd-close")?.addEventListener("click", close);
  document.getElementById("upd-repo")?.addEventListener("click", () => {
    invoke("open_external_url", { url: info.release_url }).catch((e) => showToast(String(e), true));
  });
  document.getElementById("upd-install")?.addEventListener("click", async (ev) => {
    const installBtn = ev.currentTarget;
    installBtn.disabled = true;
    installBtn.textContent = "Descargando…";
    state.updating = true;
    try {
      const msg = await invoke("install_update", { url: info.download_url });
      showToast(msg);
      installBtn.textContent = "Reiniciando…";
    } catch (err) {
      state.updating = false;
      installBtn.disabled = false;
      installBtn.textContent = "Reintentar";
      if (btn) btn.textContent = `Actualizar a v${info.latest_version}`;
      showToast(String(err), true);
    }
  });
}

document.addEventListener("DOMContentLoaded", init);
