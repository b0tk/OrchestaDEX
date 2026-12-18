// OrchestaDex 0.4 (beta): modo Turbo / Cauteloso, panel de Equipos
// (escritorios, CLI de Linux y teléfono) y xtool para apps de iPhone.
// Se carga después de app.js y usa su estado global (state, invoke, listen…).

const v040 = {
  mode: "cauteloso",
  link: null,
  xtool: null,
  xtoolBusy: false,
  remote: {}, // peerId -> { info, tasks: [], convs: [], busy }
  pairAddr: "",
  runSnapshots: {}, // runId -> Map(rel_path -> status) antes de ejecutar
  linkTimer: null,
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

// ───────────────────────── Equipos (enlace) ─────────────────────────

async function refreshLink() {
  try {
    v040.link = await invoke("link_status");
  } catch (e) {
    v040.link = null;
  }
  if (state.sideTab === "devices") renderLeftSidebar();
}

function osIcon(os, kind) {
  if (kind === "phone") return "📱";
  if (kind === "cli") return "⌨️";
  return os === "macos" ? "" : os === "windows" ? "🪟" : "🐧";
}

function renderDevicesSide(body) {
  const l = v040.link;
  if (!l) {
    body.innerHTML = `<div class="muted-xs" style="padding:12px">Cargando equipos…</div>`;
    refreshLink();
    return;
  }
  const ghLogin = state.auth?.github?.login;
  const discovered = l.discovered.filter((d) => !d.paired);
  body.innerHTML = `
    <div class="side-title-row"><span class="side-label">Equipos</span>
      <button id="ln-refresh" class="btn-xs" type="button">↻</button></div>

    <div class="side-card">
      <div class="acct-row">
        <span class="dot ${l.running ? "dot--ok" : "dot--off"}"></span>
        <div class="acct-text">
          <strong>${escapeHtml(l.device.name)}</strong>
          <span class="muted-xs">${l.running ? `Enlace activo · ${escapeHtml(l.lan_ip || "")}:${l.port}` : "Enlace apagado"}</span>
        </div>
        <button id="ln-toggle" class="${l.running ? "btn-ghost" : "btn-primary-sm"}" type="button">${l.running ? "Apagar" : "Activar"}</button>
      </div>
      <label class="ctx-toggle"><input id="ln-auto" type="checkbox" ${l.autostart ? "checked" : ""} /><span>Activar al abrir OrchestaDex</span></label>
      <span class="muted-xs">Cuenta: ${l.account ? `@${escapeHtml(l.account)}` : "sin asociar"}${!l.account && ghLogin ? ` · <button id="ln-use-gh" class="btn-link" type="button">usar @${escapeHtml(ghLogin)}</button>` : ""}</span>
    </div>

    ${
      l.running
        ? `<div class="side-card">
            <span class="side-label">Enlazar un equipo o el teléfono</span>
            ${
              l.code
                ? `<div class="link-code">${escapeHtml(l.code)}</div>
                   <span class="muted-xs">Válido ${Math.ceil(l.code_ttl / 60)} min. En el otro escritorio: Equipos → Enlazar con código. En la CLI: <code>orchestadex-cli pair ${escapeHtml(l.lan_ip || "IP")}:${l.port} CÓDIGO</code></span>`
                : `<span class="muted-xs">Genera un código para enlazar otro escritorio, un servidor con la CLI o tu teléfono.</span>`
            }
            <button id="ln-code" class="btn-ghost" type="button">${l.code ? "Generar otro código" : "Generar código"}</button>
            ${l.phone_url ? `<span class="muted-xs">📱 En el teléfono (misma red) abre <b>${escapeHtml(l.phone_url)}</b> y escribe el código.</span>` : ""}
          </div>`
        : ""
    }

    <div class="side-card">
      <span class="side-label">Enlazar con código</span>
      <input id="ln-addr" class="input input--sm" placeholder="IP o IP:puerto del otro equipo" value="${escapeHtml(v040.pairAddr)}" />
      <input id="ln-pcode" class="input input--sm" placeholder="ODX-XXXX-XXXX-XXXX-XXXX" autocomplete="off" />
      <button id="ln-pair" class="btn-primary-sm" type="button">Enlazar</button>
      <span class="muted-xs">El código no viaja por la red: ambos equipos lo usan para cifrar (XSalsa20-Poly1305) y luego se intercambian una clave propia.</span>
    </div>

    ${
      discovered.length
        ? `<div class="side-card">
            <span class="side-label">En tu red</span>
            ${discovered
              .map(
                (d) => `<div class="acct-row">
                  <span>${osIcon(d.os, d.kind)}</span>
                  <div class="acct-text"><strong>${escapeHtml(d.name)}</strong>
                  <span class="muted-xs">${escapeHtml(d.kind)} · v${escapeHtml(d.version)} · ${escapeHtml(d.addr)}${d.same_account ? " · tu cuenta" : ""}</span></div>
                  <button class="btn-xs" data-ln-use="${escapeHtml(d.addr)}" type="button">Enlazar</button>
                </div>`
              )
              .join("")}
          </div>`
        : ""
    }

    <div class="side-card">
      <span class="side-label">Enlazados (${l.peers.length})</span>
      ${
        l.peers.length
          ? l.peers
              .map((p) => {
                const r = v040.remote[p.id] || {};
                return `<div class="peer" data-peer="${escapeHtml(p.id)}">
                  <div class="acct-row">
                    <span>${osIcon(p.os, p.kind)}</span>
                    <div class="acct-text"><strong>${escapeHtml(p.name)}</strong>
                    <span class="muted-xs">${escapeHtml(p.kind)}${p.addr ? ` · ${escapeHtml(p.addr)}` : ""}${p.same_account ? " · tu cuenta" : ""}</span></div>
                    ${p.addr ? `<button class="btn-xs" data-peer-open="${escapeHtml(p.id)}" type="button">${r.open ? "▾" : "Abrir"}</button>` : ""}
                    <button class="btn-xs" data-peer-del="${escapeHtml(p.id)}" type="button" title="Desenlazar">✕</button>
                  </div>
                  ${r.open ? renderPeerPanel(p, r) : ""}
                </div>`;
              })
              .join("")
          : `<span class="muted-xs">Todavía no hay equipos enlazados.</span>`
      }
    </div>

    <div class="side-card">
      <span class="side-label">Registro en tu cuenta GitHub</span>
      <span class="muted-xs">Anota este equipo en un gist privado de tu cuenta para ver en qué otros computadores tienes OrchestaDex, aunque estén en otra red.</span>
      <button id="ln-registry" class="btn-ghost" type="button">Sincronizar registro</button>
      ${
        v040.registry
          ? v040.registry
              .map((d) => `<div class="muted-xs">${osIcon(d.os, d.kind)} ${escapeHtml(d.name)} · ${escapeHtml(d.kind)} · v${escapeHtml(d.version)}${d.lan_addr ? ` · ${escapeHtml(d.lan_addr)}` : ""}${d.id === l.device.id ? " (este)" : ""}</div>`)
              .join("")
          : ""
      }
    </div>`;

  const on = (sel, fn) => body.querySelector(sel)?.addEventListener("click", fn);
  on("#ln-refresh", refreshLink);
  on("#ln-toggle", async () => {
    try {
      v040.link = l.running ? await invoke("link_stop") : await invoke("link_start", { autostart: body.querySelector("#ln-auto")?.checked ?? null });
    } catch (e) {
      showToast(String(e), true);
    }
    renderLeftSidebar();
  });
  body.querySelector("#ln-auto")?.addEventListener("change", async (e) => {
    if (e.target.checked && !l.running) {
      v040.link = await invoke("link_start", { autostart: true }).catch((err) => (showToast(String(err), true), l));
    } else if (l.running) {
      v040.link = await invoke("link_start", { autostart: e.target.checked }).catch(() => l);
    }
    renderLeftSidebar();
  });
  on("#ln-use-gh", async () => {
    v040.link = await invoke("link_set_profile", { name: null, account: ghLogin });
    renderLeftSidebar();
  });
  on("#ln-code", async () => {
    try {
      v040.link = await invoke("link_new_code");
    } catch (e) {
      showToast(String(e), true);
    }
    renderLeftSidebar();
  });
  body.querySelector("#ln-addr")?.addEventListener("input", (e) => (v040.pairAddr = e.target.value));
  on("#ln-pair", async () => {
    const addr = body.querySelector("#ln-addr").value.trim();
    const code = body.querySelector("#ln-pcode").value.trim();
    if (!addr || !code) return showToast("Escribe la dirección y el código", true);
    try {
      const p = await invoke("link_pair", { addr, code });
      showToast(`Enlazado con ${p.name}`);
      v040.pairAddr = "";
      await refreshLink();
    } catch (e) {
      showToast(String(e), true);
    }
  });
  body.querySelectorAll("[data-ln-use]").forEach((b) =>
    b.addEventListener("click", () => {
      v040.pairAddr = b.dataset.lnUse;
      renderLeftSidebar();
      document.getElementById("ln-pcode")?.focus();
    })
  );
  body.querySelectorAll("[data-peer-del]").forEach((b) =>
    b.addEventListener("click", async () => {
      if (!(await confirmModal("Desenlazar equipo", "Se borrará la clave compartida con este equipo. Para volver a usarlo tendrás que enlazarlo con un código nuevo.", "Desenlazar"))) return;
      await invoke("link_unpair", { peerId: b.dataset.peerDel }).catch((e) => showToast(String(e), true));
      delete v040.remote[b.dataset.peerDel];
      refreshLink();
    })
  );
  body.querySelectorAll("[data-peer-open]").forEach((b) =>
    b.addEventListener("click", async () => {
      const id = b.dataset.peerOpen;
      const r = (v040.remote[id] = v040.remote[id] || {});
      r.open = !r.open;
      renderLeftSidebar();
      if (r.open) loadPeer(id);
    })
  );
  on("#ln-registry", async () => {
    try {
      v040.registry = await invoke("link_registry_sync");
      showToast("Registro sincronizado");
    } catch (e) {
      showToast(String(e), true);
    }
    renderLeftSidebar();
  });
  bindPeerPanels(body);
}

function renderPeerPanel(p, r) {
  if (r.error) return `<div class="auth-error-box"><div class="auth-error-text">${escapeHtml(r.error)}</div></div>`;
  if (!r.info) return `<span class="muted-xs">Conectando…</span>`;
  const projects = r.info.projects || [];
  return `
    <div class="peer-panel">
      <span class="muted-xs">Modo: <b>${escapeHtml(r.info.mode)}</b> · IAs: ${escapeHtml((r.info.providers || []).join(", ") || "ninguna")}</span>
      <select class="model-select model-select--sm" data-peer-proj="${escapeHtml(p.id)}">
        <option value="">(sin proyecto)</option>
        ${projects.map((x) => `<option ${x === r.project ? "selected" : ""}>${escapeHtml(x)}</option>`).join("")}
      </select>
      <textarea class="input input--sm" rows="2" data-peer-prompt="${escapeHtml(p.id)}" placeholder="Tarea para ${escapeHtml(p.name)}…"></textarea>
      <div class="row-gap">
        <button class="btn-ghost" data-peer-send="${escapeHtml(p.id)}" data-op="chat" type="button">💬 Chat</button>
        <button class="btn-primary-sm" data-peer-send="${escapeHtml(p.id)}" data-op="run" type="button">🛠 Ejecutar allá</button>
      </div>
      ${(r.tasks || [])
        .slice(0, 3)
        .map((t) => `<details class="peer-task" ${t.open ? "open" : ""}><summary class="muted-xs">${escapeHtml(t.status)} · ${escapeHtml(t.prompt.slice(0, 50))}</summary><pre class="mono-xs">${escapeHtml((t.output || "").slice(-6000))}</pre></details>`)
        .join("")}
      <button class="btn-link" data-peer-convs="${escapeHtml(p.id)}" type="button">Traer conversaciones de ${escapeHtml(p.name)}</button>
      ${
        r.convs
          ? r.convs
              .slice(0, 15)
              .map((c) => `<div class="side-title-row"><span class="muted-xs">${escapeHtml(c.title || "Sin título")}</span><button class="btn-xs" data-peer-import="${escapeHtml(p.id)}" data-conv="${escapeHtml(c.id)}" type="button">Importar</button></div>`)
              .join("")
          : ""
      }
    </div>`;
}

async function loadPeer(id) {
  const r = (v040.remote[id] = v040.remote[id] || {});
  try {
    r.info = await invoke("link_call", { peerId: id, op: "info", payload: null });
    r.error = null;
  } catch (e) {
    r.error = String(e);
  }
  if (state.sideTab === "devices") renderLeftSidebar();
}

function bindPeerPanels(body) {
  body.querySelectorAll("[data-peer-proj]").forEach((s) =>
    s.addEventListener("change", () => {
      v040.remote[s.dataset.peerProj].project = s.value;
    })
  );
  body.querySelectorAll("[data-peer-send]").forEach((b) =>
    b.addEventListener("click", async () => {
      const id = b.dataset.peerSend;
      const r = v040.remote[id];
      const prompt = body.querySelector(`[data-peer-prompt="${CSS.escape(id)}"]`)?.value.trim();
      if (!prompt) return;
      try {
        const t = await invoke("link_call", {
          peerId: id,
          op: b.dataset.op,
          payload: { prompt, project: r.project || null },
        });
        const task = { id: t.id, prompt, status: "running", output: "", open: true, from: 0 };
        r.tasks = [task, ...(r.tasks || [])];
        renderLeftSidebar();
        pollPeerTask(id, task);
      } catch (e) {
        showToast(String(e), true);
      }
    })
  );
  body.querySelectorAll("[data-peer-convs]").forEach((b) =>
    b.addEventListener("click", async () => {
      const id = b.dataset.peerConvs;
      try {
        v040.remote[id].convs = await invoke("link_call", { peerId: id, op: "conversations", payload: null });
      } catch (e) {
        showToast(String(e), true);
      }
      renderLeftSidebar();
    })
  );
  body.querySelectorAll("[data-peer-import]").forEach((b) =>
    b.addEventListener("click", async () => {
      try {
        await invoke("link_import_conversation", { peerId: b.dataset.peerImport, conversationId: b.dataset.conv });
        showToast("Conversación importada en Chats");
        state.savedConversations = await invoke("list_conversations", { projectPath: null }).catch(() => state.savedConversations);
        if (state.sideTab === "home") renderLeftSidebar();
      } catch (e) {
        showToast(String(e), true);
      }
    })
  );
}

async function pollPeerTask(peerId, task) {
  while (task.status === "running") {
    await new Promise((res) => setTimeout(res, 900));
    try {
      const r = await invoke("link_call", { peerId, op: "task", payload: { id: task.id, from: task.from } });
      if (r.output) {
        task.output += r.output;
        task.from += new TextEncoder().encode(r.output).length;
      }
      task.status = r.task.status;
    } catch (e) {
      task.status = "error";
      task.output += `\n${e}`;
    }
    if (state.sideTab === "devices") renderLeftSidebar();
  }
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
  if (listen) {
    await listen("link://event", (ev) => {
      const { kind, payload } = ev.payload || {};
      if (kind === "paired") showToast(`Enlazado: ${payload?.name || "equipo"}`);
      if (kind === "mode") {
        v040.mode = payload?.mode || v040.mode;
        renderAccessModePill();
        showToast(`Modo cambiado desde otro equipo: ${v040.mode}`);
      }
      refreshLink();
    });
    await listen("link://task", (ev) => {
      const t = ev.payload?.task;
      if (t && !ev.payload.chunk && t.status === "running") {
        addWorkLog({ ts: nowTime(), level: "info", source: "remoto", message: `${t.origin || "Equipo"} → ${t.prompt.slice(0, 80)}` });
      }
    });
  }
  refreshLink();
  // Mantiene fresca la lista de equipos vistos en la red mientras el panel está abierto.
  v040.linkTimer = setInterval(() => {
    if (state.sideTab === "devices" && !document.activeElement?.closest?.("#left-body")) refreshLink();
  }, 6000);
}
