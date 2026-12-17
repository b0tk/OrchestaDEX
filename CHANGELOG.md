# Changelog

Todos los cambios relevantes de OrchestaDex. El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y el proyecto usa [versionado semántico](https://semver.org/lang/es/).

Las notas detalladas y los instaladores de cada versión están en [Releases](https://github.com/b0tk/OrchestaDEX/releases).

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
