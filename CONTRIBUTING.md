# Contribuir a OrchestaDex

¡Gracias por tu interés en mejorar **OrchestaDex**! Hay muchas formas de ayudar: reportar bugs, verificar reportes ajenos, mejorar la documentación o enviar código.

> Parte del código de este proyecto se escribió con asistencia de IA. Lee [AI_DISCLOSURE.md](./AI_DISCLOSURE.md): **verificar y reportar bugs es una de las contribuciones más valiosas**.

## Reportar bugs

1. Busca primero en los [issues existentes](https://github.com/b0tk/OrchestaDEX/issues).
2. Abre uno nuevo con la plantilla **🐞 Reporte de bug**. Indica la versión, el sistema operativo y los pasos para reproducirlo.
3. Las vulnerabilidades de seguridad van por [SECURITY.md](./SECURITY.md), nunca en un issue público.

## Verificar bugs

Los issues con la etiqueta [`needs-verification`](https://github.com/b0tk/OrchestaDEX/labels/needs-verification) esperan que alguien los reproduzca. Comenta si lo reprodujiste (con tu SO y versión) o si no pudiste.

## Ramas y versiones

| Rama | Uso |
|---|---|
| `main` | Línea estable (0.3.x). Es la rama por defecto y desde ella se publica la web. |
| `beta` | Línea nueva (0.4.x), con funciones en prueba. |
| `feat/*`, `fix/*`, `docs/*` | Ramas de trabajo. Se abren como PR contra `main` o `beta`. |

Los releases se publican **creando un tag `vX.Y.Z`**, que dispara el workflow de build multiplataforma.

## Flujo de desarrollo

1. Haz un fork de `https://github.com/b0tk/OrchestaDEX` y crea una rama (`fix/descripcion-corta`).
2. Instala las dependencias:
   ```bash
   npm install
   ```
3. Haz tus cambios manteniendo la compatibilidad con **macOS 11.3+, Windows y Linux**.
4. Ejecuta los tests:
   ```bash
   node --test scripts/orchestrator-core.test.mjs
   cd src-tauri && cargo test
   ```
5. Si tocas `ui/src/`, compila el bundle:
   ```bash
   npm run build:ui
   ```
6. Abre el PR y rellena la plantilla, incluida la sección de **uso de IA**.

## Estilo de commits

Usamos un formato tipo [Conventional Commits](https://www.conventionalcommits.org/es/):

```
feat(windows): soporte para ConPTY
fix(auth): reintentar el login si caduca el código
docs: guía de instalación en Linux
```

## Reglas de licencia

Al contribuir aceptas los términos de [LICENSE](./LICENSE):

- Uso estrictamente **no comercial**.
- Conservar el nombre **OrchestaDex** y la atribución al repositorio original `https://github.com/b0tk/OrchestaDEX`.

Lee también el [Código de conducta](./CODE_OF_CONDUCT.md).
