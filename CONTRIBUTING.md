# Contribuir a OrchestaDex

¡Gracias por tu interés en mejorar **OrchestaDex**!

## Flujo de desarrollo

1. Haz un fork del repositorio original: `https://github.com/b0tk/OrchestaDEX`
2. Instala las dependencias:
   ```bash
   npm install
   ```
3. Realiza tus cambios manteniendo la compatibilidad multiplataforma (`macOS 11.3+`, `Windows`, `Linux`).
4. Verifica los tests antes de abrir un Pull Request:
   ```bash
   node --test scripts/orchestrator-core.test.mjs
   cd src-tauri && cargo test
   ```
5. Si modificas la interfaz o el bundle de `ui/src/`, compila para confirmar que no hay errores:
   ```bash
   npm run build:ui
   ```

## Reglas de Licencia

Al contribuir o distribuir forks de este proyecto aceptas los términos de [LICENSE](./LICENSE):
- Uso estrictamente **no comercial**.
- Conservar el nombre **OrchestaDex** y la atribución al repositorio original `https://github.com/b0tk/OrchestaDEX`.
