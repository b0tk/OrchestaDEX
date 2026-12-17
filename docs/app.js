document.addEventListener("DOMContentLoaded", () => {
  const THEME_KEY = "orchestadex-theme";
  const themeBtn = document.getElementById("btn-theme-toggle");
  const themeLabel = document.getElementById("theme-label");
  const metaScheme = document.getElementById("meta-color-scheme");

  const applyTheme = (rawTheme, persist = false) => {
    const isDark = rawTheme !== "light";
    const theme = isDark ? "dark" : "light";

    document.documentElement.setAttribute("data-theme", theme);
    if (metaScheme) {
      metaScheme.setAttribute("content", theme);
    }

    if (themeBtn) {
      themeBtn.setAttribute("aria-pressed", String(isDark));
      themeBtn.setAttribute(
        "aria-label",
        isDark
          ? "Modo oscuro activo. Cambiar a modo claro"
          : "Modo claro activo. Cambiar a modo oscuro"
      );
      themeBtn.setAttribute(
        "title",
        isDark
          ? "Modo oscuro activo (clic para modo claro)"
          : "Modo claro activo (clic para modo oscuro)"
      );
    }

    if (themeLabel) {
      themeLabel.textContent = isDark ? "Oscuro" : "Claro";
    }

    if (persist) {
      try {
        localStorage.setItem(THEME_KEY, theme);
      } catch {
        // Ignore storage errors in private mode
      }
    }
  };

  let initialTheme = document.documentElement.getAttribute("data-theme") || "dark";
  try {
    const saved = localStorage.getItem(THEME_KEY);
    if (saved === "light" || saved === "dark") {
      initialTheme = saved;
    } else {
      initialTheme = "dark";
    }
  } catch {
    initialTheme = "dark";
  }
  applyTheme(initialTheme, false);

  themeBtn?.addEventListener("click", () => {
    const current = document.documentElement.getAttribute("data-theme") || "dark";
    applyTheme(current === "dark" ? "light" : "dark", true);
  });

  const filterBtns = Array.from(document.querySelectorAll(".filter-btn[data-filter]"));
  const rows = Array.from(document.querySelectorAll(".comp-table tbody tr"));
  const statusEl = document.getElementById("filter-status");

  filterBtns.forEach((btn) => {
    btn.addEventListener("click", () => {
      const target = btn.dataset.filter || "all";
      filterBtns.forEach((b) => b.setAttribute("aria-pressed", String(b === btn)));

      let visibleCount = 0;
      rows.forEach((row) => {
        const show = target === "all" || row.dataset.cat === target;
        row.hidden = !show;
        if (show) visibleCount += 1;
      });

      if (statusEl) {
        statusEl.textContent = `Mostrando ${visibleCount} ${visibleCount === 1 ? "criterio" : "criterios"} de comparación.`;
      }
    });
  });

  const copyBtn = document.getElementById("btn-copy-clone");
  const cmdEl = document.getElementById("clone-cmd");
  copyBtn?.addEventListener("click", async () => {
    const text = cmdEl?.textContent?.trim();
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      const prev = copyBtn.textContent;
      copyBtn.textContent = "Copiado";
      setTimeout(() => {
        copyBtn.textContent = prev;
      }, 1800);
    } catch {
      copyBtn.textContent = "Manual";
    }
  });
});
