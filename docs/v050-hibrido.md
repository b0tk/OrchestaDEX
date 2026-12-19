# v0.5.0 — Comparativa de funciones y decisiones

Referencia de organización (no de recursos): app de escritorio de chat con IA frente a OrchestaDex.

| Función | App de chat de referencia | OrchestaDex hoy | Decisión |
|---|---|---|---|
| Historial con búsqueda | Barra lateral con buscador | Lista de chats sin buscador | **Adoptar** (buscador local) |
| Proyectos | Agrupan chats y archivos | Workspace/proyecto abierto | **Conservar** y mostrar en la barra lateral |
| Biblioteca de archivos y artefactos | Sección propia | No existe | **Adoptar** (`library.js`) |
| Estilos de respuesta | Selector de estilo | Presets del orquestador | **Conservar** presets |
| Conectores | Integraciones | Conectores propios | **Conservar** |
| Adjuntar archivo | Menú «+» | Botón `#btn-attach` (PDF, MD, imagen) | **Adoptar** menú «+» |
| Pegar imagen (⌘V) / arrastrar | Sí | No | **Adoptar** |
| Captura de pantalla | Sí | No | **Adoptar** (`screencapture` de macOS) |
| Atajo global / dictado | Sí | No | **Descartar** por ahora (fuera de alcance) |
| Chat directo vs. orquestación | Solo chat | IA directa + Planner/Exec/Review | **Conservar** y hacer visible el selector |
| SSH, terminal, editor, Skills | No | Sí | **Conservar**; panel derecho bajo demanda |
| Modo claro/oscuro | Sí | Roto en 0.5.0 | **Corregir** (variables de color + tema de ventana) |
| Idiomas | Varios | Solo español | **Adoptar** (es/en) |

Los textos, iconos y marca son propios del proyecto; los iconos provienen de Lucide (MIT).
