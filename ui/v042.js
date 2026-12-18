// OrchestaDex 0.4.2: Ajustes (mantener el equipo despierto, perfil de
// usuario y cuentas de otras IAs) y archivos adjuntos en el chat.
// Se carga después de app.js y v040.js y usa su estado global.

const v042 = {
  extras: null,
  kindFilter: "todas",
  pending: [], // adjuntos del próximo mensaje
  previews: {}, // id -> data URL de imágenes
  busy: false,
};

const V042_KIND_LABELS = {
  chat: "Chat",
  agente: "Agente",
  presentaciones: "Presentaciones",
  video: "Vídeo",
  imagen: "Imagen",
  audio: "Audio",
};

const V042_AREAS = [
  "Desarrollo web",
  "Desarrollo móvil",
  "Backend y APIs",
  "Ciencia de datos e IA",
  "DevOps e infraestructura",
  "Ciberseguridad",
  "Videojuegos",
  "Diseño UX/UI",
  "Marketing y contenido",
  "Producción de vídeo",
  "Educación",
  "Investigación académica",
  "Negocios y finanzas",
  "Legal",
  "Salud",
];

// ───────────────────────── Estado ─────────────────────────

async function refreshExtras() {
  try {
    v042.extras = await invoke("extras_state");
  } catch (e) {
    console.warn("extras_state", e);
    return;
  }
  if (typeof renderModelSelects === "function") renderModelSelects();
  if (state.sideTab === "settings") renderLeftSidebar();
}

/** Modelos de las IAs de chat conectadas (para los selectores). */
function v042CompatModels() {
  const list = [];
  for (const a of v042.extras?.accounts || []) {
    if (!a.connected || a.kind !== "chat") continue;
    for (const model of a.models || []) {
      list.push({
        id: `compat:${a.id}:${model}`,
        label: `${model} (${a.name})`,
        provider: "compat",
        model,
        endpoint: a.id,
      });
    }
  }
  return list;
}

// ───────────────────────── Panel de Ajustes ─────────────────────────

function settingsAccountCard(a) {
  const isChat = a.kind === "chat";
  const kindChip = `<span class="chip chip--muted chip--xs">${escapeHtml(V042_KIND_LABELS[a.kind] || a.kind)}</span>`;
  const head = `
    <div class="acct-row">
      <span class="dot ${a.connected ? "dot--ok" : "dot--off"}"></span>
      <div class="acct-text">
        <strong>${escapeHtml(a.name)} ${kindChip}</strong>
        <span class="muted-xs">${escapeHtml(a.description)}</span>
      </div>
    </div>`;
  let body = "";
  if (a.connected) {
    body = `
      ${
        isChat
          ? `<div class="field-stack">
               <label>Modelos (separados por coma)</label>
               <input class="input input--sm" data-x-models="${escapeHtml(a.id)}" value="${escapeHtml((a.models || []).join(", "))}" />
             </div>
             ${a.custom ? `<span class="muted-xs mono-xs">${escapeHtml(a.base_url)}</span>` : ""}
             <span class="muted-xs">${a.has_key ? "Clave guardada en el llavero del sistema." : "Sin clave (solo si el servidor no la pide)."}</span>`
          : `<span class="muted-xs">${a.has_key ? "Cuenta conectada con clave de API." : "Cuenta enlazada (sin clave): se abre en el navegador."}</span>`
      }
      <div class="row-gap x-actions">
        ${isChat ? `<button class="btn-primary-sm" data-x-save="${escapeHtml(a.id)}" type="button">Guardar</button>` : ""}
        ${a.web_url ? `<button class="btn-ghost" data-x-open="${escapeHtml(a.id)}" type="button">Abrir</button>` : ""}
        ${!isChat ? `<button class="btn-ghost" data-x-prompt="${escapeHtml(a.id)}" type="button" title="Pide a tu IA un prompt listo para pegar en ${escapeHtml(a.name)}">Preparar prompt</button>` : ""}
        <button class="btn-link" data-x-remove="${escapeHtml(a.id)}" type="button">Quitar</button>
      </div>`;
  } else {
    body = `
      <div class="row-gap">
        <input class="input input--sm" type="password" data-x-key="${escapeHtml(a.id)}" placeholder="${isChat ? "API Key" : "API Key (opcional)"}" autocomplete="off" />
        <button class="btn-primary-sm" data-x-connect="${escapeHtml(a.id)}" type="button">Conectar</button>
      </div>
      <div class="row-gap">
        ${a.key_url ? `<button class="btn-link" data-x-url="${escapeHtml(a.key_url)}" type="button">Obtener clave</button>` : ""}
        ${a.web_url ? `<button class="btn-link" data-x-url="${escapeHtml(a.web_url)}" type="button">Abrir web</button>` : ""}
      </div>`;
  }
  return `<div class="acct x-acct" data-x-card="${escapeHtml(a.id)}">${head}${body}</div>`;
}

