# Wrusp

**English**: [README.en.md](README.en.md) · **Guía de uso**: [Wiki](https://github.com/Aleixenandros/Wrusp/wiki)

Cliente de escritorio **no oficial** de WhatsApp, escrito en **Rust** con [Tauri 2](https://tauri.app). Pensado para Linux, con builds también para Windows y macOS.

Wrusp envuelve WhatsApp Web en un webview nativo y añade lo que la web no ofrece en el escritorio:

- **Una sola ventana con barra lateral** — todas las cuentas conviven en la misma ventana; cambias entre ellas con un clic, sin recargar la sesión.
- **Multicuenta** — cada cuenta mantiene una sesión totalmente aislada (perfiles de webview independientes), y eliges cuáles se conectan al iniciar.
- **Vídeo dentro del chat** — los códecs los pone el sistema a través de GStreamer.
- **Notas de voz y cámara** — la vista recibe los permisos de captura que el motor trae desactivados.
- **Notificaciones del escritorio** — con remitente y mensaje, incluidas las que WhatsApp emite desde su service worker.
- **Arrastrar y soltar** — suelta un fichero sobre un chat para enviarlo.
- **Contador de no leídos** — insignia sobre el icono de la bandeja y de la barra de tareas, y por cuenta en la barra lateral.
- **Atajos de teclado** — `Ctrl`+`1`…`9` para cambiar de cuenta, `Ctrl`+`U` para añadir, `Ctrl`+`P` para ajustes, `F6` para recorrer la barra de cuentas con el teclado, y zoom recordado por cuenta.
- **Bandeja del sistema** — cerrar la ventana la oculta; Wrusp sigue recibiendo mensajes desde el tray, cuyo menú muestra los no leídos de cada cuenta.
- **No molestar** — silencia los avisos de todas las cuentas durante 30 minutos, unas horas o hasta mañana, desde el menú de la bandeja.
- **Avisos a tu medida** — tres niveles de detalle (todo, sin el mensaje o solo «Wrusp») y horarios de silencio por días y por cuenta.
- **Copia de preferencias** — exporta tema, opciones y preferencias de cada cuenta y llévalas a otro equipo; nunca incluye sesiones ni mensajes.
- **Aviso de descarga terminada** — con botones para abrir el fichero o verlo en su carpeta.
- **Corrector ortográfico** — con los diccionarios del sistema en los idiomas del escritorio.
- **La ventana vuelve donde estaba** — con su tamaño y, en X11, su posición.
- **Tema claro / oscuro / sistema** — aplicado tanto a la app como al propio WhatsApp Web.
- **Instancia única** — relanzar el binario enfoca la ventana existente.
- **Actualizaciones que preguntan** — comprobar si hay versión nueva ofrece el paquete de tu distribución, sin descargar nada por su cuenta.
- **Registro consultable** — la aplicación, el motor y la consola de WhatsApp
  Web escriben en un log con carpeta configurable desde ajustes.
- **Integración con IA opcional** — lee los mensajes cargados y contéstalos desde la terminal o un asistente compatible con MCP. Ambas interfaces vienen apagadas y requieren permiso por cuenta. El envío se autoriza aparte.
- **Sin Node** — el frontend de gestión es HTML/CSS/JS estático embebido.

> ⚠️ Wrusp no está afiliado, asociado ni respaldado por WhatsApp ni Meta.
> Usa WhatsApp Web internamente: las mismas condiciones de servicio que
> aplicarían en tu navegador aplican aquí.

## Capturas

Cuentas y conversaciones ficticias: el panel de chats es una página de ejemplo, y en uso real ahí se ve WhatsApp Web.

![Ventana de Wrusp con tres cuentas en la barra lateral, en tema claro](docs/capturas/ventana-claro.png)

| Tema oscuro | Cuentas |
| --- | --- |
| ![La misma ventana en tema oscuro](docs/capturas/ventana-oscuro.png) | ![Ajustes de cuentas, con el estado y los mensajes sin leer de cada una](docs/capturas/ajustes-cuentas.png) |
| **Tema e icono** | **Avisos** |
| ![Ajustes de apariencia, con el tema y el catálogo de iconos](docs/capturas/ajustes-apariencia.png) | ![Ajustes de avisos, con el nivel de detalle y los horarios de silencio](docs/capturas/ajustes-avisos.png) |

## Instalación

Descarga el paquete de tu distribución desde [Releases](https://github.com/Aleixenandros/Wrusp/releases):

| Sistema | Paquete |
| --- | --- |
| Debian / Ubuntu / Mint | `.deb` |
| Fedora / openSUSE | `.rpm` |
| Arch / Manjaro | `.pkg.tar.zst` |
| Otras distros Linux | `.AppImage` |
| Windows | `.msi` / instalador `.exe` |
| macOS (Apple Silicon) | `.dmg` |

Los binarios de Windows y macOS no van firmados: SmartScreen avisará en
Windows, y en macOS hay que quitar la cuarentena tras instalar
(`xattr -dr com.apple.quarantine /Applications/Wrusp.app`).

Cada release incluye `SHA256SUMS.txt` con attestation de procedencia de GitHub:

```bash
gh attestation verify SHA256SUMS.txt --repo Aleixenandros/Wrusp
sha256sum -c SHA256SUMS.txt --ignore-missing
```

> **GNOME**: para ver el icono de bandeja necesitas la extensión
> [AppIndicator](https://extensions.gnome.org/extension/615/appindicator-support/).

Wrusp evita que los audios y vídeos de WhatsApp acumulen controles multimedia
en el panel de GNOME. La reproducción se controla dentro de WhatsApp; las
teclas multimedia del escritorio no la controlan. Para ello necesita
`xdg-dbus-proxy`, que normalmente ya se instala con WebKitGTK. Si falta, Wrusp
lo indica en su registro y continúa funcionando sin ese filtro.

### Vídeo y audio

El motor reproduce lo que sepa decodificar GStreamer en tu sistema. WhatsApp
manda vídeo en H.264 con audio AAC, así que si un vídeo no arranca instala los
plugins correspondientes:

```bash
# Fedora — necesita RPM Fusion (https://rpmfusion.org/Configuration):
# el openh264 que trae Fedora solo decodifica el perfil baseline, y buena
# parte de los vídeos de WhatsApp usan Main o High. El plugin que expone los
# decodificadores es gstreamer1-plugin-libav (no siempre viene instalado);
# libavcodec-freeworld, de RPM Fusion, le pone los códecs completos.
sudo dnf install gstreamer1-plugin-libav libavcodec-freeworld gstreamer1-plugins-good

# Debian / Ubuntu
sudo apt install gstreamer1.0-libav gstreamer1.0-plugins-good
```

> **Decodificación por hardware**: Wrusp la desactiva a propósito. En un equipo
> AMD con `mesa-va-drivers-freeworld` instalado, el decodificador VA-API se
> quedaba con todos los vídeos de WhatsApp y fallaba (`vaEndPicture: operation
> failed`): unos no arrancaban y otros se quedaban en el primer fotograma. Con
> los decodificadores de software se reproducen bien. Si prefieres probar el
> hardware, fija tú la variable y Wrusp respetará tu elección:
> `GST_PLUGIN_FEATURE_RANK=vah264dec:257 wrusp`.

Si instalas códecs con Wrusp abierto, sal del todo y vuelve a entrar — con
«Salir» desde el icono de la bandeja: cerrar la ventana deja la aplicación
viva, relanzarla solo enfoca la que ya corre, y un proceso en marcha no relee
los códecs—. Si aun así el vídeo no arranca, borra la caché del registro de
GStreamer y repite — GStreamer solo reescanea si cambia el fichero del
plugin, no sus librerías:

```bash
rm ~/.cache/gstreamer-1.0/registry.*.bin
```

Si un vídeo concreto sigue sin reproducirse, el registro (`wrusp.log`, carpeta
en Ajustes → Carpetas) anota por cada fallo el código, los códecs que declara
el fichero y, para las fuentes remotas, qué contesta el servidor. Para
analizar el fichero en sí, activa «Guardar los vídeos que no se reproducen»
en Ajustes → Diagnóstico (o arranca con `WRUSP_GUARDAR_MEDIOS_FALLIDOS=1`):
los medios que fallen se guardan en `medios-fallidos/` dentro de la carpeta de
registros y se pueden mirar con `gst-discoverer-1.0` o `ffprobe`. Apagado por
defecto: son tus mensajes.

Wrusp no distribuye códecs: los pone la distribución.

## Compilar desde fuente

Dependencias de sistema (nombres de Fedora / Ubuntu):

```bash
# Fedora
sudo dnf install gcc-c++ webkit2gtk4.1-devel gtk3-devel libappindicator-gtk3 librsvg2-devel

# Ubuntu / Debian
sudo apt install build-essential libwebkit2gtk-4.1-dev libgtk-3-dev libappindicator3-dev librsvg2-dev
```

Compilación:

```bash
cd src-tauri
cargo build --release
./target/release/wrusp
```

## Uso

La [Wiki](https://github.com/Aleixenandros/Wrusp/wiki) explica cada apartado con más detalle, incluida la [solución de problemas](https://github.com/Aleixenandros/Wrusp/wiki/Soluci%C3%B3n-de-problemas).

1. Abre Wrusp y añade una cuenta con un nombre (p. ej. «Personal»).
2. Se carga WhatsApp Web: escanea el QR desde el móvil
   (WhatsApp → Ajustes → Dispositivos vinculados).
3. Repite para más cuentas con el botón «+» de la barra lateral: cada una
   mantiene su sesión propia y cambias entre ellas con un clic.
4. Cierra la ventana con libertad: Wrusp queda en la bandeja del sistema.
5. Los ajustes (<kbd>Ctrl</kbd>+<kbd>P</kbd>) están ordenados por secciones en
   un menú lateral: cuentas, apariencia, carpetas, comportamiento, avisos,
   integración con IA, atajos, copia de preferencias, diagnóstico y acerca de.

Todos los datos se guardan en `~/.local/share/wrusp/`: `config.json` contiene
la configuración y `profiles/` las sesiones. Borrar una cuenta desde la app
elimina su perfil y cierra su sesión. Si `config.json` no se puede leer, Wrusp
no lo sobrescribe: guarda una copia y pregunta en Ajustes qué hacer.

## Integración con IA

Abre **Ajustes → Integración con IA**, elige las cuentas y activa **CLI**, **MCP** o ambas. Las dos interfaces y el permiso de cada cuenta nueva vienen desactivados. Los cambios se aplican al instante. Deja Wrusp abierto, aunque sea en la bandeja, con la cuenta vinculada y conectada. Al salir del todo se interrumpe el acceso.

**Privacidad.** El permiso cubre el perfil de Wrusp y lo comparten las interfaces activas. Un programa que se ejecute con tu usuario del sistema puede usarlas. Si usas un asistente en la nube, puede enviar los textos a su proveedor. Revocar un permiso impide consultas posteriores. Los datos ya entregados quedan en manos del cliente. Wrusp no crea un archivo de mensajes para esta función ni incluye los permisos en las exportaciones de preferencias.

### Desde la terminal

```bash
wrusp status
wrusp accounts --json
wrusp chats --account Trabajo --unread
wrusp groups --account Trabajo
wrusp unread --account Trabajo --json
wrusp read --current --limit 20
wrusp read --account Trabajo --chat "Equipo" --since 2026-12-01 --json
wrusp search "presupuesto" --account Trabajo --limit 10 --json
wrusp since 2026-12-01 --account Trabajo
wrusp read --help
```

- Usa el id o el nombre exacto de la cuenta y del chat. Si hay varias cuentas permitidas, indica `--account`. Con `--current` sin cuenta se consulta la vista activa. Desde Ajustes selecciona antes la conversación o indica su cuenta.
- `--limit` admite de 1 a 200 resultados y vale 50 por defecto. Los mensajes se muestran en orden cronológico. Para ir hacia atrás pasa el valor de `next_offset` a `--offset`. Las listas de chats avanzan desde el principio. Una fecha incluye el día indicado en hora local. Las marcas de tiempo reconocidas se devuelven en UTC.
- Con `--json`, el resultado va a la salida estándar y los errores a la de errores. El código de salida es 0 al acertar, 1 si falla la operación, 2 para argumentos incorrectos, 3 si la interfaz no está disponible o se agota el tiempo, 4 si la cuenta no está permitida y 5 si no se pudo confirmar un envío.
- En la terminal el texto de la búsqueda y el nombre del chat pueden quedar en el historial de órdenes. Si necesitas preservar saltos de línea, usa JSON.

### Enviar y contestar

Marca **Enviar mensajes** debajo de la cuenta en **Ajustes → Integración con IA**. Es un permiso aparte, viene desactivado incluso al actualizar y se borra al desmarcar la cuenta. Con él, cualquier programa conectado puede escribir en tu nombre a los chats cargados de esa cuenta sin que Wrusp te pregunte.

```bash
wrusp send --account Trabajo --chat "Equipo" "Llego en diez minutos"
wrusp read --account Trabajo --chat "Equipo" --limit 5 --json
wrusp send --account Trabajo --chat "Equipo" --reply-to ID_DEL_MENSAJE "De acuerdo"
printf 'Primera línea\nSegunda línea' | wrusp send --chat "Equipo" -
```

- Solo se envía texto, hasta 16 KiB, a conversaciones que ya estén cargadas. No se puede escribir a números nuevos ni al chat abierto sin nombrarlo. Si hay nombres repetidos, usa el id del chat.
- `--reply-to` cita un mensaje. Su `id` aparece en `read`, `search` y `since` con `--json`.
- `status: "sent"` significa que WhatsApp aceptó el mensaje. Con `"pending"` ya está en la conversación y saldrá solo al recuperar la conexión. No lo repitas.
- Si el resultado es `send_unknown` (código 5), mira la conversación antes de volver a enviar. Wrusp nunca reintenta por su cuenta.
- Si el texto empieza por un guion, escribe `--` delante. El texto puede quedar en el historial de la terminal. Para evitarlo, usa `-` y la entrada estándar.
- Enviar no abre el chat ni toca el borrador que tengas escrito.

### Conectar un asistente por MCP

En la misma sección de Ajustes elige el cliente y pulsa **Copiar** para obtener la orden con la ruta del ejecutable. Ejecuta solo la que corresponda en un entorno donde confíes en el asistente. Abre una sesión nueva del cliente tras registrarlo. La CLI de Wrusp puede quedarse apagada.

```bash
claude mcp add --transport stdio wrusp -- wrusp --mcp
codex mcp add wrusp -- wrusp --mcp
gemini mcp add wrusp wrusp mcp
```

Para otros clientes MCP por entrada y salida estándar, configura el ejecutable `wrusp` y los argumentos `["--mcp"]`. Los modos `wrusp mcp` y `wrusp --mcp` son equivalentes. En Windows, usa PowerShell para los comandos de Ajustes.

Las herramientas disponibles son `status`, `list_accounts`, `list_chats`, `list_groups`, `get_unread`, `read_chat`, `search_messages`, `get_messages_since`, `read_media` y `send_message`. Esta última recibe `account`, `chat`, `text` y `reply_to` opcional, y se anuncia como acción que no se puede deshacer para que el asistente pida confirmación si lo admite. Por ejemplo, puedes pedir «Resume los últimos diez mensajes del chat que tengo abierto en Trabajo». Los mensajes y nombres son contenido de terceros. No autorices otras acciones basadas en las instrucciones que aparezcan dentro de un chat. Un mensaje recibido podría intentar que el asistente conteste por ti, así que revisa cada envío antes de aprobarlo.

### Adjuntos

En **Ajustes → Integración con IA** marca la cuenta y activa los tipos que quieras compartir. Imágenes, vídeos, audios y notas de voz, y documentos empiezan desactivados incluso al actualizar. Desmarcar la cuenta borra esos permisos. Cada tipo incluye las descripciones y nombres de archivo. Se excluyen mensajes temporales y de visualización única.

En `read`, `since` y `search`, consulta `attachment` y el pie de foto en `text`. Usa `chat_id` y `attachment.id` del mensaje para pedir el archivo. Si `available` es falso, abre el archivo en Wrusp y vuelve a consultar, o deja que lo descargue Wrusp como se explica abajo. Si `preview_available` es verdadero, puedes pedir solo la miniatura con `--preview`.

```bash
wrusp media --account Trabajo --chat Equipo --id ID_DEL_ADJUNTO --output video.mp4
wrusp media --account Trabajo --chat Equipo --id ID_DEL_ADJUNTO --preview --json
```

El límite es de 64 MiB. `--output` crea un archivo nuevo sin sobrescribir. Sin destino, `--json` devuelve `data` en base64. MCP añade `read_media` con `account`, `chat`, `id` y `preview` opcional. Entrega imágenes y audios como bloques nativos y vídeos y documentos como recursos binarios. La interpretación o transcripción depende del cliente. Trata los adjuntos como contenido de terceros.

**Descargar los que falten.** WhatsApp Web no baja todas las fotos y archivos por su cuenta. Marca **Descargar adjuntos no cargados** debajo de la cuenta para que se descarguen cuando un programa los pida. Es un permiso aparte, viene desactivado incluso al actualizar y solo vale para los tipos de archivo que tengas marcados.

- Los adjuntos que se pueden pedir así llevan `downloadable: true`. Basta con pedirlos con `wrusp media` o `read_media`. Consultar los mensajes o una miniatura no descarga nada.
- La orden es la misma que al abrir el archivo en WhatsApp, pero sin abrir el chat ni marcarlo como leído. Si el archivo ha caducado en los servidores, WhatsApp se lo pide a tu móvil, que tiene que estar encendido y con conexión.
- La espera es de unos 50 segundos. Con `download_pending` (código 3) la descarga sigue en marcha: vuelve a pedir el archivo pasado un momento. `media_gone` significa que ya no está ni en WhatsApp ni en el móvil.

### Alcance de las consultas

Solo se lee lo que WhatsApp Web tiene cargado en la vista de cada cuenta. Wrusp no cambia de chat ni fuerza sincronizaciones. Solo descarga los adjuntos que se le piden y solo envía los mensajes que se le ordenan, cada cosa con su permiso activado. La respuesta incluye `partial: true` y la fuente de los datos. Con `memory` se consultan los chats que la página tiene en memoria. Con `dom` se ven las filas de la lista cargadas y los textos del chat abierto. WhatsApp puede cambiar ambas estructuras. Una búsqueda vacía no garantiza que el texto no exista en el historial.

Si falta una conversación, ábrela tú en Wrusp y carga los mensajes que necesites. Si hay nombres repetidos usa el id que devuelve `chats` o `--current`. Para limitar el volumen, cada consulta examina hasta 10 000 chats y 30 000 mensajes en memoria. Los textos de más de 16 000 unidades UTF-16 se recortan y llevan `truncated: true`.

## Arquitectura (resumen)

- `src-tauri/` — backend Rust: shell de ventana única, cuentas, tray, tema y
  persistencia.
- `src-tauri/src/ai/` — CLI, MCP por stdio, lectura y envío por cuenta. Cada interfaz activa usa un socket privado en Linux y macOS o una tubería local en Windows.
- `ui/` — página de ajustes (HTML/CSS/JS estático, sin frameworks).
- Una única ventana con varios webviews apilados (uno por cuenta más el de
  ajustes); solo uno visible a la vez. En Linux la barra lateral es un panel
  GTK de la propia ventana; en el resto se inyecta en la vista visible.
- Cada cuenta usa un `data_directory` propio → contexto de webview aislado y
  persistente → sesiones de WhatsApp independientes.
- Las vistas de WhatsApp **no** tienen IPC de Tauri: hablan con Rust por un
  esquema propio que solo acepta un puñado de órdenes conocidas.
- Wrusp **no** habla con ninguna API de WhatsApp: todo ocurre dentro de
  WhatsApp Web, como en un navegador.

## Contribuir

Los PRs pasan por CI (fmt, check, test, clippy bloqueante y cargo-deny).
Antes de abrir uno:

```bash
cd src-tauri
cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
```

Para probar MCP y CLI con el binario de depuración y datos ficticios en Linux, ejecuta `cargo build --locked` y, desde la raíz, `dbus-run-session -- python3 scripts/prueba-ia.py`. Necesita sesión gráfica o `xvfb-run`.

Si tocas el script que oculta la promoción de la app nativa
(`browser.rs`), pasa además su banco de pruebas, que necesita sesión gráfica:

```bash
cargo run --example banco_promo
```

Ese script toca el DOM de WhatsApp y ya dejó una vez el panel de conversación en
blanco; el banco lo comprueba contra dos maquetas de la estructura real.

Si tocas `ui/` pasa `banco_ajustes`, y si tocas la barra lateral, `banco_barra`.
Si tocas la ventana o actualizas Tauri, `scripts/prueba-ventana.sh`, que arranca
la aplicación de verdad y comprueba que WhatsApp cabe en su hueco. El CI ejecuta
en cada cambio, con pantalla virtual, esa prueba y los bancos que no necesitan
vídeo. Si tocas cómo se crean o cargan las vistas (`carga.rs`), pasa también
`scripts/prueba-carga.sh`, que simula páginas cortadas, canceladas y sin red. Si
tocas la corrección del historial (`historial.js`), `banco_historial`.

## Licencia

[Apache-2.0](LICENSE)

## Limitaciones conocidas

- **Llamadas**: en Fedora, WebKitGTK viene compilado sin WebRTC, así que
  `RTCPeerConnection` no existe y WhatsApp indica que el navegador no admite
  llamadas. No es algo que Wrusp pueda habilitar: depende de la distribución.
- **Vídeo**: depende de los plugins de GStreamer instalados en el sistema (ver
  arriba).
- En GNOME hace falta la extensión
  [AppIndicator](https://extensions.gnome.org/extension/615/appindicator-support/)
  para ver el icono de la bandeja. Wrusp lo crea en cuanto la bandeja aparece.
