// OrchestaDex 0.6.0: interfaz sobria al estilo de la app de escritorio de Claude.
// Solo reorganiza nodos existentes (los ids y sus listeners se conservan) y añade
// el saludo y el menú de usuario. Los estilos están en v060.css.

(function () {
  const $ = (id) => document.getElementById(id);
  const tr = (k, fallback) => {
    try {
      const v = typeof t === "function" ? t(k) : k;
      return v && v !== k ? v : fallback;
    } catch {
      return fallback;
    }
  };

  let profileName = "";

  /** Barra lateral a toda la altura: [sidebar | splitter | (cabecera + contenido)]. */
  function restructureShell() {
    const app = $("app");
    const header = app?.querySelector(".header");
    const shell = app?.querySelector(".ag-shell");
    const left = $("panel-left");
    const split = $("splitter-left");
    if (!app || !header || !shell || !left || app.classList.contains("odx60")) return;

    const col = document.createElement("div");
    col.className = "odx60-main";
    app.insertBefore(col, header);
    col.appendChild(header);
    col.appendChild(shell);
    app.insertBefore(left, col);
    if (split) app.insertBefore(split, col);
    app.classList.add("odx60");

    // Zona superior de la barra lateral: semáforos de macOS, marca y botón de ocultar.
    const top = document.createElement("div");
    top.className = "odx60-side-top";
    top.setAttribute("data-tauri-drag-region", "");
    top.innerHTML = `
      <div class="odx60-traffic" data-tauri-drag-region></div>
      <span class="odx60-brand" data-tauri-drag-region>
        <img class="odx60-brand-logo" src="./assets/logo.png" alt="" />
        <span>OrchestaDex</span>
      </span>
      <button id="btn-toggle-left-side" class="icon-btn odx60-side-toggle" type="button" title="Ocultar barra lateral (⌘B)">
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4"><rect x="1.5" y="2.5" width="13" height="11" rx="2"/><line x1="5.5" y1="2.5" x2="5.5" y2="13.5"/></svg>
      </button>`;
    left.insertBefore(top, left.firstChild);
    top.querySelector("#btn-toggle-left-side").addEventListener("click", () => $("btn-toggle-left")?.click());

    // Navegación vertical justo debajo de «Nueva conversación».
    const dock = left.querySelector(".side-dock");
    const newBtn = left.querySelector(".side-top-action");
    if (dock && newBtn) newBtn.after(dock);

    buildUserMenu(left);
  }

  /** Pie de la barra lateral con avatar; agrupa Ajustes, Cuentas y la versión. */
  function buildUserMenu(left) {
    const foot = document.createElement("div");
    foot.className = "odx60-user";
    foot.innerHTML = `
      <div id="odx60-menu" class="odx60-menu hidden" role="menu"></div>
      <button id="odx60-user-btn" class="odx60-user-btn" type="button" aria-haspopup="menu" aria-expanded="false">
        <span id="odx60-avatar" class="odx60-avatar">O</span>
        <span class="odx60-user-text">
          <span id="odx60-user-name" class="odx60-user-name">OrchestaDex</span>
          <span id="odx60-user-sub" class="odx60-user-sub"></span>
        </span>
        <svg class="odx60-chev" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="m7 15 5 5 5-5"/><path d="m7 9 5-5 5 5"/></svg>
      </button>`;
    left.appendChild(foot);

    const menu = foot.querySelector("#odx60-menu");
    for (const id of ["btn-header-settings", "btn-header-accounts", "btn-check-update"]) {
      const b = $(id);
      if (!b) continue;
      b.classList.add("odx60-menu-item");
      b.setAttribute("role", "menuitem");
      menu.appendChild(b);
    }

    const userBtn = foot.querySelector("#odx60-user-btn");
    const close = () => {
      menu.classList.add("hidden");
      userBtn.setAttribute("aria-expanded", "false");
    };
    userBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      const open = menu.classList.toggle("hidden") === false;
      userBtn.setAttribute("aria-expanded", String(open));
    });
    menu.addEventListener("click", () => setTimeout(close, 0));
    document.addEventListener("click", (e) => {
      if (!foot.contains(e.target)) close();
    });
    document.addEventListener("keydown", (e) => {
      if (e.key === "Escape") close();
    });

    // El subtítulo refleja la versión y las cuentas que ya pinta app.js en esos botones.
    const syncSub = () => {
      const ver = $("btn-check-update")?.textContent?.trim() || "";
      const acc = $("btn-header-accounts")?.textContent?.trim() || "";
      const sub = $("odx60-user-sub");
      if (sub) sub.textContent = [acc, ver].filter(Boolean).join(" · ");
    };
    const mo = new MutationObserver(syncSub);
    for (const id of ["btn-check-update", "btn-header-accounts"]) {
      const b = $(id);
      if (b) mo.observe(b, { childList: true, characterData: true, subtree: true });
    }
    syncSub();
  }

  function setUserName(name) {
    profileName = (name || "").trim();
    const shown = profileName || "OrchestaDex";
    const n = $("odx60-user-name");
    const a = $("odx60-avatar");
    if (n) n.textContent = shown;
    if (a) a.textContent = shown.charAt(0).toUpperCase();
    decorateHero(true);
  }

  async function loadProfile() {
    const inv = window.__TAURI__?.core?.invoke;
    if (!inv) return;
    try {
      const prefs = await inv("get_prefs");
      setUserName(prefs?.profile?.name || "");
    } catch {}
  }

  function greeting() {
    const h = new Date().getHours();
    const key = h >= 5 && h < 12 ? "morning" : h >= 12 && h < 20 ? "afternoon" : "evening";
    const fallback = { morning: "Buenos días", afternoon: "Buenas tardes", evening: "Buenas noches" }[key];
    const g = tr(`greet.${key}`, fallback);
    return profileName ? `${g}, ${profileName}` : g;
  }

  /** Saludo del chat vacío: logo + frase con serifa en una sola línea. */
  function decorateHero(force) {
    const hero = document.querySelector("#chat-messages .ag-hero");
    if (!hero) return;
    const title = hero.querySelector(".hero-title");
    if (!title) return;
    if (!force && hero.dataset.odx60 === "1") return;
    hero.dataset.odx60 = "1";
    let row = hero.querySelector(".odx60-greet");
    if (!row) {
      row = document.createElement("div");
      row.className = "odx60-greet";
      const logo = hero.querySelector(".hero-logo");
      if (logo) row.appendChild(logo);
      row.appendChild(title);
      hero.insertBefore(row, hero.firstChild);
    }
    title.textContent = greeting();
  }

  function init() {
    restructureShell();
    const box = $("chat-messages");
    if (box) new MutationObserver(() => decorateHero(false)).observe(box, { childList: true });
    decorateHero(false);
    loadProfile();
    // Al guardar el perfil en Ajustes, el nombre del saludo se actualiza al cerrar el modal.
    const modal = $("modal-backdrop");
    if (modal) {
      new MutationObserver(() => {
        if (modal.classList.contains("hidden")) loadProfile();
      }).observe(modal, { attributes: true, attributeFilter: ["class"] });
    }
    document.addEventListener("odx-language", () => decorateHero(true));
  }

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
})();