function renderSettingsSide(body) {
  const x = v042.extras;
  if (!x) {
    body.innerHTML = `<div class="muted-xs" style="padding:12px">Cargando ajustes…</div>`;
    refreshExtras();
    return;
  }
  const p = x.profile || {};
  const osName = x.os === "macos" ? "el Mac" : x.os === "windows" ? "el PC" : "el equipo";
  const levels = [
    ["", "Sin indicar"],
    ["principiante", "Principiante"],
    ["intermedio", "Intermedio"],
    ["avanzado", "Avanzado"],
    ["experto", "Experto"],
  ];
  const kinds = ["todas", "chat", "agente", "presentaciones", "video", "imagen", "audio"];
  const accounts = (x.accounts || []).filter((a) => v042.kindFilter === "todas" || a.kind === v042.kindFilter);
  const connectedCount = (x.accounts || []).filter((a) => a.connected).length;

  body.innerHTML = `
    <div class="side-title-row"><span class="side-label">Ajustes</span></div>

    <div class="side-card x-section">
      <span class="x-section-title">Energía</span>
      <label class="check-row">
        <input id="x-awake" type="checkbox" ${x.keep_awake ? "checked" : ""} ${x.keep_awake_supported ? "" : "disabled"} />
        <span><strong>No dejar que ${osName} entre en reposo</strong></span>
      </label>
      <span class="muted-xs">${
        x.keep_awake_active
          ? `Activo: ${osName} no se suspenderá mientras OrchestaDex esté abierto. Al cerrar la app vuelve a su comportamiento normal.`
          : "Útil para tareas largas de las IAs, builds o equipos enlazados. Solo actúa mientras OrchestaDex está abierto."
      }</span>
    </div>

    <div class="side-card x-section">
      <div class="side-title-row">
        <span class="x-section-title">Perfil de usuario</span>
        <label class="ctx-toggle" title="Si está activo, las IAs reciben tu perfil para adaptar sus respuestas">
          <input id="x-p-enabled" type="checkbox" ${p.enabled !== false ? "checked" : ""} /><span>Usar</span>
        </label>
      </div>
      <span class="muted-xs">Las IAs adaptan ejemplos, vocabulario y nivel de detalle a tu área.</span>
      <div class="field-stack"><label for="x-p-name">Nombre</label>
        <input id="x-p-name" class="input input--sm" value="${escapeHtml(p.name || "")}" placeholder="Cómo quieres que te llamen" /></div>
      <div class="field-stack"><label for="x-p-area">Área a la que te dedicas</label>
        <input id="x-p-area" class="input input--sm" list="x-areas" value="${escapeHtml(p.area || "")}" placeholder="Ej. Ciencia de datos e IA" />
        <datalist id="x-areas">${V042_AREAS.map((a) => `<option value="${escapeHtml(a)}"></option>`).join("")}</datalist></div>
      <div class="field-stack"><label for="x-p-role">Rol</label>
        <input id="x-p-role" class="input input--sm" value="${escapeHtml(p.role || "")}" placeholder="Ej. Backend senior, estudiante, freelance" /></div>
      <div class="field-stack"><label for="x-p-level">Nivel</label>
        <select id="x-p-level" class="model-select select-full">${levels
          .map(([v, l]) => `<option value="${v}" ${(p.level || "") === v ? "selected" : ""}>${l}</option>`)
          .join("")}</select></div>
      <div class="field-stack"><label for="x-p-lang">Idioma de las respuestas</label>
        <input id="x-p-lang" class="input input--sm" value="${escapeHtml(p.language || "")}" placeholder="Ej. Español" /></div>
      <div class="field-stack"><label for="x-p-stack">Herramientas habituales</label>
        <input id="x-p-stack" class="input input--sm" value="${escapeHtml(p.stack || "")}" placeholder="Ej. Python, Figma, Premiere, React" /></div>
      <div class="field-stack"><label for="x-p-about">Sobre tu trabajo</label>
        <textarea id="x-p-about" class="textarea-sm" placeholder="Qué haces, qué esperas de la IA, cómo prefieres las respuestas…">${escapeHtml(p.about || "")}</textarea></div>
      <div class="row-gap x-actions">
        <button id="x-p-save" class="btn-primary-sm" type="button">Guardar perfil</button>
        <button id="x-p-import" class="btn-ghost" type="button" title="Archivo .json, .md o .txt con líneas «Área: …»">Cargar perfil</button>
        <button id="x-p-export" class="btn-link" type="button">Exportar</button>
      </div>
    </div>

    <div class="side-card x-section">
      <span class="x-section-title">Otras IAs · ${connectedCount} conectadas</span>
      <span class="muted-xs">Las de chat aparecen en el selector de modelos. Las de vídeo, presentaciones o imagen se abren en su web y OrchestaDex te prepara el prompt.</span>
      <div class="x-kinds">${kinds
        .map(
          (k) =>
            `<button class="preset-pill ${v042.kindFilter === k ? "active" : ""}" data-x-kind="${k}" type="button">${
              k === "todas" ? "Todas" : escapeHtml(V042_KIND_LABELS[k])
            }</button>`
        )
        .join("")}</div>
      ${accounts.map(settingsAccountCard).join("")}
    </div>

    <div class="side-card x-section">
      <span class="x-section-title">Añadir otra IA (compatible con OpenAI)</span>
      <span class="muted-xs">LM Studio remoto, Together, Fireworks, Azure, tu propio servidor…</span>
      <input id="x-c-name" class="input input--sm" placeholder="Nombre (ej. Mi servidor)" />
      <input id="x-c-url" class="input input--sm" placeholder="URL base (https://…/v1)" />
      <input id="x-c-key" class="input input--sm" type="password" placeholder="API Key (opcional)" autocomplete="off" />
      <input id="x-c-models" class="input input--sm" placeholder="Modelos, separados por coma" />
      <button id="x-c-add" class="btn-primary-sm" type="button">Añadir</button>
    </div>
  `;
  bindSettingsSide(body);
}

