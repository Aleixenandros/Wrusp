# Registro de cambios

Todas las novedades destacables de Wrusp.

Los enlaces de descarga de cada versión están en [Releases](https://github.com/Aleixenandros/Wrusp/releases).

## [0.8.0] — 2026-12-31

### Añadido

- **Los asistentes y la terminal pueden pedir fotos y archivos que WhatsApp aún no ha descargado.** Hasta ahora había que abrirlos antes a mano en Wrusp. Con el permiso nuevo «Descargar adjuntos no cargados», debajo de cada cuenta en Ajustes, WhatsApp Web los descarga cuando un programa los pide con `wrusp media` o `read_media`, sin abrir el chat ni marcarlo como leído. Viene desactivado, también al actualizar, y solo vale para los tipos de archivo que tengas marcados.
- **Los mensajes dicen qué adjuntos se pueden descargar.** Llevan `downloadable: true`, y `wrusp accounts --json` indica en `download` si la cuenta tiene el permiso. Consultar los mensajes o una miniatura no descarga nada.
- **Avisos claros cuando un archivo tarda o ya no está.** La espera es de unos 50 segundos. Con `download_pending` la descarga sigue en marcha y basta con volver a pedirlo. Si el archivo ha caducado en los servidores, WhatsApp se lo pide al móvil, y `media_gone` avisa de que tampoco está allí.

### Seguridad

- **zbus 5.19.2 y 6.11.1, y zvariant 5.15.2** ([RUSTSEC-2026-0740](https://rustsec.org/advisories/RUSTSEC-2026-0740) y [RUSTSEC-2026-0741](https://rustsec.org/advisories/RUSTSEC-2026-0741)): un solo mensaje de otro programa podía cortar la conexión con el escritorio, que es por donde salen los avisos, o gastar mucha memoria.

## [0.7.4] — 2026-12-28

### Corregido

- **Al vincular una cuenta ya no se pierden los mensajes más recientes.** El móvil manda el historial en bloques. Si un solo mensaje de un bloque tenía un guion bajo en su identificador, WhatsApp Web descartaba el bloque entero y lo daba por copiado, sin avisar: faltaban chats y mensajes de los últimos días, y volver a vincular no servía de nada. Wrusp corrige esos identificadores antes de que WhatsApp guarde el bloque y anota en el registro cuántos ha encontrado. Si ya te faltan mensajes, vuelve a vincular la cuenta con esta versión.
- **Cambiar el tema ya no recarga WhatsApp.** Cada cambio entre claro, oscuro y automático recargaba todas las cuentas abiertas y cortaba lo que estuvieran haciendo. Ahora el tema se cambia al momento, como desde los ajustes de WhatsApp.
- **Una cuenta ya no se queda en blanco si WhatsApp no termina de cargar.** Cuando la página llegaba cortada, se cancelaba a medias o no acababa nunca, Wrusp enseñaba la ventana vacía y daba la cuenta por abierta. Ahora la recarga una vez y, si sigue igual, lo dice en la propia ventana con un botón «Reintentar». El motivo queda en el registro. De momento, solo en Linux.

### Seguridad

- **zbus 5.19.1 y 6.9.0** ([RUSTSEC-2026-0724](https://rustsec.org/advisories/RUSTSEC-2026-0724)): un mensaje con un campo desconocido podía cortar la conexión con el escritorio, que es por donde salen los avisos.

## [0.7.3] — 2026-12-25

### Corregido

- **En Windows, «No molestar» y las horas de silencio usan la hora del equipo.** Wrusp trabajaba allí con la hora UTC: en España las franjas programadas empezaban y acababan una hora tarde en invierno y dos en verano, «Hasta mañana (8:00)» duraba siempre doce horas y el menú, los Ajustes y el registro mostraban la hora desplazada.

### Mantenimiento

- **Windows y macOS compilan sin avisos.** El código que solo usa Linux ya no se compila en los otros sistemas.
- **La revisión de dependencias vuelve a mirar todo el árbol**, no solo las directas, en busca de paquetes sin mantenimiento o con fallos de seguridad de memoria.

### Documentación

- **El README enlaza a la [Wiki](https://github.com/Aleixenandros/Wrusp/wiki)**, con guías de instalación, uso y solución de problemas.

## [0.7.2] — 2026-12-25

### Corregido

- **Los desplegables de Ajustes se leen con el tema oscuro.** El de «Conectar un asistente» y el filtro del registro mostraban texto claro sobre fondo blanco. Las casillas y los botones de opción sin marcar también siguen ahora el tema.

### Actualización

- **Dependencias:** tokio 1.55.0, zbus 6.8.0 y libc 0.2.192.
- **Publicación:** tauri-action 1.0.1 e install-action 2.91.6.

## [0.7.1] — 2026-12-25

### Corregido

- **Subir por una conversación con la rueda ya no salta muy atrás en el tiempo.** Al cargar mensajes anteriores, WhatsApp recolocaba la vista y WebKitGTK 2.54 la recolocaba otra vez con su anclaje de desplazamiento. Con la rueda suave los dos ajustes se sumaban, la vista saltaba un bloque entero de mensajes y eso pedía el siguiente. Wrusp desactiva ahora el anclaje del motor y conserva el desplazamiento suave.

### Documentación

- **Capturas de la aplicación en el README**, hechas con cuentas y conversaciones ficticias.

## [0.7.0] — 2026-12-23

### Añadido

- **Enviar y contestar mensajes desde la terminal y por MCP.** Usa `wrusp send --chat "Equipo" "Llego en diez minutos"` o la herramienta `send_message`. Con `--reply-to` (`reply_to` en MCP) respondes citando un mensaje. Solo admite texto y conversaciones ya cargadas en WhatsApp Web. No abre el chat ni toca tu borrador.
- **Permiso «Enviar mensajes» por cuenta** en Ajustes → Integración con IA. Viene apagado, también al actualizar, y se borra al desmarcar la cuenta. Al activarlo, los programas conectados pueden escribir en tu nombre sin que Wrusp pregunte.
- **Resultado claro de cada envío.** `sent` indica que WhatsApp aceptó el mensaje y `pending` que saldrá solo al recuperar la conexión. Si no se puede confirmar, Wrusp lo dice (código de salida 5) y nunca reintenta por su cuenta, para no duplicar mensajes.
- **Los mensajes leídos incluyen su `id`**, necesario para contestar a uno concreto.

### Corregido

- **Lectura en las versiones recientes de WhatsApp Web.** WhatsApp ha cambiado el módulo que guarda la lista de chats y la forma de identificar los mensajes. En esas versiones, Wrusp solo podía leer lo que se veía en pantalla. Ahora vuelve a consultar los chats y mensajes cargados en memoria.

### Actualización

- Sal del todo de Wrusp y vuelve a abrirlo tras actualizar, y abre una sesión nueva en tu asistente para que vea la herramienta `send_message`.

## [0.6.1] — 2026-12-21

### Cambios

- **Integración con el escritorio en Linux.** Wrusp usa la API asíncrona de zbus 6.7.0 para consultar la bandeja, seguir el tema del sistema y gestionar las notificaciones. Los avisos comparten una conexión y, al cerrar un aviso, Wrusp descarta la acción asociada.
- **Actualización de Tauri a 2.13.1** en Linux, Windows y macOS. El complemento de instancia única conserva su propia dependencia de zbus 5.19 en Linux.

## [0.6.0] — 2026-12-21

### Añadido

- **Adjuntos en MCP y CLI.** En Ajustes → Integración con IA puedes permitir por cuenta imágenes, vídeos, audios y notas de voz, y documentos. Los cuatro permisos empiezan apagados incluso al actualizar. Desmarcar la cuenta borra sus permisos de adjuntos.
- **Consulta y lectura por separado.** Los mensajes incluyen el tipo de archivo y su descripción. Usa `wrusp media` o la herramienta MCP `read_media` para pedir un archivo cargado de hasta 64 MiB o una miniatura disponible. Se excluyen los mensajes temporales y de visualización única.

## [0.5.1] — 2026-12-20

### Añadido

- **Integración con IA de solo lectura.** En Ajustes → Integración con IA puedes activar por separado la terminal (CLI) y el servidor MCP para asistentes como Claude Code, Codex y Gemini CLI. Ambas interfaces vienen apagadas. Elige qué cuentas quieres permitir y copia la orden para conectar tu asistente. Los cambios se aplican sin reiniciar Wrusp.
- **Consultas desde la terminal.** Con `wrusp accounts`, `chats`, `groups`, `unread`, `read`, `search` y `since` puedes consultar las conversaciones, leer textos y buscar por fecha o contenido. Prueba `wrusp read --current --limit 10` o añade `--json` para usar los resultados en un script. `wrusp status` comprueba la conexión.
- **Ocho herramientas MCP.** El asistente se comunica con Wrusp mediante `wrusp --mcp`, sin abrir puertos de red. Puedes dejar la CLI desactivada. Un programa de tu usuario del sistema puede utilizar las interfaces activas. Si usas un asistente en la nube, puede enviar los mensajes a su proveedor.

### Alcance y privacidad

- **Solo se consultan los datos que WhatsApp Web tiene cargados.** Los resultados son parciales. Si falta un chat, ábrelo en Wrusp. Las consultas no cambian de conversación, no envían mensajes ni crean una copia del historial. Cada cuenta nueva empieza sin permiso y las exportaciones de preferencias excluyen estos permisos.

### Corregido

- **Conexión de Codex en Linux.** Si un asistente inicia Wrusp sin la variable de entorno `XDG_RUNTIME_DIR`, Wrusp localiza el canal en el directorio privado de la sesión y comprueba su propietario y sus permisos.

## [0.5.0] — 2026-12-20

- La publicación de esta etiqueta se detuvo antes de distribuir paquetes al comprobar la conexión con Codex. Las novedades se publican en la 0.5.1.

## [0.4.28] — 2026-12-14

### Corregido

- **WhatsApp vuelve a caber en la ventana y se ve la caja de escribir (Linux).** En la 0.4.27 la página se salía por la derecha y por abajo: con la ventana maximizada en una pantalla de 1920 × 1080, WhatsApp se creía de 1920 × 1080 en un hueco de 1860 × 1052, al que le faltaban la barra lateral y la barra de título, y la caja de escribir quedaba fuera. Tauri 2.13 coloca ahora las vistas en un contenedor que les da exactamente el tamaño que se les pide, y Wrusp seguía pidiendo el de la ventana entera. Las vistas se crean ahora con el tamaño de su hueco y lo siguen al maximizar, restaurar o cambiar de cuenta, también la de Ajustes y las cuentas abiertas en segundo plano.

### Mantenimiento

- **Una prueba que arranca la aplicación de verdad.** `scripts/prueba-ventana.sh` abre Wrusp con un perfil desechable y una página local con el armazón de WhatsApp, maximiza, restaura, cambia de cuenta y comprueba que la página mide lo mismo que su hueco. Sin el arreglo falla; el CI la ejecuta en cada cambio con pantalla virtual. Ningún banco vio el fallo porque ninguno monta la ventana de Wrusp.

## [0.4.27] — 2026-12-12

### Corregido

- **Un `config.json` que no se puede leer ya no se pierde.** Hasta ahora cualquier fallo de lectura —un byte que no era UTF-8, un JSON cortado, un permiso denegado— se trataba como primera ejecución, y a los pocos segundos el guardado de la geometría de la ventana escribía encima una configuración vacía, sin copia: adiós a la lista de cuentas y a las preferencias. Ahora solo la ausencia del fichero arranca con valores de fábrica; en cualquier otro caso Wrusp no escribe nada, guarda una copia comprobada del original (`config.json.corrupto`) y Ajustes ofrece «Reintentar la lectura», «Recuperar la copia de seguridad» —con un resumen de lo que contiene— y «Empezar de cero». Los perfiles de las cuentas no se tocan.
- **Comprobar una carpeta ya no borra un fichero tuyo.** La sonda de escritura se llamaba siempre `.wrusp-write-test`, se escribía encima de lo que hubiera y se borraba después. Ahora lleva un nombre único, se crea en exclusiva y solo se borra la que se creó. Y perder el foco en un campo de carpeta cuya ruta no ha cambiado ya no la vuelve a guardar.
- **Un adjunto que se corta a medias ya no se mezcla con el siguiente.** Si fallaba la lectura o el envío de un trozo, el siguiente fichero reutilizaba su índice y la página lo pegaba a continuación de lo ya recibido: `b.txt` llegaba a la previsualización con el principio de `a.txt`. Cada gesto de soltar es ahora un lote propio, los índices no se reutilizan, lo parcial se descarta al abortar y la longitud se comprueba antes de entregar el fichero a WhatsApp.
- **«Como máximo cinco vídeos de diagnóstico por sesión» ahora se cumple.** El límite solo contaba los pendientes de cada vista, así que siete fallos daban siete copias, y dos cuentas podían escribir el mismo nombre en el mismo segundo. El cupo se reserva en Rust antes de pedir los bytes, es común a todas las cuentas, los nombres son exclusivos y Ajustes enseña cuántas van en la sesión y dónde se guardan.
- **Pausar un vídeo silenciado lo deja en pausa.** El vigía que reanuda los GIF parados tomaba por GIF cualquier vídeo silenciado al que se hubiera entregado la fuente, y lo volvía a poner en marcha a los pocos segundos. Ahora distingue la entrega de metadatos de la intención de reproducir: los GIF y el reproductor Comet arrancan igual, y lo que pausas tú sigue en pausa aunque salga y vuelva a entrar en pantalla.
- **Las descargas por HTTP funcionan y no dan por buena una a medias.** Cada descarga se escribe en un temporal propio, asociado a su vista, y solo pasa a su nombre definitivo cuando el motor confirma el final: dos cuentas que bajan el mismo enlace ya no comparten estado, y un fallo o una cancelación deja intacto lo que hubiera en el destino. Una descarga que llega con menos bytes de los que anunció el servidor se da por fallida —el motor la daba por terminada— y el aviso de «descarga terminada» solo abre el fichero completo.
- **El tema elegido se conserva al recargar.** El script de cada vista llevaba grabado el tema con el que se creó, y un `F5` lo devolvía al de arranque. Ahora cada carga lee el vigente. Si guardar el tema falla, Ajustes vuelve al último que sí se guardó en vez de quedarse marcando otro.
- **Los no leídos se ponen al día al renombrar o borrar una cuenta**, sin esperar al siguiente mensaje: título de la ventana, bandeja, insignia y barra salen de la misma cuenta, y la cuenta borrada deja de sumar en el acto.
- **Un alta que no llega a abrirse y una baja a medias son recuperables.** Si la vista de una cuenta recién creada falla, la cuenta queda como «pendiente de abrir» con «Reintentar» sobre la misma, en vez de invitar a crearla otra vez. Los perfiles de las cuentas borradas que no se llegaron a eliminar quedan apuntados y se retoman al arrancar; si no se pueden borrar, Ajustes lo dice.
- **La lista de cuentas aparece sin esperar al diagnóstico.** Era la última petición de la página, detrás del catálogo de versiones y de un diagnóstico que lanza procesos y recorre el disco. Ahora es la primera, cada sección se inicia por su cuenta y el diagnóstico se pide al abrir su pestaña. Si la lista falla hay «Reintentar», distinto de «Todavía no hay cuentas».
- **Si el navegador no abre la descarga de una actualización, se puede reintentar**: un solo mensaje de error y el botón «Descargar» sigue ahí, en vez de anunciar a la vez el fallo y «Descarga abierta».
- **El diagnóstico dice lo que de verdad ha pasado.** Un fallo de consulta ya no anuncia «Diagnóstico actualizado», «no comprobado» (falta `gst-inspect`) se distingue de «no detectado» (falta el decodificador), y limpiar la caché de GStreamer solo confirma el éxito si se ha borrado todo.
- **El visor del registro mira el registro que se está escribiendo.** Tras cambiar la carpeta, el visor, el tamaño y «Abrir» apuntaban a la nueva mientras Wrusp seguía escribiendo en la anterior hasta reiniciar. Ahora se distingue la carpeta activa de la pendiente, y si una lectura falla el texto anterior se marca como antiguo y «Copiar» se desactiva.
- **El interruptor de arrancar con el equipo refleja lo que hay en disco**: los fallos al crear o quitar la entrada se enseñan y el interruptor vuelve a su sitio, y donde no está implementado no aparece. Cancelar el selector de carpetas ya no abre un segundo selector.
- **La comparación de versiones entiende las preliminares con guiones** (`0.5.0-rc-hotfix.2` es posterior a `0.5.0-rc-hotfix.1`) e ignora los metadatos de compilación. Las iniciales de una cuenta cuyo nombre empieza por un emoji salen enteras («😃T»), iguales en la lista y en la barra.
- **El informe de diagnóstico mide la ventana de verdad** —tamaño y escala—; buscaba un tipo de ventana que Wrusp no crea y salía vacío.
- **Sin bandeja en la sesión, Wrusp ya no llena el registro de avisos GTK (Wayland).** Sin nadie que atienda `org.kde.StatusNotifierWatcher`, la biblioteca del indicador recurría a un icono de GTK que en Wayland no existe. Ahora Wrusp espera a que haya bandeja para crear el icono, y lo crea en cuanto aparece —por ejemplo al activar la extensión AppIndicator.
- **Al cambiar de cuenta, el foco del teclado va a la cuenta que se ve**, en vez de quedarse en ninguna parte.

### Añadido

- **Elegir qué cuentas se conectan al iniciar.** Por defecto sigue abriéndose solo la primera; en Ajustes → Cuentas se pueden marcar más, que se abren de una en una después de la primera. Cada cuenta enseña su estado —«Sin abrir», «Cargando», «Abierta» o «Error»—, de modo que una cuenta sin abrir no se confunde con una abierta sin mensajes.
- **Avisos: cuánto enseñan y cuándo callan.** Nueva sección en Ajustes. Tres niveles de detalle —«Mostrar todo», «Ocultar mensaje» y «Solo Wrusp», que no enseña ni remitente ni cuenta— y horarios de silencio por días y por cuenta, con la próxima reactivación a la vista. Durante una franja los mensajes se siguen contando en la insignia.
- **Copia de preferencias.** Exporta tema, opciones y preferencias de cada cuenta a un fichero con versión de esquema, e impórtalo en otro equipo viendo antes qué cambiaría. Nunca incluye sesiones: ni perfiles, ni cookies, ni mensajes, ni registros, ni vídeos. Importar dos veces no duplica cuentas, y un fichero de una versión desconocida o un fallo de escritura dejan la configuración como estaba.
- **Medios de diagnóstico a la vista.** Ajustes → Diagnóstico lista los vídeos guardados para analizar, con su tamaño y antigüedad, «Abrir la carpeta» y borrado de los que elijas, con confirmación, separados del informe técnico y de la caché. Solo toca los ficheros que escribió Wrusp.
- **La barra de cuentas se maneja con el teclado.** `F6` lleva el foco a la barra; las flechas, `Inicio` y `Fin` la recorren, `Intro` abre la cuenta y `Esc` vuelve al chat. Cada botón tiene nombre accesible con la cuenta, el silencio y los no leídos.

### Cambiado

- **La cuenta activa se reconoce sin depender del color.** Lleva una marca lateral además del aro, las silenciadas una campana tachada, y las insignias de no leídos tienen contraste suficiente en los dos temas. Dos cuentas con las mismas iniciales se distinguen con un superíndice. Con muchas cuentas la lista se desplaza y «+» y Ajustes quedan siempre a la vista.
- **Tarjeta de cuenta reordenada.** Avatar, nombre, estado y «Abrir» en la primera fila; renombrar, color, silencio y orden en «Más opciones»; «Eliminar cuenta» aparte, con una confirmación que nombra la cuenta y explica qué se borra. Ya no hay desplazamiento horizontal ni botones recortados con nombres largos o texto al 125 %. Se renombra con un clic, `Intro` confirma y `Esc` cancela.
- **Ajustes dice qué se ha guardado y qué espera a reiniciar.** Los errores salen junto al campo con «Reintentar» en vez de en un aviso fugaz, los cambios que necesitan reinicio enseñan el valor que sigue activo, una operación en curso no se puede lanzar dos veces, y las secciones del menú se recorren con las flechas, `Inicio` y `Fin`.

### Mantenimiento

- **Dependencias al día.** `serde_json` 1.0.157 (RUSTSEC-2026-0649, 0650 y 0659) y fuera las versiones retiradas de `serde` y `pin-project-lite`. Tauri 2.13, wry 0.58, tao 0.38 y los enlaces de GTK 0.19 y WebKitGTK 3.1; con ellos desaparecen del árbol dieciséis excepciones de `cargo deny`, que se han retirado. Rust 1.100.1. `zbus` sigue en la rama 5 porque el complemento de instancia única todavía la exige.
- **El GIF que vuelve al chat sin avanzar** tiene un remedio defensivo en el vigía y más contexto en el registro; el fallo era intermitente y no se ha podido reproducir, así que queda pendiente de confirmar en uso real.
- **Bancos de regresión nuevos y en CI.** `banco_barra` (barra de cuentas inyectada, teclado y contraste) y `banco_tema` (tema tras recargar); `banco_ajustes` pasa de 6 a 25 escenarios, y `banco_soltar` y `banco_faststart` cubren el adjunto cortado y la pausa. Los que no necesitan vídeo se ejecutan en cada cambio con pantalla virtual.
- **Herramientas de compilación fijadas.** Los flujos fijan `cargo-deny`, `cargo-cyclonedx` y la CLI de Tauri y dejan escritas las versiones usadas en cada ejecución. Un inventario mensual revisa el compilador, las dependencias, el soporte del entorno Flatpak y que la versión coincida en Cargo, Tauri y AppStream.
- **Prototipo Flatpak** sobre GNOME 51 (la rama 47 ya no tenía soporte) y metadatos de AppStream al día.

## [0.4.26] — 2026-11-23

### Corregido

- **Los vídeos y GIF vuelven a reproducirse con el nuevo reproductor de WhatsApp Web (Linux).** WhatsApp ha activado su reproductor Comet (`WAWebVideoPlayerX` / `WAWebVideo`), que monta la etiqueta `<video muted playsinline>` en el documento sin el atributo DOM `autoplay`, le asigna el `blob:` después y espera a que el motor emita `loadedmetadata` o `loadeddata` antes de mostrar los controles o llamar a `play()`. Como Wrusp retenía la fuente de cualquier `<video>` sin `autoplay` hasta que alguien llamase a `play()`, ninguno de los dos daba el primer paso y el reproductor quedaba bloqueado sin fuente ni controles. Ahora los `<video>` silenciosos ya conectados al documento reciben su fuente `data:` en cola al asignárseles el `blob:`, y el observador de visibilidad y el vigía de GIF los tratan igual que a los que llevan `autoplay`.

### Mantenimiento

- **Dependencias al día (`cargo deny`).** Actualizadas `url` 2.5.9 (RUSTSEC-2026-0592), `cookie` 0.18.3 (RUSTSEC-2026-0594) y `async-executor` 1.14.1.

## [0.4.25] — 2026-10-30

### Cambiado

- **La barra lateral es ahora un panel propio de la ventana, fuera de las páginas (Linux).** Hasta ahora era HTML inyectado en cada vista: la raíz de WhatsApp se desplazaba 60 px con CSS, un observador vigilaba todo el documento para recolocar los visores a pantalla completa, y cualquier menú que WhatsApp midiese contra su ventana salía desplazado o recortado. Ahora la barra es un widget GTK a la izquierda de las vistas y WhatsApp ocupa exactamente el ancho que ve: sin CSS inyectado, sin observador, sin el apaño de la anchura de la 0.4.24. Mismo aspecto, mismos atajos (Ctrl+1…9, Ctrl+Tab, Ctrl+U, Ctrl+P), mismos colores e insignias. Si el panel no pudiera instalarse, las vistas vuelven a dibujar la barra dentro como antes; `WRUSP_BARRA_INYECTADA=1` en el entorno fuerza ese modo. En Windows y macOS no cambia nada.

### Añadido

- **El informe de diagnóstico incluye el audio**: lo que WirePlumber tiene guardado para los flujos de Wrusp, si los flujos nuevos quedan fuera de esa restauración, y el silencio y el volumen de los que estén sonando. Habría señalado en un minuto la causa del audio al 0 % de la 0.4.24. Sin nombres de dispositivo ni de máquina.
- **El registro mide cuánto tarda un GIF en arrancar** desde que WhatsApp le asigna el vídeo: espera en la cola de preparación, preparación de la copia y arranque del motor. Los cinco primeros de cada vista y los que pasen de dos segundos, hasta veinte líneas.

## [0.4.24] — 2026-10-30

### Corregido

- **Los sonidos de WhatsApp vuelven a oírse, y por el dispositivo que toque.** WirePlumber guarda el volumen y el silencio de cada flujo de audio por nombre de aplicación y se los vuelve a aplicar al siguiente flujo de esa aplicación; el motor silencia el flujo de cada GIF, el escritorio lo guardaba como preferencia de Wrusp y de ahí en adelante las notas de voz, los vídeos y los avisos nacían al 0 %, con cualquier dispositivo. Los flujos de Wrusp quedan ahora fuera de esa restauración (`state.restore-props=false`): el volumen lo decide la página, como en Chrome y Firefox, y seguir al dispositivo por defecto (altavoces, auriculares Bluetooth) ya no depende de un estado guardado. El panel de sonido enseña además el icono de Wrusp.
- **El selector de reacciones ya no se recorta por la derecha.** WhatsApp coloca sus menús flotantes con el ancho de la ventana, pero su raíz empieza donde acaba la barra lateral, 60 px a la derecha, y un menú pegado al borde se salía y se cortaba sin el «+» de más emojis. Las vistas de cuenta le dan a la página la anchura que de verdad ocupa; `100vw` y las consultas de medios no cambian.
- **Un GIF que se quede parado a la vista se reanuda solo.** Un vigía mira cada segundo los vídeos silenciosos con reproducción automática que están a la vista con datos: uno en pausa dos tics seguidos se reanuda y queda anotado en el registro cómo estaba; uno sin pausar cuyo tiempo no avanza lo tiene suspendido el motor y se anota, porque desde la página no se puede tocar. El banco nuevo `banco_gif` recorre doce casos (entrar a la vista o fuera de ella, desplazarse y volver, filas que salen y vuelven, una fila oculta que se revela, ocultar la vista, un reproductor reciclado) y en todos los GIF se reproducen y se reanudan; el caso que falla en uso real sigue sin reproducirse, y el registro dirá cómo estaba el vídeo cuando pase.

### Mantenimiento

- **`cargo deny` vuelve a pasar.** `zvariant`, `zvariant_derive` y `zbus_names` se fundieron en zbus 6 y sus crates sueltos quedaron archivados; Wrusp sigue con zbus 5 porque `tauri-plugin-single-instance` lo exige, y los tres avisos quedan documentados como excepción hasta que ese plugin migre.

## [0.4.23] — 2026-10-08

### Corregido

- **El filtro de controles multimedia funciona también con el proxy D-Bus de Ubuntu.** Las versiones anteriores a 0.1.6 no admiten la forma de conectar de la biblioteca Rust: la prueba de Linux fallaba y la 0.4.22 podía perder las notificaciones o la instancia única en esos sistemas. Ahora el filtro se instala después de inicializar la instancia única; las notificaciones y el tema usan el bus original, y WebKit mantiene el filtro que evita los reproductores acumulados.

### Mantenimiento

- **La prueba del filtro multimedia también bloquea la publicación de versiones**, además del CI de la rama principal. Comprueba el cliente GLib que usa WebKit y las conexiones Rust al escritorio.

## [0.4.22] — 2026-10-08

### Corregido

- **Los audios, vídeos y sonidos de WhatsApp dejan de acumular reproductores en GNOME.** Desactivar la API `MediaSession` no impedía que WebKitGTK 2.54 publicase controles multimedia. Wrusp filtra ahora ese registro con `xdg-dbus-proxy`, solo para su propia instancia. El audio, el vídeo y los avisos siguen funcionando; la reproducción se controla dentro de WhatsApp, sin controles del escritorio ni teclas multimedia. Los reproductores que ya estaban acumulados se retiran al salir completamente de la versión anterior.

## [0.4.21] — 2026-09-29

### Añadido

- **«No molestar» desde la bandeja.** Silencia los avisos de todas las cuentas durante 30 minutos, 1, 2 u 8 horas o hasta las 8:00 del día siguiente, y vuelve solo al acabar. Mientras dura, el menú dice hasta qué hora, y «Volver a avisar» lo quita antes. Es lo mismo que silenciar una cuenta, para todas a la vez y con fecha de caducidad: al reiniciar Wrusp, los avisos vuelven.
- **El menú de la bandeja muestra los no leídos de cada cuenta**, como «Trabajo (5)». En Linux el texto emergente del icono no se ve, así que hasta ahora no había forma de saber qué cuenta tenía mensajes sin abrir la ventana.
- **Aviso al terminar una descarga**, con dos botones: abrir el fichero o enseñarlo seleccionado en su carpeta. Respeta el interruptor de notificaciones y el «No molestar».

### Corregido

- **Varias acciones ya no dejan la ventana sin responder mientras esperan.** Descargar un fichero sin carpeta de descargas configurada lanzaba un programa para averiguarla; elegir una carpeta en Ajustes, abrir la pestaña Diagnóstico o copiar su informe esperaban a otros programas; copiar una imagen del chat la descodificaba con el cargador de imágenes aislado de Fedora; y guardar cualquier ajuste bloqueaba la configuración mientras el disco confirmaba la escritura, algo que con el disco ocupado tarda segundos. Todo eso sigue funcionando igual, pero fuera del hilo que dibuja la ventana.
- **Una descarga que falla ya no deja un fichero vacío en tu carpeta de descargas.**
- **Los errores de la pantalla de Ajustes se ven.** Si no se podía añadir, renombrar, borrar, reordenar, colorear, silenciar o abrir una cuenta, o abrir un enlace o el selector de carpetas, no pasaba nada visible; ahora lo dice un aviso.
- **Diagnóstico ya no da por bueno un decodificador de vídeo que solo sirve a medias.** Con openh264 como único decodificador H.264, que solo entiende el perfil más básico, salía «Disponible» en verde aunque muchos vídeos de móvil no se fueran a ver; ahora sale «Limitado», con el paquete que lo arregla.

### Cambiado

- **Cada línea del registro lleva su hora**, también las del motor, las de GStreamer y las de la consola de las páginas. Sin ella, un cuelgue solo se podía situar mirando el registro mientras pasaba.
- **El registro deja fuera el ruido de los gráficos de WhatsApp.** WhatsApp dibuja círculos con un valor que WebKit no admite, y cada uno dejaba una línea de error: eran casi siete de cada diez líneas del registro. Se omiten y queda una línea que dice cuántas.
- **La pantalla de Ajustes tiene una política de seguridad de contenido.** Es la única vista con acceso a las órdenes internas de Wrusp, y ahora solo puede cargar lo suyo y conectarse a sí misma, al canal interno y a la consulta de versiones de GitHub.

### Mantenimiento

- **La consola de la pantalla de Ajustes también va al registro**, como la de las cuentas: un fallo al arrancar esa página ya no deja rastro solo en una consola que nadie ve.
- **Wrusp arranca aunque WebKitGTK cambie la señal con la que pregunta por los permisos.** Conectarse a una señal que no existe es un error fatal en la biblioteca de GLib que usa Wrusp; ahora se comprueba antes y, si falta, se anota y los permisos siguen su camino de siempre.
- **La revisión de licencias, procedencia y dependencias prohibidas bloquea el CI**, y la publicación de una versión pasa la revisión completa, avisos de seguridad incluidos.
- **Dependencias al día**: `dirs` 7 (sin cambios de rutas en Linux), parches de Tauri y acciones del CI.

## [0.4.20] — 2026-09-28

### Corregido

- **Entrar en un chat ya no deja la ventana esperando al escritorio.** Con el tema «Sistema», cada vez que cambiaba el contador de no leídos, por ejemplo al entrar en un chat que los tuviera, Wrusp preguntaba al escritorio si el tema era oscuro para pintar la barra lateral, y esperaba la respuesta en el hilo que dibuja la ventana. Casi siempre la respuesta es inmediata, pero si el escritorio tardaba, la ventana se quedaba sin responder: es la causa más probable de los cuelgues de hasta 30 segundos al entrar en chats con archivos grandes cuando Wrusp lleva horas abierto. Ahora Wrusp lee el tema del escritorio una vez, en segundo plano, y se entera solo cuando cambia.

### Mantenimiento

- **El registro anota cuándo la ventana deja de responder.** Si el hilo que dibuja la ventana pasa más de 2 segundos sin atender, queda una línea con la hora y la duración, para que un cuelgue deje rastro aunque nadie lo esté midiendo en ese momento.

## [0.4.19] — 2026-09-23

### Corregido

- **Mayús+N vuelve a escribir una N mayúscula.** Desde la 0.4.17 abría «Nuevo chat»: al ver a Wrusp como Safari en Linux, WhatsApp deja ese atajo sin tecla modificadora, una combinación que su código no esperaba. «Nuevo chat» pasa a ser Ctrl+Alt+N, como en WhatsApp Web en Linux y en Windows; en su lista de atajos WhatsApp lo seguirá mostrando como «N».
- **Los atajos de Wrusp ya no se quedan con los de WhatsApp.** Ctrl+Alt+P (perfil), Ctrl+Alt+Mayús+U (marcar como no leído) y Ctrl+Alt+Tab (chat siguiente) hacían además lo de Wrusp: abrir los ajustes, añadir una cuenta o cambiar de cuenta. Y Ctrl++, el zoom de Wrusp, le llegaba también a WhatsApp, que en Linux lo tiene como su propio atajo de ampliar. Los atajos de Wrusp son ahora Ctrl y una tecla, sin Alt, y lo que atiende Wrusp ya no le llega a WhatsApp.
- **Entrar en un chat con muchos vídeos y GIF ya no hace crecer la memoria hasta colgar la aplicación.** Un vídeo que salía de la pantalla conservaba su reproductor, con varias copias del fichero dentro, hasta que el motor decidía limpiar, cosa que podía no pasar en toda la sesión: la tarde del cuelgue, Wrusp llegó a 4 GB más otros 4 de swap. Ahora el reproductor de un vídeo que sale del chat se desmonta a los pocos segundos y, si el vídeo vuelve, se recupera solo.

### Cambiado

- **Wrusp ocupa la mitad de memoria en un chat con muchos vídeos y fotos.** Además de lo anterior, los procesos de las páginas devuelven al sistema la memoria que sueltan, y el contenido se pinta con el procesador en lugar de con la gráfica. Con la gráfica, cada imagen que pasaba por la pantalla se quedaba como textura para siempre: en un equipo con gráfica integrada eso es memoria normal, solo que no aparece en el monitor del sistema como memoria de Wrusp, y en una cuenta con mucho uso pasaba de 1 GB a los cuarenta minutos. En la prueba de un chat con 12 GIF, un vídeo y 300 fotos, al salir del chat Wrusp ocupa unos 580 MB, frente a 1,14 GB en la 0.4.18. A cambio, pintar fotos nuevas cuesta algo más de procesador; quien prefiera la gráfica puede arrancar Wrusp con `WEBKIT_SKIA_ENABLE_CPU_RENDERING=0`.
- **Menos procesador y audio en reposo.** WhatsApp crea al arrancar un contexto de audio que no usa, y WebKitGTK lo dejaba en marcha mandando silencio sin parar: era la mitad del procesador que gastaba cada cuenta sin hacer nada, y mantenía abierto un flujo de sonido que no dejaba descansar el audio del equipo, auriculares Bluetooth incluidos. Ahora nace suspendido, como en Chrome y en Safari, y WhatsApp lo pone en marcha cuando de verdad va a sonar algo.
- **La pantalla de Ajustes solo ocupa memoria mientras se usa.** Antes se quedaba abierta, oculta, toda la sesión (unos 200 MB entre su proceso, su memoria gráfica y su proceso de red); ahora se abre al entrar en ella y se cierra sola un minuto después de salir.

### Mantenimiento

- **El registro deja de llenarse de errores de seguridad de contenido.** Cada aviso interno de una cuenta (contador de no leídos, notas del vídeo) chocaba con la política de WhatsApp y dejaba una línea de error; era casi todo lo que se escribía en él.
- **Los programas que abre Wrusp ya no heredan sus ajustes internos.** Si el navegador o el gestor de ficheros no estaban abiertos, arrancaban con los ajustes de vídeo y de memoria pensados para el motor de Wrusp.
- **Bancos de pruebas nuevos**: `banco_chat_videos` mide memoria, memoria gráfica, procesador y bloqueos en un chat con vídeos y fotos, y compara variantes y versiones; `banco_audio` comprueba que el audio de WhatsApp no se queda sonando. `banco_disfraz` prueba ahora el teclado, y `banco_rendimiento` vuelve a medir el disfraz de verdad (desde la 0.4.17 medía uno que fallaba al arrancar).

## [0.4.18] — 2026-09-20

### Añadido

- **Wrusp recuerda dónde y cómo dejaste la ventana.** Vuelve a abrirse con el tamaño y la posición de la última vez, y maximizada si así la dejaste. Si la pantalla donde estaba ya no está conectada, no se abre fuera de la vista: conserva el tamaño y deja que el sistema la coloque. En Wayland la posición la decide el escritorio, así que ahí solo se recuerda el tamaño.
- **Corrector ortográfico al escribir en WhatsApp**, con los diccionarios del sistema en los idiomas de tu escritorio. Viene puesto y se puede apagar en Ajustes → Comportamiento.
- **El registro se puede leer desde la propia aplicación**, en Ajustes → Diagnóstico, con búsqueda, filtros (Wrusp, vídeo y medios, red, errores) y un botón para copiarlo. Ya no hace falta abrir la carpeta y buscar el fichero en un editor.
- **Botón «Copiar informe de diagnóstico»**, que deja listo para pegar en una incidencia lo que siempre se acaba preguntando: versión, sistema, motor, códecs de vídeo y audio, tamaños en disco y variables multimedia. No incluye nombres de cuentas, identificadores ni mensajes, y las rutas personales salen como `~`.
- **Los ajustes avisan de lo que hacen.** Guardar una carpeta, cambiar el tema o el icono y limpiar la caché lo confirman con un aviso; antes solo se veía texto cuando algo fallaba. Y un ajuste que no se pueda guardar vuelve a su sitio en vez de enseñar un estado que no es el de verdad.

### Corregido

- **Una instalación nueva arrancaba con los ajustes cambiados.** Sin `config.json` que leer, Wrusp no usaba los valores por defecto que documenta: empezaba sin notificaciones, sin icono elegido y cerrándose al cerrar la ventana en vez de quedarse en la bandeja. Afectaba a la primera ejecución y a cualquiera a la que se le hubiera apartado el fichero por ilegible.
- **La comprobación de actualizaciones ya no confunde una versión de prueba con la definitiva.** Comparaba tres números sueltos, así que una `0.5.0-rc.1` empataba con la `0.5.0` y se podía ofrecer una candidata como si fuera la final.

### Seguridad

- **La página de ajustes no puede salir de su propio origen.** Es la única vista con acceso a las órdenes internas de Wrusp, y admitía cualquier navegación: un enlace que la llevara a un sitio remoto la habría convertido en un navegador con ese acceso. Ahora aprende su origen en la primera carga y rechaza el resto; un enlace del proyecto se abre fuera, como en los chats.
- **Abrir enlaces desde ajustes comprueba la dirección entera, no su principio.** La comprobación anterior daba por buenas direcciones que solo empezaban igual, como otro repositorio de nombre parecido o un dominio que continuara el del proyecto. Por ahí pasan las descargas que ofrece la comprobación de actualizaciones.

### Mantenimiento

- **Interruptores deslizantes** en Ajustes, en lugar de las casillas del navegador, con foco visible para el teclado y sin animación si el sistema pide no animar. Cambio de panel con una transición corta en vez de un salto seco.
- **`banco_actualizacion` pasa a llamarse `banco_ajustes`** y recorre ahora la página de ajustes entera: la pregunta al actualizar, el visor del registro, el informe, los avisos y que el arranque de la página llegue hasta el final. Son 24 comprobaciones y cantan con la interfaz de la versión anterior.

## [0.4.17] — 2026-09-20

### Añadido

- **Comprobar actualizaciones pregunta antes de descargar.** Si hay una versión más nueva, Wrusp lo dice y ofrece tres salidas: «Descargar», «Ver las novedades» y «Ahora no». Nada se descarga por su cuenta, y comprobar sigue sin abrir nada solo. La descarga que ofrece es el paquete que le sirve a tu sistema (`.rpm` en Fedora y familia, `.deb` en Debian y Ubuntu, `.pkg.tar.zst` en Arch, y el AppImage donde no haya gestor de paquetes conocido), no la lista de los nueve ficheros de cada versión; si para tu arquitectura no hay ese paquete, se abre la lista en vez de ofrecerte el equivocado. La descarga la hace tu navegador, como hasta ahora.

### Corregido

- **Un catálogo de iconos ilegible dejaba media pantalla de ajustes sin arrancar.** Si `appicons/manifest.json` no llegaba como una lista, el selector de iconos fallaba fuera de su red y se llevaba por delante, en silencio, todo lo que se inicializa después: carpetas, interruptores, «Acerca de» y diagnóstico. Ahora el fallo se queda en el selector de iconos. Lo encontró el banco nuevo.

### Mantenimiento

- **WhatsApp deja de anunciar su aplicación para Mac.** WebKitGTK le presentaba a WhatsApp un navegador Safari en un Mac, pasando por encima del que fija Wrusp, y WhatsApp obraba en consecuencia: anunciaba su aplicación de escritorio, esperaba la tecla Comando en los atajos y pintaba los emojis con la fuente del sistema en vez de con sus propias imágenes. Wrusp corrige ahora la plataforma que ve la página, y solo la plataforma.
- **Bancos nuevos:** `banco_actualizacion`, que corre la página de ajustes de verdad contra una versión publicada real sin tocar la red, y `banco_disfraz`, que mide qué navegador ve una página cargada con la dirección de WhatsApp. Los dos cantan con la versión anterior.
- Dependencias al día: `tauri-plugin-single-instance` 2.4.4, `uuid` 1.26.1 y `taiki-e/install-action` 2.87.13.

## [0.4.16] — 2026-09-11

### Corregido

- **WhatsApp vuelve a poder medir los vídeos.** La 0.4.15 solo le daba su fuente a un vídeo cuando alguien lo reproducía. WhatsApp mide cada vídeo (dimensiones y duración) con una sonda que lo carga sin reproducirlo nunca, así que esa sonda esperaba hasta rendirse: «video-load-timeout» en el registro a los pocos minutos de instalarla. Ahora pedir la carga de un vídeo le entrega su fuente igual que reproducirlo.

### Añadido

- **Maqueta de la sonda de WhatsApp en `banco_faststart`**, copiada paso a paso de su código público. Falla con la 0.4.15 y pasa con el arreglo.

## [0.4.15] — 2026-09-11

### Corregido

- **La aplicación ya no se congela al reproducir vídeos y GIF.** Se cazó un cuelgue en uso real, con WhatsApp parado más de dos minutos, y el volcado del proceso dice qué pasaba. Cuando un vídeo fallaba, Wrusp le cambiaba la fuente para arreglarlo. Ese cambio obliga al motor a desmontar el reproductor en el hilo principal, y con un reproductor recién fallado el desmontaje se quedaba esperando a un hilo de GStreamer que, a su vez, lo esperaba a él. Ahora la fuente de cada vídeo se decide antes y se entrega **una sola vez**: Wrusp guarda el vídeo que pone WhatsApp y se lo da al reproductor ya preparado cuando lo pulsas, o nada más aparecer si es un GIF. Wrusp ya no cambia la fuente de un vídeo que tiene reproductor.
- **Menos carga al entrar en un chat.** Los vídeos que no se reproducen ya no abren reproductor, ni conexión al bus del sistema, ni copia en memoria. En el banco de 24 adjuntos se hace una lectura en vez de cinco.
- **Volver a asignar el mismo vídeo ya no lo reinicia.** Cuando WhatsApp repintaba un vídeo en marcha, el vídeo volvía al principio.
- **El icono de la bandeja se decodifica una vez**, no en cada cambio del contador de mensajes.

### Retirado

- La preparación anticipada de la 0.4.13 y la reparación tras un fallo, incluidos el reintento con una URL nueva y la detención del pipeline. Las tres cambiaban la fuente de un reproductor vivo. Un vídeo que falla se anota en el registro con sus códecs y se deja como está.

### Añadido

- **Bancos nuevos:**
  - `banco_rendimiento`, que mide el coste de cada script inyectado.
  - `banco_memoria`, con un freno.
  - `banco_mpris`, que mide las conexiones al bus por vídeo.
- **Maquetas nuevas en `banco_faststart`:**
  - El coste de cambiar la fuente de un vídeo que suena.
  - Un GIF que recibe su fuente una sola vez.
  - La fuente retenida hasta el clic.
- **Mejoras en `banco_faststart`:**
  - Un freno que para el banco si crecen los descriptores del bus de sesión.
  - `WRUSP_BANCO_BROWSER`, para correr las maquetas contra otra versión del script.

## [0.4.14] — 2026-09-09

### Corregido

- **Entrar en un chat con vídeos o GIF ya no cuelga la aplicación.** La 0.4.13 preparaba la fuente de cada vídeo al aparecer en el chat, y el cupo que debía limitar cuántos se preparaban a la vez solo contaba las copias ya terminadas. Como un chat registra todos sus vídeos en el mismo instante, ninguno había terminado todavía y **todos** pasaban la comprobación: cuarenta lecturas de fichero simultáneas en el registro real, con dos procesos del motor al 45 % de CPU y 2,3 GB entre ambos. Ahora las preparaciones se cuentan al pedirlas, van de una en una, y solo dos se adelantan sin que nadie muestre interés; el resto espera a que el ratón se acerque, o al momento de pulsar. Medido en el banco con dos docenas de adjuntos: 24 lecturas antes, 5 ahora, y la página responde durante todo el proceso.
- **Menos memoria en vuelo:** el tope de copias baja de seis a cuatro.

### Añadido

- **La maqueta de los dos docenas de adjuntos cuenta ahora las lecturas y los latidos de la página**, así que una regresión como esta canta en el banco en vez de aparecer en un chat real.

## [0.4.13] — 2026-09-09

### Corregido

- **El vídeo se prepara antes de que lo pulses, no después de que falle.** La 0.4.12 sustituía la fuente cuando el motor ya la había rechazado: funcionaba, pero el reproductor enseñaba su error un instante antes de arreglarse, y al mover la barra el fallo llegaba con el vídeo en marcha, que es lo que se veía como salto o como cuelgue. Ahora la fuente se deja lista en cuanto el vídeo aparece en el chat, y de nuevo cuando el ratón se acerca a él, que es lo que precede a un clic. Dejar un vídeo listo no lo precarga: sigue sin abrir su pipeline hasta que se reproduce, y como mucho se preparan seis a la vez.
- **Un vídeo con la copia ya puesta ya no falla por partida doble.** La marca que decía de qué fichero salía cada fuente era compartida entre la preparación anticipada y la reproducción, así que la primera en terminar dejaba a la segunda sin protección: un error que llegase en ese hueco se tomaba por definitivo y desmontaba un reproductor que solo estaba cambiando de fuente.
- **Un vídeo ya no podía recibir una fuente vacía.** Al llegar al tope de copias en memoria, el desalojo podía soltar la que se acababa de leer antes de entregarla, y el vídeo recién pulsado fallaba con «formato no admitido» sin que hubiera nada malo en el fichero. La copia recién llegada ya no entra en el desalojo, y una fuente vacía se rechaza antes de tocar el reproductor.

### Añadido

- **Cotas en la lectura del MP4**, adoptadas de [oxidezap](https://github.com/oxidezap/client) (MIT): tope de cajas por tramo, de anidamiento y de entradas en las tablas de trozos, comprobadas antes de multiplicar. Los números del fichero deciden cuánta memoria se reserva, y un MP4 preparado a mala idea podía pedir más en metadatos que lo que ocupa el fichero. Ninguno de esos casos rompía la versión anterior, porque el sondeo barato ya solo mira las primeras cajas; lo que cambia es que el trabajo queda acotado por construcción y no por lo que otro freno deje pasar.
- **Reubicación de trozos por búsqueda binaria** en vez de recorrer la lista de cajas por cada trozo. Un MP4 con sesenta cajas y doscientos mil trozos se reordena en 147 milisegundos.
- **Maquetas nuevas en `banco_faststart`**: la fuente lista antes de pulsar, con el control que la hace cantar en la versión anterior, el disparador del ratón con el cupo de copias lleno, y ficheros que cuestan caro con las cotas medidas.

### Nota técnica

- El observador de visibilidad **no sirve** para esto en WebKitGTK 2.52: avisa la primera vez, cuando el elemento aparece, y después de desplazarse no vuelve a avisar. Medido en el banco con un observador ajeno a Wrusp puesto sobre el mismo vídeo, que tampoco se entera, así que es del motor. Por eso la preparación se dispara al aparecer el vídeo y con el ratón encima, y no al entrar en pantalla. La misma limitación explica que la pausa de los GIF fuera de la vista, que la 0.4.4 daba por hecha, no funcione siempre.

## [0.4.12] — 2026-09-03

### Corregido

- **Los vídeos de los chats se reproducen, se puede mover la barra y el chat no se cuelga.** Con siete vídeos reales volcados de un chat y el banco dentro de WebKitGTK quedó medido dónde estaba el fallo: no en los ficheros (`ffprobe`, GStreamer y el propio banco los reproducen), sino en el cargador de blobs del motor. Entregados como `blob:`, que es como los sirve WhatsApp, unas veces el motor los rechazaba sin leer un byte («formato no admitido»), otras arrancaban y rompían al mover la barra, y otras colgaban el proceso web entero, que es lo que se notaba como aplicación clavada. Los mismos bytes entregados como `data:` URL arrancan, saltan a cualquier punto en menos de 150 ms y siguen. Wrusp entrega ahora cada vídeo como `data:` en el momento de reproducirlo, leído de forma nativa con `FileReader`, con tope de 64 MiB por vídeo y como mucho seis copias vivas, y reordenado antes si traía el índice al final. `MediaSource` con el fichero entero también colgaba el motor, así que no era alternativa. Las notas de voz siguen como `blob:`, que nunca ha fallado con audio.

### Añadido

- **Tres maquetas de salto en `banco_faststart`** (`WRUSP_BANCO_FICHERO` + `WRUSP_BANCO_SOLO=Salto`): el mismo vídeo real entregado como `blob:`, como `data:` y por `MediaSource`, con salto al 60 % a mitad de reproducción. Es la prueba que separó el fichero del transporte. `WRUSP_BANCO_ESPERA=segundos` alarga el plazo por maqueta.

## [0.4.11] — 2026-09-03

### Corregido

- **Segundo intento con una URL nueva del mismo blob.** Los siete vídeos volcados de un chat real con la 0.4.10 están bien: `ffprobe` los lee, GStreamer los reproduce y el banco los reproduce dentro de WebKitGTK, con los mismos ajustes del motor que usa Wrusp, tanto por `src` como por `<source type>`; la CSP de WhatsApp admite `blob:` en `media-src` y `canPlayType` responde «probably». Y sin embargo dentro de WhatsApp fallan con «formato no admitido» antes de leer un solo byte y sin que nadie haya llamado a `play()`. Ese es el síntoma de una URL de blob que el proceso de red no resuelve. Cuando el remux no tiene nada que hacer, Wrusp reacuña ahora una URL nueva del mismo blob y reintenta; solo si esa también falla se detiene el reproductor.

### Añadido

- **Más contexto en cada fallo de medio**: si la fuente era `src` o `<source>`, `autoplay`, `preload`, si el elemento estaba en el documento, y si el blob seguía accesible por `fetch` en el momento del fallo.
- **Maqueta de diagnóstico en `banco_faststart`** (`WRUSP_BANCO_FICHERO` + `WRUSP_BANCO_AJUSTES`): `canPlayType` con las cadenas de códec habituales, `<source type>`, MSE, y la CSP de WhatsApp como `<meta>` con `WRUSP_BANCO_CSP`.

## [0.4.10] — 2026-09-03

### Corregido

- **El interruptor de guardar los vídeos que fallan tiene efecto inmediato.** La 0.4.9 lo leía una sola vez, al crear la vista de cada cuenta: activarlo con Wrusp abierto no hacía nada, ni siquiera tras F5, y solo valía si se activaba antes de arrancar. Ahora la página retiene siempre los últimos cinco vídeos que fallan y avisa; es Rust quien decide en ese instante, con el ajuste actual, si los guarda.

### Añadido

- **`WRUSP_BANCO_FICHERO=/ruta.mp4` en `banco_faststart`**: reproduce en el banco un vídeo cualquiera, por ejemplo uno guardado desde un chat, en vez del generado con ffmpeg.

## [0.4.9] — 2026-09-03

### Corregido

- **Los vídeos aún no descargados ya no cuentan como fallos.** WhatsApp los deja con `src=""`, y el motor falla con código 4 al resolver la cadena vacía a la propia página. La 0.4.8 los trataba como vídeos remotos: 71 «fallos» en el registro y, por cada uno, un sondeo que descargaba 600 KiB del HTML de WhatsApp. Ahora se reconocen y se ignoran, con un único aviso por vista.

### Añadido

- **Interruptor «Guardar los vídeos que no se reproducen» en Ajustes → Diagnóstico.** Hace lo mismo que la variable de entorno de la 0.4.8 sin pasar por una terminal: hasta cinco por sesión en `medios-fallidos/` dentro de la carpeta de registros. Se aplica a las vistas abiertas después de activarlo, o tras F5 en el chat.
- **El banco puede correr con los ajustes del motor de Wrusp** (`WRUSP_BANCO_AJUSTES=1`) y con un perfil H.264 concreto (`WRUSP_BANCO_PERFIL=baseline`). Medido: H.264 High, Main y Baseline 3.1 con marca `mp42`, HEVC y VP9 se reproducen como `blob:` con los ajustes de Wrusp. El único blob real que falló en el registro de la 0.4.8 declaraba justo Baseline 3.1 `mp42`, así que la diferencia está en los bytes del fichero y hace falta el volcado.

## [0.4.8] — 2026-09-03

### Corregido

- **Ningún medio abre su pipeline hasta que se reproduce.** La precarga se aplazaba solo a los blobs que Wrusp conocía; el registro de la 0.4.7 mostró que WhatsApp pone además vídeos con fuente `https:` (servidos por su service worker), y cada uno levantaba un pipeline de GStreamer nada más aparecer en el chat. Ahora se aplaza para cualquier fuente `blob:` o `https:`, y se devuelve al reproducir. Menos memoria y menos CPU en chats con muchos vídeos.

### Añadido

- **El registro dice qué códecs trae cada vídeo que falla**: marca del contenedor, entradas de códec (`avc1`, `hvc1`, `mp4a`…) y, para H.264, perfil y nivel. Para las fuentes remotas, además, origen y ruta, y el resultado de una petición de rango como la que hace el motor: estado HTTP, tipo de contenido, `Content-Range` y códecs de lo recibido. Es lo que faltaba para distinguir un códec ausente de un servicio que no contesta.
- **Volcado a disco de los medios que fallan**, apagado por defecto: con `WRUSP_GUARDAR_MEDIOS_FALLIDOS=1` (o una ruta de carpeta) en el entorno, los blobs que fallan se guardan en `/tmp/wrusp-medios-fallidos/` para analizarlos con `gst-discoverer-1.0` o `ffprobe`. Documentado en el README.
- **`WRUSP_BANCO_VCODEC` en `banco_faststart`** para fabricar el vídeo de prueba con otro códec. Medido con él: H.264 (baseline y high), HEVC y VP9 se reproducen como `blob:` en WebKitGTK 2.52.5; HEVC va por el decodificador VA-API sin problema y VP9 **solo** va por hardware, así que la rebaja de VA-API sigue limitada a H.264.

## [0.4.7] — 2026-09-03

### Corregido

- **Los chats con GIF dejan de clavar la aplicación.** La 0.4.6 introdujo un bucle: para un vídeo cuyo MP4 ya venía con el índice delante, el remux no tenía nada que hacer, pero el manejador del evento `play` lo seguía viendo como «pendiente de arreglar» y lo pausaba, lo preparaba y lo volvía a arrancar, y ese arranque disparaba otro `play`. Cada GIF del chat entraba en un bucle infinito de pausa y reproducción: medido en el registro del sistema, 33 segundos de CPU en una sesión de 30 segundos, y 11 minutos de CPU con 3,1 GB de pico en otra de dos horas. El bucle existía desde la 0.4.3, pero hasta la 0.4.5 el tope de 35 candidatos expulsaba los vídeos antes de que se notara; al quitarlo en la 0.4.6 afectó a todos. Ahora el resultado de preparar un blob queda registrado también cuando no hay nada que reordenar, y el manejador no lo toca más.
- **Los vídeos que fallan sin que el remux pueda hacer nada dicen por qué.** El registro de la 0.4.6 mostró que los ocho vídeos candidatos que fallaron con código 4 ya tenían el índice delante: la causa del código 4 en este equipo no es la que se venía persiguiendo desde la 0.3.8. Cada fallo anota ahora el motivo por el que no se reordena (índice ya delante, fragmentado, no es MP4, etc.), el esquema de la fuente y el tipo y tamaño del blob.
- **Los blobs que WhatsApp crea fuera de la página ya no quedan sin diagnóstico.** 22 de los 30 fallos de la 0.4.6 eran de blobs que no habían pasado por el `createObjectURL` de la página (WhatsApp descifra parte de los medios en workers). Ahora, al fallar, se leen con `fetch`, entran por el mismo camino de reparación y, si no se dejan leer, el registro lo dice.

### Añadido

- **Maqueta de regresión del bucle** en `banco_faststart`: un MP4 ya ordenado en un `<video autoplay loop>` tiene que arrancar sin que se acumulen pausas ni arranques. `WRUSP_BANCO_MOVFLAGS` permite generar otras variantes del vídeo de prueba (por ejemplo, fragmentado).

## [0.4.6] — 2026-09-02

### Corregido

- **Los vídeos con reproducción automática vuelven a verse, y el chat deja de clavarse.** El remux que endereza los MP4 con el índice al final solo se lanzaba al pulsar reproducir; los GIF y las previsualizaciones silenciosas de WhatsApp llevan `autoplay`, cargan en cuanto reciben la fuente y fallaban antes de que nadie pudiera reordenarlas. La 0.4.4, además, empezó a tratar ese fallo (código 4, «fuente no admitida») como transitorio: el reproductor no se desmontaba y WhatsApp se quedaba reintentando, que es exactamente lo que dejaba la ventana sin responder en la 0.4.3. En el registro real: 233 fallos de ese código desde la 0.4.4 y cero vídeos reordenados. Ahora el fallo es el disparador: si la fuente es un blob que aún no se ha enderezado, se reordena y se reintenta en el acto; si ya lo estaba, o no era uno de esos blobs, el reproductor se detiene como hacía la 0.4.3.
- **Los GIF ya no se quedan congelados al volver a la pantalla.** La 0.4.4 pausaba los vídeos con `autoplay` al salir del área visible para no gastar CPU, pero no los reanudaba al volver. Ahora se reanudan, y solo los que pausó Wrusp, no los que paró el usuario.
- **Un vídeo ya no deja de ser reparable por abrir un chat con muchos adjuntos.** La lista de blobs candidatos se acotaba a 35 entradas y expulsaba vídeos que WhatsApp aún no había reproducido; al pulsarlos ya no había forma de enderezarlos. El tope se aplica ahora solo a las copias reordenadas, que son la única memoria que añade Wrusp, y los blobs sin tipo por debajo de 64 KiB (miniaturas, stickers) ni se apuntan.
- **Pegar una imagen ya no la envía por duplicado.** Desde la 0.4.3 Wrusp comprobaba si WhatsApp había aceptado el adjunto buscando el botón de enviar con un marcado que la WhatsApp real ya no usa, y al no encontrarlo seguía probando vía tras vía: pegado, cuatro soltados sintéticos y las entradas de fichero del menú de adjuntar. Cada vía añadía la misma imagen al previsualizador. Ahora un pegado que WhatsApp toma es un pegado hecho, y hay una sola entrega en curso por gesto: dos Ctrl+V seguidos ya no se solapan.
- **Arrastrar un fichero sobre un mensaje vuelve a adjuntarlo.** El soltado sintético caía sobre el elemento que había bajo el ratón al entrar, pero WhatsApp monta su capa «Suelta aquí» al recibir el arrastre y es esa capa la que escucha el soltado. Ahora el soltado va sobre lo que haya bajo el ratón después de entrar. La confirmación de que WhatsApp lo ha aceptado mira varias señales (botón de enviar con cualquiera de sus marcados, panel de edición, entradas de fichero desmontadas) y, si el soltado no deja rastro, hay una única vía de respaldo en vez de una cascada.
- **La primera cuenta ya no carga WhatsApp tres veces al arrancar.** El tema se aplicaba a la ventana recargando todas las vistas, incluida la que se acababa de crear con el tema ya puesto.

### Añadido

- **Diagnóstico de cada fallo de medio en el registro:** código, estado de red y de datos, si la fuente era un blob candidato o ya reordenado, y su tamaño y tipo. Antes solo salía el código, y no se podía distinguir «remux no aplicado» de «códec ausente».
- **Bancos ampliados** (`cargo run --example banco_faststart` y `banco_soltar`): vídeo con `autoplay` que se repara al fallar y sigue tras salir de la pantalla; pegado que WhatsApp toma sin que el previsualizador se reconozca (una sola entrega); capa «Suelta aquí» que escucha el soltado; dos Ctrl+V seguidos. El arnés retira el temporizador y cierra la ventana de cada maqueta al terminar: antes una maqueta lenta se colaba en la siguiente y el fallo salía atribuido a quien no era.

## [0.4.5] — 2026-09-01

### Seguridad

- **Los identificadores de cuenta quedan blindados.** El id de cada cuenta nombra su carpeta de perfil (`profiles/<id>`), y hasta ahora se aceptaba tal cual viniera en `config.json`: un id manipulado con `../` o una ruta absoluta podía sacar el borrado de una cuenta fuera de `profiles/` y llevarse por delante un directorio ajeno. Ahora el id se valida como UUID canónico en todos los límites —al cargar la configuración se descartan, con aviso en el registro, las entradas inválidas o duplicadas—, la ruta del perfil se comprueba confinada como hijo directo de `profiles/` antes de crearla o borrarla, y borrar una cuenta inexistente devuelve error en vez de aparentar éxito.
- **Una vista ya no puede hablar en nombre de otra.** Las órdenes del canal `wrusp://` viajaban con el id de cuenta dentro del mensaje y se creían sin más: cualquier vista podía atribuir no leídos —y con ellos una notificación— a otra cuenta. El manejador recibe ahora la etiqueta de la webview emisora, que la pone el motor y la página no puede falsear, y la orden del contador solo puede actualizar la cuenta que la emite.
- **Cámara y micrófono solo para WhatsApp.** Antes de conceder un permiso de captura o notificaciones se comprueba que la vista siga en un origen de WhatsApp, con la misma política que ya limita la navegación: si algún día un enlace sacara la vista de ahí, la página de destino no heredará un canal con cámara y micrófono concedidos.

### Corregido

- **La configuración se guarda de forma atómica y los fallos ya no se tragan.** `config.json` se escribía directamente: un cierre a mitad de escritura podía dejarlo truncado, el arranque siguiente lo interpretaba en silencio como configuración vacía y las cuentas «desaparecían». Ahora se escribe a un temporal que se sincroniza y se renombra encima del definitivo —nunca hay un estado a medias—, un fichero ilegible se aparta a `config.json.corrupto` para poder recuperarlo en vez de dejarlo morir pisado, y si una mutación no puede persistirse se revierte en memoria y el error llega a quien la pidió, en vez de aparentar que todo fue bien.
- **Dos descargas simultáneas ya no pueden pisarse.** El nombre alternativo (`foto (2).jpg`) se elegía mirando si existía, y dos descargas a la vez podían pasar ambas esa comprobación y acabar en el mismo fichero; tras 999 colisiones, además, se volvía a la ruta original ocupada. Ahora el destino se reserva creándolo en exclusiva —una sola operación atómica del sistema de ficheros— y nunca se devuelve una ruta ocupada.
- **El `.gitignore` pasa a estar versionado.** Se ignoraba a sí mismo, así que quien clonaba el repositorio no recibía las reglas de exclusión de artefactos de compilación.

## [0.4.4] — 2026-08-31

### Corregido

- **Eliminación de cuelgues al entrar a chats con múltiples vídeos o GIFs:**
  - Se implementa control de concurrencia y visibilidad (`IntersectionObserver` / Viewport Throttling) para elementos `<video>`. Los vídeos o GIFs con `autoplay` que están fuera de la pantalla no abren pipelines innecesarios ni saturan la CPU.
  - Manejo no destructivo de avisos y errores de transporte transitorios en `vigilarFallo`: evita que stalls o hipos de buffering eliminen permanentemente el `src` del reproductor.

- **Optimización de memoria RAM:**
  - Se añade un LRU Cache con límite acotado (máximo 35 elementos) y revocación automática de `ObjectURL` para Blobs multimedia huérfanos, evitando la acumulación desmedida de memoria durante sesiones de chat prolongadas.

- **Rendimiento de WebKitGTK:**
  - Habilitadas las directivas de desplazamiento suave y caché de páginas (`enable_smooth_scrolling` y `enable_page_cache`).

## [0.4.3] — 2026-08-27

### Corregido

- **Los vídeos de los chats vuelven a reproducirse.** La 0.4.2 quitó el parche que los sostenía y no puso nada en su lugar: en el registro real quedaron siete vídeos muertos con `atom has bogus size 720732826` y «Este archivo no es válido y no se puede reproducir». WhatsApp entrega muchos MP4 con su índice al final del fichero, y WebKitGTK sirve los `blob:` por un búfer pequeño: cuando el demuxer va a buscar ese índice, recibe datos de otra posición y se rinde. Wrusp ataca ahora la causa en vez de rodearla: al pulsar reproducir, reordena el MP4 poniendo el índice delante y corrigiendo los desplazamientos de cada trozo. Es el mismo vídeo, byte a byte, solo que ordenado —verificado contra `ffmpeg`: los hashes de fotograma coinciden con el original—, y reordenar uno de 9,6 MiB cuesta 4,5 ms. Si el vídeo ya venía bien, no se toca y no cuesta nada: antes de leer un solo byte se miran solo las cabeceras.

  Se recupera además la precarga perezosa que la 0.4.2 también se llevó: WebKitGTK levanta un pipeline de GStreamer por cada vídeo o nota de voz que haya en el chat, aunque nadie los toque. Medido en banco propio con dos docenas de adjuntos: sin esto, dos vídeos quedaban rotos sin que nadie los abriera.

- **La ventana deja de quedarse muerta después de un vídeo que falla.** Los botones de minimizar, maximizar y cerrar los dibuja GTK dentro del propio proceso, así que si no responden es que la aplicación está ocupada. Lo estaba: un MP4 corrupto dejaba a `avdec_aac` reintentando, y con él **2127 líneas de error en un solo segundo** —medidas en el registro— que había que escribir al disco desde el hilo que dibuja la ventana. Tres cambios: el fallo de un vídeo corta su reproductor en vez de dejarlo reintentando, GStreamer va callado por defecto (`GST_DEBUG=2` desde consola para diagnosticar) y el registro ya no se escribe desde ese hilo, sino por una tubería que vacía un hilo aparte.

- **Arrastrar un fichero a un chat vuelve a adjuntarlo.** El transporte funcionaba —el registro decía «soltado aceptado en P»— pero no adjuntaba nada: se daba por bueno el primer elemento que llamase a `preventDefault`, y eso lo hace WhatsApp en toda la ventana para que el navegador no abra el fichero encima de la conversación. Ahora se comprueba el efecto, no la cortesía: si tras el soltado no aparece el previsualizador con el botón de enviar, se prueba el siguiente destino y, al final, la misma entrada de fichero que hay detrás del menú de adjuntar. Las imágenes y los vídeos van por la entrada de medios y el resto por la de documentos.

### Añadido

- **Banco de pruebas de la reordenación de vídeos** (`cargo run --example banco_faststart`). Comprueba byte a byte que cada trozo del fichero reordenado apunta a los mismos datos que antes —`stco` y `co64`—, que lo que no hay que tocar no se toca, y con `ffmpeg` a mano reproduce de verdad un H.264/AAC con el índice al final y un chat con dos docenas de adjuntos.
- **Banco de pruebas de la entrega de ficheros** (`cargo run --example banco_soltar`). Imita a quien corta el evento sin adjuntar nada, que es lo que despistaba a Wrusp, y comprueba que el fichero acaba puesto y por la entrada que le toca. Con el script de la 0.4.2 canta el fallo con el mismo mensaje que salía en el registro real.

## [0.4.2] — 2026-08-27

### Corregido

- **Reproducción de vídeo nativa fluida sin consumo de CPU:** los vídeos vuelven a reproducirse de forma nativa por GStreamer sin conversión a `data:` URL ni retrasos de decodificación en JavaScript, eliminando la pantalla gris con siluetas y la saturación del procesador al pulsar reproducir.
- **Acción inmediata de los botones de ventana:** retirado el manejador de arrastre a nivel de ventana que capturaba los clics sobre la barra de título en estado desmaximizado; los botones de cerrar, minimizar y maximizar responden al primer clic en cualquier modo.

## [0.4.1] — 2026-08-27

### Corregido

- **Rendimiento en chats multimedia sin picos de CPU ni cuelgues:**
  - Precarga perezosa (`preload="none"`) en audios y vídeos inactivos: evita que WebKitGTK arranque decenas de pipelines concurrentes de GStreamer al abrir un chat. La carga solo se inicia al reproducir.
  - Eliminado el límite restrictivo de 2 MiB en la conversión de blobs a `data:` URL, evitando la corrupción de buffers y bucles de decodificación en `avdec_aac` y `h264parse`.
  - Eliminado el recálculo forzado de estilos (`layout thrashing`) en `corregirCapas` sobre burbujas de mensajes.
  - Reducido el nivel de registro por defecto de GStreamer a `GST_DEBUG=1` para evitar saturación de E/S de disco.
- **Visualización completa de emojis:**
  - Configurado el disfraz de plataforma para que WhatsApp Web entregue su conjunto completo de imágenes de emojis estilo Apple, solventando los huecos en blanco causados por la incompatibilidad de WebKitGTK con la fuente vectorial `Noto-COLRv1.ttf` en Linux.
- **Arrastrar y soltar ficheros locales:**
  - Captura de eventos de soltado a nivel de ventana principal GTK (`WindowEvent::DragDrop`) y enrutado directo a la vista de chat activa.
- **Responsividad de los botones de la ventana:**
  - Implementada caché de estado en `icon::apply` para evitar lecturas de disco y operaciones síncronas innecesarias en el bucle principal de GTK ante cambios de no leídos.

## [0.4.0] — 2026-08-27

### Añadido

- **Personalización y gestión de cuentas:**
  - Selector de color de acento por cuenta, visible en la barra lateral y en la lista de ajustes.
  - Silenciado individual de notificaciones por cuenta con indicador visual.
  - Reordenación en caliente de cuentas (botones subir/bajar en ajustes).
  - Nuevos atajos de teclado para rotación rápida entre cuentas: `Ctrl+Tab` / `Ctrl+Shift+Tab` y `Ctrl+PageDown` / `Ctrl+PageUp`.
- **Notificaciones interactivas y privacidad:**
  - Al hacer clic sobre una notificación de escritorio, Wrusp se enfoca y abre directamente la cuenta receptora del mensaje.
  - Modo privado de notificaciones opcional para ocultar el contenido de los mensajes en los avisos del sistema.
- **Diagnóstico del sistema y multimedia:**
  - Nuevo panel de diagnóstico en ajustes con verificación en vivo de códecs GStreamer (H.264 / AAC), motor WebKitGTK y uso de disco.
  - Botón para purgar la caché de plugins de GStreamer.
- **Integración con el sistema y distribución:**
  - Opción de inicio automático al encender el equipo (`~/.config/autostart/wrusp.desktop`) con soporte de argumento `--hidden`.
  - Selector de directorios mejorado con cascada `zenity` → `kdialog` → `qarma`.
  - Manifiesto Flatpak (`distribution/flatpak/org.wrusp.Wrusp.yaml`) y metadatos AppStream.

## [0.3.12] — 2026-08-24

### Corregido

- **Las notificaciones ya aparecen en GNOME.** Wrusp recibía el aviso de WhatsApp y GNOME confirmaba la llamada D-Bus, pero el emisor se desconectaba inmediatamente después. GNOME liga la fuente de notificaciones a esa conexión y la destruía antes de llegar a pintar el banner. Ahora todos los avisos pasan por una única conexión que permanece viva mientras Wrusp está abierto. También se declara explícitamente `Wrusp.desktop`, la categoría de mensajería y el sonido estándar, para que el escritorio aplique el icono y las preferencias correctas de la aplicación.

### Añadido

- **Banco manual de notificaciones** (`cargo run --example banco_notificaciones`). Emite dos avisos consecutivos para comprobar que el escritorio los muestra y que ambos comparten el mismo emisor D-Bus; es exactamente la condición que faltaba en GNOME.

## [0.3.11] — 2026-08-24

### Corregido

- **Abrir un chat con muchos vídeos e imágenes deja de bloquear la aplicación.** El parche que evita la corrupción de MP4 grandes convertía cada vídeo a base64 nada más aparecer, aunque no se reprodujese: varios adjuntos disparaban lecturas completas simultáneas y duplicaban su tamaño en memoria. Ahora cada MP4 se materializa solo al pulsar reproducir, su memoria se libera al salir del chat y los observadores agrupan el trabajo de las miniaturas en lugar de recorrer y medir todo el documento repetidamente.

## [0.3.10] — 2026-08-24

### Corregido

- **Los chats vuelven a abrirse: la 0.3.9 dejaba el panel de conversación en blanco.** Al ocultar el anuncio de «WhatsApp para Mac», el script subía por los elementos que lo envuelven buscando la tarjeta que hay que esconder, y el único freno era su tamaño. Pero ese anuncio vive **dentro del panel de conversación**, y un elemento al que aún no se le ha calculado la posición mide cero, así que pasaba por «pequeño»: el panel entero acababa oculto y ahí se quedaba el resto de la sesión, aunque después pulsaras un chat. Reproducido con una maqueta de la estructura de WhatsApp antes de tocar nada, y verificado después. Que solo pasara en una de las cuentas es cuestión de cuál de las dos llegó a enseñar el anuncio.

  De paso se corrige algo que la 0.3.9 hacía sin que se notara: **los mensajes de la propia conversación que mencionaran «WhatsApp para Mac» —o que llevaran un enlace a la tienda— también desaparecían**. Ahora nada del contenido de los chats se toca nunca, y el anuncio se busca por texto solo donde puede estar: la pantalla sin conversación abierta y las ventanas emergentes.

  Y por si acaso: lo que se oculta se vigila. Si deja de anunciar nada, vuelve a mostrarse. Una equivocación de puntería dura una pasada, no toda la sesión.

### Añadido

- **Banco de pruebas del script del anuncio** (`cargo run --example banco_promo`). Levanta dos maquetas con la estructura de WhatsApp Web y comprueba lo que debe desaparecer y lo que no: el panel, la lista de chats, la caja de escritura y los mensajes siguen vivos; el anuncio y la emergente, no. Con el script de la 0.3.9 canta cinco fallos.

## [0.3.9] — 2026-08-24

### Corregido

- **Copiar una imagen del chat copia la imagen, no su dirección.** Con el clic derecho sobre una foto y «Copiar imagen», lo que acababa en el portapapeles era `blob:https://web.whatsapp.com/…`; pegarlo en cualquier sitio daba ese texto. Medido con banco propio contra WebKitGTK 2.52: el motor **sí** sabe copiar imágenes (escribir `image/png` o `image/jpeg` desde la página deja la foto de verdad en el portapapeles del escritorio) y traer los bytes de la página a Wrusp cuesta 5 ms para 160 KB. Lo que falla es la acción del menú nativo cuando la imagen es un blob, que es como WhatsApp sirve todas las suyas. Wrusp sustituye esa entrada del menú por una propia que pide los bytes a la página y los deja en el portapapeles. Si es WhatsApp —y no el menú— quien copia la dirección, también se corrige.
- **Los botones de minimizar, maximizar y cerrar dejan de quedarse muertos.** Los dibuja el gestor de ventanas, así que si no responden es que la aplicación no contesta. Había dos esperas síncronas en el hilo que dibuja la interfaz: la notificación de escritorio (una llamada D-Bus al servidor de notificaciones) y la lectura del portapapeles al pegar (una espera a que conteste otra aplicación). Como las notificaciones llegan cuando llegan, el bloqueo no tenía patrón. Ahora ninguna de las dos bloquea la ventana.
- **Los iconos que salían en blanco en el selector.** De los 193 del catálogo, 14 no pintaban nada visible: seis traían el degradado sin convertir —el atributo era un objeto de JavaScript volcado como texto, que ningún navegador pinta— y a ocho les faltaba el fondo, así que quedaba el logo blanco sobre nada. Reparados y verificados uno a uno. El selector pinta además cada icono sobre un tablero de contraste medio: el catálogo tiene iconos blancos y negros, y sobre un fondo liso siempre había unos cuantos que parecían celdas vacías, en el tema claro o en el oscuro.
- **Menos insistencia con «WhatsApp para Mac».** El disfraz de Chrome se quedaba corto: faltaba `window.chrome` —la comprobación más extendida para separar Chrome de Safari—, la lista de complementos del visor de PDF y un par de propiedades de `navigator` que WebKitGTK no tiene. Viéndonos como Safari, WhatsApp deducía Mac. Además, el anuncio se busca ahora también por su texto y no solo por el enlace a la tienda, y las ventanas emergentes se cierran por su propio botón.

### Cambiado

- **Los ajustes se ordenan con un menú lateral.** Estaban en una sola columna, con casi todo plegado dentro de desplegables. Ahora hay seis secciones —Cuentas, Apariencia, Carpetas, Comportamiento, Atajos y Acerca de— y se abre la última que estuvieras mirando. El tema pasa de la cabecera a Apariencia, junto al icono de la aplicación.

## [0.3.8] — 2026-08-20

### Corregido

- **Los vídeos MP4 grandes se reproducen desde el primer fotograma, sin una pantalla gris durante media reproducción.** WebKitGTK 2.52 obliga a pasar los vídeos `blob:` por `playbin3` y les aplica un búfer circular fijo de 2 MiB. Cuando el MP4 es mayor y tiene su índice al final —la forma en que WhatsApp entrega muchos vídeos—, GStreamer 1.28 recibe primero datos de la mitad y después los del inicio: el registro mostraba rangos mezclados, H.264/AAC corrupto y timestamps que retrocedían de 13,03 s a 0,06 s. Wrusp materializa únicamente esos blobs MP4 problemáticos por una ruta que evita el búfer, preservando la posición, el estado de reproducción y la promesa de `play()`. Verificado con el vídeo real que fallaba y con un MP4 de control de 5,7 MiB: 402 fotogramas decodificados, cero descartados y ningún error.

## [0.3.7] — 2026-08-20

### Corregido

- **Los vídeos dejan de quedarse clavados después de unos fotogramas en Fedora 44.** WebKitGTK 2.52 y GStreamer 1.28 negocian en el sink GL texturas External OES que después no pueden volver a mapear; el registro real mostraba `Cannot map External OES textures`, `invalid video buffer received` y finalmente `Decode error`. Wrusp usa ahora el sink de memoria normal sin apagar el renderizador de toda la vista. Verificado con un H.264 de 1024×576 leído también desde canvas, como hace WhatsApp: el camino anterior produjo 345 buffers inválidos en 345 fotogramas; el nuevo entregó los 354 fotogramas, todos los callbacks y cero errores.
- **Las notificaciones llegan cuando Wrusp está abierto pero en segundo plano.** Se estaban descartando siempre que la ventana fuese visible y la cuenta estuviese seleccionada, incluso cubierta por otra aplicación o situada en otro escritorio. Ahora solo se omiten cuando esa cuenta está seleccionada y Wrusp tiene realmente el foco.

## [0.3.6] — 2026-08-19

### Corregido

- **Los vídeos vuelven a reproducirse: la culpa era de la decodificación por hardware.** Con `mesa-va-drivers-freeworld` instalado —que el propio README recomendaba— el decodificador VA-API pasa a tener más rango que el de software y se queda con todos los vídeos… y con los de WhatsApp falla. En el registro de un caso real, los tres reproductores de la sesión usaron `vah264dec` y los tres murieron en `vaEndPicture: operation failed` y «Failed to decode data», con avisos de flujo mal formado. Con un fichero suelto ese mismo decodificador va bien, así que lo que no digiere es la forma troceada en que WhatsApp entrega el vídeo. Wrusp baja ahora el rango de los decodificadores por hardware para que ganen los de software, y respeta tu elección si ya traes la variable puesta. El README recomendaba ese paquete sin avisar de esto: corregido.

### Añadido

- **Registro de la cadena completa de notificaciones.** Hasta ahora, cuando no llegaba una notificación no había forma de saber en qué eslabón se perdía. El registro anota el permiso que se concede al arrancar, cada notificación que entrega el motor (sin su contenido: el registro no es sitio para los mensajes de nadie), y qué se hace con ella — enviada al escritorio, descartada porque tienes esa cuenta a la vista, o descartada porque las desactivaste en ajustes.

## [0.3.5] — 2026-08-19

### Corregido

- **El escritorio deja de llenarse de controles de reproducción muertos.** WebKitGTK publica una sesión de medios en el escritorio por cada audio o vídeo que suena —de ahí los «wrusp» del panel de GNOME— pero no la retira al terminar: veinte vídeos dejaban veinte entradas, y ahí se quedaban hasta cerrar la aplicación. Comprobado en el bus de la sesión, con reproductores acumulados del proceso web de Wrusp. Se desactiva esa integración del motor, verificado con la misma prueba antes y después: sin el cambio aparece una entrada nueva por reproducción, con él ninguna, y el vídeo y el audio se siguen reproduciendo igual. A cambio, las teclas de medios del teclado ya no controlan lo que suena en WhatsApp.

## [0.3.4] — 2026-08-19

### Corregido

- **Vuelven las notificaciones de escritorio.** Desde WebKitGTK 2.40 el motor decide el permiso preguntándoselo a la aplicación por una vía nueva, y además siembra el valor de `Notification.permission` **solo al lanzar el proceso web**, antes de que Tauri deje configurar la vista. El resultado, medido: la página veía el permiso en «default» pese a que Wrusp lo concedía, WhatsApp no emitía un solo aviso, y no había forma de arreglarlo desde la página porque pedir el permiso sin un clic del usuario devuelve «denegado». Ahora Wrusp contesta esa consulta y se asegura de que el proceso web arranque con el permiso ya concedido; comprobado de extremo a extremo, con la notificación llegando al escritorio. No lo rompió una versión de Wrusp, sino la actualización del motor del sistema.
- **Pegar una captura se entrega ahora como un pegado de verdad.** La 0.3.3 recuperaba la imagen del portapapeles pero se la ofrecía a WhatsApp como si la hubieras soltado, y WhatsApp no la recogía. Ahora se le entrega como el evento de pegado que espera, con el fichero dentro, apuntando a la caja de escritura donde estabas.
- **Arrastrar y soltar: la entrega llega donde tiene que llegar.** Los eventos se dirigían a un punto que podía quedar fuera del panel de conversación —y un evento solo lo ven su destino y sus padres—, y se lanzaban los tres seguidos sin dar tiempo a que WhatsApp actualizara su estado. Ahora se prueban el punto del soltado, la caja con el foco y el centro de la conversación, con un respiro entre eventos, y se comprueba si el otro lado lo acepta.

### Añadido

- **El puente de ficheros deja rastro en el registro.** Cada entrega anota cuántos ficheros se empujaron y si WhatsApp los aceptó, con nombres y destino. Las dos averías anteriores no dejaban ni una línea: se diagnosticaban a ciegas.

## [0.3.3] — 2026-08-19

### Corregido

- **Pegar una imagen en un chat vuelve a adjuntarla.** WebKitGTK no le entrega a la página lo que se pega si no es texto: medido con banco de pruebas propio, teniendo un PNG en el portapapeles el evento `paste` llega con `tipos=[] ficheros=0 items=[]`, mientras que con texto llega `tipos=[text/plain]`. El motor sí tiene la imagen —la incrusta en la caja de escritura como `<img src="blob:…">`—, pero WhatsApp busca un fichero en ese evento y no encontraba nada. Ahora, cuando el motor no le pasa nada a la página, Wrusp lee el portapapeles desde Rust y le entrega la imagen a WhatsApp como si la hubieras soltado en el chat; la imagen deja además de colarse dentro de la caja de texto. También funciona con un fichero copiado en el gestor de ficheros.
- **Arrastrar y soltar vuelve a funcionar: WhatsApp cerró la puerta que usaba el puente.** Los ficheros soltados se le servían a la página en `wrusp://drop/…` y esta los pedía con `fetch`; la política de seguridad de contenido de WhatsApp Web no admite esquemas propios en `connect-src`, así que la petición se rechazaba y el puente se rendía sin decir nada (en el registro: «Refused to connect to wrusp://drop/lista»). El mismo bloqueo afecta desde hace tiempo a la barra lateral, que sobrevive porque tiene un camino alternativo. Ahora es Rust quien **empuja** los bytes a la vista en trozos, una vía que la política de la página no gobierna, verificado reproduciendo esa misma política en el banco de pruebas: dos ficheros soltados a la vez llegan con su tamaño y su suma de control exactos. De paso la página ya no puede pedirle nada a Wrusp: solo recibe lo que acabas de soltar o pegar.

## [0.3.2] — 2026-08-18

### Corregido

- **Descargar un fichero de un chat vuelve a funcionar, y ahora pregunta dónde guardarlo.** WhatsApp entrega las descargas navegando a un `blob:` con atributo `download`, y el filtro de navegación de las vistas solo admitía `https`: la descarga se cancelaba antes de llegar al gestor y no pasaba absolutamente nada, fuera un PDF, una imagen o un vídeo (confirmado con arnés local: `blob:` y `data:` morían en el filtro; solo una descarga HTTP directa llegaba a guardarse). Ahora los `blob:` creados por la propia página se aceptan —los de cualquier otro origen se siguen rechazando— y WebKit los convierte en la descarga que son. Además, en vez de guardar en silencio, cada descarga abre el diálogo nativo de «guardar como», partiendo de la carpeta configurada en ajustes y del nombre que sugiere la página; cancelar el diálogo cancela la descarga, y todo queda anotado en el registro. En Windows y macOS se conserva el guardado directo en la carpeta configurada.
- **Documentación de códecs en Fedora afinada tras un caso real.** El README omitía `gstreamer1-plugin-libav` en la línea de Fedora (es el plugin que expone `avdec_h264`; sin él, `libavcodec-freeworld` no aporta nada) y, sobre todo, no avisaba de que «volver a abrir la aplicación» exige salir de verdad: cerrar la ventana deja Wrusp vivo en la bandeja, relanzar el binario solo enfoca la instancia en marcha, y un proceso ya arrancado no relee el registro de GStreamer. Caso diagnosticado: códecs instalados con la aplicación abierta — el registro tardó día y medio en reescanearse solo y el proceso seguía siendo el anterior, así que solo se reproducía el perfil baseline (un vídeo de iPhone sí; los Main/High, clavados en el primer fotograma) pese a estar ya todo instalado. Verificado que con el registro al día `avdec_h264` decodifica un High 1080p60 real sin errores.

## [0.3.1] — 2026-08-17

### Corregido

- **El visor de fotos ya no queda cortado por la barra lateral.** La barra abre su hueco con padding en `body`, pero las capas fijas a pantalla completa —el visor de medios, entre otras— se anclan al viewport y lo ignoraban: sus primeros 60 píxeles quedaban debajo de la barra. Como las clases de WhatsApp cambian en cada despliegue, la corrección no depende de ningún selector: cualquier capa fija que cubra casi todo el viewport pegada al borde izquierdo recibe el mismo hueco automáticamente. Los menús y globos pequeños no se tocan.

## [0.3.0] — 2026-08-17

### Corregido

- **Los vídeos vuelven a reproducirse: se oculta la parte de vídeo de WebCodecs.** WebKitGTK anuncia `VideoDecoder` y asegura soportar H.264, pero su decodificación real no emite un solo fotograma (240 unidades válidas → 0 fotogramas y «Decode error», medido con arnés propio). WhatsApp Web, al verse en Chrome con WebCodecs disponible, elige su reproductor moderno sobre esa API: el play no hacía nada y el fotograma no se movía aunque el tiempo corriera. Esto explica también por qué «al principio funcionaba sin tocar nada»: lo que cambió no fue Wrusp, fue WhatsApp desplegando ese reproductor. Sin la API a la vista, la página cae al reproductor clásico `<video>`/MSE, que funciona. El audio (`AudioDecoder`) se deja intacto: las notas de voz no presentaban síntomas.

### Añadido

- **Registro consultable desde ajustes.** Todo lo que la aplicación y el motor escriben —incluida la consola JavaScript de WhatsApp Web y los avisos de GStreamer— queda en `wrusp.log`, en una carpeta configurable (por defecto `~/.local/state/wrusp/logs`) con botón para abrirla desde preferencias. Rotación sencilla a los 5 MB. Pensado para que la próxima vez que un vídeo no arranque, el porqué esté escrito en un sitio que se pueda mirar.

## [0.2.2] — 2026-08-17

### Corregido

- **Revertida la desactivación del renderizador DMA-BUF de la 0.2.1**: resultó una regresión. Con esa variable, `requestVideoFrameCallback` no dispara nunca, y WhatsApp usa justo esa API para revelar el vídeo cuando llega el primer fotograma: el reproductor se quedaba clavado en el póster —siempre el mismo fotograma aunque el tiempo avanzara— y el botón de play parecía no hacer nada. Con el renderizador por defecto la reproducción, el MSE y la lectura de fotogramas funcionan; los vídeos que no arrancan son cuestión de códecs del sistema (ver README).

## [0.2.1] — 2026-08-17

### Corregido

- **Los vídeos vuelven a reproducirse y las miniaturas dejan de salir con nieve.** El renderizador DMA-BUF de WebKitGTK no deja leer los fotogramas de vídeo desde canvas ni WebGL —el primero devuelve negro y el segundo, ruido de textura sin inicializar—, y esa lectura es justo la vía por la que WhatsApp genera miniaturas y previsualizaciones: según el vídeo, salía nieve o un «no se puede reproducir el video». Wrusp lo desactiva al arrancar (solo en Linux, y respetando el valor si ya lo has fijado tú fuera).
- **El desplazamiento dentro de los chats va más fluido.** Mismo origen y mismo remedio: sin el renderizador DMA-BUF, una página tipo chat con miles de mensajes pasa de 75 a 97 FPS.
- El README recomendaba en Fedora el plugin openh264, que solo decodifica el perfil baseline de H.264: bastantes vídeos de WhatsApp usan Main o High y no arrancaban o se veían a medias. Las instrucciones apuntan ahora a `libavcodec-freeworld` (RPM Fusion), con el aviso de limpiar la caché del registro de GStreamer si los códecs llegan después que la aplicación.

## [0.2.0] — 2026-08-14

### Añadido

- **Arrastrar y soltar ficheros sobre un chat.** El motor entrega la ruta de lo que sueltas, pero no construye el fichero que la página necesita, así que soltar algo sobre un chat no hacía absolutamente nada. Ahora Wrusp recoge lo soltado y se lo entrega a WhatsApp en el punto exacto donde lo has soltado, con su nombre y su tipo. Solo se puede acceder a lo que acabas de soltar y durante unos segundos, así que la página no tiene forma de leer nada más del disco.

## [0.1.1] — 2026-08-14

### Corregido

- **El motor deja de cerrarle el portapapeles a la página.** WebKitGTK bloquea por defecto el acceso de JavaScript al portapapeles, así que WhatsApp no podía leer lo que se pega ni escribir al copiar.
- **Los recursos internos de WhatsApp dejan de abrirse en el navegador.** La vista solo admitía `web.whatsapp.com`, así que lo que WhatsApp carga dentro desde otros dominios suyos —el visor de PDF en `webtp.whatsapp.net` y el mantenimiento de caché en `flows.whatsapp.net`— se cancelaba y acababa como pestañas sueltas en el navegador cada poco rato. Ahora se cargan donde deben, y con ellos vuelven a verse los PDF dentro de la aplicación. Los enlaces de un chat y la web pública de WhatsApp se siguen abriendo fuera.

## [0.1.0] — 2026-08-14

### Añadido

- **Cliente de escritorio no oficial de WhatsApp para Linux**, escrito en Rust con Tauri 2. No reimplementa nada del protocolo: envuelve WhatsApp Web en un webview nativo, con las mismas condiciones de servicio que tendría en un navegador.
- **Multicuenta con sesiones aisladas**: cada cuenta tiene su propio perfil de webview, así que las sesiones no se mezclan y borrar una cuenta cierra la suya.
- **Una sola ventana con barra lateral**: todas las cuentas conviven en la misma ventana y cambiar entre ellas es un clic, sin recargar la sesión.
- **El vídeo se reproduce dentro del chat**, con los códecs que ya trae el sistema por GStreamer.
- **Notas de voz y cámara**, concediendo a la vista los permisos de captura que WebKitGTK trae desactivados.
- **Notificaciones de escritorio** con remitente y mensaje, recogidas de la señal nativa del motor —que cubre también las del service worker, la vía real de WhatsApp— y respetando la cuenta que tienes delante.
- **Contador de no leídos** en la barra lateral, en el icono de la aplicación y en la bandeja.
- **Icono en la bandeja del sistema**: cerrar la ventana la oculta y Wrusp sigue recibiendo mensajes.
- **Atajos de teclado**: `Ctrl`+`1`…`9` para cambiar de cuenta, `Ctrl`+`U` para añadir una, `Ctrl`+`P` para los ajustes y zoom por cuenta que se recuerda.
- **Tema claro, oscuro o el del sistema**, aplicado también a WhatsApp Web.
- **Arrastrar y soltar** un fichero sobre un chat para enviarlo, y descargas a la carpeta que elijas.
- **Instancia única**: relanzar el binario enfoca la ventana que ya está abierta.
- Paquetes para Linux (deb, rpm, AppImage y Arch), Windows (msi e instalador) y macOS (dmg), con `SHA256SUMS.txt` y attestation de procedencia.

### Notas

- **Las llamadas no funcionan en Fedora**, y no es cosa de Wrusp: su WebKitGTK está compilado sin WebRTC, así que `RTCPeerConnection` no existe y WhatsApp responde que el navegador no admite llamadas. Depende de que la distribución lo habilite.
- El vídeo necesita que el sistema traiga los códecs de GStreamer correspondientes. Wrusp no distribuye ninguno.
- En GNOME hace falta la extensión AppIndicator para ver el icono de la bandeja; es comportamiento del escritorio, no de la aplicación.
- Los binarios de Windows y macOS no van firmados.

[0.3.1]: https://github.com/Aleixenandros/Wrusp/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/Aleixenandros/Wrusp/compare/v0.2.2...v0.3.0
[0.2.2]: https://github.com/Aleixenandros/Wrusp/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/Aleixenandros/Wrusp/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/Aleixenandros/Wrusp/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/Aleixenandros/Wrusp/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/Aleixenandros/Wrusp/releases/tag/v0.1.0
