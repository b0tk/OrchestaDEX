// OrchestaDex 0.4.2: Ajustes (mantener despierto, perfil, conexiones a otras IAs)
// y archivos adjuntos en el chat (PDF → Markdown, Markdown, imágenes).
// Se carga después de app.js y usa su estado global (state, invoke, showToast…).

const v042 = {
  attachments: [], // { name, kind, mime, size, markdown, image_b64, pages, truncated }
  prefs: null,
  connectors: [],
};

// ───────────────────────── Adjuntos ─────────────────────────

function v042Core() {
  return window.OrchestaCore;
}

function v042FormatSize(bytes) {
  if (bytes >= 1048576) return `${(bytes / 1048576).toFixed(1)} MB`;
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

function v042RenderAttachments() {
  const row = document.getElementById("attach-chips");
  if (!row) return;
  row.innerHTML = v042.attachments
    .map((a, i) => {
      const icon = a.kind === "pdf" ? "📄" : a.kind === "image" ? "🖼" : "📝";
      const extra = a.kind === "pdf" && a.pages ? ` · ${a.pages} pág. → MD` : "";
      const cut = a.truncated ? " · recortado" : "";
      const thumb =
        a.kind === "image" && a.image_b64
          ? `<img class="attach-thumb" alt="" src="data:${escapeHtml(a.mime)};base64,${a.image_b64}" />`
          : `<span aria-hidden="true">${icon}</span>`;
      return `<span class="attach-chip" title="${escapeHtml(a.name)} · ${v042FormatSize(a.size)}${extra}${cut}">
        ${thumb}<span class="attach-name">${escapeHtml(a.name)}</span><span class="muted-xs">${escapeHtml(extra + cut)}</span>
        <button class="attach-x" data-attach-rm="${i}" type="button" title="Quitar" aria-label="Quitar ${escapeHtml(a.name)}">✕</button>
      </span>`;
    })
    .join("");
  row.querySelectorAll("[data-attach-rm]").forEach((btn) =>
    btn.addEventListener("click", () => {
      v042.attachments.splice(Number(btn.dataset.attachRm), 1);
      v042RenderAttachments();
    })
  );
}

/** Añade un resultado de adjunto (archivo, pegado, captura); muestra el error si lo hay. */
function v042AddOutcome(o) {
  if (o.error) {
    showToast(o.error, true);
    return false;
  }
  const a = o.attachment;
  const check = v042Core().canAddAttachment(v042.attachments, a);
  if (!check.ok) {
    showToast(check.reason, true);
    return false;
  }
  v042.attachments.push(a);
  if (a.truncated) {
    showToast(`«${a.name}» era muy largo: se enviará solo el inicio (≈120 000 caracteres).`);
  }
  return true;
}

async function v042PickAttachments(startDir) {
  try {
    const outcomes = await invoke("pick_attachments", {
      startDir: typeof startDir === "string" ? startDir : null,
    });
    for (const o of outcomes) v042AddOutcome(o);
    v042RenderAttachments();
  } catch (err) {
    showToast(String(err), true);
  }
}

/** Adjuntos listos para enviar. No toca el estado: `v042ClearAttachments` los limpia. */
function v042Collect() {
  const docs = v042.attachments
    .filter((a) => a.markdown != null)
    .map((a) => ({ name: a.name, markdown: a.markdown, pages: a.pages || null, truncated: !!a.truncated }));
  const images = v042.attachments
    .filter((a) => a.kind === "image")
    .map((a) => ({ name: a.name, mime: a.mime, data: a.image_b64 }));
  const meta = v042.attachments.map((a) => ({ name: a.name, kind: a.kind }));
  return { docs, images, meta, count: v042.attachments.length };
}

function v042ClearAttachments() {
  v042.attachments = [];
  v042RenderAttachments();
}

/** Chips de adjuntos dentro de la burbuja del usuario (solo nombres, nunca el contenido). */
function v042AttachmentBadges(m) {
  if (!Array.isArray(m.attachments) || !m.attachments.length) return "";
  const icon = (k) => (k === "pdf" ? "📄" : k === "image" ? "🖼" : "📝");
  return `<div class="bubble-attachments">${m.attachments
    .map((a) => `<span class="attach-chip attach-chip--sent">${icon(a.kind)} ${escapeHtml(a.name)}</span>`)
    .join("")}</div>`;
}

// ───────────────────────── Ajustes ─────────────────────────

async function v042LoadPrefs() {
  v042.prefs = await invoke("get_prefs");
  return v042.prefs;
}

async function openSettingsModal() {
  const backdrop = document.getElementById("modal-backdrop");
  const dialog = document.getElementById("modal-dialog");
  if (!backdrop || !dialog) return;
  try {
    await v042LoadPrefs();
    v042.connectors = await invoke("list_connectors");
  } catch (err) {
    showToast(String(err), true);
    return;
  }
  const p = v042.prefs;
  const awakeNote = p.keep_awake_supported
    ? "Evita que el Mac entre en reposo mientras OrchestaDex esté abierto (usa <code>caffeinate</code>). Se libera al desactivarlo o al cerrar la app."
    : "Disponible solo en macOS por ahora.";

  dialog.innerHTML = `
    <div class="modal-head">
      <strong>Ajustes</strong>
      <button id="set-close" class="icon-btn" type="button">✕</button>
    </div>
    <div class="modal-body settings-body">
      <section class="settings-sec">
        <h4>General</h4>
        <label class="settings-switch">
          <input id="set-awake" type="checkbox" ${p.keep_awake ? "checked" : ""} ${p.keep_awake_supported ? "" : "disabled"} />
          <span><strong>Mantener el equipo despierto</strong><br /><span class="muted-xs">${awakeNote}</span></span>
        </label>
        <div id="set-awake-state" class="muted-xs"></div>
        <label class="settings-switch">
          <input id="set-discord" type="checkbox" ${p.discord_presence ? "checked" : ""} />
          <span><strong>Discord Rich Presence</strong><br /><span class="muted-xs">Muestra en Discord que usas OrchestaDex. Solo texto genérico: nunca proyectos, rutas ni chats. Se omite si Discord no está abierto.</span></span>
        </label>
      </section>

      <section class="settings-sec">
        <h4>Perfil</h4>
        <p class="muted-xs">Se guarda solo en este equipo y se añade al contexto de la IA para adaptar sus respuestas.</p>
        <div class="field-stack"><label for="prof-name">Nombre</label>
          <input id="prof-name" class="ag-input settings-input" maxlength="80" value="${escapeHtml(p.profile.name)}" /></div>
        <div class="field-stack"><label for="prof-field">Área a la que te dedicas</label>
          <input id="prof-field" class="ag-input settings-input" maxlength="120" placeholder="Ej. desarrollo de videojuegos, derecho laboral, diseño…" value="${escapeHtml(p.profile.field)}" /></div>
        <div class="field-stack"><label for="prof-notes">Preferencias y contexto</label>
          <textarea id="prof-notes" class="textarea-sm" maxlength="800" placeholder="Idioma, nivel, estilo de respuesta…">${escapeHtml(p.profile.notes)}</textarea></div>
        <div><button id="prof-save" class="btn-primary-sm" type="button">Guardar perfil</button></div>
      </section>

      <section class="settings-sec">
        <h4>Conexiones a otras IAs</h4>
        <p class="muted-xs">Solo se ofrecen servicios con API oficial. La clave se guarda en el almacén seguro del sistema.</p>
        <div id="set-connectors"></div>
      </section>
    </div>
    <div class="modal-foot">
      <button id="set-done" class="btn" type="button">Cerrar</button>
    </div>
  `;
  backdrop.classList.remove("hidden");
  const close = () => backdrop.classList.add("hidden");
  document.getElementById("set-close")?.addEventListener("click", close);
  document.getElementById("set-done")?.addEventListener("click", close);

  const awakeBox = document.getElementById("set-awake");
  const awakeState = document.getElementById("set-awake-state");
  const paintAwake = (view) => {
    awakeState.textContent = view.keep_awake_active ? "● Activo ahora mismo" : "○ Inactivo";
  };
  paintAwake(p);
  awakeBox?.addEventListener("change", async () => {
    try {
      const view = await invoke("set_keep_awake", { enabled: awakeBox.checked });
      v042.prefs = view;
      paintAwake(view);
    } catch (err) {
      awakeBox.checked = !awakeBox.checked;
      showToast(String(err), true);
    }
  });

  const discordBox = document.getElementById("set-discord");
  discordBox?.addEventListener("change", async () => {
    try {
      v042.prefs = await invoke("set_discord_presence", { enabled: discordBox.checked });
    } catch (err) {
      discordBox.checked = !discordBox.checked;
      showToast(String(err), true);
    }
  });

  document.getElementById("prof-save")?.addEventListener("click", async () => {
    try {
      v042.prefs = await invoke("save_profile", {
        profile: {
          name: document.getElementById("prof-name").value,
          field: document.getElementById("prof-field").value,
          notes: document.getElementById("prof-notes").value,
        },
      });
      showToast("Perfil guardado");
    } catch (err) {
      showToast(String(err), true);
    }
  });

  v042RenderConnectors();
}

function v042RenderConnectors() {
  const host = document.getElementById("set-connectors");
  if (!host) return;
  host.innerHTML = v042.connectors
    .map(
      (c) => `
    <div class="connector-card" data-connector="${escapeHtml(c.id)}">
      <div class="connector-head">
        <strong>${escapeHtml(c.label)}</strong>
        <span class="chip ${c.connected ? "chip--ssh" : "chip--muted"}">${c.connected ? "Conectado" : "Sin conectar"}</span>
        <a class="muted-xs" href="#" data-open-doc="${escapeHtml(c.docs_url)}">Documentación</a>
      </div>
      <p class="muted-xs">${escapeHtml(c.description)}</p>
      <div class="connector-key">
        <input class="ag-input settings-input" type="password" autocomplete="off" spellcheck="false"
          placeholder="${c.connected ? "•••••••• (pega una nueva para reemplazar)" : "API key"}" data-key-input />
        <button class="btn-xs" data-key-save type="button">Guardar</button>
        ${c.connected ? `<button class="btn-xs" data-key-del type="button">Desconectar</button>` : ""}
      </div>
      <p class="muted-xs">${escapeHtml(c.key_help)}</p>
      ${
        c.connected
          ? `<div class="field-stack"><label>Enviar una tarea a ${escapeHtml(c.label)}</label>
             <textarea class="textarea-sm" data-task-input placeholder="Ej. Crea una presentación de 8 diapositivas sobre…"></textarea>
             <div><button class="btn-primary-sm" data-task-run type="button">Enviar tarea</button></div></div>`
          : ""
      }
    </div>`
    )
    .join("");

  host.querySelectorAll("[data-connector]").forEach((card) => {
    const id = card.dataset.connector;
    const refresh = async () => {
      v042.connectors = await invoke("list_connectors");
      v042RenderConnectors();
    };
    card.querySelector("[data-open-doc]")?.addEventListener("click", (e) => {
      e.preventDefault();
      invoke("open_external_url", { url: e.currentTarget.dataset.openDoc }).catch(() => {});
    });
    card.querySelector("[data-key-save]")?.addEventListener("click", async () => {
      const key = card.querySelector("[data-key-input]").value.trim();
      if (!key) return showToast("Pega primero la API key.", true);
      try {
        await invoke("save_connector_key", { id, key });
        showToast("Clave guardada en el almacén seguro");
        await refresh();
      } catch (err) {
        showToast(String(err), true);
      }
    });
    card.querySelector("[data-key-del]")?.addEventListener("click", async () => {
      try {
        await invoke("save_connector_key", { id, key: "" });
        showToast("Desconectado");
        await refresh();
      } catch (err) {
        showToast(String(err), true);
      }
    });
    card.querySelector("[data-task-run]")?.addEventListener("click", async (e) => {
      const btn = e.currentTarget;
      const prompt = card.querySelector("[data-task-input]").value;
      btn.disabled = true;
      try {
        const task = await invoke("connector_run", { id, prompt });
        showToast("Tarea enviada. Abriendo en el navegador…");
        await invoke("open_external_url", { url: task.task_url });
      } catch (err) {
        showToast(String(err), true);
      } finally {
        btn.disabled = false;
      }
    });
  });
}

// ───────────────────────── Arranque ─────────────────────────

function v042Init() {
  document.getElementById("btn-attach")?.addEventListener("click", v042PickAttachments);
  document.getElementById("btn-header-settings")?.addEventListener("click", openSettingsModal);
  v042RenderAttachments();
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", v042Init);
} else {
  v042Init();
}
