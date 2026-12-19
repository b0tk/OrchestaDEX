// OrchestaDex 0.5.0: Apariencia (tema claro/oscuro/sistema y tamaño de texto).
// Función que no tenía OrchestaDex todavía: se guarda solo en este equipo
// (localStorage) y se aplica con variables CSS, sin tocar el backend de Rust.
// Se carga después de app.js/v042.js y se engancha al modal de Ajustes existente.

const V050_THEME_KEY = "odx-appearance"; // "system" | "light" | "dark"
const V050_FONT_KEY = "odx-font-scale"; // "0.92" | "1" | "1.12" | "1.25"

function v050GetStoredTheme() {
  try {
    return localStorage.getItem(V050_THEME_KEY) || "system";
  } catch {
    return "system";
  }
}

function v050GetStoredFontScale() {
  try {
    const v = parseFloat(localStorage.getItem(V050_FONT_KEY));
    return Number.isFinite(v) && v >= 0.8 && v <= 1.4 ? v : 1;
  } catch {
    return 1;
  }
}

function v050ResolveTheme(pref) {
  if (pref === "light" || pref === "dark") return pref;
  const prefersLight = window.matchMedia && window.matchMedia("(prefers-color-scheme: light)").matches;
  return prefersLight ? "light" : "dark";
}

function v050ApplyTheme(pref) {
  const resolved = v050ResolveTheme(pref);
  document.documentElement.setAttribute("data-theme", resolved);
  // Aspecto nativo de la ventana (si no hay puente Tauri, el fondo opaco de la UI basta).
  const inv = window.__TAURI__?.core?.invoke;
  if (inv) inv("set_window_theme", { theme: pref === "system" ? "system" : resolved }).catch(() => {});
}

function v050ApplyFontScale(scale) {
  document.documentElement.style.setProperty("--nv-font-scale", String(scale));
}

function v050SetTheme(pref) {
  try {
    localStorage.setItem(V050_THEME_KEY, pref);
  } catch {}
  v050ApplyTheme(pref);
}

function v050SetFontScale(scale) {
  try {
    localStorage.setItem(V050_FONT_KEY, String(scale));
  } catch {}
  v050ApplyFontScale(scale);
}

function v050WatchSystemTheme() {
  const mq = window.matchMedia && window.matchMedia("(prefers-color-scheme: light)");
  if (!mq) return;
  const onChange = () => {
    if (v050GetStoredTheme() === "system") v050ApplyTheme("system");
  };
  if (mq.addEventListener) mq.addEventListener("change", onChange);
  else if (mq.addListener) mq.addListener(onChange);
}

/** Inserta la sección "Apariencia" dentro del modal de Ajustes ya renderizado por v042. */
function v050InjectAppearanceSection() {
  const body = document.querySelector(".settings-body");
  if (!body || document.getElementById("set-appearance")) return;
  const theme = v050GetStoredTheme();
  const fontScale = v050GetStoredFontScale();

  const section = document.createElement("section");
  section.className = "settings-sec";
  section.id = "set-appearance";
  section.innerHTML = `
    <h4>${t("set.appearance")}</h4>
    <div class="field-stack">
      <label for="set-language">${t("set.language")}</label>
      <select id="set-language" class="ag-input settings-input">
        <option value="" ${window.OdxI18n.pref === "" ? "selected" : ""}>${t("set.language.auto")}</option>
        ${window.OdxI18n.langs.map(([k, name]) => `<option value="${k}" ${window.OdxI18n.pref === k ? "selected" : ""}>${name}</option>`).join("")}
      </select>
    </div>
    <div class="field-stack">
      <label for="set-theme">${t("set.theme")}</label>
      <select id="set-theme" class="ag-input settings-input">
        <option value="system" ${theme === "system" ? "selected" : ""}>${t("set.theme.system")}</option>
        <option value="dark" ${theme === "dark" ? "selected" : ""}>${t("set.theme.dark")}</option>
        <option value="light" ${theme === "light" ? "selected" : ""}>${t("set.theme.light")}</option>
      </select>
    </div>
    <div class="field-stack">
      <label for="set-font-scale">${t("set.fontsize")}</label>
      <select id="set-font-scale" class="ag-input settings-input">
        <option value="0.92" ${fontScale === 0.92 ? "selected" : ""}>Pequeño</option>
        <option value="1" ${fontScale === 1 ? "selected" : ""}>Normal</option>
        <option value="1.12" ${fontScale === 1.12 ? "selected" : ""}>Grande</option>
        <option value="1.25" ${fontScale === 1.25 ? "selected" : ""}>Muy grande</option>
      </select>
    </div>
  `;
  // La primera sección ("General") es el punto de referencia para insertar justo después.
  const firstSection = body.querySelector(".settings-sec");
  if (firstSection && firstSection.nextSibling) {
    body.insertBefore(section, firstSection.nextSibling);
  } else {
    body.insertBefore(section, body.firstChild);
  }

  document.getElementById("set-language")?.addEventListener("change", (e) => {
    window.OdxI18n.set(e.target.value);
  });
  document.getElementById("set-theme")?.addEventListener("change", (e) => {
    v050SetTheme(e.target.value);
  });
  document.getElementById("set-font-scale")?.addEventListener("change", (e) => {
    v050SetFontScale(parseFloat(e.target.value));
  });
}

function v050Init() {
  v050ApplyTheme(v050GetStoredTheme());
  v050ApplyFontScale(v050GetStoredFontScale());
  v050WatchSystemTheme();

  // openSettingsModal (definida en v042.js) reconstruye el modal cada vez que se abre;
  // observamos ese botón para inyectar la sección de Apariencia después de que pinte el suyo.
  document.getElementById("btn-header-settings")?.addEventListener("click", () => {
    // El modal se llena de forma asíncrona (await get_prefs); reintentamos hasta que exista.
    let tries = 0;
    const tryInject = () => {
      tries += 1;
      if (document.querySelector(".settings-body")) {
        v050InjectAppearanceSection();
      } else if (tries < 20) {
        setTimeout(tryInject, 50);
      }
    };
    tryInject();
  });
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", v050Init);
} else {
  v050Init();
}

// Al cambiar de idioma, se repinta lo que app.js genera dinámicamente.
document.addEventListener("odx-language", () => {
  try { if (typeof renderChatMessages === "function") renderChatMessages(); } catch {}
  try { if (typeof applyChatModeUi === "function") applyChatModeUi(); } catch {}
});
