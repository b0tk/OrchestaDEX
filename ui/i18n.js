// OrchestaDex 0.5.0 — idiomas de la interfaz (es / en / pt).
// `t(key)` devuelve el texto en el idioma activo (con respaldo en español).
// Los textos fijos del HTML se marcan con data-i18n, data-i18n-title y data-i18n-placeholder.
// El idioma elegido se guarda en preferences.json (Rust) y se replica en localStorage
// solo para pintar bien el primer fotograma.

const I18N_DICT = {
  es: {
    "greet.morning": "Buenos días", "greet.afternoon": "Buenas tardes", "greet.evening": "Buenas noches",
    "loop.toggle": "↻ Bucle",
    "loop.tip": "Bucle de IA: repite la tarea hasta que la IA escriba LOOP_DONE o se llegue al tope de vueltas",
    "loop.itersTip": "Vueltas máximas del bucle (1 a 20)",
    "loop.confirm": "El bucle deja a la IA trabajar sola varias vueltas. Si el modo de acceso permite escribir, puede modificar archivos sin pedirte confirmación en cada vuelta. ¿Activar el bucle?",
    "loop.needsProject": "El bucle necesita una carpeta de proyecto abierta.",
    "loop.noImages": "El bucle todavía no admite imágenes. Quítalas o desactiva el bucle.",
    "loop.onlyChat": "El bucle funciona con IA directa. Cambia el modo a IA directa.",
    "loop.status": "Vuelta {i}/{max}",
    "loop.done": "Bucle terminado: la IA indicó que la tarea está lista.",
    "loop.max_iters": "Bucle detenido en el tope de {max} vueltas.",
    "loop.no_change": "Bucle detenido: la salida no cambió entre vueltas.",
    "loop.budget": "Bucle detenido: se agotó el presupuesto de tokens.",
    "loop.cancelled": "Bucle cancelado.",
    "loop.error": "Bucle detenido por un error: {detail}",
    "composer.placeholder.fast": "Pregunta directa ⚡",
    "composer.placeholder.direct": "Pregunta directa a la IA",
    "starter.analyze": "Analizar proyecto",
    "starter.bugs": "Buscar bugs",
    "starter.feature": "Nueva feature",
    "starter.review": "Revisar cambios",
    "starter.analyze.prompt": "Analiza la arquitectura de este proyecto y propón mejoras.",
    "starter.bugs.prompt": "Audita posibles bugs, seguridad y rendimiento en el código actual.",
    "starter.feature.prompt": "Diseña e implementa una nueva funcionalidad siguiendo TDD.",
    "starter.review.prompt": "Revisa los cambios Git actuales y prepara un resumen de commit.",
    "lib.search": "Buscar en la biblioteca…",
    "side.new": "Nueva conversación",
    "side.search": "Buscar chats…",
    "side.search.empty": "Sin resultados",
    "dock.chats": "Chats", "dock.chats.tip": "Conversaciones y Proyecto",
    "dock.library": "Biblioteca", "dock.library.tip": "Archivos adjuntos y código generado",
    "dock.gentle": "Gentle", "dock.gentle.tip": "Gentle Skills Nativas",
    "dock.migrate": "Migrar", "dock.migrate.tip": "Migrar / Exportar Claude y Antigravity",
    "dock.git": "Git/SSH", "dock.git.tip": "Git y SSH Remotos",
    "dock.skills": "Skills", "dock.skills.tip": "Skills y Plugins",
    "dock.xtool": "iPhone", "dock.xtool.tip": "Apps para iPhone con xtool",
    "dock.accounts": "Cuentas", "dock.accounts.tip": "Cuentas y Modelos",
    "header.accounts": "Cuentas", "header.settings": "Ajustes",
    "header.noproject": "Sin proyecto",
    "composer.placeholder": "¿En qué te ayudo hoy?",
    "composer.mode.orch": "Orquestador", "composer.mode.chat": "IA directa",
    "composer.mode.chat.tip": "Una sola IA, sin Planner/Exec/Review",
    "composer.file": "Archivo", "composer.project": "Proyecto",
    "composer.send": "Enviar (Enter)", "composer.stop": "Detener",
    "attach.add": "Adjuntar", "attach.add.tip": "Adjuntar archivos, capturas o imágenes",
    "attach.file": "Adjuntar archivo", "attach.shot.region": "Captura de una zona",
    "attach.shot.window": "Captura de una ventana", "attach.shot.full": "Captura de pantalla completa",
    "attach.paste": "Pegar imagen del portapapeles", "attach.project": "Desde el proyecto",
    "attach.paste.empty": "No hay ninguna imagen en el portapapeles. Prueba con ⌘V dentro del campo de mensaje.",
    "attach.drop": "Suelta aquí para adjuntar",
    "attach.toolarge": "demasiado grande (máx. 20 MB)",
    "attach.noproject": "Abre un proyecto para elegir archivos desde él.",
    "right.code": "Código / Vista", "right.term": "Terminal", "right.logs": "Logs",
    "lib.title": "Biblioteca", "lib.all": "Todo", "lib.files": "Archivos", "lib.code": "Código",
    "lib.project.all": "Todos los proyectos", "lib.empty": "Aún no hay archivos ni código guardados.",
    "lib.loading": "Cargando…", "lib.copy": "Copiar", "lib.copied": "Copiado", "lib.open": "Abrir chat",
    "set.appearance": "Apariencia", "set.theme": "Tema", "set.theme.system": "Automático (sistema)",
    "set.theme.dark": "Oscuro", "set.theme.light": "Claro",
    "set.fontsize": "Tamaño del texto", "set.language": "Idioma",
    "set.language.auto": "Automático (sistema)",
  },
  en: {
    "greet.morning": "Good morning", "greet.afternoon": "Good afternoon", "greet.evening": "Good evening",
    "loop.toggle": "↻ Loop",
    "loop.tip": "AI loop: repeats the task until the AI writes LOOP_DONE or the iteration cap is reached",
    "loop.itersTip": "Maximum loop iterations (1 to 20)",
    "loop.confirm": "The loop lets the AI work on its own for several rounds. If the access mode allows writing, it may change files without asking you on each round. Enable the loop?",
    "loop.needsProject": "The loop needs an open project folder.",
    "loop.noImages": "The loop does not support images yet. Remove them or turn the loop off.",
    "loop.onlyChat": "The loop works with direct AI. Switch the mode to direct AI.",
    "loop.status": "Round {i}/{max}",
    "loop.done": "Loop finished: the AI reported the task is ready.",
    "loop.max_iters": "Loop stopped at the cap of {max} rounds.",
    "loop.no_change": "Loop stopped: the output did not change between rounds.",
    "loop.budget": "Loop stopped: the token budget ran out.",
    "loop.cancelled": "Loop cancelled.",
    "loop.error": "Loop stopped due to an error: {detail}",
    "composer.placeholder.fast": "Ask directly ⚡",
    "composer.placeholder.direct": "Ask the AI directly",
    "starter.analyze": "Analyze project",
    "starter.bugs": "Find bugs",
    "starter.feature": "New feature",
    "starter.review": "Review changes",
    "starter.analyze.prompt": "Analyze this project's architecture and suggest improvements.",
    "starter.bugs.prompt": "Audit the current code for bugs, security and performance issues.",
    "starter.feature.prompt": "Design and implement a new feature following TDD.",
    "starter.review.prompt": "Review the current Git changes and prepare a commit summary.",
    "lib.search": "Search the library…",
    "side.new": "New conversation",
    "side.search": "Search chats…",
    "side.search.empty": "No results",
    "dock.chats": "Chats", "dock.chats.tip": "Conversations and Project",
    "dock.library": "Library", "dock.library.tip": "Attached files and generated code",
    "dock.gentle": "Gentle", "dock.gentle.tip": "Native Gentle Skills",
    "dock.migrate": "Migrate", "dock.migrate.tip": "Migrate / Export Claude and Antigravity",
    "dock.git": "Git/SSH", "dock.git.tip": "Git and remote SSH",
    "dock.skills": "Skills", "dock.skills.tip": "Skills and Plugins",
    "dock.xtool": "iPhone", "dock.xtool.tip": "iPhone apps with xtool",
    "dock.accounts": "Accounts", "dock.accounts.tip": "Accounts and Models",
    "header.accounts": "Accounts", "header.settings": "Settings",
    "header.noproject": "No project",
    "composer.placeholder": "How can I help today?",
    "composer.mode.orch": "Orchestrator", "composer.mode.chat": "Direct AI",
    "composer.mode.chat.tip": "A single AI, no Planner/Exec/Review",
    "composer.file": "File", "composer.project": "Project",
    "composer.send": "Send (Enter)", "composer.stop": "Stop",
    "attach.add": "Attach", "attach.add.tip": "Attach files, screenshots or images",
    "attach.file": "Attach file", "attach.shot.region": "Capture an area",
    "attach.shot.window": "Capture a window", "attach.shot.full": "Capture the full screen",
    "attach.paste": "Paste image from clipboard", "attach.project": "From project",
    "attach.paste.empty": "There is no image on the clipboard. Try ⌘V inside the message box.",
    "attach.drop": "Drop here to attach",
    "attach.toolarge": "too large (max 20 MB)",
    "attach.noproject": "Open a project to pick files from it.",
    "right.code": "Code / View", "right.term": "Terminal", "right.logs": "Logs",
    "lib.title": "Library", "lib.all": "All", "lib.files": "Files", "lib.code": "Code",
    "lib.project.all": "All projects", "lib.empty": "No files or code saved yet.",
    "lib.loading": "Loading…", "lib.copy": "Copy", "lib.copied": "Copied", "lib.open": "Open chat",
    "set.appearance": "Appearance", "set.theme": "Theme", "set.theme.system": "Automatic (system)",
    "set.theme.dark": "Dark", "set.theme.light": "Light",
    "set.fontsize": "Text size", "set.language": "Language",
    "set.language.auto": "Automatic (system)",
  },
  pt: {
    "greet.morning": "Bom dia", "greet.afternoon": "Boa tarde", "greet.evening": "Boa noite",
    "loop.toggle": "↻ Loop",
    "loop.tip": "Loop de IA: repete a tarefa até a IA escrever LOOP_DONE ou atingir o limite de voltas",
    "loop.itersTip": "Voltas máximas do loop (1 a 20)",
    "loop.confirm": "O loop deixa a IA trabalhar sozinha por várias voltas. Se o modo de acesso permitir escrita, ela pode alterar arquivos sem pedir confirmação a cada volta. Ativar o loop?",
    "loop.needsProject": "O loop precisa de uma pasta de projeto aberta.",
    "loop.noImages": "O loop ainda não aceita imagens. Remova-as ou desative o loop.",
    "loop.onlyChat": "O loop funciona com IA direta. Mude o modo para IA direta.",
    "loop.status": "Volta {i}/{max}",
    "loop.done": "Loop concluído: a IA indicou que a tarefa está pronta.",
    "loop.max_iters": "Loop parado no limite de {max} voltas.",
    "loop.no_change": "Loop parado: a saída não mudou entre voltas.",
    "loop.budget": "Loop parado: o orçamento de tokens acabou.",
    "loop.cancelled": "Loop cancelado.",
    "loop.error": "Loop parado por um erro: {detail}",
    "composer.placeholder.fast": "Pergunta direta ⚡",
    "composer.placeholder.direct": "Pergunte diretamente à IA",
    "starter.analyze": "Analisar projeto",
    "starter.bugs": "Buscar bugs",
    "starter.feature": "Nova feature",
    "starter.review": "Revisar mudanças",
    "starter.analyze.prompt": "Analise a arquitetura deste projeto e proponha melhorias.",
    "starter.bugs.prompt": "Audite possíveis bugs, segurança e desempenho no código atual.",
    "starter.feature.prompt": "Projete e implemente uma nova funcionalidade seguindo TDD.",
    "starter.review.prompt": "Revise as mudanças atuais do Git e prepare um resumo de commit.",
    "lib.search": "Buscar na biblioteca…",
    "side.new": "Nova conversa",
    "side.search": "Buscar conversas…",
    "side.search.empty": "Sem resultados",
    "dock.chats": "Chats", "dock.chats.tip": "Conversas e Projeto",
    "dock.library": "Biblioteca", "dock.library.tip": "Arquivos anexados e código gerado",
    "dock.gentle": "Gentle", "dock.gentle.tip": "Gentle Skills nativas",
    "dock.migrate": "Migrar", "dock.migrate.tip": "Migrar / Exportar Claude e Antigravity",
    "dock.git": "Git/SSH", "dock.git.tip": "Git e SSH remotos",
    "dock.skills": "Skills", "dock.skills.tip": "Skills e Plugins",
    "dock.xtool": "iPhone", "dock.xtool.tip": "Apps para iPhone com xtool",
    "dock.accounts": "Contas", "dock.accounts.tip": "Contas e Modelos",
    "header.accounts": "Contas", "header.settings": "Ajustes",
    "header.noproject": "Sem projeto",
    "composer.placeholder": "Como posso ajudar hoje?",
    "composer.mode.orch": "Orquestrador", "composer.mode.chat": "IA direta",
    "composer.mode.chat.tip": "Uma única IA, sem Planner/Exec/Review",
    "composer.file": "Arquivo", "composer.project": "Projeto",
    "composer.send": "Enviar (Enter)", "composer.stop": "Parar",
    "attach.add": "Anexar", "attach.add.tip": "Anexar arquivos, capturas ou imagens",
    "attach.file": "Anexar arquivo", "attach.shot.region": "Captura de uma área",
    "attach.shot.window": "Captura de uma janela", "attach.shot.full": "Captura da tela inteira",
    "attach.paste": "Colar imagem da área de transferência", "attach.project": "Do projeto",
    "attach.paste.empty": "Não há imagem na área de transferência. Tente ⌘V no campo de mensagem.",
    "attach.drop": "Solte aqui para anexar",
    "attach.toolarge": "grande demais (máx. 20 MB)",
    "attach.noproject": "Abra um projeto para escolher arquivos dele.",
    "right.code": "Código / Vista", "right.term": "Terminal", "right.logs": "Logs",
    "lib.title": "Biblioteca", "lib.all": "Tudo", "lib.files": "Arquivos", "lib.code": "Código",
    "lib.project.all": "Todos os projetos", "lib.empty": "Ainda não há arquivos nem código salvos.",
    "lib.loading": "Carregando…", "lib.copy": "Copiar", "lib.copied": "Copiado", "lib.open": "Abrir chat",
    "set.appearance": "Aparência", "set.theme": "Tema", "set.theme.system": "Automático (sistema)",
    "set.theme.dark": "Escuro", "set.theme.light": "Claro",
    "set.fontsize": "Tamanho do texto", "set.language": "Idioma",
    "set.language.auto": "Automático (sistema)",
  },
};

