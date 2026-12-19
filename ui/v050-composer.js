// OrchestaDex 0.5.0 — campo de mensaje: menú «+», pegar imágenes (⌘V),
// arrastrar y soltar, y capturas de pantalla. Reutiliza el estado de adjuntos de v042.js.

const V050_MAX_DROP_BYTES = 20 * 1024 * 1024;

function v050BlobToBase64(blob) {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onerror = () => reject(r.error);
    r.onload = () => resolve(String(r.result).split(",")[1] || "");
    r.readAsDataURL(blob);
  });
}

function v050ExtFromMime(mime) {
  return { "image/png": "png", "image/jpeg": "jpg", "image/webp": "webp", "image/gif": "gif" }[mime] || "png";
}

/** Adjunta un File/Blob (pegado o arrastrado) a través del backend, que valida y limita. */
async function v050AttachBlob(blob, fallbackName) {
  const name = blob.name || fallbackName;
  if (blob.size > V050_MAX_DROP_BYTES) {
    showToast(`«${name}»: ${t("attach.toolarge")}`, true);
    return;
  }
  try {
    const b64 = await v050BlobToBase64(blob);
    const outcome = await invoke("attach_bytes", { name, b64 });
    v042AddOutcome(outcome);
    v042RenderAttachments();
  } catch (err) {
    showToast(String(err), true);
  }
}

function v050PastedName(mime) {
  return `imagen-${new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19)}.${v050ExtFromMime(mime)}`;
}

async function v050Screenshot(mode) {
  try {
    const outcome = await invoke("capture_screenshot", { mode });
    if (!outcome) return; // cancelada
    v042AddOutcome(outcome);
    v042RenderAttachments();
    document.getElementById("chat-input")?.focus();
  } catch (err) {
    showToast(String(err), true);
  }
}

async function v050PasteFromClipboard() {
  try {
    const items = await navigator.clipboard.read();
    for (const item of items) {
      const type = item.types.find((x) => x.startsWith("image/"));
      if (type) {
        const blob = await item.getType(type);
        await v050AttachBlob(new File([blob], v050PastedName(type), { type }), v050PastedName(type));
        return;
      }
    }
    showToast(t("attach.paste.empty"));
  } catch {
    showToast(t("attach.paste.empty"));
  }
}

// ───────────────────────── Menú «+» ─────────────────────────

let v050MenuEl = null;

function v050CloseMenu() {
  v050MenuEl?.remove();
  v050MenuEl = null;
  document.removeEventListener("mousedown", v050OutsideClose, true);
  document.removeEventListener("keydown", v050EscClose, true);
}
function v050OutsideClose(e) {
  if (v050MenuEl && !v050MenuEl.contains(e.target) && !e.target.closest("#btn-attach")) v050CloseMenu();
}
function v050EscClose(e) {
  if (e.key === "Escape") v050CloseMenu();
}

function v050MenuItems() {
  const I = window.OdxIcons.icon;
  return [
    { id: "file", ico: "paperclip", label: t("attach.file"), run: () => v042PickAttachments() },
    { id: "shot-region", ico: "camera", label: t("attach.shot.region"), run: () => v050Screenshot("region") },
    { id: "shot-window", ico: "camera", label: t("attach.shot.window"), run: () => v050Screenshot("window") },
    { id: "shot-full", ico: "camera", label: t("attach.shot.full"), run: () => v050Screenshot("full") },
    { id: "paste", ico: "clipboard", label: t("attach.paste"), run: () => v050PasteFromClipboard() },
    {
      id: "project",
      ico: "folder",
      label: t("attach.project"),
      run: () => {
        if (!state.workspaceRoot) return showToast(t("attach.noproject"));
        v042PickAttachments(state.workspaceRoot);
      },
    },
  ].map((it) => ({ ...it, html: I(it.ico, 15) }));
}

function v050OpenMenu(anchor) {
  if (v050MenuEl) return v050CloseMenu();
  const menu = document.createElement("div");
  menu.className = "plus-menu glass";
  menu.setAttribute("role", "menu");
  const items = v050MenuItems();
  menu.innerHTML = items
    .map(
      (it) => `<button class="plus-item" role="menuitem" type="button" data-plus="${it.id}">${it.html}<span>${escapeHtml(it.label)}</span></button>`
    )
    .join("");
  document.body.appendChild(menu);
  const r = anchor.getBoundingClientRect();
  menu.style.left = `${Math.max(8, r.left)}px`;
  menu.style.bottom = `${window.innerHeight - r.top + 8}px`;
  menu.querySelectorAll("[data-plus]").forEach((b) =>
    b.addEventListener("click", () => {
      const it = items.find((x) => x.id === b.dataset.plus);
      v050CloseMenu();
      it?.run();
    })
  );
  v050MenuEl = menu;
  document.addEventListener("mousedown", v050OutsideClose, true);
  document.addEventListener("keydown", v050EscClose, true);
}

// ───────────────────────── Pegar y soltar ─────────────────────────

function v050OnPaste(e) {
  const files = [...(e.clipboardData?.files || [])].filter((f) => f.type.startsWith("image/"));
  if (!files.length) return; // texto normal: no se toca
  e.preventDefault();
  files.forEach((f) => v050AttachBlob(f, v050PastedName(f.type)));
}

function v050HasFiles(e) {
  return [...(e.dataTransfer?.types || [])].includes("Files");
}

function v050InitDrop() {
  const zone = document.getElementById("panel-center");
  if (!zone) return;
  let depth = 0;
  const on = (v) => zone.classList.toggle("drop-active", v);
  zone.addEventListener("dragenter", (e) => { if (v050HasFiles(e)) { depth++; on(true); } });
  zone.addEventListener("dragover", (e) => { if (v050HasFiles(e)) e.preventDefault(); });
  zone.addEventListener("dragleave", () => { depth = Math.max(0, depth - 1); if (!depth) on(false); });
  zone.addEventListener("drop", (e) => {
    if (!v050HasFiles(e)) return;
    e.preventDefault();
    depth = 0;
    on(false);
    [...e.dataTransfer.files].forEach((f) => v050AttachBlob(f, f.name || v050PastedName(f.type)));
  });
  zone.setAttribute("data-drop-label", t("attach.drop"));
  document.addEventListener("odx-language", () => zone.setAttribute("data-drop-label", t("attach.drop")));
}

function v050ComposerInit() {
  // Sustituye el clic directo del botón «+» (v042) por el menú.
  const old = document.getElementById("btn-attach");
  if (old) {
    const btn = old.cloneNode(false);
    btn.innerHTML = window.OdxIcons.icon("plus", 16);
    btn.title = t("attach.add.tip");
    btn.dataset.i18nTitle = "attach.add.tip";
    old.replaceWith(btn);
    btn.addEventListener("click", () => v050OpenMenu(btn));
  }
  document.getElementById("chat-input")?.addEventListener("paste", v050OnPaste);
  v050InitDrop();
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", v050ComposerInit);
} else {
  v050ComposerInit();
}