function readProfileForm() {
  const v = (id) => document.getElementById(id)?.value?.trim() || "";
  return {
    name: v("x-p-name"),
    area: v("x-p-area"),
    role: v("x-p-role"),
    level: v("x-p-level"),
    language: v("x-p-lang"),
    stack: v("x-p-stack"),
    about: v("x-p-about"),
    enabled: Boolean(document.getElementById("x-p-enabled")?.checked),
  };
}

const splitModels = (s) =>
  String(s || "")
    .split(",")
    .map((m) => m.trim())
    .filter(Boolean);

async function v042Run(fn, okMsg) {
  try {
    const res = await fn();
    if (res && res.accounts) v042.extras = res;
    if (okMsg) showToast(okMsg);
    if (typeof renderModelSelects === "function") renderModelSelects();
    if (state.sideTab === "settings") renderLeftSidebar();
    return res;
  } catch (e) {
    showToast(String(e), true);
    return null;
  }
}

function bindSettingsSide(body) {
  const acc = (id) => v042.extras?.accounts?.find((a) => a.id === id);

  body.querySelector("#x-awake")?.addEventListener("change", (e) =>
    v042Run(
      () => invoke("set_keep_awake", { enabled: e.target.checked }),
      e.target.checked ? "El equipo no entrará en reposo mientras OrchestaDex esté abierto" : "Reposo normal restaurado"
    )
  );

  body.querySelector("#x-p-save")?.addEventListener("click", () =>
    v042Run(() => invoke("save_profile", { profile: readProfileForm() }), "Perfil guardado")
  );
  body.querySelector("#x-p-enabled")?.addEventListener("change", () =>
    v042Run(() => invoke("save_profile", { profile: readProfileForm() }))
  );
  body.querySelector("#x-p-import")?.addEventListener("click", async () => {
    const res = await v042Run(() => invoke("import_profile"));
    if (res) showToast("Perfil cargado");
  });
  body.querySelector("#x-p-export")?.addEventListener("click", async () => {
    try {
      const path = await invoke("export_profile");
      if (path) showToast(`Perfil exportado: ${path}`);
    } catch (e) {
      showToast(String(e), true);
    }
  });

  body.querySelectorAll("[data-x-kind]").forEach((b) =>
    b.addEventListener("click", () => {
      v042.kindFilter = b.dataset.xKind;
      renderLeftSidebar();
    })
  );

  body.querySelectorAll("[data-x-connect]").forEach((b) =>
    b.addEventListener("click", () => {
      const a = acc(b.dataset.xConnect);
      const key = body.querySelector(`[data-x-key="${CSS.escape(a.id)}"]`)?.value || "";
      if (a.kind === "chat" && !key.trim()) {
        showToast(`Pega la API Key de ${a.name}`, true);
        return;
      }
      v042Run(
        () => invoke("connect_extra_account", { id: a.id, name: a.name, apiKey: key, baseUrl: null, models: a.models }),
        `${a.name} conectado`
      );
    })
  );

  body.querySelectorAll("[data-x-save]").forEach((b) =>
    b.addEventListener("click", () => {
      const a = acc(b.dataset.xSave);
      const models = splitModels(body.querySelector(`[data-x-models="${CSS.escape(a.id)}"]`)?.value);
      if (!models.length) {
        showToast("Indica al menos un modelo", true);
        return;
      }
      v042Run(
        () =>
          invoke("connect_extra_account", {
            id: a.id,
            name: a.name,
            apiKey: null,
            baseUrl: a.custom ? a.base_url : null,
            models,
          }),
        "Modelos guardados"
      );
    })
  );

  body.querySelectorAll("[data-x-remove]").forEach((b) =>
    b.addEventListener("click", async () => {
      const a = acc(b.dataset.xRemove);
      const ok = await confirmModal("Quitar cuenta", `¿Quitar ${a.name}? Se borrará su clave del llavero.`, "Quitar");
      if (ok) v042Run(() => invoke("disconnect_extra_account", { id: a.id }), `${a.name} desconectado`);
    })
  );

  body.querySelectorAll("[data-x-open]").forEach((b) =>
    b.addEventListener("click", () => invoke("open_external_url", { url: acc(b.dataset.xOpen).web_url }).catch((e) => showToast(String(e), true)))
  );
  body.querySelectorAll("[data-x-url]").forEach((b) =>
    b.addEventListener("click", () => invoke("open_external_url", { url: b.dataset.xUrl }).catch((e) => showToast(String(e), true)))
  );

  body.querySelectorAll("[data-x-prompt]").forEach((b) =>
    b.addEventListener("click", () => {
      const a = acc(b.dataset.xPrompt);
      const what = V042_KIND_LABELS[a.kind]?.toLowerCase() || a.kind;
      const inp = document.getElementById("chat-input");
      if (!inp) return;
      inp.value = `Escribe un prompt listo para pegar en ${a.name} (${what}). Debe ser concreto: objetivo, público, estilo, duración o número de diapositivas y formato de salida. El tema es: `;
      inp.dispatchEvent(new Event("input"));
      inp.focus();
      inp.setSelectionRange(inp.value.length, inp.value.length);
      showToast(`Completa el tema y envía. Luego copia la respuesta y pulsa «Abrir» en ${a.name}.`);
    })
  );

  body.querySelector("#x-c-add")?.addEventListener("click", () => {
    const v = (id) => document.getElementById(id)?.value?.trim() || "";
    const models = splitModels(v("x-c-models"));
    if (!v("x-c-name") || !v("x-c-url") || !models.length) {
      showToast("Completa nombre, URL y al menos un modelo", true);
      return;
    }
    v042Run(
      () =>
        invoke("connect_extra_account", {
          id: null,
          name: v("x-c-name"),
          apiKey: v("x-c-key"),
          baseUrl: v("x-c-url"),
          models,
        }),
      `${v("x-c-name")} añadida`
    );
  });
}