const I18N_LANGS = [["es", "Español"], ["en", "English"], ["pt", "Português"]];
const I18N_LS_KEY = "odx-lang";
let i18nPref = ""; // "" = automático
let i18nLang = "es";

function i18nDetectSystem() {
  const base = String(navigator.language || "es").toLowerCase().split("-")[0];
  return I18N_DICT[base] ? base : "es";
}

function i18nResolve(pref) {
  return I18N_DICT[pref] ? pref : i18nDetectSystem();
}

/** Texto traducido; `vars` reemplaza {nombre}. Respaldo: español → la propia clave. */
function t(key, vars) {
  let s = (I18N_DICT[i18nLang] && I18N_DICT[i18nLang][key]) ?? I18N_DICT.es[key] ?? key;
  if (vars) for (const [k, v] of Object.entries(vars)) s = s.replaceAll(`{${k}}`, String(v));
  return s;
}

function i18nApply(root = document) {
  root.querySelectorAll("[data-i18n]").forEach((el) => { el.textContent = t(el.dataset.i18n); });
  root.querySelectorAll("[data-i18n-title]").forEach((el) => { el.title = t(el.dataset.i18nTitle); });
  root.querySelectorAll("[data-i18n-placeholder]").forEach((el) => { el.placeholder = t(el.dataset.i18nPlaceholder); });
  document.documentElement.lang = i18nLang;
}

