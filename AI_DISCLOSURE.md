# Uso de Inteligencia Artificial en OrchestaDex

OrchestaDex es un orquestador de IAs y **también se ha desarrollado con ayuda de IAs**. Lo explicamos aquí para que cualquier persona que use, audite o contribuya al proyecto sepa qué partes del código revisar con más atención.

> **En resumen:** una parte importante del código se generó o refactorizó con asistentes de programación basados en IA. Los mantenedores humanos lo revisaron, pero **pueden quedar errores que no se hayan detectado**. Si encuentras un bug, [publícalo como issue](https://github.com/b0tk/OrchestaDEX/issues/new/choose) para que se pueda verificar y corregir en público.

## Mantenedores humanos

| Persona | Rol |
|---|---|
| [Claudio Perez (`@b0tk`)](https://github.com/b0tk) | Autor original y mantenedor. Revisa y publica cada release. |
| [MauJara (`@ElNidea`)](https://github.com/ElNidea) | Contribuidor: soporte y experiencia nativa en Windows ([#5](https://github.com/b0tk/OrchestaDEX/pull/5)). |

Las IAs se usan como **herramientas**, no como autoras. Las personas mantenedoras son responsables del código publicado.

## Partes desarrolladas con asistencia de IA

Esta tabla recoge los cambios que se hicieron con un asistente de IA (generación, refactor o documentación) y luego se revisaron a mano:

| Versión / cambio | Áreas del código | Tipo de asistencia |
|---|---|---|
| **v0.2.1**: runtime de Node.js gestionado | `src-tauri/src/node_runtime.rs`, `auth.rs`, `discovery.rs` | Generación de código |
| **v0.3.0**: logins, actualizador integrado, rediseño | `src-tauri/src/auth.rs`, `updater.rs`, `lib.rs`, `ui/app.js`, `ui/index.html`, `ui/styles.css` | Generación y refactor |
| **v0.3.1**: IA directa, auto-selección por tokens, paleta | `src-tauri/src/ai.rs`, `usage.rs`, `ui/` | Generación de código |
| Actualizador por arquitectura de CPU | `src-tauri/src/updater.rs` | Generación de código |
| **v0.3.2**: descarga de Node.js con reintentos y espejo | `src-tauri/src/node_runtime.rs` | Generación de código |
| Errores TLS por reloj del sistema | `src-tauri/src/auth.rs` | Generación de código |
| CI: builds por tag, DMG Intel, publicación tolerante a fallos | `.github/workflows/ci.yml` | Generación de código |
| **v0.4.x**: xtool, modo Turbo/Cauteloso, equipos enlazados, control remoto, CLI de Linux | `crates/odx-core/**`, `cli/**`, `src-tauri/src/link.rs`, `src-tauri/src/ai.rs`, `ui/v040.js` | Generación de código (módulos nuevos completos) |
| **v0.4.2**: ajustes (mantener despierto, perfil, conexiones), adjuntos en el chat (PDF → Markdown, imágenes), conector de Manus | `src-tauri/src/attachments.rs`, `keepawake.rs`, `prefs.rs`, `connectors.rs`, `ai.rs`, `lib.rs`, `updater.rs`, `ui/v042.js`, `ui/src/orchestrator-core.js`, `ui/app.js`, `ui/index.html`, `ui/styles.css`, tests asociados | Generación de código (módulos nuevos completos) con pruebas escritas junto al código |
| **v0.5.0**: actualización de interfaz (paleta desaturada, modo claro corregido, menú «+» con capturas, pegar y arrastrar imágenes, biblioteca, buscador de chats, idiomas es/en/pt) | `ui/styles.css`, `ui/index.html`, `ui/app.js`, `ui/v042.js`, `ui/v050.js`, `ui/v050-composer.js`, `ui/library.js`, `ui/i18n.js`, `ui/icons.js`, `src-tauri/src/attachments.rs`, `prefs.rs`, `lib.rs`, `scripts/*.test.mjs`, tests asociados | Generación de código (módulos nuevos completos) con pruebas escritas junto al código |
| **v0.5.1**: bucles de IA (repetición hasta `LOOP_DONE`, tope de vueltas, detección de salida repetida, presupuesto y cancelación) e instalador WebView2 offline para Windows | `crates/odx-core/src/loop_ctrl.rs`, `src-tauri/src/ai.rs`, `prefs.rs`, `lib.rs`, `ui/app.js`, `ui/index.html`, `ui/styles.css`, `ui/i18n.js`, tests asociados | Generación de código (módulo nuevo `loop_ctrl.rs` con pruebas) y revisión a mano |
| **v0.5.2**: ahorro nativo de tokens (índice de skills, tope de contexto, ventana de historial), Discord Rich Presence y retiro del panel de Equipos | `src-tauri/src/tokens.rs`, `discord.rs`, `access.rs`, `ai.rs`, `skills_plugins.rs`, `project_config.rs`, `gentle.rs`, `prefs.rs`, `lib.rs`, `ui/v040.js`, `ui/v042.js`, tests asociados | Generación de código (módulo `tokens.rs` con pruebas) y revisión a mano |
| **v0.6.0**: nueva imagen sobria estilo app de escritorio de Claude (barra lateral a toda altura, menú de usuario, saludo con serifa, campo de mensaje rediseñado) | `ui/v060.css`, `ui/v060.js`, `ui/index.html`, `ui/i18n.js`, `scripts/*.test.mjs` | Generación de código y revisión visual con capturas |
| Documentación, sitio web y archivos de comunidad | `README.md`, `docs/**`, `AI_DISCLOSURE.md`, `CONTRIBUTING.md`, `SECURITY.md`, `.github/**` | Redacción y maquetación |

Lo escrito a mano o sin uso conocido de IA:

- La concepción, el diseño del producto, la licencia y las decisiones de arquitectura (`@b0tk`).
- El soporte para Windows (`src-tauri/src/platform/**`, DPAPI, ConPTY, Mica/Acrylic, instalador `.msi`), aportado por `@ElNidea` en [#5](https://github.com/b0tk/OrchestaDEX/pull/5).

Esta lista es un **mínimo**: si dudas de cualquier archivo, trátalo como asistido por IA y revísalo.

### Zonas sensibles que merecen revisión extra

En estas áreas un error puede afectar a la seguridad o a los datos del usuario. Son las más importantes de auditar:

- **Credenciales y autenticación:** `src-tauri/src/auth.rs`, `src-tauri/src/platform/` (Keychain, DPAPI, archivos `0600`).
- **Criptografía y red entre equipos:** `crates/odx-core/src/crypto.rs`, `identity.rs`, `server.rs`, `client.rs`, `peers.rs`.
- **Ejecución de comandos y terminal:** `crates/odx-core/src/runner.rs`, `xtool.rs`, `src-tauri/src/terminal.rs`, `ssh.rs`.
- **Actualizador y descargas:** `src-tauri/src/updater.rs`, `node_runtime.rs`.
- **Archivos adjuntos (entrada no confiable):** `src-tauri/src/attachments.rs` interpreta PDF e imágenes elegidos por el usuario (la librería de PDF puede fallar con archivos malformados; se aísla con `catch_unwind`).
- **Claves de conectores y red:** `src-tauri/src/connectors.rs` (API key de Manus) y la lista de URLs permitidas en `updater.rs`.
- **Procesos del sistema:** `src-tauri/src/keepawake.rs` lanza y termina `caffeinate`.

## Cómo reportar un bug (sobre todo en código generado por IA)

1. Abre un issue con la plantilla **🐞 Reporte de bug** y marca si crees que el fallo está en código asistido por IA.
2. Si es una **vulnerabilidad de seguridad**, no la publiques en un issue: sigue [SECURITY.md](./SECURITY.md).
3. Cada bug confirmado recibe la etiqueta `ai-generated` (si aplica) y `needs-verification` hasta que alguien lo reproduce. Así todo el proceso queda público y se puede seguir.

## Política para contribuciones

Se aceptan PRs hechos con ayuda de IA, con estas condiciones:

- Indica en la plantilla del PR **si usaste IA y en qué partes**.
- **Entiende y prueba** el código que envías: ejecuta los tests (`node --test scripts/orchestrator-core.test.mjs` y `cargo test`).
- No pegues secretos, tokens ni datos privados en prompts o en el código.
- La persona que abre el PR es responsable de su contenido, aunque lo haya generado una IA.
