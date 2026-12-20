// OrchestaDex: modo Turbo / Cauteloso y xtool para apps de iPhone.
// (El panel de Equipos enlazados se retiró en 0.5.2.)
// Se carga después de app.js y usa su estado global (state, invoke, listen…).

const v040 = {
  mode: "cauteloso",
  xtool: null,
  xtoolBusy: false,
  runSnapshots: {}, // runId -> Map(rel_path -> status) antes de ejecutar
};

// ───────────────────────── Modo de acceso ─────────────────────────

function renderAccessModePill() {
  const pill = document.getElementById("access-mode-pill");
  if (!pill) return;
  const turbo = v040.mode === "turbo";
  pill.textContent = turbo ? "⚡ Turbo" : "🛡 Cauteloso";
  pill.classList.toggle("chip--turbo", turbo);
  pill.title = turbo
    ? "Turbo: acceso completo al computador. La IA aplica todo sin preguntar y te da un resumen al final. Clic para cambiar a Cauteloso."
    : "Cauteloso: cada cambio en el código te pide confirmación antes de aplicarse. Clic para cambiar a Turbo.";
}

async function setAccessMode(mode) {
  if (mode === "turbo" && v040.mode !== "turbo") {
    const ok = await confirmModal(
      "Activar modo Turbo",
      "La IA tendrá acceso completo a este computador: podrá crear, modificar y borrar archivos y ejecutar comandos sin preguntarte. Al terminar te dará un resumen. ¿Activarlo?",
      "Activar Turbo"
    );
    if (!ok) return;
  }
  try {
    v040.mode = await invoke("access_mode_set", { mode });
    renderAccessModePill();
    showToast(v040.mode === "turbo" ? "Modo Turbo activo" : "Modo Cauteloso activo");
  } catch (e) {
    showToast(String(e), true);
  }
}

function confirmModal(title, text, okLabel = "Aceptar") {
  return new Promise((resolve) => {
    const backdrop = document.getElementById("modal-backdrop");
    const dialog = document.getElementById("modal-dialog");
    dialog.innerHTML = `
      <div class="modal-head"><strong>${escapeHtml(title)}</strong></div>
      <div class="modal-body modal-body--text">${escapeHtml(text)}</div>
      <div class="modal-foot">
        <button id="m-no" class="btn" type="button">Cancelar</button>
        <button id="m-yes" class="btn-primary-sm" type="button">${escapeHtml(okLabel)}</button>
      </div>`;
    backdrop.classList.remove("hidden");
    const done = (v) => {
      backdrop.classList.add("hidden");
      resolve(v);
    };
    document.getElementById("m-no").onclick = () => done(false);
    document.getElementById("m-yes").onclick = () => done(true);
  });
}

function resolveEditPath(p) {
  return p.startsWith("/") || /^[A-Za-z]:[\\/]/.test(p) || !state.workspaceRoot ? p : `${state.workspaceRoot}/${p}`;
}

function lineDelta(oldText, newText) {
  const a = (oldText || "").split("\n");
  const b = (newText || "").split("\n");
  const count = (arr) => arr.reduce((m, l) => m.set(l, (m.get(l) || 0) + 1), new Map());
  const ca = count(a);
  const cb = count(b);
  let removed = 0;
  let added = 0;
  ca.forEach((n, l) => (removed += Math.max(0, n - (cb.get(l) || 0))));
  cb.forEach((n, l) => (added += Math.max(0, n - (ca.get(l) || 0))));
  return { added, removed };
}

// Llamado desde el listener ai://edits. Devuelve true si gestionó los cambios.
async function v040HandleEdits(msg, edits) {
  if (!edits?.length) return false;
  msg.review = { mode: v040.mode, applied: [], skipped: [] };
  if (v040.mode === "turbo") {
    for (const ed of edits) {
      try {
        await invoke("write_text_file", { path: resolveEditPath(ed.path), content: ed.content });
        msg.review.applied.push(ed.path);
      } catch (e) {
        msg.review.skipped.push(`${ed.path} (${e})`);
      }
    }
    renderChatMessages();
    persistActiveConversation().catch(() => {});
    return true;
  }
  // Cauteloso: se pregunta cambio por cambio.
  let applyAll = false;
  for (let i = 0; i < edits.length; i++) {
    const ed = edits[i];
    const path = resolveEditPath(ed.path);
    let decision = applyAll ? "apply" : null;
    if (!decision) {
      let old = null;
      try {
        old = await invoke("read_text_file", { path });
      } catch {
        old = null;
      }
      decision = await reviewEditModal(ed, old, i, edits.length);
      if (decision === "all") {
        applyAll = true;
        decision = "apply";
      }
    }
    if (decision === "apply") {
      try {
        await invoke("write_text_file", { path, content: ed.content });
        msg.review.applied.push(ed.path);
      } catch (e) {
        msg.review.skipped.push(`${ed.path} (${e})`);
      }
    } else if (decision === "stop") {
      edits.slice(i).forEach((e) => msg.review.skipped.push(e.path));
      break;
    } else {
      msg.review.skipped.push(ed.path);
    }
  }
  renderChatMessages();
  persistActiveConversation().catch(() => {});
  return true;
}

