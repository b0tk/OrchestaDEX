# Changelog

Todos los cambios relevantes de OrchestaDex. El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y el proyecto usa [versionado semántico](https://semver.org/lang/es/).

Las notas detalladas y los instaladores de cada versión están en [Releases](https://github.com/b0tk/OrchestaDEX/releases).

## [0.4.2] - 2026-12-18 (rama `beta`)
### Añadido
- **Ajustes** (botón ⚙ de la cabecera o pestaña *Ajustes*):
  - **No dejar que el equipo entre en reposo** mientras OrchestaDex está abierto (macOS con `caffeinate`, Windows con `SetThreadExecutionState`, Linux con `systemd-inhibit`). Al cerrar la app todo vuelve a la normalidad.
  - **Perfil de usuario**: nombre, área a la que te dedicas, rol, nivel, idioma, herramientas y notas. Las IAs lo reciben para adaptar sus respuestas. Se puede **cargar** desde un `.json`, `.md` o `.txt` y exportar.
  - **Otras IAs**: DeepSeek, Groq, Mistral, OpenRouter, xAI Grok y Perplexity como modelos de chat (aparecen en el selector y en el orquestador), cualquier API compatible con OpenAI, y herramientas de vídeo, presentaciones, imagen y audio (Manus, Gamma, Canva, Runway, HeyGen, Synthesia, Luma, Midjourney, Ideogram, ElevenLabs) con acceso directo y prompts preparados. Las claves se guardan en el llavero del sistema.
- **Adjuntos en el chat**: botón **+** encima del cuadro de texto.
  - Los **PDF se convierten primero a Markdown** y la IA consulta ese Markdown (se puede abrir para revisarlo).
  - Markdown, texto y código se adjuntan tal cual.
  - **Imágenes** (PNG, JPG, GIF, WEBP): se envían como imagen a Claude, Gemini, OpenAI, Ollama y APIs compatibles, y como ruta a las CLIs. También se pueden pegar o arrastrar.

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
