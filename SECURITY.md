# Política de seguridad

## Versiones con soporte

| Versión | Soporte |
|---|---|
| 0.4.x (línea nueva) | ✅ Correcciones de seguridad |
| 0.3.x (estable) | ✅ Correcciones de seguridad |
| < 0.3 | ❌ Sin soporte, actualiza |

## Reportar una vulnerabilidad

**No abras un issue público** para vulnerabilidades de seguridad.

Usa el reporte privado de GitHub: **[Security → Report a vulnerability](https://github.com/b0tk/OrchestaDEX/security/advisories/new)**.

Incluye, si puedes:

- La versión y el sistema operativo afectados.
- Los pasos para reproducirlo o una prueba de concepto.
- El impacto (fuga de credenciales, ejecución remota, escalada, etc.).

Respondemos en un plazo de **7 días**. Coordinaremos contigo la publicación del aviso cuando exista una corrección.

## Áreas sensibles

Parte del código se escribió con asistencia de IA (ver [AI_DISCLOSURE.md](./AI_DISCLOSURE.md)). Agradecemos especialmente que se audite:

- El almacenamiento de credenciales (Keychain, DPAPI, archivos `0600`).
- La criptografía y la red entre equipos enlazados (`crates/odx-core`).
- La ejecución de comandos (xtool, terminal PTY, SSH).
- El actualizador integrado y las descargas de Node.js.