function reviewEditModal(ed, oldText, idx, total) {
  return new Promise((resolve) => {
    const backdrop = document.getElementById("modal-backdrop");
    const dialog = document.getElementById("modal-dialog");
    const isNew = oldText === null;
    const d = lineDelta(oldText, ed.content);
    dialog.innerHTML = `
      <div class="modal-head">
        <strong>¿Aplicar este cambio? (${idx + 1}/${total})</strong>
        <span class="chip ${isNew ? "chip--ssh" : "chip--muted"}">${isNew ? "archivo nuevo" : `+${d.added} −${d.removed} líneas`}</span>
      </div>
      <div class="mono-xs" style="padding:0 16px 6px">${escapeHtml(ed.path)}</div>
      <pre class="modal-body edit-preview">${escapeHtml(ed.content.slice(0, 12000))}</pre>
      <div class="modal-foot">
        <button id="m-stop" class="btn" type="button">Detener</button>
        <button id="m-skip" class="btn" type="button">Omitir</button>
        ${total - idx > 1 ? `<button id="m-all" class="btn" type="button">Aplicar todos</button>` : ""}
        <button id="m-apply" class="btn-primary-sm" type="button">Aplicar</button>
      </div>`;
    backdrop.classList.remove("hidden");
    const done = (v) => {
      backdrop.classList.add("hidden");
      resolve(v);
    };
    document.getElementById("m-stop").onclick = () => done("stop");
    document.getElementById("m-skip").onclick = () => done("skip");
    document.getElementById("m-apply").onclick = () => done("apply");
    const all = document.getElementById("m-all");
    if (all) all.onclick = () => done("all");
  });
}

// Antes/después de cada ejecución: en Turbo las CLIs escriben directo en el
// proyecto, así que el resumen final compara el estado de git.
async function v040BeforeRun(runId) {
  if (v040.mode !== "turbo" || !state.workspaceRoot) return;
  try {
    const files = await invoke("git_status_files", { root: state.workspaceRoot });
    v040.runSnapshots[runId] = new Map(files.map((f) => [f.rel_path, f.status]));
  } catch {
    // sin git: el resumen usa solo los bloques aplicados
  }
}

async function v040AfterRun(runId) {
  const before = v040.runSnapshots[runId];
  delete v040.runSnapshots[runId];
  const msg = state.messages.find((m) => m.runId === runId);
  if (!msg || v040.mode !== "turbo") return;
  let changed = [];
  if (before && state.workspaceRoot) {
    try {
      const files = await invoke("git_status_files", { root: state.workspaceRoot });
      changed = files.filter((f) => before.get(f.rel_path) !== f.status).map((f) => `${f.status} ${f.rel_path}`);
    } catch {
      changed = [];
    }
  }
  msg.turboSummary = { changed, at: nowTime() };
  renderChatMessages();
  if (state.workspaceRoot) {
    state.gitFiles = await invoke("git_status_files", { root: state.workspaceRoot }).catch(() => state.gitFiles);
  }
}

function renderRunSummary(m) {
  const parts = [];
  if (m.review) {
    const r = m.review;
    parts.push(`
      <div class="run-summary ${r.mode === "turbo" ? "run-summary--turbo" : ""}">
        <strong>${r.mode === "turbo" ? "⚡ Turbo · cambios aplicados" : "🛡 Cauteloso · revisión"}</strong>
        <span class="muted-xs">${r.applied.length} aplicados${r.skipped.length ? ` · ${r.skipped.length} omitidos` : ""}</span>
        ${r.applied.length ? `<div class="mono-xs">${r.applied.map((p) => `✓ ${escapeHtml(p)}`).join("<br>")}</div>` : ""}
        ${r.skipped.length ? `<div class="mono-xs muted-xs">${r.skipped.map((p) => `– ${escapeHtml(p)}`).join("<br>")}</div>` : ""}
      </div>`);
  }
  if (m.turboSummary) {
    const c = m.turboSummary.changed;
    parts.push(`
      <div class="run-summary run-summary--turbo">
        <strong>⚡ Resumen del modo Turbo</strong>
        <span class="muted-xs">${c.length ? `${c.length} archivos cambiaron en el proyecto` : "Sin cambios detectados en git"} · ${escapeHtml(m.turboSummary.at)}</span>
        ${c.length ? `<div class="mono-xs">${c.slice(0, 40).map(escapeHtml).join("<br>")}</div>` : ""}
      </div>`);
  }
  return parts.join("");
}

// ───────────────────────── xtool (iPhone) ─────────────────────────