// ───────────────────────── Adjuntos ─────────────────────────

const V042_IMAGE_EXT = /\.(png|jpe?g|gif|webp)$/i;

function fmtSize(n) {
  if (!n) return "";
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${Math.round(n / 1024)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

function attachmentLabel(a) {
  if (a.kind === "image") return "Imagen";
  if (/\.pdf$/i.test(a.name)) return a.pages ? `PDF → MD · ${a.pages} pág.` : "PDF → MD";
  return "Texto";
}

async function ensurePreview(a) {
  if (a.kind !== "image" || v042.previews[a.id]) return;
  try {
    v042.previews[a.id] = await invoke("attachment_preview", { attachment: a });
    document.querySelectorAll(`[data-att-thumb="${CSS.escape(a.id)}"]`).forEach((img) => {
      img.src = v042.previews[a.id];
      img.classList.remove("hidden");
      img.parentElement?.querySelector(".att-ico")?.remove();
    });
  } catch {
    // la imagen ya no existe: se queda el icono
  }
}

/** Chips de adjuntos. `removable` para los del mensaje que se está escribiendo. */
function v042AttachmentChipsHtml(atts, removable = false) {
  if (!atts?.length) return "";
  return `<div class="att-chips">${atts
    .map((a) => {
      const thumb =
        a.kind === "image"
          ? `<img class="att-thumb ${v042.previews[a.id] ? "" : "hidden"}" data-att-thumb="${escapeHtml(a.id)}" src="${v042.previews[a.id] || ""}" alt="" />`
          : "";
      const icon = a.kind === "image" ? (v042.previews[a.id] ? "" : "🖼") : /\.pdf$/i.test(a.name) ? "📕" : "📄";
      return `
        <div class="att-chip" title="${escapeHtml(a.note || a.name)}">
          ${thumb}${icon ? `<span class="att-ico">${icon}</span>` : ""}
          <button class="att-name" data-att-open="${escapeHtml(a.id)}" type="button">${escapeHtml(a.name)}</button>
          <span class="att-meta">${escapeHtml(attachmentLabel(a))}${a.size ? ` · ${fmtSize(a.size)}` : ""}${a.note ? " · ⚠" : ""}</span>
          ${removable ? `<button class="att-x" data-att-remove="${escapeHtml(a.id)}" type="button" title="Quitar">×</button>` : ""}
        </div>`;
    })
    .join("")}</div>`;
}

function findAttachment(id) {
  const p = v042.pending.find((a) => a.id === id);
  if (p) return p;
  for (const m of state.messages || []) {
    const a = (m.attachments || []).find((x) => x.id === id);
    if (a) return a;
  }
  return null;
}

async function openAttachment(id) {
  const a = findAttachment(id);
  if (!a) return;
  if (a.kind === "image") {
    await ensurePreview(a);
    const src = v042.previews[a.id];
    if (!src) {
      showToast("La imagen ya no está disponible", true);
      return;
    }
    const backdrop = document.getElementById("modal-backdrop");
    const dialog = document.getElementById("modal-dialog");
    dialog.innerHTML = `
      <div class="modal-head"><strong>${escapeHtml(a.name)}</strong></div>
      <div class="modal-body att-preview"><img src="${src}" alt="" /></div>
      <div class="modal-foot"><button id="att-close" class="btn" type="button">Cerrar</button></div>`;
    backdrop.classList.remove("hidden");
    document.getElementById("att-close").onclick = () => backdrop.classList.add("hidden");
    return;
  }
  try {
    const md = await invoke("attachment_markdown", { attachment: a });
    const name = a.name.replace(/\.[^.]+$/, "") + ".md";
    openGeneratedArtifactInEditor({ name, lang: "md", content: md });
  } catch (e) {
    showToast(String(e), true);
  }
}

function renderAttachBar() {
  const list = document.getElementById("attach-list");
  if (!list) return;
  list.innerHTML = v042AttachmentChipsHtml(v042.pending, true);
  list.classList.toggle("hidden", !v042.pending.length);
  v042.pending.forEach(ensurePreview);
}

function addPending(atts = [], errors = []) {
  for (const a of atts) v042.pending.push(a);
  renderAttachBar();
  for (const a of atts) if (a.note) showToast(`${a.name}: ${a.note}`);
  if (errors.length) showToast(errors.join("\n"), true);
  if (atts.length) {
    const docs = atts.filter((a) => a.kind === "document" && /\.pdf$/i.test(a.name)).length;
    if (docs) showToast(`${docs} PDF convertido${docs > 1 ? "s" : ""} a Markdown`);
  }
}

async function pickAttachments(kind) {
  closeAttachMenu();
  if (v042.busy) return;
  v042.busy = true;
  setAttachBusy(true);
  try {
    const res = await invoke("attachments_pick", { kind });
    addPending(res.attachments, res.errors);
  } catch (e) {
    showToast(String(e), true);
  } finally {
    v042.busy = false;
    setAttachBusy(false);
  }
}

function setAttachBusy(on) {
  const btn = document.getElementById("btn-attach");
  if (!btn) return;
  btn.classList.toggle("is-busy", on);
  btn.disabled = on;
  const hint = document.getElementById("chat-status-hint");
  if (hint && on) hint.textContent = "Preparando adjuntos…";
  if (hint && !on && hint.textContent === "Preparando adjuntos…") hint.textContent = "Listo";
}

function closeAttachMenu() {
  document.getElementById("attach-menu")?.classList.add("hidden");
}

function toggleAttachMenu() {
  const menu = document.getElementById("attach-menu");
  if (!menu) return;
  menu.classList.toggle("hidden");
}

function blobToDataUrl(blob) {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(r.result);
    r.onerror = () => reject(r.error);
    r.readAsDataURL(blob);
  });
}

