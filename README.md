<div align="center">
  <img src="./docs/assets/orchestadex-logo.gif" alt="OrchestaDex Logo Animado" width="210" />
  <h1>OrchestaDex</h1>
  <p><strong>Orquestador Multi-IA nativo en Rust + Tauri v2: combina Claude, ChatGPT, Gemini y modelos locales (Ollama / LAN) en un solo pipeline, con interfaz inspirada en Antigravity.</strong></p>

  <p>
    <a href="https://github.com/b0tk/OrchestaDEX/releases/latest"><img alt="Último release" src="https://img.shields.io/github/v/release/b0tk/OrchestaDEX?label=release&color=7c3aed"></a>
    <a href="https://github.com/b0tk/OrchestaDEX/releases"><img alt="Descargas" src="https://img.shields.io/github/downloads/b0tk/OrchestaDEX/total?color=0ea5e9"></a>
    <a href="https://github.com/b0tk/OrchestaDEX/actions/workflows/tests.yml"><img alt="Tests" src="https://github.com/b0tk/OrchestaDEX/actions/workflows/tests.yml/badge.svg"></a>
    <img alt="Plataformas" src="https://img.shields.io/badge/plataformas-macOS%20%7C%20Windows%20%7C%20Linux-informational">
    <img alt="Rust + Tauri v2" src="https://img.shields.io/badge/Rust-Tauri%20v2-orange?logo=rust">
    <a href="./LICENSE"><img alt="Licencia" src="https://img.shields.io/badge/licencia-No%20Comercial-lightgrey"></a>
    <a href="./AI_DISCLOSURE.md"><img alt="Desarrollado con asistencia de IA" src="https://img.shields.io/badge/c%C3%B3digo-asistido%20por%20IA-blueviolet"></a>
    <a href="https://github.com/b0tk/OrchestaDEX/stargazers"><img alt="Estrellas" src="https://img.shields.io/github/stars/b0tk/OrchestaDEX?style=social"></a>
  </p>

  <p>
    <a href="https://b0tk.github.io/OrchestaDEX/">Sitio web</a> ·
    <a href="#descargas">Descargas</a> ·
    <a href="https://b0tk.github.io/OrchestaDEX/guia.html">Guía</a> ·
    <a href="#arquitectura">Arquitectura</a> ·
    <a href="./AI_DISCLOSURE.md">Uso de IA</a> ·
    <a href="./CONTRIBUTING.md">Contribuir</a> ·
    <a href="./CHANGELOG.md">Changelog</a>
  </p>

  <p><em>Si OrchestaDex te resulta útil, dale una ⭐ al repositorio: ayuda a que más gente lo descubra.</em></p>
</div>

---

## Qué es OrchestaDex

**OrchestaDex** es una aplicación de escritorio multiplataforma (**macOS 11.3+, Windows y Linux**) construida con **Rust + Tauri v2** y frontend web ligero (`CodeMirror 6` + `xterm.js`), diseñada para orquestar múltiples IAs (cloud y locales) desde una interfaz limpia estilo Antigravity, manteniendo un consumo de memoria mínimo y sin bloquear al usuario en un único proveedor.

