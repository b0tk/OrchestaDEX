// OrchestaDex 0.5.0 — Biblioteca (archivos adjuntos y bloques de código de tus chats)
// y buscador de conversaciones en la barra lateral. Todo se calcula en el equipo:
// lee las conversaciones guardadas con `load_conversation`, sin comandos nuevos.

const LIB_MAX_CONVS = 40;
const libState = { items: [], loaded: false, loading: false, filter: "all", project: "", query: "" };
const libCache = new Map(); // id@updated_at -> items[]

/** Extrae adjuntos y bloques de código de una conversación guardada. Pura y testeable. */
function libExtract(conv) {
  const out = [];
  const base = { convId: conv.id, title: conv.title, project: conv.project_path || "", at: conv.updated_at };
  for (const m of conv.messages || []) {
    if (Array.isArray(m.attachments)) {
      for (const a of m.attachments) out.push({ ...base, type: "file", name: a.name, kind: a.kind });
    }
    if (m.role === "assistant" && typeof m.content === "string") {
      const re = /```([\w+#.-]*)[^\n]*\n([\s\S]*?)```/g;
      let hit;
      while ((hit = re.exec(m.content))) {
        const code = hit[2].replace(/\s+$/, "");
        if (code.trim().length < 3) continue;
        out.push({ ...base, type: "code", lang: hit[1] || "text", code, name: code.split("\n")[0].slice(0, 60) });
      }
    }
  }
  return out;
}

async function libRefresh() {
  if (libState.loading) return;
  libState.loading = true;
  try {
    const list = (state.savedConversations || []).slice(0, LIB_MAX_CONVS);
    const all = [];
    for (const s of list) {
      const key = `${s.id}@${s.updated_at}`;
      if (!libCache.has(key)) {
        try {
          libCache.set(key, libExtract(await invoke("load_conversation", { id: s.id })));
        } catch {
          libCache.set(key, []);
        }
      }
      all.push(...libCache.get(key));
    }
    libState.items = all;
    libState.loaded = true;
  } finally {
    libState.loading = false;
  }
}

function libProjectName(p) {
  return p ? p.split(/[\\/]/).filter(Boolean).pop() || p : "";
}

function libVisible() {
  const q = libState.query.trim().toLowerCase();
  return libState.items.filter((it) => {
    if (libState.filter === "files" && it.type !== "file") return false;
    if (libState.filter === "code" && it.type !== "code") return false;
    if (libState.project && it.project !== libState.project) return false;
    if (q && !`${it.name} ${it.title} ${it.lang || ""}`.toLowerCase().includes(q)) return false;
    return true;
  });
}