async function refreshXtool() {
  try {
    v040.xtool = await invoke("xtool_status");
  } catch (e) {
    v040.xtool = { installed: false, supported: false, hint: String(e) };
  }
  if (state.sideTab === "xtool") renderLeftSidebar();
}

async function runXtoolInTerminal(action, arg) {
  try {
    const cmd = await invoke("xtool_command", { action, arg: arg || null });
    await openRightPane("terminal");
    await ensureTerminalMounted();
    setTimeout(() => invoke("pty_write", { id: state.ptyId, data: `${cmd}\n` }), 300);
  } catch (e) {
    showToast(String(e), true);
  }
}

function renderXtoolSide(body) {
  const x = v040.xtool;
  if (!x) {
    body.innerHTML = `<div class="muted-xs" style="padding:12px">Revisando xtool…</div>`;
    refreshXtool();
    return;
  }
  body.innerHTML = `
    <div class="side-title-row"><span class="side-label">Apps para iPhone · xtool</span>
      <button id="xt-refresh" class="btn-xs" type="button">↻</button></div>
    <div class="side-card">
      <div class="acct-row">
        <span class="dot ${x.installed ? "dot--ok" : "dot--off"}"></span>
        <div class="acct-text">
          <strong>xtool ${x.version ? escapeHtml(x.version) : ""}</strong>
          <span class="muted-xs">${x.installed ? escapeHtml(x.path || "") : "No instalado"}</span>
        </div>
        ${x.supported && !x.installed ? `<button id="xt-install" class="btn-primary-sm" type="button" ${v040.xtoolBusy ? "disabled" : ""}>${v040.xtoolBusy ? "Instalando…" : "Instalar"}</button>` : ""}
      </div>
      <div class="acct-row">
        <span class="dot ${x.swift ? "dot--ok" : "dot--off"}"></span>
        <div class="acct-text"><strong>Swift</strong><span class="muted-xs">${escapeHtml(x.swift || "No encontrado")}</span></div>
      </div>
      <span class="muted-xs">${escapeHtml(x.hint || "")}</span>
    </div>
    ${
      x.installed
        ? `<div class="side-card">
            <span class="side-label">Pasos</span>
            <button class="btn-ghost xt-act" data-xt="setup" type="button">1 · Configurar (xtool setup)</button>
            <button class="btn-ghost xt-act" data-xt="auth" type="button">2 · Cuenta Apple (xtool auth)</button>
            <div class="row-gap">
              <input id="xt-name" class="input input--sm" placeholder="NombreDeLaApp" />
              <button id="xt-new" class="btn-ghost" type="button">3 · Nueva app</button>
            </div>
            <button class="btn-ghost xt-act" data-xt="devices" type="button">Ver iPhone conectados</button>
            <button class="btn-primary-sm xt-act" data-xt="dev" type="button" ${state.workspaceRoot ? "" : "disabled"}>▶ Compilar e instalar en el iPhone</button>
            <span class="muted-xs">${state.workspaceRoot ? `Proyecto: ${escapeHtml(state.workspaceRoot)}` : "Abre la carpeta de la app (Package.swift) para compilarla."}</span>
          </div>`
        : ""
    }
    <div class="side-card">
      <span class="muted-xs">xtool compila apps SwiftPM para iOS sin Xcode, firma con tu Apple ID y las instala por USB o red. La IA del chat puede escribir el código de la app; con xtool la pruebas en tu iPhone.</span>
      <button id="xt-docs" class="btn-link" type="button">Guía de xtool</button>
    </div>`;
  body.querySelector("#xt-refresh")?.addEventListener("click", refreshXtool);
  body.querySelector("#xt-docs")?.addEventListener("click", () => invoke("open_external_url", { url: "https://xtool.sh" }).catch(() => {}));
  body.querySelector("#xt-install")?.addEventListener("click", async () => {
    v040.xtoolBusy = true;
    renderLeftSidebar();
    openRightPane("logs");
    try {
      v040.xtool = await invoke("xtool_install");
      showToast("xtool instalado");
    } catch (e) {
      showToast(String(e), true);
    }
    v040.xtoolBusy = false;
    renderLeftSidebar();
  });
  body.querySelectorAll(".xt-act").forEach((b) => b.addEventListener("click", () => runXtoolInTerminal(b.dataset.xt)));
  body.querySelector("#xt-new")?.addEventListener("click", () => {
    const name = body.querySelector("#xt-name")?.value.trim();
    if (!name) return showToast("Escribe un nombre para la app", true);
    runXtoolInTerminal("new", name);
  });
}

// ───────────────────────── Inicio ─────────────────────────

async function v040Init() {
  try {
    v040.mode = await invoke("access_mode_get");
  } catch {
    v040.mode = "cauteloso";
  }
  renderAccessModePill();
  document.getElementById("access-mode-pill")?.addEventListener("click", () =>
    setAccessMode(v040.mode === "turbo" ? "cauteloso" : "turbo")
  );
}