async function attachFiles(files) {
  const ok = [];
  const errors = [];
  setAttachBusy(true);
  for (const f of files) {
    try {
      const name = f.name && f.name !== "image.png" ? f.name : `captura-${Date.now()}.${(f.type.split("/")[1] || "png").replace("jpeg", "jpg")}`;
      const data = await blobToDataUrl(f);
      ok.push(await invoke("attachment_from_bytes", { name, dataBase64: data }));
    } catch (e) {
      errors.push(String(e));
    }
  }
  setAttachBusy(false);
  addPending(ok, errors);
}

/** La llama app.js al enviar: entrega los adjuntos y vacía la barra. */
function v042TakeAttachments() {
  const atts = v042.pending.slice();
  v042.pending = [];
  renderAttachBar();
  return atts;
}

function v042BindMessageAttachments(box) {
  box?.querySelectorAll("[data-att-open]").forEach((b) => {
    if (b.closest("#attach-list")) return;
    b.addEventListener("click", () => openAttachment(b.dataset.attOpen));
  });
  for (const m of state.messages || []) (m.attachments || []).forEach(ensurePreview);
}

function bindAttachBar() {
  document.getElementById("btn-attach")?.addEventListener("click", (e) => {
    e.stopPropagation();
    toggleAttachMenu();
  });
  document.querySelectorAll("[data-attach-kind]").forEach((b) =>
    b.addEventListener("click", (e) => {
      e.stopPropagation();
      pickAttachments(b.dataset.attachKind || null);
    })
  );
  document.addEventListener("click", (e) => {
    if (!e.target.closest?.("#attach-menu")) closeAttachMenu();
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") closeAttachMenu();
  });

  const list = document.getElementById("attach-list");
  list?.addEventListener("click", (e) => {
    const rm = e.target.closest("[data-att-remove]");
    if (rm) {
      v042.pending = v042.pending.filter((a) => a.id !== rm.dataset.attRemove);
      renderAttachBar();
      return;
    }
    const open = e.target.closest("[data-att-open]");
    if (open) openAttachment(open.dataset.attOpen);
  });

  // Pegar imágenes (capturas) en el cuadro de texto.
  document.getElementById("chat-input")?.addEventListener("paste", (e) => {
    const files = [...(e.clipboardData?.files || [])].filter((f) => f.type.startsWith("image/") || V042_IMAGE_EXT.test(f.name));
    if (!files.length) return;
    e.preventDefault();
    attachFiles(files);
  });

  // Arrastrar archivos sobre la ventana (Tauri entrega las rutas).
  if (listen) {
    listen("tauri://drag-drop", async (ev) => {
      const paths = ev.payload?.paths || [];
      if (!paths.length || document.getElementById("panel-center")?.offsetParent === null) return;
      setAttachBusy(true);
      try {
        const res = await invoke("attachments_from_paths", { paths });
        addPending(res.attachments, res.errors);
      } catch (e) {
        showToast(String(e), true);
      } finally {
        setAttachBusy(false);
      }
    }).catch(() => {});
  }
}

// ───────────────────────── Inicio ─────────────────────────

async function v042Init() {
  bindAttachBar();
  renderAttachBar();
  document.getElementById("btn-header-settings")?.addEventListener("click", () => setSidebarTab("settings"));
  await refreshExtras();
}