function libRender(body) {
  const I = window.OdxIcons.icon;
  const projects = [...new Set(libState.items.map((i) => i.project).filter(Boolean))];
  const rows = libVisible();
  body.innerHTML = `
    <div class="side-title-row"><span class="side-label">${escapeHtml(t("lib.title"))}</span></div>
    <div class="lib-filters" role="tablist">
      ${[["all", "lib.all"], ["files", "lib.files"], ["code", "lib.code"]]
        .map(([k, key]) => `<button class="seg-btn${libState.filter === k ? " active" : ""}" data-lib-filter="${k}" type="button">${escapeHtml(t(key))}</button>`)
        .join("")}
    </div>
    <div class="side-search side-search--lib">${I("search", 14)}<input id="lib-search" class="side-search-input" type="text" value="${escapeHtml(libState.query)}" placeholder="${escapeHtml(t("lib.search"))}" /></div>
    ${projects.length > 1 ? `<select id="lib-project" class="model-select model-select--sm" style="width:100%"><option value="">${escapeHtml(t("lib.project.all"))}</option>${projects.map((p) => `<option value="${escapeHtml(p)}"${p === libState.project ? " selected" : ""}>${escapeHtml(libProjectName(p))}</option>`).join("")}</select>` : ""}
    <div id="lib-list" class="lib-list">
      ${libState.loading && !libState.loaded ? `<span class="muted-xs">${escapeHtml(t("lib.loading"))}</span>` : ""}
      ${libState.loaded && !rows.length ? `<span class="muted-xs">${escapeHtml(t("lib.empty"))}</span>` : ""}
      ${rows
        .slice(0, 200)
        .map(
          (it, i) => `
        <div class="lib-item" data-lib-i="${i}">
          <span class="lib-ico">${I(it.type === "code" ? "code" : it.kind === "image" ? "image" : "file", 15)}</span>
          <button class="lib-main" data-lib-open="${escapeHtml(it.convId)}" type="button" title="${escapeHtml(t("lib.open"))}">
            <span class="tree-name">${escapeHtml(it.name || "—")}</span>
            <span class="conv-meta">${escapeHtml(it.type === "code" ? it.lang : it.kind)} · ${escapeHtml(it.title)}</span>
          </button>
          ${it.type === "code" ? `<button class="conv-act-btn" data-lib-copy="${i}" title="${escapeHtml(t("lib.copy"))}" type="button">${I("copy", 13)}</button>` : ""}
        </div>`
        )
        .join("")}
    </div>`;
  body.querySelectorAll("[data-lib-filter]").forEach((b) => b.addEventListener("click", () => { libState.filter = b.dataset.libFilter; libRender(body); }));
  body.querySelector("#lib-project")?.addEventListener("change", (e) => { libState.project = e.target.value; libRender(body); });
  const search = body.querySelector("#lib-search");
  search?.addEventListener("input", (e) => {
    libState.query = e.target.value;
    const pos = e.target.selectionStart;
    libRender(body);
    const again = body.querySelector("#lib-search");
    again?.focus();
    again?.setSelectionRange(pos, pos);
  });
  body.querySelectorAll("[data-lib-open]").forEach((b) =>
    b.addEventListener("click", async () => {
      try { setSidebarTab("home"); await openSavedConversation(b.dataset.libOpen); } catch (err) { showToast(String(err), true); }
    })
  );
  body.querySelectorAll("[data-lib-copy]").forEach((b) =>
    b.addEventListener("click", async () => {
      const it = rows[Number(b.dataset.libCopy)];
      try { await navigator.clipboard.writeText(it.code); showToast(t("lib.copied")); } catch (err) { showToast(String(err), true); }
    })
  );
}

// ───────────────────────── Buscador de chats (pestaña Chats) ─────────────────────────

let sideQuery = "";
let libLastTab = "";

function sideApplyFilter(body) {
  const q = sideQuery.trim().toLowerCase();
  let shown = 0;
  body.querySelectorAll(".conv-row").forEach((row) => {
    const hit = !q || row.textContent.toLowerCase().includes(q);
    row.classList.toggle("hidden", !hit);
    if (hit) shown++;
  });
  let empty = body.querySelector("#side-search-empty");
  if (q && !shown) {
    if (!empty) {
      empty = document.createElement("span");
      empty.id = "side-search-empty";
      empty.className = "muted-xs";
      empty.style.padding = "4px 8px";
      body.querySelector(".side-search")?.after(empty);
    }
    empty.textContent = t("side.search.empty");
  } else empty?.remove();
}

function sideInjectSearch(body) {
  const I = window.OdxIcons.icon;
  const box = document.createElement("div");
  box.className = "side-search";
  box.innerHTML = `${I("search", 14)}<input id="side-search-input" class="side-search-input" type="text" value="${escapeHtml(sideQuery)}" placeholder="${escapeHtml(t("side.search"))}" autocomplete="off" />`;
  body.prepend(box);
  box.querySelector("input").addEventListener("input", (e) => { sideQuery = e.target.value; sideApplyFilter(body); });
  sideApplyFilter(body);
}

// Envuelve el render original: añade el buscador en «Chats» y gestiona la pestaña «Biblioteca».
function libInstallHook() {
  if (typeof renderLeftSidebar !== "function" || renderLeftSidebar.__odx) return;
  const original = renderLeftSidebar;
  const wrapped = function () {
    const body = document.getElementById("left-body");
    if (body && state.sideTab === "library") {
      libRender(body);
      if (libLastTab !== "library") {
        libRefresh().then(() => state.sideTab === "library" && libRender(body));
      }
      libLastTab = "library";
      return;
    }
    libLastTab = state.sideTab;
    const r = original.apply(this, arguments);
    if (body && state.sideTab === "home") sideInjectSearch(body);
    return r;
  };
  wrapped.__odx = true;
  renderLeftSidebar = wrapped;
}

// Cuando cambia el historial, la biblioteca se recalcula la próxima vez que se abra.
document.addEventListener("odx-language", () => { try { renderLeftSidebar(); } catch {} });

if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", libInstallHook);
else libInstallHook();

window.OdxLibrary = { extract: libExtract };