function i18nSet(pref, { persist = true } = {}) {
  i18nPref = I18N_DICT[pref] ? pref : "";
  i18nLang = i18nResolve(i18nPref);
  try { localStorage.setItem(I18N_LS_KEY, i18nPref); } catch {}
  i18nApply();
  document.dispatchEvent(new CustomEvent("odx-language", { detail: i18nLang }));
  const inv = window.__TAURI__?.core?.invoke;
  if (persist && inv) inv("set_language", { language: i18nPref }).catch(() => {});
}

async function i18nInit() {
  // 1) Pintado inmediato con la réplica local; 2) la fuente de verdad es preferences.json.
  let pref = "";
  try { pref = localStorage.getItem(I18N_LS_KEY) || ""; } catch {}
  i18nSet(pref, { persist: false });
  const inv = window.__TAURI__?.core?.invoke;
  if (inv) {
    try {
      const prefs = await inv("get_prefs");
      if (prefs && typeof prefs.language === "string" && prefs.language !== i18nPref) {
        i18nSet(prefs.language, { persist: false });
      }
    } catch {}
  }
}

window.OdxI18n = { t, set: i18nSet, apply: i18nApply, langs: I18N_LANGS, get pref() { return i18nPref; } };

if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", i18nInit);
else i18nInit();
