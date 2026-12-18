# OrchestaDex CLI (Linux, sin interfaz) · beta 0.4.0

Versión 100% terminal de OrchestaDex para servidores, VMs y contenedores (Proxmox CT, etc.).
Entrega un **código de enlace** para conectar de forma cifrada todos tus escritorios OrchestaDex,
otras CLIs y tu teléfono (control remoto + chat).

## Instalación

```bash
tar xzf orchestadex-cli-linux-x86_64.tar.gz
sudo install orchestadex-cli/orchestadex-cli /usr/local/bin/
orchestadex-cli serve --project /srv/mi-proyecto
```

`serve` muestra algo así:

```
  Código de enlace:  ODX-K7QM-4XTP-9WRD-HZ2C
  Dirección:         192.168.1.50:47800
```

- **Escritorio:** Equipos → Enlazar con código → `192.168.1.50:47800` + código.
- **Otra CLI:** `orchestadex-cli pair 192.168.1.50:47800 ODX-...`
- **Teléfono:** abre `http://192.168.1.50:47800` en la misma red y escribe el código.

El código dura 15 minutos y sirve para varios equipos. Pulsa Enter (o `orchestadex-cli code`) para otro.

## Comandos

| Comando | Qué hace |
|---|---|
| `serve [--port] [--project] [--mode]` | Activa el enlace y muestra el código |
| `code` | Pide un código nuevo al servicio en marcha |
| `pair <host> <código>` | Enlaza este equipo con otro |
| `peers` / `unpair <equipo>` | Lista o quita equipos enlazados |
| `discover` | Busca OrchestaDex en la red local |
| `ask <equipo> "tarea" [--project] [--chat]` | Ejecuta una tarea en otro equipo y muestra la salida |
| `run "tarea"` | Ejecuta una tarea de IA aquí |
| `mode turbo\|cauteloso` | Modo de acceso (ver abajo) |
| `account [login]` / `register` | Asocia tu cuenta GitHub y registra el equipo en un gist privado |
| `xtool status\|install\|setup\|new <App>\|dev` | xtool para apps de iPhone |
| `service` | Imprime una unidad systemd para dejarlo como servicio |

## Modos de acceso

- **Turbo:** acceso completo; la IA (claude, codex o gemini) aplica todo sin preguntar y termina con un resumen.
- **Cauteloso** (por defecto): la IA no toca archivos; propone los cambios y tú decides aplicarlos (en el teléfono, botón *Aplicar cambios*).

## Seguridad

- El código nunca viaja por la red: ambos lados derivan de él una clave (SHA-512) y los mensajes van cifrados con XSalsa20-Poly1305 (NaCl secretbox).
- Al enlazar, cada equipo recibe una clave propia de 256 bits; el código deja de ser necesario.
- Cada mensaje lleva hora e id único (anti-repetición). Tras 5 intentos fallidos el código se invalida.
- Las claves se guardan en `~/.orchestadex/peers.json` con permisos 600.
- Beta: la página del control remoto se sirve por HTTP en la LAN; úsala solo en redes de confianza (o por VPN, p. ej. WireGuard/Tailscale).

Requiere tener instaladas y con sesión las CLIs de IA que quieras usar (`claude`, `codex`, `gemini`).
