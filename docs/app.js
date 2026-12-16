document.addEventListener("DOMContentLoaded", () => {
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
