# Changelog

Todos los cambios relevantes de OrchestaDex. El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y el proyecto usa [versionado semántico](https://semver.org/lang/es/).

Las notas detalladas y los instaladores de cada versión están en [Releases](https://github.com/b0tk/OrchestaDEX/releases).

## [0.6.0] - 2026-12-20
### Cambiado
- **Nueva imagen, más limpia y sobria**, inspirada en la app de escritorio de Claude para Mac y con la paleta actual de OrchestaDex (verde `#5fb8a0` solo para acciones).
  - **Barra lateral a toda la altura** con fondo propio: marca arriba junto a los semáforos de macOS, *Nueva conversación* con círculo de color, navegación vertical con iconos (Chats, Biblioteca, Gentle, Migrar, Git/SSH, Skills, iPhone, Cuentas) y lista de chats en una sola línea.
  - **Menú de usuario** al pie de la barra lateral (avatar con la inicial del perfil): agrupa *Ajustes*, *Cuentas* y *Buscar actualizaciones*. La cabecera queda solo con el proyecto activo y los iconos de paneles.
  - **Pantalla de inicio** con saludo según la hora y tu nombre del perfil en tipografía con serifa, el campo de mensaje centrado y las sugerencias debajo.
  - **Campo de mensaje** más amplio (768 px), esquinas de 20 px, botón **+** abajo a la izquierda y botón de enviar cuadrado. *Archivo* y *Proyecto* pasan a interruptores de icono para que todo quepa en una fila.
  - **Conversación:** burbuja del usuario sin borde, respuesta de la IA sin cabecera ni avatar y con texto con serifa, bloques de código planos.
  - Modales, menús y panel derecho con bordes finos y sin efecto vidrio.
### Añadido
- Saludos y textos del menú de usuario en español, inglés y portugués.
### Notas
- Solo cambia la interfaz (`ui/v060.css`, `ui/v060.js`): no hay cambios en el backend de Rust ni en los datos guardados.
- Las pruebas de UI aceptan `CHROME_PATH` para usar un Chromium distinto al de Playwright en macOS.

## [0.5.2] - 2026-12-19
### Añadido
- **Ahorro nativo de tokens** (sin instalar skills ni plugins): las skills activas ya no se inyectan completas (hasta 2400 caracteres cada una). Se envía un índice de una línea por skill y el detalle solo de las que la consulta menciona, con tope por skill (1200) y total (3600). La descripción del proyecto se limita a 900 caracteres y ya no se duplica entre Gentle y el contexto del proyecto. El historial se recorta por presupuesto (~24 000 caracteres): se conserva completo el último intercambio, se acortan los mensajes viejos y se descartan los más antiguos. Aplica a todos los proveedores (CLI y API).
- **Discord Rich Presence** conectado: texto genérico («Orquestador multi-IA», «Trabajando en bucle» durante un bucle), nunca proyectos ni chats. Interruptor en Ajustes. El hilo duerme en un canal (sin sondeo constante). Se omite si Discord no está abierto.
### Quitado
- **Equipos enlazados / teléfono / registro de dispositivos** en el escritorio (panel, comandos, servidor y descubrimiento de red). La CLI de Linux no cambia. El modo Turbo/Cauteloso y xtool se conservan.
### Notas
- Discord necesita un Application ID de discord.com/developers: hasta que se fije en `src-tauri/src/discord.rs` (o en `ORCHESTADEX_DISCORD_APP_ID`) la presencia no se conecta.
- Memoria: la app ya no abre el servidor de enlace ni el descubrimiento de red. El objetivo de 20 MB no se midió ni se alcanzó (WebView + CodeMirror + terminal lo impiden); falta una línea base medida.

## [0.5.1] - 2026-12-19
### Añadido
- **Bucles de IA** (botón *↻ Bucle* en el composer, solo en IA directa con carpeta de proyecto abierta). La IA repite la tarea y, en cada vuelta, recibe el objetivo y la salida de la vuelta anterior. Se detiene al escribir `LOOP_DONE` en una línea propia, al llegar al máximo de vueltas (1 a 20, por defecto 5), si la salida no cambia entre dos vueltas, si se agota el presupuesto de tokens o si pulsas Detener. Funciona con Claude, Gemini y Codex (CLI o API), con los mismos fallbacks y modo de acceso que la IA directa.
- Aviso de riesgo la primera vez que activas el bucle: puede escribir archivos sin confirmación por vuelta si el modo de acceso lo permite.
- Evento `ai://loop` y contador «Vuelta N/M» en la barra de estado del chat.
### Cambiado
- **Windows:** el instalador incluye el runtime de WebView2 (`offlineInstaller`), así que ya no descarga nada durante la instalación. WebView2 sigue siendo el motor de la interfaz; la app usa Rust para la lógica.
### Notas
- Pendiente para una versión posterior: presencia en Discord (Rich Presence) y reducción de memoria. El código de Discord existe pero no está conectado en esta versión.
- Pruebas: 11 tests nuevos de la política de parada (`odx-core`) y prueba de compatibilidad de preferencias (`src-tauri`). La prueba end-to-end con una IA real no se ha ejecutado todavía.

## [0.5.0] - 2026-12-18 (rama `Beta5`, pendiente de publicar)
### Cambiado
- **Actualización de interfaz:** paleta desaturada (el acento neón `#00ffbb` pasa a un verde-grisáceo `#5fb8a0`), brillos y sombras reducidos, saludo y campo de mensaje centrados cuando el chat está vacío, y la barra de herramientas de la izquierda pasa a una cuadrícula de 3 columnas.
- **Modo claro corregido:** los colores fijos de `styles.css` (superposiciones, sombras, paneles y textos sobre color) pasan a variables (`--nv-ov`, `--nv-deep`, `--nv-panel`, `--nv-shadow`, `--nv-text-strong`, `--nv-on-primary`…) definidas en ambos temas. La ventana nativa también cambia de aspecto (`set_window_theme`).
### Añadido
- **Menú «+»** en el campo de mensaje: adjuntar archivo, captura de una zona/ventana/pantalla completa (`screencapture` de macOS, con permiso de Grabación de pantalla), pegar imagen del portapapeles y elegir archivos desde el proyecto.
- **Pegar imágenes con ⌘V y arrastrar y soltar** archivos sobre el chat (`attach_bytes`, con validación de formato y límite de tamaño antes de decodificar).
- **Biblioteca** en la barra lateral: archivos adjuntos y bloques de código de tus chats, con filtros por tipo y proyecto, y copiar código.
- **Buscador de chats** en la barra lateral (filtrado local).
- **Idiomas:** español, inglés y portugués para la barra lateral, el campo de mensaje, la cabecera, el panel derecho, la biblioteca y Ajustes. El idioma se guarda en `preferences.json`. Los demás textos dinámicos siguen en español por ahora.
- **Apariencia** en Ajustes: tema Automático/Oscuro/Claro, idioma y tamaño de texto.
- Iconos Lucide (ISC/MIT) en los controles nuevos.
- Pruebas: contraste WCAG ≥ 4.5:1 en claro y oscuro (Playwright), humo de la UI con puente Tauri simulado, diccionarios de idiomas y extracción de la biblioteca; tests de Rust para adjuntos, capturas, tema de ventana e idioma.
### Notas
- La ventana desactiva `dragDropEnabled` de Tauri para que funcione el arrastrar y soltar HTML5.
- Nueva dependencia de desarrollo: `playwright-core`.

## [0.4.2] - 2026-12-18
> **Nota de ramas:** desde esta versión `main` es la única rama de desarrollo y `beta` se eliminó. El trabajo paralelo de `beta` (`extras.rs`: chat compatible con OpenAI, Gamma, anti-reposo en Windows/Linux, pegar/arrastrar archivos) se conserva en la rama `archive/beta-0.4.2-extras` para integrarlo en una versión posterior.

### Añadido
- **Ajustes** (botón *Ajustes* en la cabecera o paleta de comandos):
  - **Mantener el equipo despierto** mientras OrchestaDex esté abierto. En macOS usa `caffeinate -i -w <pid>`: se libera al desactivar la opción, al salir de la app y, si la app se cierra de golpe, `caffeinate` termina solo. La preferencia se recuerda entre arranques. En Windows y Linux aún no está disponible y la opción aparece desactivada.
  - **Perfil de usuario** (nombre, área profesional y preferencias), guardado en `~/.orchestadex/preferences.json` (permisos `600`) y añadido al prompt de sistema de la IA.
  - **Conexiones a otras IAs.** Primer conector: **Manus** (API oficial v2). La clave va al almacén seguro del sistema y desde Ajustes se pueden enviar tareas; se abren en la web de Manus.
- **Adjuntos en el chat:** botón **+** sobre el cuadro de mensaje para añadir PDF, Markdown (`.md`) e imágenes (PNG, JPG, WEBP, GIF).
  - Los **PDF se convierten a Markdown antes** de que cualquier IA los consulte (un `## Página N` por página). Un PDF escaneado o protegido da un error claro en lugar de enviar un documento vacío.
  - Las **imágenes** se envían al proveedor elegido (Anthropic, OpenAI, Gemini, Ollama o servidores locales compatibles con OpenAI) y **solo en modo «IA directa»**. Las CLIs de IA no admiten imágenes y la app lo avisa antes de enviar.
  - Límites: 6 adjuntos por mensaje (4 imágenes), PDF/MD hasta 20 MB, imágenes hasta 5 MB, y ≈120 000 caracteres de Markdown por documento (se avisa si se recorta).
  - El contenido de los archivos no se escribe en los logs.
### Cambiado
- La lista de URLs que la app puede abrir incluye ahora `https://manus.im/app/` y `https://open.manus.ai/docs/`.
### Limitaciones conocidas
- La conversión de PDF extrae texto, no reconoce tablas ni maquetación compleja, y no hace OCR.
- El conector de Manus se probó con la forma de petición/respuesta de su documentación oficial, no contra una cuenta real. Si falla, abre un issue.

## [0.4.1] - 2026-12-17 (línea nueva, rama `beta`)
### Añadido
- Todo lo de la línea 0.4: **xtool**, modo **Turbo / Cauteloso**, **equipos enlazados**, **control remoto** y **CLI para Linux**.
- El soporte nativo de Windows de la 0.3.3.

## [0.3.3] - 2026-12-17 (estable, rama `main`)
### Añadido
- **Soporte nativo para Windows** ([#5](https://github.com/b0tk/OrchestaDEX/pull/5), `@ElNidea`): módulo `platform/` por SO, credenciales con DPAPI, PowerShell/ConPTY, Mica/Acrylic e instalador `.msi`.
- Sección de descargas en la web.

## [0.4.0-beta.1] - 2026-12-17 (pre-release)
### Añadido
- xtool, modo Turbo/Cauteloso, equipos enlazados (`crates/odx-core`), control remoto y CLI de Linux.

## [0.3.2] - 2026-12-16
### Corregido
- Descarga de Node.js con reintentos, espejo alternativo y errores detallados.
- El actualizador elige el instalador según la arquitectura de la CPU.
- Mensaje claro cuando falla TLS por un reloj del sistema incorrecto.

## [0.3.1] - 2026-12-16
### Añadido
- IA directa, auto-selección de modelo por tokens y paleta NovuVitae.

## [0.3.0] - 2026-12-16
### Añadido
- Actualizador dentro de la app y rediseño minimalista.
### Corregido
- Errores en los logins por navegador.

## [0.2.1] - 2026-12-16
### Añadido
- Runtime de Node.js gestionado para instalar las CLIs.

## [0.2.0] - 2026-12-16
### Añadido
- Logins PTY multiplataforma, actualizador desde GitHub y releases automáticos multi-SO.

## [0.1.0] - 2026-12-15
- Versión inicial.

[0.4.1]: https://github.com/b0tk/OrchestaDEX/releases/tag/v0.4.1
[0.3.3]: https://github.com/b0tk/OrchestaDEX/releases/tag/v0.3.3
[0.4.0-beta.1]: https://github.com/b0tk/OrchestaDEX/releases/tag/v0.4.0-beta.1
[0.3.2]: https://github.com/b0tk/OrchestaDEX/releases/tag/v0.3.2
[0.3.1]: https://github.com/b0tk/OrchestaDEX/releases/tag/v0.3.1
[0.3.0]: https://github.com/b0tk/OrchestaDEX/releases/tag/v0.3.0
[0.2.1]: https://github.com/b0tk/OrchestaDEX/tree/v0.2.1
[0.2.0]: https://github.com/b0tk/OrchestaDEX/releases/tag/v0.2.0
