# Changelog

Todos los cambios relevantes de OrchestaDex. El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y el proyecto usa [versionado semántico](https://semver.org/lang/es/).

Las notas detalladas y los instaladores de cada versión están en [Releases](https://github.com/b0tk/OrchestaDEX/releases).

## [0.5.0] - 2026-12-18 (rama `Beta5`, pendiente de publicar)
### Cambiado
- **Actualización de interfaz:** nueva paleta desaturada (el acento neón `#00ffbb` pasa a un verde-grisáceo `#5fb8a0` en toda la app) y brillos/sombras reducidos para bajar la carga visual general, manteniendo la estructura de paneles existente (barra lateral, centro de chat, panel derecho de código/terminal/logs).
### Añadido
- **Apariencia** en Ajustes: tema **Automático / Oscuro / Claro** y **tamaño de texto** (Pequeño/Normal/Grande/Muy grande), guardados solo en este equipo (`localStorage`), sin tocar el backend de Rust.
### Notas
- Sin cambios de backend (Rust/Tauri); todo el trabajo es de `ui/` (CSS + un módulo nuevo `ui/v050.js`).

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