> **Página web del proyecto:** [b0tk.github.io/OrchestaDEX](https://b0tk.github.io/OrchestaDEX/) — análisis detallado de **ventajas y desventajas frente a Antigravity**.

---

## Descargas

| Sistema | Archivo |
|---|---|
| macOS Apple Silicon | `OrchestaDex_x.y.z_aarch64.dmg` |
| macOS Intel | `OrchestaDex_x.y.z_x64.dmg` |
| Windows | `OrchestaDex_x.y.z_x64-setup.exe` o `.msi` |
| Linux | `.deb` o `.AppImage` (y `orchestadex-cli-linux-x86_64.tar.gz` en la línea 0.4) |

- **Estable (0.3.x):** [último release](https://github.com/b0tk/OrchestaDEX/releases/latest).
- **Línea nueva (0.4.x):** xtool, modo Turbo/Cauteloso, equipos enlazados, control remoto y CLI de Linux. Está en la [lista de releases](https://github.com/b0tk/OrchestaDEX/releases).

> **macOS:** los builds usan firma ad-hoc. La primera vez, haz **clic derecho → Abrir** para autorizarlo en Gatekeeper.

---

## Novedades de 0.6.0

- **Nueva imagen más limpia y sobria**, al estilo de la app de escritorio de Claude y con la paleta de OrchestaDex: barra lateral a toda la altura con navegación por iconos, menú de usuario al pie (Ajustes, Cuentas, actualizaciones), saludo con tu nombre en la pantalla de inicio y un campo de mensaje más amplio. Detalles en el [CHANGELOG](./CHANGELOG.md).

## Novedades de la línea 0.4 (0.4.2)

- **Ajustes:** botón *Ajustes* en la cabecera.
  - **Mantener el equipo despierto** mientras OrchestaDex esté abierto (macOS, mediante `caffeinate`; se libera al desactivarlo o salir).
  - **Perfil**: tu nombre y el área a la que te dedicas, para que la IA adapte sus respuestas. Se guarda solo en tu equipo.
  - **Conexiones a otras IAs**: Manus (API oficial). La clave se guarda en el almacén seguro del sistema.
- **Adjuntos en el chat:** el botón **+** sobre el cuadro de mensaje añade **PDF, Markdown e imágenes**. Los PDF se convierten primero a Markdown y solo entonces los consulta la IA. Las imágenes se envían en modo *IA directa* a proveedores con API (Anthropic, OpenAI, Gemini, Ollama). Detalles y límites en el [CHANGELOG](./CHANGELOG.md).

> Los archivos adjuntos y el perfil no se escriben en los logs. El texto de los documentos se guarda en el historial local de la conversación (`~/.orchestadex/conversations/`) y se envía al proveedor de IA que elijas.

## Novedades de la línea 0.4 (0.4.1)

- **Apps para iPhone con xtool:** panel *iPhone* que instala [xtool](https://github.com/xtool-org/xtool) (AppImage en Linux, instalador oficial en macOS) y ejecuta `setup`, `auth`, `new` y `dev` en la terminal integrada para compilar e instalar apps SwiftPM en el iPhone.
- **Modo Turbo / Cauteloso:** *Turbo* da acceso completo al computador (las CLIs corren con todos los permisos dentro del proyecto, se aplican los cambios sin preguntar y al final se muestra un resumen con los archivos cambiados). *Cauteloso* pide confirmación por cada cambio de código (Aplicar / Omitir / Aplicar todos).
- ~~Equipos y teléfono como control remoto~~: retirados del escritorio en 0.5.2 (ahorran memoria y superficie de red). La CLI de Linux conserva su propio enlace.
- **OrchestaDex CLI para Linux:** versión 100% terminal para servidores y contenedores que entrega el código de enlace. Ver [cli/README.md](./cli/README.md).

---

## Características principales

- **Interfaz Antigravity-first + Editor bajo demanda:**
  - Arranque centrado en la conversación y pasos del orquestador (`Planner → Executor → Reviewer`), con compositor flotante, Markdown rico (tablas, alertas estilo GitHub, encabezados y bloques copiables) y animaciones fluidas.
  - El cajón derecho (**CodeMirror 6**, **Terminal PTY** y **Logs**) permanece oculto por defecto y **se abre automáticamente** cuando una respuesta entrega archivos (`<<<FILE:ruta.ext>>>`) o código con extensión.
- **Orquestador Multi-IA:**
  - Combina modelos distintos por rol (`Planner`, `Executor`, `Reviewer`) con presets listos (`Neon + Claude`, `Full Neon`, `Híbrido Local`) o selección manual por proyecto.
- **Inicio de sesión por navegador (sin exigir API keys):**
  - Autenticación por navegador para **Claude**, **ChatGPT**, **Google / Gemini** y **GitHub** (con detección de Node.js/CLIs y modal de respaldo con URL/código copiable).
  - API keys opcionales almacenadas de forma segura en **macOS Keychain** (o archivo con permisos `0600` en Linux y **Windows DPAPI** cifrado por usuario en Windows).
- **Modelos Locales y Red LAN:**
  - Auto-descubrimiento de **Ollama** (`:11434`) y servidores compatibles con **OpenAI** (LM Studio `:1234`, llama.cpp `:8080`, vLLM `:8000`) en localhost, hosts LAN configurados o IPs de `~/.ssh/config`.
- **Historial persistente y Migración:**
  - Guarda automáticamente cada conversación en `~/.orchestadex/conversations/<id>.json` agrupada por **Este proyecto** y **Recientes**, con memoria multi-turno y renombrado/eliminación.
  - Escanea e importa conversaciones, proyectos y contexto desde **Claude Code** (`~/.claude`) y **Antigravity** (`~/.gemini/antigravity`), o exporta paquetes portátiles `.json` / `.md`.
- **Gentle Skills nativas & Skills por proyecto:**
  - Configuración nativa de persona, modo ODD/Inline, TDD, Evidence Budget y 4 Review Lenses, más búsqueda e instalación de `SKILL.md` desde GitHub.
- **SSH Remotos & Terminal PTY nativa:**
  - Lectura de `~/.ssh/config`, explorador remoto y terminal `portable-pty` + `xterm.js` local o SSH.

---

## Ventajas y Desventajas frente a Antigravity

| Criterio | OrchestaDex | Antigravity |
|---|---|---|
| **Base y peso** | Nativo en **Rust + Tauri v2** (~19 MB `.app` en macOS) | Entorno completo con runtime agéntico y navegador integrado |
| **Multi-IA y mezcla Cloud + Local** | **Sí**: mezcla Claude, ChatGPT, Gemini y Ollama/LAN en un mismo pipeline | Centrado en su propio ecosistema y modelos gestionados |
| **Privacidad / LAN / Ollama** | **Nativo**: auto-descubrimiento en red local y SSH directo | Orientado principalmente a servicios en la nube |
| **Autonomía agéntica y herramientas** | Orquestador de texto/código + aplicación manual o guiada | **Superior**: agente autónomo con subagentes, navegador y MCP nativo |
| **Onboarding de login** | Requiere **Node.js** (y `gh`/`brew` para GitHub CLI, o PAT) | Integrado de fábrica sin CLIs externos |
| **Código fuente y personalización** | **Abierto y modificable** (uso no comercial con atribución) | Software cerrado |

---

## Arquitectura

```text
OrchestaDex/
├── docs/                  # Sitio web estático (comparativa vs Antigravity, GitHub Pages)
├── scripts/
│   ├── build-ui.mjs       # Bundler esbuild (CodeMirror 6, xterm.js, orchestrator-core)
│   └── orchestrator-core.test.mjs
├── src-tauri/src/
│   ├── lib.rs             # Registro de comandos Tauri v2 y manejo de ventanas
│   ├── ai.rs              # Streaming multi-proveedor y pipeline Planner→Executor→Reviewer
│   ├── auth.rs            # Login por navegador, streaming de URLs OAuth y Keychain
│   ├── conversations.rs   # Persistencia local de historial por proyecto
│   ├── discovery.rs       # Auto-descubrimiento Ollama / LAN / CLIs
│   ├── gentle.rs          # Parametrización nativa de Gentle Skills
│   ├── migration.rs       # Migración/exportación desde Claude y Antigravity
│   ├── project_config.rs  # Configuración y skills por proyecto
│   ├── skills_plugins.rs  # Buscador e instalador de skills/plugins desde GitHub
│   ├── ssh.rs             # Explorador y ejecución SSH nativa
│   ├── terminal.rs        # PTY multiplataforma (portable-pty)
│   └── workspace.rs       # Archivos locales, Git status/diff/commit y búsqueda
└── ui/                    # Interfaz HTML/CSS/JS estilo Antigravity
```

---

## Instalación y compilación

### Requisitos
- **Node.js 20+** (`npm`)
- **Rust** (`cargo` / `rustc` estable)
- En Linux (Ubuntu/Debian): `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`

### Comandos de desarrollo, tests y build

```bash
# 1. Instalar dependencias JS
npm install

# 2. Ejecutar tests unitarios JS
node --test scripts/orchestrator-core.test.mjs

# 3. Ejecutar tests unitarios Rust
cd src-tauri && cargo test && cd ..

# 4. Modo desarrollo
npm run dev

# 5. Compilar bundle de producción (.app/.dmg en macOS, .exe/.msi en Windows, .deb/.AppImage en Linux)
npm run build
```

> **Nota para macOS (builds sin certificado Apple Developer):** los paquetes compilados localmente usan firma ad-hoc (`codesign --force --deep --sign -`). Al abrirlo en otro Mac, haz **clic derecho → Abrir** la primera vez para autorizarlo en Gatekeeper. En Macs Apple Silicon requiere **Rosetta 2** si se compila como binario `x86_64`.

---

## Desarrollo asistido por IA

OrchestaDex se ha desarrollado **con ayuda de asistentes de programación de IA**, siempre bajo la revisión de los mantenedores humanos. En [AI_DISCLOSURE.md](./AI_DISCLOSURE.md) se detalla qué partes del código se generaron con IA y qué zonas sensibles conviene auditar.

Aunque el código se revisa, **pueden quedar bugs**. Si encuentras uno, [publícalo como issue](https://github.com/b0tk/OrchestaDEX/issues/new/choose) para que se pueda verificar y corregir en público. Las vulnerabilidades se reportan en privado ([SECURITY.md](./SECURITY.md)).

---

## Comunidad

- 💬 [Discussions](https://github.com/b0tk/OrchestaDEX/discussions): preguntas, ideas y presentación de proyectos.
- 🐞 [Issues](https://github.com/b0tk/OrchestaDEX/issues): bugs y propuestas. Mira los [`needs-verification`](https://github.com/b0tk/OrchestaDEX/labels/needs-verification) y los [`good first issue`](https://github.com/b0tk/OrchestaDEX/labels/good%20first%20issue).
- 🤝 [Guía de contribución](./CONTRIBUTING.md) · [Código de conducta](./CODE_OF_CONDUCT.md) · [Soporte](./SUPPORT.md)

---

## Contribuidores

- **[Claudio Perez](https://github.com/b0tk)** (`@b0tk`) — autor original y mantenedor.
- **[MauJara](https://github.com/ElNidea)** (`@ElNidea`) — soporte y experiencia nativa para Windows ([#5](https://github.com/b0tk/OrchestaDEX/pull/5)): módulo `platform/` aislado por SO, credenciales cifradas con DPAPI, terminal PTY con PowerShell/ConPTY, Mica/Acrylic, instalador `.msi` y ejecución sin consolas parpadeantes.

---

## Licencia y Atribución

Este proyecto se distribuye bajo la **[OrchestaDex Non-Commercial Attribution License 1.0](./LICENSE)**.

- **Permitido:** usar, estudiar, modificar, editar, hacer fork y compartir versiones modificadas o sin modificar para **fines estrictamente no comerciales** (uso personal, educativo, investigación o comunidad sin fines de lucro).
- **Prohibido:** cualquier uso comercial, venta, suscripción, SaaS pago, rebranding propietario o monetización sin autorización previa por escrito del autor original.
- **Obligatorio:** conservar el nombre original **OrchestaDex**, mantener intacto el archivo `LICENSE` y dar crédito visible con enlace al repositorio original:
  **`https://github.com/b0tk/OrchestaDEX`**
