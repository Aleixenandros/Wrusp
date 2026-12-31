//! Banco de la página de ajustes: se carga entera y se usa como la usaría una
//! persona.
//!
//! Nació en la 0.4.17 para la comprobación de actualizaciones
//! (`banco_actualizacion`), desde la 0.4.18 cubre lo que la página hace sin
//! ayuda de nadie y desde la 0.4.27 también lo que hace **cuando algo falla**:
//! el puente con Rust que rechaza una orden, que tarda diez segundos o que
//! contesta que la configuración no se pudo leer.
//!
//! Lo que comprueba de verdad no es solo que cada cosa funcione, sino unas
//! cuantas costumbres que se rompen en silencio:
//!
//! - que comprobar actualizaciones **no descargue nada** sin que lo pidan;
//! - que el paquete que se ofrece sea el de esta distribución y arquitectura;
//! - que cada sección arranque por su cuenta: una que falle o tarde no deja
//!   mudas a las demás, y las cuentas no esperan a nadie (ADR-045, A12);
//! - que un error se quede escrito junto a su control, con su reintento, y
//!   que la pantalla no enseñe como guardado lo que no se guardó;
//! - que nada se salga de la ventana a 580, 680, 681 y 900 px con el texto al
//!   125 %.
//!
//! Carga `ui/index.html`, `ui/main.js` y `ui/style.css` de verdad, empotrados
//! aquí para que no haya copias que envejezcan, con dos postizos: el puente
//! con Rust, que apunta lo que se le pide y contesta lo que cada escenario
//! diga, y `fetch`, que responde con una versión publicada real de GitHub. No
//! toca la red ni crea ningún `<video>`. Necesita sesión gráfica:
//!
//! ```sh
//! cargo run --example banco_ajustes
//! ```
//!
//! `WRUSP_BANCO_SOLO=texto` corre solo los escenarios cuyo nombre lo contenga.

use gtk::prelude::*;
use webkit2gtk::{SettingsExt, WebView, WebViewExt};

const INDEX: &str = include_str!("../../ui/index.html");
const MAIN_JS: &str = include_str!("../../ui/main.js");
const STYLE: &str = include_str!("../../ui/style.css");

/// Respuesta de `releases/latest` como la da GitHub, recortada a lo que lee la
/// página. Los nombres y los tamaños son los de la v0.4.16 publicada.
const RELEASE: &str = r##"{
  "tag_name": "v0.4.16",
  "html_url": "https://github.com/Aleixenandros/Wrusp/releases/tag/v0.4.16",
  "assets": [
    { "name": "SHA256SUMS.txt", "size": 1024,
      "browser_download_url": "https://github.com/Aleixenandros/Wrusp/releases/download/v0.4.16/SHA256SUMS.txt" },
    { "name": "Wrusp-0.4.16-1-x86_64.pkg.tar.zst", "size": 4718592,
      "browser_download_url": "https://github.com/Aleixenandros/Wrusp/releases/download/v0.4.16/Wrusp-0.4.16-1-x86_64.pkg.tar.zst" },
    { "name": "Wrusp-0.4.16-1.x86_64.rpm", "size": 4928307,
      "browser_download_url": "https://github.com/Aleixenandros/Wrusp/releases/download/v0.4.16/Wrusp-0.4.16-1.x86_64.rpm" },
    { "name": "Wrusp_0.4.16_aarch64.app.tar.gz", "size": 4508876,
      "browser_download_url": "https://github.com/Aleixenandros/Wrusp/releases/download/v0.4.16/Wrusp_0.4.16_aarch64.app.tar.gz" },
    { "name": "Wrusp_0.4.16_aarch64.dmg", "size": 4613734,
      "browser_download_url": "https://github.com/Aleixenandros/Wrusp/releases/download/v0.4.16/Wrusp_0.4.16_aarch64.dmg" },
    { "name": "Wrusp_0.4.16_amd64.AppImage", "size": 82634342,
      "browser_download_url": "https://github.com/Aleixenandros/Wrusp/releases/download/v0.4.16/Wrusp_0.4.16_amd64.AppImage" },
    { "name": "Wrusp_0.4.16_amd64.deb", "size": 5452595,
      "browser_download_url": "https://github.com/Aleixenandros/Wrusp/releases/download/v0.4.16/Wrusp_0.4.16_amd64.deb" },
    { "name": "Wrusp_0.4.16_x64-setup.exe", "size": 3670016,
      "browser_download_url": "https://github.com/Aleixenandros/Wrusp/releases/download/v0.4.16/Wrusp_0.4.16_x64-setup.exe" },
    { "name": "Wrusp_0.4.16_x64_en-US.msi", "size": 5033164,
      "browser_download_url": "https://github.com/Aleixenandros/Wrusp/releases/download/v0.4.16/Wrusp_0.4.16_x64_en-US.msi" }
  ]
}"##;

/// Los postizos, delante del guion de la página. `banco` es lo que cada
/// escenario toca: qué contesta cada orden, cuál falla y cuál tarda.
const POSTIZOS: &str = r##"
window.__wruspPedido = [];
const banco = {
  about: {
    version: '0.4.15',
    repository: 'https://github.com/Aleixenandros/Wrusp',
    releases: 'https://github.com/Aleixenandros/Wrusp/releases',
    issues: 'https://github.com/Aleixenandros/Wrusp/issues',
    license: 'https://github.com/Aleixenandros/Wrusp/blob/main/LICENSE',
    packageSuffix: '.rpm',
    arch: 'x86_64',
  },
  cuentas: [],
  responde: {},      // orden → valor, o función (args, vez) → valor
  falla: {},         // orden → motivo, o función (args, vez) → motivo o null
  demora: {},        // orden → milisegundos
  veces: {},
  catalogoFalla: false,
};
window.__banco = banco;
const cuenta = (id, name, mas) => Object.assign({
  id, name, color: null, muted: false, openAtStart: false, first: false,
  initials: name.slice(0, 1).toUpperCase(), state: 'closed', error: '', unread: 0, quietUntil: '',
}, mas || {});
const porDefecto = {
  get_about: () => banco.about,
  get_ai_settings: () => ({cli:false, mcp:false, cliRunning:false, mcpRunning:false, binary:'/opt/Mi app/wrusp'}),
  list_accounts: () => banco.cuentas,
  get_theme: () => 'system',
  get_app_icon: () => 'whatsapp-logo-2449-orange',
  get_toggles: () => ({
    closeToTray: true, notifications: true, autostart: false, autostartSupported: true,
    saveFailedMedia: false, spellCheck: true,
  }),
  get_folders: () => ({
    downloadDir: '', downloadDefault: '/home/u/Descargas',
    tempDir: '', tempDefault: '/tmp', tempActive: '/tmp',
    logDir: '', logDefault: '/home/u/.local/state/wrusp/logs',
    logActive: '/home/u/.local/state/wrusp/logs',
  }),
  get_diagnostics: () => ({
    webkitVersion: 'WebKitGTK 2.54.3', h264: 'ok', h264DecoderName: 'avdec_h264',
    aac: 'ok', aacDecoderName: 'avdec_aac',
    gstreamerCacheSize: 1048576, profilesSize: 314572800, logSize: 5242880,
    osInfo: 'linux x86_64',
  }),
  // Tres líneas que caen en filtros distintos, y uno de los textos lleva
  // marcado: el visor no debe interpretarlo.
  get_log_tail: () => [
    'wrusp: página: vídeo entregado como data: (900 KiB)',
    'CONSOLE NETWORK ERROR WebSocket connection failed',
    'wrusp: <b>notificación</b> enviada al escritorio (id 7)',
  ].join('\n'),
  diagnostic_report: () => '### Diagnóstico de Wrusp\n\n- **Wrusp:** 0.4.27\n',
  get_config_health: () => ({ ok: true, reason: '', rescue: '', rescueError: '', backup: [], canOverwrite: false }),
  get_notification_settings: () => ({ detail: 'all', quietHours: [], status: '' }),
  get_pending_cleanups: () => ({ count: 0, errors: [] }),
  get_failed_media: () => ({
    enabled: false, forced: false, variable: 'WRUSP_GUARDAR_MEDIOS_FALLIDOS',
    dir: '/home/u/.local/state/wrusp/logs/medios-fallidos', saved: 0, max: 5, files: [], totalBytes: 0,
  }),
  clear_gstreamer_cache: () => 2,
};
window.__TAURI__ = {
  core: {
    invoke: (orden, args) => {
      const vez = (banco.veces[orden] = (banco.veces[orden] || 0) + 1);
      window.__wruspPedido.push({ orden, args });
      const responder = () => {
        const fallo = banco.falla[orden];
        const motivo = typeof fallo === 'function' ? fallo(args, vez) : fallo;
        if (motivo) return Promise.reject(motivo);
        const r = orden in banco.responde ? banco.responde[orden] : porDefecto[orden];
        const valor = typeof r === 'function' ? r(args, vez) : r;
        return Promise.resolve(valor === undefined ? null : valor);
      };
      const ms = banco.demora[orden];
      return ms ? new Promise((listo) => setTimeout(listo, ms)).then(responder) : responder();
    },
  },
};

// La versión publicada, sin salir a la red. Cualquier otra dirección es un
// fallo: la página no debería pedir nada más.
window.__wruspFetch = [];
window.fetch = (url) => {
  window.__wruspFetch.push(String(url));
  if (String(url).includes('api.github.com')) {
    return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(RELEASE_JSON) });
  }
  // El catálogo de iconos, que la página pide al arrancar.
  if (String(url).includes('manifest.json')) {
    if (banco.catalogoFalla) return Promise.reject(new Error('sin catálogo'));
    return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(['whatsapp-logo-2449-orange', 'ferris']) });
  }
  return Promise.resolve({ ok: false, status: 404, json: () => Promise.resolve({}) });
};
window.__wruspErrores = [];
window.addEventListener('error', (e) => window.__wruspErrores.push(String(e.message)));
window.addEventListener('unhandledrejection', (e) => window.__wruspErrores.push('promesa: ' + String(e.reason)));
try { localStorage.removeItem('wrusp-panel'); } catch (e) { /* sin almacenamiento */ }
"##;

/// Lo que comparten las comprobaciones de todos los escenarios.
const UTILES: &str = r##"
const informe = (pruebas, nota) => {
  if (window.__wruspErrores.length)
    pruebas.push(['la página no lanza errores: ' + window.__wruspErrores.join(' ; ').slice(0, 200), false]);
  let partes = pruebas.map(([q, ok]) => (ok ? 'OK' : 'FALLO') + ' ' + q);
  // El título del documento es el canal con Rust y tiene su tope: con muchas
  // comprobaciones se cortaba por la mitad y la última salía a medias. Si no
  // cabe todo, se cuentan las que van bien y se detallan las que no.
  if (partes.join(' | ').length > 700) {
    const fallos = pruebas.filter(([, ok]) => !ok);
    partes = [`OK ${pruebas.length - fallos.length} comprobaciones`]
      .concat(fallos.map(([q]) => 'FALLO ' + q));
  }
  const linea = partes.join(' | ');
  document.title = 'WRUSP:' + (pruebas.every(([, ok]) => ok) ? 'TODO BIEN' : 'HAY FALLOS')
    + ' :: ' + linea + (nota ? ' | ' + String(nota).slice(0, 300) : '');
};
const $id = (id) => document.getElementById(id);
const espera = (ms) => new Promise((listo) => setTimeout(listo, ms));
const pedidos = (orden) => window.__wruspPedido.filter((p) => p.orden === orden);
const pedidas = () => window.__wruspPedido.map((p) => p.orden);
const visible = (el) => {
  el = typeof el === 'string' ? $id(el) : el;
  // `getComputedStyle` de un hijo de un elemento oculto sigue diciendo su
  // propio display, así que lo que vale es si ocupa sitio en la pantalla.
  return !!el && el.getClientRects().length > 0;
};
const texto = (id) => ($id(id) || { textContent: '' }).textContent;
const abrirPanel = (nombre) => document.querySelector(`.nav button[data-panel="${nombre}"]`).click();
const avisos = () => [...document.querySelectorAll('.toast')].map((t) => t.textContent);
const botonCon = (raiz, frase) => [...raiz.querySelectorAll('button')].find((b) => visible(b) && b.textContent.includes(frase));
// Nada asoma por los lados: ni la página se desplaza en horizontal ni hay un
// control que empiece o acabe fuera de la ventana.
const sinDesborde = () => document.documentElement.scrollWidth <= window.innerWidth + 1;
const todoDentro = (raiz) => [...raiz.querySelectorAll('button, input')].filter(visible).every((el) => {
  const r = el.getBoundingClientRect();
  return r.left >= -0.5 && r.right <= window.innerWidth + 0.5;
});
const escenario = (cuerpo) => setTimeout(async () => {
  const pruebas = [];
  let nota = '';
  try {
    nota = (await cuerpo(pruebas)) || '';
  } catch (e) {
    pruebas.push(['el guion del banco termina: ' + ((e && e.message) || e), false]);
  }
  informe(pruebas, nota);
}, 250);
"##;

/// Comprobación de actualizaciones: no descarga nada sin preguntar y ofrece
/// el paquete de este sistema. `ESPERADA` es la dirección que debe pedirse al
/// pulsar «Descargar», vacía si ni siquiera debe aparecer la pregunta.
const ACTUALIZACION: &str = r##"
escenario(async (pruebas) => {
  // Como lo hace una persona: primero se abre «Acerca de». Sin esto el panel
  // está oculto y nada de dentro ocupa sitio.
  abrirPanel('acerca');
  $id('check-updates').click();
  await espera(400);
  const abiertas = () => pedidos('open_external').map((p) => p.args.url);
  const aviso = $id('update-prompt');
  const estado = texto('about-update');
  pruebas.push(['la pestaña «Acerca de» está a la vista', visible('check-updates')]);
  // Lo primero, en todos los casos: comprobar no descarga nada por su cuenta.
  pruebas.push(['comprobar no abre nada sin preguntar', abiertas().length === 0]);
  pruebas.push([
    'se consulta la versión publicada una sola vez',
    window.__wruspFetch.filter((u) => u.includes('api.github.com')).length === 1,
  ]);
  if (ESPERADA === '') {
    pruebas.push(['sin versión nueva no hay pregunta', !visible('update-prompt')]);
    pruebas.push(['y lo dice', estado.includes('al día')]);
    return 'estado: ' + estado.trim();
  }
  pruebas.push(['con versión nueva aparece la pregunta', visible('update-prompt')]);
  pruebas.push([
    'la pregunta dice qué versión y pregunta',
    /0\.4\.16/.test(aviso.textContent) && aviso.textContent.includes('¿Quieres descargarla?'),
  ]);
  pruebas.push(['se puede decir que no', visible('update-later')]);
  pruebas.push(['y ver las novedades antes de decidir', visible('update-notes')]);

  $id('update-download').click();
  await espera(250);
  const urls = abiertas();
  pruebas.push(['al pulsar Descargar se pide una sola dirección', urls.length === 1]);
  pruebas.push(['y es la que le sirve a este sistema', urls[0] === ESPERADA]);
  pruebas.push(['ya descargada, no vuelve a ofrecer los mismos botones', !visible('update-download')]);
  pruebas.push(['y dice qué ha pasado', /descarga/i.test(texto('update-detail'))]);
  // «Ahora no» tiene que cerrar el aviso, se haya pulsado o no Descargar.
  $id('update-later').click();
  pruebas.push(['«Ahora no» cierra el aviso', !visible('update-prompt')]);
  return 'estado: ' + estado.trim() + ' · pedida: ' + (urls[0] || '(ninguna)');
});
"##;

/// La página entera, tal como arranca sin que nada falle.
const PAGINA_ENTERA: &str = r##"
// La orden de «+» que Rust manda a una vista de ajustes recién creada llega
// antes que `main.js` y solo deja esta marca (ADR-047). Se mira justo tras el
// guion de la página, antes de tocar nada.
const altaAlArrancar = {
  panel: visible('panel-cuentas'),
  foco: document.activeElement ? document.activeElement.id : '',
  marca: window.__wruspQuiereAlta,
};
escenario(async (pruebas) => {
  // Cada sección pide lo suyo sin esperar a las demás.
  for (const orden of ['list_accounts', 'get_config_health', 'get_theme', 'get_folders', 'get_toggles',
    'get_notification_settings', 'get_about', 'get_app_icon'])
    pruebas.push(['al arrancar se pide ' + orden, pedidas().includes(orden)]);
  pruebas.push(['las cuentas son lo primero que se pide', pedidas()[0] === 'list_accounts']);
  pruebas.push(['el diagnóstico no se pide hasta abrir su panel', !pedidas().includes('get_diagnostics')]);
  pruebas.push([
    'la orden de añadir cuenta que llega antes que la página se atiende al arrancar',
    altaAlArrancar.panel && altaAlArrancar.foco === 'add-name' && altaAlArrancar.marca === false,
  ]);
  pruebas.push(['sin cuentas se dice que no hay, no que falló', visible('empty') && !visible('accounts-error')]);
  pruebas.push(['sin problema de configuración no hay aviso', !visible('config-problem')]);

  // Los interruptores son interruptores, no casillas del navegador. Hay que
  // abrir su panel: lo que está oculto no tiene medidas que mirar.
  abrirPanel('comportamiento');
  const casilla = document.querySelector('.toggle input[type="checkbox"]');
  pruebas.push(['los ajustes usan interruptores deslizantes', Math.round(casilla.getBoundingClientRect().width) >= 36]);
  pruebas.push(['y el del corrector ortográfico está entre ellos', !!document.querySelector('.toggle input[data-toggle="spellCheck"]')]);
  pruebas.push(['el de autoarranque se ve donde está implementado', visible('toggle-autostart')]);

  abrirPanel('diagnostico');
  await espera(150);
  pruebas.push(['al abrir Diagnóstico, se consulta', pedidas().includes('get_diagnostics')]);
  pruebas.push(['H.264 disponible, con su decodificador', texto('diag-h264') === 'Disponible' && texto('diag-h264-detail') === 'avdec_h264']);
  pruebas.push(['AAC disponible', texto('diag-aac') === 'Disponible' && $id('diag-aac').classList.contains('ok')]);
  $id('copy-report').click();
  await espera(200);
  const copiados = pedidos('copy_text');
  pruebas.push(['el informe de diagnóstico se copia', copiados.length === 1]);
  pruebas.push(['y es el informe, no otra cosa', copiados.length === 1 && copiados[0].args.text.includes('Diagnóstico de Wrusp')]);
  pruebas.push(['una acción que sale bien lo dice', avisos().some((a) => a.includes('Informe copiado'))]);

  // El registro se lee al desplegarlo, no antes.
  pruebas.push(['el registro no se lee hasta que se abre el visor', !pedidas().includes('get_log_tail')]);
  pruebas.push(['y hasta entonces no hay nada que copiar', $id('log-copy').disabled]);
  $id('log-viewer').open = true;
  $id('log-viewer').dispatchEvent(new Event('toggle'));
  await espera(200);
  const lineas = $id('log-lines');
  pruebas.push(['al abrirlo, se lee', pedidas().includes('get_log_tail')]);
  pruebas.push(['y se ven sus líneas', lineas.textContent.includes('vídeo entregado')]);
  pruebas.push(['y dice de qué carpeta', texto('log-path').includes('/home/u/.local/state/wrusp/logs')]);
  // El registro trae texto de fuera: se enseña, no se interpreta.
  pruebas.push(['el registro se enseña como texto, no como marcado', lineas.querySelector('b') === null && lineas.textContent.includes('<b>')]);
  $id('log-filter').value = 'red';
  $id('log-filter').dispatchEvent(new Event('change'));
  pruebas.push(['el filtro deja solo lo suyo', lineas.textContent.includes('WebSocket') && !lineas.textContent.includes('vídeo entregado')]);
  $id('log-filter').value = 'todo';
  $id('log-filter').dispatchEvent(new Event('change'));
  $id('log-search').value = 'notificación';
  $id('log-search').dispatchEvent(new Event('input'));
  pruebas.push(['y la búsqueda también', lineas.textContent.includes('notificación') && !lineas.textContent.includes('WebSocket')]);
});
"##;

/// A12 — las cuentas no esperan al diagnóstico ni al catálogo de iconos.
const CUENTAS_SIN_ESPERAR: &str = r##"
escenario(async (pruebas) => {
  // A los 250 ms de cargar, con el diagnóstico tardando diez segundos y el
  // catálogo de iconos roto, la cuenta ya se puede abrir.
  pruebas.push(['el diagnóstico está pedido y sin contestar', pedidas().includes('get_diagnostics') && texto('diag-h264') === 'Sin consultar']);
  abrirPanel('cuentas');
  const abrir = botonCon($id('account-list'), 'Abrir');
  pruebas.push(['la cuenta está en la lista sin esperar al diagnóstico', !!abrir]);
  if (abrir) abrir.click();
  await espera(100);
  pruebas.push(['y se puede abrir', pedidos('open_account').length === 1 && pedidos('open_account')[0].args.id === 'a1']);
  abrirPanel('apariencia');
  pruebas.push(['el catálogo roto se dice junto al selector, con reintento', visible('icon-status') && !!botonCon($id('icon-status'), 'Reintentar')]);
  pruebas.push(['y no se lleva por delante lo demás', pedidas().includes('get_about') && pedidas().includes('get_toggles')]);
});
"##;

/// A12 — una lista que no se pudo leer no es una lista vacía.
const LISTA_QUE_FALLA: &str = r##"
escenario(async (pruebas) => {
  pruebas.push(['se dice que no se pudo cargar', visible('accounts-error') && texto('accounts-error-text').includes('disco ocupado')]);
  pruebas.push(['y no «todavía no hay cuentas»', !visible('empty') && !visible('accounts-loading')]);
  $id('accounts-retry').click();
  await espera(150);
  pruebas.push(['«Reintentar» vuelve a leerla', pedidos('list_accounts').length === 2]);
  pruebas.push(['y la enseña', !visible('accounts-error') && !!botonCon($id('account-list'), 'Abrir')]);
});
"##;

/// D01, F01 y A17 — la tarjeta de cuenta, a un ancho y con el texto al 125 %.
const TARJETA_DE_CUENTA: &str = r##"
escenario(async (pruebas) => {
  const lista = $id('account-list');
  const filas = [...lista.querySelectorAll('.account')];
  pruebas.push(['las tres cuentas están en la lista', filas.length === 3]);
  pruebas.push(['sin desplazamiento horizontal', sinDesborde()]);
  pruebas.push(['ninguna acción asoma fuera de la ventana', todoDentro(lista)]);
  pruebas.push(['el nombre de 40 caracteres se lee entero', filas[0].querySelector('.name').textContent.length === 40
    && filas[0].querySelector('.name').scrollWidth <= filas[0].querySelector('.name').clientWidth + 1]);
  // Las iniciales las da Rust, las mismas que la barra: un emoji no se parte.
  pruebas.push(['el avatar lleva las iniciales de la barra', filas[1].querySelector('.avatar').textContent === '😃T']);
  // F01: cada estado con su palabra. Una cuenta sin abrir no se confunde con
  // una abierta sin mensajes.
  const estados = filas.map((f) => f.querySelector('.chip').textContent);
  pruebas.push(['se distingue abierta, sin abrir y con error', estados.join('|') === 'Abierta|Sin abrir|Error']);
  pruebas.push(['los no leídos y el arranque se dicen', filas[0].querySelector('.meta').textContent.includes('3 sin leer')
    && filas[0].querySelector('.meta').textContent.includes('Se conecta al iniciar')]);
  pruebas.push(['la que falló dice por qué y ofrece reintentar', filas[2].textContent.includes('no hay conexión') && !!botonCon(filas[2], 'Reintentar')]);
  botonCon(filas[2], 'Reintentar').click();
  await espera(100);
  pruebas.push(['y reintenta sobre la misma cuenta', pedidos('retry_account').length === 1 && pedidos('retry_account')[0].args.id === 'a3']);

  // «Más opciones» de la del nombre largo.
  const fila = () => lista.querySelector('.account[data-id="a1"]');
  const mas = () => fila().querySelector('.more');
  pruebas.push(['las opciones empiezan plegadas', mas().getAttribute('aria-expanded') === 'false' && !fila().querySelector('.account-options')]);
  mas().click();
  pruebas.push(['«Más opciones» las despliega y lo dice', mas().getAttribute('aria-expanded') === 'true'
    && mas().getAttribute('aria-controls') === fila().querySelector('.account-options').id]);
  pruebas.push(['con las opciones abiertas nada se sale', sinDesborde() && todoDentro(lista)]);

  // Renombrar sin doble clic: botón, campo enfocado, Intro guarda.
  botonCon(fila(), 'Renombrar').click();
  let campo = fila().querySelector('input.rename');
  pruebas.push(['«Renombrar» abre el campo con el nombre y el foco', !!campo && campo.value.length === 40 && document.activeElement === campo]);
  pruebas.push(['con Guardar y Cancelar a la vista y dentro de la ventana', !!botonCon(fila(), 'Guardar') && !!botonCon(fila(), 'Cancelar') && sinDesborde() && todoDentro(lista)]);
  // Escape cancela y no guarda nada.
  campo.value = 'Otro nombre';
  campo.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
  await espera(50);
  pruebas.push(['Escape cancela sin guardar', !fila().querySelector('input.rename') && pedidos('rename_account').length === 0]);
  // Intro (el envío del formulario) guarda.
  botonCon(fila(), 'Renombrar').click();
  campo = fila().querySelector('input.rename');
  campo.value = '  Trabajo  ';
  campo.form.requestSubmit();
  await espera(100);
  const renombres = pedidos('rename_account');
  pruebas.push(['Intro guarda el nombre, sin espacios de más', renombres.length === 1 && renombres[0].args.id === 'a1' && renombres[0].args.name === 'Trabajo']);

  // Color: se elige directamente.
  const rosa = [...fila().querySelectorAll('.swatch')].find((s) => s.getAttribute('aria-label') === 'Rosa');
  rosa.click();
  await espera(100);
  pruebas.push(['el color se elige por su nombre', pedidos('set_account_color').length === 1 && pedidos('set_account_color')[0].args.color === '#ec4899']);
  // Conectar al iniciar: la primera siempre; las demás, a elegir.
  const inicio = (id) => lista.querySelector(`[data-key="${id}:inicio"]`);
  pruebas.push(['la primera se conecta siempre y no se puede desmarcar', inicio('a1').checked && inicio('a1').disabled]);
  lista.querySelector('.account[data-id="a2"] .more').click();
  inicio('a2').click();
  await espera(100);
  const arranques = pedidos('set_account_open_at_start');
  pruebas.push(['otra cuenta se puede marcar para conectarse al iniciar', arranques.length === 1 && arranques[0].args.id === 'a2' && arranques[0].args.enabled === true]);

  // Eliminar: aparte, con el nombre y lo que se borra, y con marcha atrás.
  botonCon(fila(), 'Eliminar cuenta').click();
  const pregunta = fila().querySelector('.danger-zone');
  pruebas.push(['eliminar pregunta nombrando la cuenta y lo que se borra', pregunta.textContent.includes(fila().querySelector('.name').textContent)
    && pregunta.textContent.includes('perfil') && pedidos('remove_account').length === 0]);
  pruebas.push(['la pregunta tampoco se sale de la ventana', sinDesborde() && todoDentro(lista)]);
  botonCon(pregunta, 'Cancelar').click();
  pruebas.push(['«Cancelar» no elimina nada', pedidos('remove_account').length === 0 && !!botonCon(fila(), 'Eliminar cuenta')]);
  botonCon(fila(), 'Eliminar cuenta').click();
  [...fila().querySelectorAll('.danger-zone button')].find((b) => b.textContent.startsWith('Eliminar «')).click();
  await espera(100);
  pruebas.push(['confirmar elimina esa cuenta, una vez', pedidos('remove_account').length === 1 && pedidos('remove_account')[0].args.id === 'a1']);
  return 'ancho útil ' + window.innerWidth + ' px';
});
"##;

/// A11 — altas y bajas que se quedan a medias.
const ALTAS_Y_BAJAS: &str = r##"
escenario(async (pruebas) => {
  // El alta tarda: dos pulsaciones seguidas son una sola cuenta.
  $id('add-name').value = 'Nueva';
  $id('add-form').requestSubmit();
  $id('add-form').requestSubmit();
  await espera(500);
  pruebas.push(['dos envíos seguidos crean una sola cuenta', pedidos('add_account').length === 1]);
  const caja = $id('add-status');
  pruebas.push(['la cuenta creada cuya vista no abrió se dice «pendiente de abrir»', visible(caja) && caja.textContent.includes('creada, pendiente de abrir')
    && caja.textContent.includes('fallo simulado')]);
  pruebas.push(['y está en la lista, en error', !!document.querySelector('.account[data-id="n1"] .chip-error')]);
  botonCon(caja, 'Reintentar abrir').click();
  await espera(150);
  pruebas.push(['el reintento abre esa misma cuenta', pedidos('open_account').length === 1 && pedidos('open_account')[0].args.id === 'n1']);
  pruebas.push(['sin crear otra', pedidos('add_account').length === 1]);
  pruebas.push(['y al abrirse el aviso se quita', !visible(caja)]);

  // Un perfil que no se pudo borrar no se calla.
  const limpieza = $id('cleanup-status');
  pruebas.push(['la limpieza pendiente se dice, con su motivo', visible(limpieza) && limpieza.textContent.includes('perfil') && limpieza.textContent.includes('en uso')]);
  $id('cleanup-retry').click();
  await espera(150);
  pruebas.push(['«Reintentar la limpieza» la reintenta', pedidos('retry_profile_cleanups').length === 1]);
  pruebas.push(['y cuando ya no queda nada, se quita', !visible(limpieza)]);

  // Rust avisa de un cambio mientras se escribe un nombre: no se pisa.
  document.querySelector('.account[data-id="n1"] .more').click();
  botonCon($id('account-list'), 'Renombrar').click();
  const campo = document.querySelector('input.rename');
  campo.value = 'A medio escribir';
  const antes = pedidos('list_accounts').length;
  window.__wruspCuentasCambian();
  await espera(250);
  pruebas.push(['un aviso de cambio no pisa el nombre que se está escribiendo', document.querySelector('input.rename') === campo
    && campo.value === 'A medio escribir' && pedidos('list_accounts').length === antes]);
});
"##;

/// A01 y F03 — la configuración no se pudo leer.
const CONFIGURACION_ILEGIBLE: &str = r##"
escenario(async (pruebas) => {
  const caja = $id('config-problem');
  pruebas.push(['el aviso de configuración ilegible está a la vista', visible(caja)]);
  pruebas.push(['dice el motivo', texto('config-problem-reason').includes('no es JSON válido')]);
  pruebas.push(['y dónde quedó la copia del fichero', texto('config-problem-rescue').includes('config.json.ilegible-1')]);
  pruebas.push(['enseña lo que hay en la copia de seguridad antes de recuperarla', visible('config-backup')
    && texto('config-backup-list').includes('2 cuentas') && texto('config-backup-list').includes('Tema oscuro')]);
  // Reintentar, y sigue sin poder leerse.
  $id('config-retry').click();
  await espera(150);
  pruebas.push(['un reintento que falla lo dice y deja el aviso', pedidos('retry_config_load').length === 1
    && visible('config-problem-status') && texto('config-problem-status').includes('sigue sin poder leerse') && visible(caja)]);
  // Empezar de cero pregunta antes.
  $id('config-fresh').click();
  pruebas.push(['«Empezar de cero» pregunta antes de hacer nada', visible('config-fresh-confirm') && pedidos('start_fresh_config').length === 0]);
  $id('config-fresh-no').click();
  pruebas.push(['y se puede decir que no', !visible('config-fresh-confirm') && pedidos('start_fresh_config').length === 0]);
  // Recuperar la copia.
  const lecturas = pedidos('list_accounts').length;
  $id('config-restore').click();
  await espera(250);
  pruebas.push(['«Recuperar la copia de seguridad» la recupera', pedidos('restore_config_backup').length === 1]);
  pruebas.push(['el aviso desaparece', !visible(caja)]);
  pruebas.push(['y la página vuelve a leerlo todo', pedidos('list_accounts').length > lecturas && pedidos('get_toggles').length >= 2]);
});
"##;

/// A09 — un tema que no se pudo guardar no se queda puesto.
const TEMA_QUE_NO_SE_GUARDA: &str = r##"
escenario(async (pruebas) => {
  abrirPanel('apariencia');
  const boton = (modo) => document.querySelector(`.theme-switch button[data-mode="${modo}"]`);
  pruebas.push(['arranca en claro', document.documentElement.dataset.theme === 'light' && boton('light').getAttribute('aria-pressed') === 'true']);
  boton('dark').click();
  await espera(150);
  pruebas.push(['se pidió el cambio', pedidos('set_theme').length === 1 && pedidos('set_theme')[0].args.theme === 'dark']);
  pruebas.push(['al fallar, la página vuelve al claro', document.documentElement.dataset.theme === 'light'
    && boton('light').classList.contains('active') && !boton('dark').classList.contains('active')]);
  const caja = $id('theme-status');
  pruebas.push(['y lo dice junto al selector, con el motivo', visible(caja) && caja.textContent.includes('disco lleno') && caja.classList.contains('error')]);
  pruebas.push(['sin dar por aplicado el tema', !avisos().some((a) => a.includes('aplicado'))]);
  banco.falla.set_theme = null;
  botonCon(caja, 'Reintentar').click();
  await espera(150);
  pruebas.push(['«Reintentar» lo aplica cuando ya se puede', pedidos('set_theme').length === 2
    && document.documentElement.dataset.theme === 'dark' && boton('dark').getAttribute('aria-pressed') === 'true' && !visible(caja)]);
  // Los desplegables los dibuja el motor: sin `color-scheme` salían claros
  // con el texto claro encima.
  pruebas.push(['los desplegables siguen el tema oscuro', [...document.querySelectorAll('select')]
    .every((s) => getComputedStyle(s).colorScheme === 'dark')]);
});
"##;

/// A13 — si el navegador no se abre, un solo error y «Descargar» sigue ahí.
const DESCARGA_QUE_NO_ABRE: &str = r##"
escenario(async (pruebas) => {
  abrirPanel('acerca');
  $id('check-updates').click();
  await espera(300);
  $id('update-download').click();
  await espera(200);
  pruebas.push(['se intentó abrir', pedidos('open_external').length === 1]);
  pruebas.push(['el fallo se dice', visible('update-error') && texto('update-error').includes('no hay navegador')]);
  pruebas.push(['una sola vez, y sin decir que la descarga se abrió', !/Descarga abierta/.test($id('update-prompt').textContent)
    && !texto('about-update').includes('no se pudo')]);
  pruebas.push(['y «Descargar» sigue disponible', visible('update-download')]);
  $id('update-download').click();
  await espera(200);
  pruebas.push(['el segundo clic pide una sola apertura', pedidos('open_external').length === 2]);
  pruebas.push(['y ahora sí: descarga abierta, sin error', /Descarga abierta/.test(texto('update-detail')) && !visible('update-error') && !visible('update-download')]);
});
"##;

/// A14 — el diagnóstico y la limpieza dicen lo que ha pasado de verdad.
const DIAGNOSTICO_QUE_FALLA: &str = r##"
escenario(async (pruebas) => {
  abrirPanel('diagnostico');
  await espera(150);
  pruebas.push(['una consulta que falla se dice, con reintento', visible('diag-status') && texto('diag-status').includes('gst no responde')
    && !!botonCon($id('diag-status'), 'Reintentar')]);
  pruebas.push(['y no deja datos que parezcan de ahora', texto('diag-h264') === 'Sin datos' && texto('diag-webkit') === '—']);
  $id('refresh-diagnostics').click();
  await espera(150);
  pruebas.push(['«Actualizar» no dice «actualizado» si falló', !avisos().some((a) => a.includes('actualizado'))]);

  // Sin gst-inspect no se sabe; sin avdec_aac, no está. Ninguno es un verde.
  banco.falla.get_diagnostics = null;
  banco.responde.get_diagnostics = Object.assign(porDefecto.get_diagnostics(), {
    h264: 'missing', h264DecoderName: '', aac: 'unchecked', aacDecoderName: '',
  });
  $id('refresh-diagnostics').click();
  await espera(150);
  pruebas.push(['ya con datos, sí lo dice', avisos().some((a) => a.includes('actualizado')) && !visible('diag-status')]);
  pruebas.push(['H.264 ausente: «No detectado», en rojo', texto('diag-h264') === 'No detectado' && $id('diag-h264').classList.contains('error')]);
  pruebas.push(['AAC sin comprobar: «No comprobado», y no en verde', texto('diag-aac') === 'No comprobado' && !$id('diag-aac').classList.contains('ok')
    && texto('diag-aac-detail').includes('gst-inspect-1.0')]);
  banco.responde.get_diagnostics = Object.assign(porDefecto.get_diagnostics(), { aac: 'missing', aacDecoderName: '' });
  $id('refresh-diagnostics').click();
  await espera(150);
  pruebas.push(['AAC ausente: «No detectado», como en el informe', texto('diag-aac') === 'No detectado' && !$id('diag-aac').classList.contains('ok')]);

  // La limpieza de la caché.
  const caja = $id('gst-status');
  const dichos = avisos().length;
  $id('clear-gst-cache').click();
  await espera(150);
  pruebas.push(['una limpieza que falla lo dice junto al botón', caja.classList.contains('error') && caja.textContent.includes('Permiso denegado')]);
  pruebas.push(['y no anuncia que se borró', avisos().length === dichos]);
  banco.falla.clear_gstreamer_cache = null;
  banco.responde.clear_gstreamer_cache = 0;
  $id('clear-gst-cache').click();
  await espera(150);
  pruebas.push(['sin nada que borrar, tampoco', caja.textContent.includes('No había caché') && avisos().length === dichos]);
  banco.responde.clear_gstreamer_cache = 2;
  $id('clear-gst-cache').click();
  await espera(150);
  pruebas.push(['cuando borra, dice cuánto', caja.textContent.includes('2 ficheros') && caja.classList.contains('ok')]);
});
"##;

/// A02, A15 y A16 — carpetas: la activa, la pendiente y lo que no se guardó.
const CARPETAS_Y_REGISTRO: &str = r##"
escenario(async (pruebas) => {
  abrirPanel('carpetas');
  const estado = $id('log-dir-status');
  pruebas.push(['la carpeta de registros nueva sale como pendiente de reinicio', visible(estado) && estado.textContent.includes('Pendiente de reiniciar')]);
  pruebas.push(['con la que se sigue usando', estado.textContent.includes('/viejo/registro')]);
  pruebas.push(['las que no cambian no dicen nada', !visible('download-dir-status') && !visible('temp-dir-status')]);

  // Salir de un campo que no se ha tocado no guarda nada.
  const descargas = $id('download-dir');
  descargas.dispatchEvent(new FocusEvent('blur'));
  await espera(80);
  pruebas.push(['salir de un campo sin cambiarlo no guarda', pedidos('set_download_dir').length === 0]);
  descargas.value = '/home/u/Otra';
  descargas.dispatchEvent(new FocusEvent('blur'));
  await espera(120);
  pruebas.push(['cambiarlo y salir sí', pedidos('set_download_dir').length === 1 && pedidos('set_download_dir')[0].args.path === '/home/u/Otra']);

  // Una carpeta que no se puede usar: el error, junto a su campo.
  const temporales = $id('temp-dir');
  temporales.value = '/solo/lectura';
  temporales.dispatchEvent(new FocusEvent('blur'));
  await espera(120);
  const fallo = $id('temp-dir-status');
  pruebas.push(['una carpeta rechazada lo dice junto a su campo', visible(fallo) && fallo.classList.contains('error') && fallo.textContent.includes('no se puede escribir')]);
  pruebas.push(['con reintento, y conservando lo escrito', !!botonCon(fallo, 'Reintentar') && temporales.value === '/solo/lectura']);
  pruebas.push(['sin decir que se guardó', !avisos().some((a) => a.includes('temporales guardada'))]);

  // El selector: cancelar no es fallar.
  const elegir = document.querySelector('[data-pick="download-dir"]');
  const guardados = pedidos('set_download_dir').length;
  elegir.click();
  await espera(120);
  pruebas.push(['cancelar el selector no guarda ni da error', pedidos('pick_folder').length === 1 && pedidos('set_download_dir').length === guardados && !visible('download-dir-status')]);
  banco.falla.pick_folder = 'no hay ningún selector de ficheros instalado';
  elegir.click();
  await espera(120);
  pruebas.push(['un selector que no se abre sí lo dice', visible('download-dir-status') && texto('download-dir-status').includes('ningún selector')]);

  // El registro: si la lectura falla, lo de antes no se queda como si valiera.
  abrirPanel('diagnostico');
  $id('log-viewer').open = true;
  $id('log-viewer').dispatchEvent(new Event('toggle'));
  await espera(150);
  pruebas.push(['el visor dice de qué carpeta lee: la activa', texto('log-path').includes('/viejo/registro')]);
  pruebas.push(['con una lectura buena se puede copiar', !$id('log-copy').disabled && texto('log-lines').includes('vídeo entregado')]);
  banco.falla.get_log_tail = 'no se pudo abrir wrusp.log';
  $id('log-refresh').click();
  await espera(150);
  pruebas.push(['si la lectura falla, la muestra anterior se quita', texto('log-lines') === '' && texto('log-summary').includes('No se pudo leer')]);
  pruebas.push(['y «Copiar» se desactiva hasta leer otra vez', $id('log-copy').disabled]);
  $id('log-copy').click();
  await espera(80);
  pruebas.push(['así que no se copia un registro viejo', pedidos('copy_text').length === 0]);
});
"##;

/// A16 y D03 — interruptores que dicen la verdad.
const INTERRUPTORES: &str = r##"
escenario(async (pruebas) => {
  abrirPanel('comportamiento');
  pruebas.push(['donde no hay autoarranque, su interruptor no se enseña', !visible('toggle-autostart')]);
  const bandeja = document.querySelector('[data-toggle="closeToTray"]');
  pruebas.push(['el interruptor refleja lo guardado', bandeja.checked === true]);
  bandeja.click();
  await espera(150);
  const caja = document.querySelector('[data-toggle-status="closeToTray"]');
  pruebas.push(['si no se guarda, vuelve a donde estaba', pedidos('set_toggle').length === 1 && bandeja.checked === true]);
  pruebas.push(['y el motivo queda junto a él, con reintento', visible(caja) && caja.textContent.includes('solo lectura') && !!botonCon(caja, 'Reintentar')]);
  banco.falla.set_toggle = null;
  botonCon(caja, 'Reintentar').click();
  await espera(150);
  pruebas.push(['el reintento guarda lo que se quería', pedidos('set_toggle').length === 2 && pedidos('set_toggle')[1].args.enabled === false
    && bandeja.checked === false && !visible(caja)]);
});
"##;

/// A17 — versiones de prueba con guiones dentro de la etiqueta.
const VERSIONES: &str = r##"
escenario(async (pruebas) => {
  const mayor = window.__wruspEsMayor;
  const casos = [
    ['0.5.0-rc-hotfix.2', '0.5.0-rc-hotfix.1', true],
    ['0.5.0-rc-hotfix.1', '0.5.0-rc-hotfix.2', false],
    ['0.5.0', '0.5.0-rc-hotfix.2', true],
    ['0.5.0-rc-hotfix.2', '0.5.0', false],
    ['0.5.0-rc.2', '0.5.0-rc.10', false],
    ['0.5.0-rc.10', '0.5.0-rc.2', true],
    // Lo que va detrás de `+` no cuenta, en ningún orden.
    ['0.5.0+build.9', '0.5.0+build.1', false],
    ['0.5.0+build.1', '0.5.0+build.9', false],
    ['0.5.0-rc.1+b2', '0.5.0-rc.1+b1', false],
    ['0.5.1+b1', '0.5.0+b9', true],
    ['0.4.27', '0.4.26', true],
    ['0.4.26', '0.4.27', false],
  ];
  for (const [a, b, esperado] of casos)
    pruebas.push([`${a} ${esperado ? 'es' : 'no es'} posterior a ${b}`, mayor(a, b) === esperado]);
});
"##;

/// F02 — cuánto enseña un aviso y cuándo se calla.
const AVISOS: &str = r##"
escenario(async (pruebas) => {
  abrirPanel('avisos');
  const radio = (valor) => document.querySelector(`input[name="detail"][value="${valor}"]`);
  pruebas.push(['el detalle guardado está marcado', radio('hide-message').checked]);
  pruebas.push(['quién está en silencio ahora, y hasta cuándo', texto('quiet-now').includes('hasta mañana a las 07:00')]);
  radio('app-only').click();
  await espera(150);
  pruebas.push(['«Solo Wrusp» se guarda', pedidos('set_notification_detail').length === 1 && pedidos('set_notification_detail')[0].args.detail === 'app-only' && radio('app-only').checked]);
  banco.falla.set_notification_detail = 'no se pudo escribir';
  radio('all').click();
  await espera(150);
  pruebas.push(['si no se guarda, la elección vuelve a la que vale', radio('app-only').checked && !radio('all').checked && visible('detail-status')]);

  // Horarios: la franja guardada, una nueva y el guardado conjunto.
  const reglas = () => [...document.querySelectorAll('.quiet-rule')];
  pruebas.push(['la franja guardada se enseña con sus días y horas', reglas().length === 1
    && reglas()[0].querySelectorAll('.quiet-days input:checked').length === 2
    && reglas()[0].querySelector('.quiet-hours input').value === '22:30']);
  pruebas.push(['sin cambios no hay nada que guardar', $id('quiet-save').disabled]);
  $id('quiet-add').click();
  pruebas.push(['«Añadir franja» añade una y avisa de que falta guardar', reglas().length === 2 && !$id('quiet-save').disabled && visible('quiet-dirty')]);
  // La nueva, solo para una cuenta: sin elegir ninguna no se guarda.
  const nueva = reglas()[1];
  const [todas, primera] = nueva.querySelectorAll('.quiet-accounts input');
  todas.click();
  pruebas.push(['al quitar «Todas» se pueden elegir cuentas', !primera.disabled && !primera.checked]);
  $id('quiet-save').click();
  await espera(120);
  pruebas.push(['una franja sin cuenta no se guarda, y se dice cuál', pedidos('set_quiet_hours').length === 0 && texto('quiet-status').includes('franja 2')]);
  primera.click();
  $id('quiet-save').click();
  await espera(200);
  const guardado = pedidos('set_quiet_hours');
  const franjas = guardado.length ? guardado[0].args.rules : [];
  pruebas.push(['con cuenta, se guardan todas las franjas juntas', guardado.length === 1 && franjas.length === 2]);
  pruebas.push(['la vieja tal cual', JSON.stringify(franjas[0]) === JSON.stringify({ days: [5, 6], start: 1350, end: 540, accounts: [] })]);
  pruebas.push(['la nueva con su cuenta', franjas.length === 2 && JSON.stringify(franjas[1].accounts) === '["a1"]' && franjas[1].start === 1320 && franjas[1].end === 420]);
  pruebas.push(['y deja de haber cambios pendientes', $id('quiet-save').disabled && !visible('quiet-dirty')]);
});
"##;

/// F03 — exportar e importar preferencias, con vista previa.
const COPIA: &str = r##"
escenario(async (pruebas) => {
  abrirPanel('copia');
  $id('prefs-export').click();
  await espera(150);
  pruebas.push(['exportar pide la carpeta y dice dónde quedó', pedidos('export_preferences').length === 1
    && pedidos('export_preferences')[0].args.dir === '/home/u/Documentos'
    && texto('prefs-export-status').includes('/home/u/Documentos/wrusp-preferencias.json')]);

  // Un fichero de una versión que no se conoce: no se toca nada.
  banco.falla.preview_preferences_import = 'Versión de preferencias desconocida (9)';
  $id('prefs-import').click();
  await espera(150);
  pruebas.push(['un fichero que no se entiende se rechaza y se dice', visible('prefs-import-status') && texto('prefs-import-status').includes('desconocida')
    && texto('prefs-import-status').includes('No se ha cambiado nada')]);
  pruebas.push(['sin vista previa ni aplicar nada', !visible('prefs-preview') && pedidos('apply_preferences_import').length === 0]);

  banco.falla.preview_preferences_import = null;
  $id('prefs-import').click();
  await espera(150);
  pruebas.push(['uno bueno enseña antes lo que cambiaría', visible('prefs-preview') && texto('prefs-preview-changes').includes('Tema: claro → oscuro')
    && texto('prefs-preview-changes').includes('Cuenta nueva: Trabajo')]);
  pruebas.push(['y lo que no se va a aplicar', texto('prefs-preview-notes').includes('perfil pendiente de borrar')]);
  pruebas.push(['sin aplicar nada todavía', pedidos('apply_preferences_import').length === 0]);
  // Un fallo de escritura deja todo como estaba.
  banco.falla.apply_preferences_import = 'No se pudo guardar la configuración';
  $id('prefs-apply').click();
  await espera(150);
  pruebas.push(['si al aplicar falla, se dice que no se importó nada', texto('prefs-import-status').includes('No se importó nada') && visible('prefs-preview')]);
  banco.falla.apply_preferences_import = null;
  const lecturas = pedidos('list_accounts').length;
  $id('prefs-apply').click();
  await espera(250);
  const aplicado = pedidos('apply_preferences_import');
  pruebas.push(['al confirmar se aplica ese fichero, con la huella de lo que se vio', aplicado.length === 2
    && aplicado[1].args.path === '/home/u/copia.json' && aplicado[1].args.token === 'huella-1']);
  pruebas.push(['y la página vuelve a leerlo todo', pedidos('list_accounts').length > lecturas && !visible('prefs-preview')]);
});
"##;

/// F04 — los medios de diagnóstico: cuántos, cuánto ocupan y borrar algunos.
const MEDIOS: &str = r##"
escenario(async (pruebas) => {
  abrirPanel('diagnostico');
  await espera(150);
  const resumen = texto('media-summary');
  pruebas.push(['dice cuántos se han guardado en la sesión, y el tope', resumen.includes('2 de 5')]);
  pruebas.push(['cuántos ficheros hay, cuánto ocupan y dónde', resumen.includes('2 ficheros') && resumen.includes('6,0 MB') && resumen.includes('medios-fallidos')]);
  pruebas.push(['avisa de que el entorno sigue forzando el guardado', visible('media-forced') && texto('media-forced').includes('WRUSP_GUARDAR_MEDIOS_FALLIDOS')]);
  const filas = () => [...document.querySelectorAll('#media-list li')];
  pruebas.push(['cada fichero con su tamaño y su antigüedad', filas().length === 2 && filas()[0].textContent.includes('hace 3 días')]);
  pruebas.push(['sin nada elegido no hay qué borrar', $id('media-delete').disabled]);
  filas()[1].querySelector('input').click();
  pruebas.push(['al elegir uno se puede borrar', !$id('media-delete').disabled]);
  $id('media-delete').click();
  pruebas.push(['borrar pregunta antes, diciendo cuánto', visible('media-confirm') && texto('media-confirm-text').includes('1 fichero')
    && texto('media-confirm-text').includes('2,0 MB') && pedidos('delete_failed_media').length === 0]);
  $id('media-confirm-yes').click();
  await espera(150);
  const borrados = pedidos('delete_failed_media');
  pruebas.push(['se borra solo el elegido', borrados.length === 1 && JSON.stringify(borrados[0].args.names) === '["1765000000-2-f2.mp4"]']);
  pruebas.push(['la lista y el total se actualizan', filas().length === 1 && texto('media-summary').includes('1 fichero') && texto('media-summary').includes('4,0 MB')]);
  pruebas.push(['y se dice lo que se ha hecho', texto('media-status').includes('1 fichero borrado')]);
  $id('media-open').click();
  await espera(80);
  pruebas.push(['«Abrir la carpeta» la abre', pedidos('open_failed_media_dir').length === 1]);
});
"##;

const INTEGRACION_IA: &str = r##"
escenario(async (pruebas) => {
  abrirPanel('ia');
  const cli = $id('ai-cli'), mcp = $id('ai-mcp');
  const permisos = () => [...$id('ai-accounts').querySelectorAll(':scope > div > label input')];
  const medios = () => [...$id('ai-accounts').querySelectorAll('.ai-media input')];
  pruebas.push(['ambas interfaces se inician apagadas', !cli.checked && !mcp.checked && !cli.disabled && !mcp.disabled]);
  pruebas.push(['sin cuentas autorizadas por defecto', permisos().length === 2 && permisos().every(c => !c.checked)]);
  pruebas.push(['los nombres de cuenta no son HTML', !$id('ai-accounts').querySelector('b')]);
  cli.click();
  await espera(100);
  pruebas.push(['la CLI no activa MCP', cli.checked && !mcp.checked && pedidos('set_ai_enabled')[0]?.args.channel === 'cli']);
  permisos()[1].click();
  await espera(100);
  pruebas.push(['solo se permite la elegida', !permisos()[0].checked && permisos()[1].checked && pedidos('set_ai_account')[0]?.args.id === 'a2']);
  pruebas.push(['autorizar textos deja los cuatro tipos de archivo apagados', medios().length === 4 && medios().every(c => !c.checked)]);
  const envio = () => $id('ai-accounts').querySelector('.ai-send input');
  pruebas.push(['y el envío de mensajes también', !envio().checked && texto('ai-scope').includes('solo lectura')]);
  const descarga = () => $id('ai-accounts').querySelector('.ai-download input');
  pruebas.push(['y la descarga de adjuntos también', !descarga().checked]);
  medios()[1].click();
  await espera(100);
  pruebas.push(['se activan solo los vídeos de Trabajo', medios().filter(c => c.checked).length === 1 && medios()[1].checked && pedidos('set_ai_account')[1].args.kind === 'video']);
  envio().click();
  await espera(100);
  pruebas.push(['el envío se activa aparte, sin tocar los adjuntos', envio().checked && medios()[1].checked
    && pedidos('set_ai_account')[2].args.kind === 'send' && texto('ai-scope').includes('envío activado en 1')]);
  descarga().click();
  await espera(100);
  pruebas.push(['la descarga se activa aparte, sin tocar lo demás', descarga().checked && envio().checked
    && medios().filter(c => c.checked).length === 1 && pedidos('set_ai_account')[3].args.kind === 'download']);
  banco.falla.set_ai_enabled = 'disco lleno';
  mcp.click();
  await espera(100);
  pruebas.push(['si falla el guardado queda apagado y se explica', !mcp.checked && texto('ai-status').includes('disco lleno')]);
  banco.falla.set_ai_account = 'bloqueada';
  medios()[0].click();
  await espera(100);
  pruebas.push(['se revierte el adjunto si falla el guardado', !medios()[0].checked && medios()[1].checked]);
  permisos()[0].click();
  await espera(100);
  pruebas.push(['si falla un permiso se revierte', !permisos()[0].checked && texto('ai-account-status').includes('bloqueada')]);
  const cliente = $id('ai-client');
  cliente.value = 'json';
  cliente.dispatchEvent(new Event('change'));
  $id('ai-copy').click();
  await espera(100);
  const config = JSON.parse(pedidos('copy_text')[0].args.text);
  pruebas.push(['se copia la ruta completa y el modo MCP', config.mcpServers.wrusp.command === '/opt/Mi app/wrusp' && config.mcpServers.wrusp.args[0] === '--mcp']);
  pruebas.push(['el panel cabe en la ventana', document.documentElement.scrollWidth <= innerWidth + 1]);
});
"##;

/// D03 — pestañas con teclado y nombres para el lector de pantalla.
const TECLADO: &str = r##"
escenario(async (pruebas) => {
  const pestanas = [...document.querySelectorAll('.nav [role="tab"]')];
  pruebas.push(['cada pestaña dice qué panel gobierna, y el panel, quién lo nombra', pestanas.every((p) => {
    const panel = $id(p.getAttribute('aria-controls'));
    return !!panel && panel.getAttribute('role') === 'tabpanel' && panel.getAttribute('aria-labelledby') === p.id;
  })]);
  const enOrden = () => pestanas.filter((p) => p.tabIndex === 0);
  pruebas.push(['solo la elegida está en el orden de tabulación', enOrden().length === 1 && enOrden()[0].getAttribute('aria-selected') === 'true']);
  const tecla = (key) => document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
  pestanas[0].focus();
  tecla('ArrowDown');
  pruebas.push(['flecha abajo pasa a la siguiente, con el foco', document.activeElement === pestanas[1]
    && pestanas[1].getAttribute('aria-selected') === 'true' && visible('panel-apariencia') && !visible('panel-cuentas')]);
  tecla('End');
  pruebas.push(['Fin va a la última', document.activeElement === pestanas[pestanas.length - 1] && visible('panel-acerca')]);
  tecla('ArrowDown');
  pruebas.push(['y desde la última se vuelve a la primera', document.activeElement === pestanas[0] && visible('panel-cuentas')]);
  tecla('ArrowUp');
  tecla('Home');
  pruebas.push(['Inicio va a la primera', document.activeElement === pestanas[0] && enOrden().length === 1]);
  abrirPanel('atajos');
  const atajos = texto('panel-atajos');
  pruebas.push(['el atajo de la cuenta anterior sale entero', /Ctrl\s*\+\s*Mayús\s*\+\s*Tab/.test(atajos.replace(/\s+/g, ' ')) && atajos.includes('Cuenta anterior')]);
  // Una orden en curso no se manda dos veces, y el foco vuelve a su control.
  abrirPanel('apariencia');
  const icono = [...document.querySelectorAll('#icon-grid button')].find((b) => b.title === 'ferris');
  icono.focus();
  icono.click();
  icono.click();
  await espera(450);
  pruebas.push(['dos pulsaciones seguidas mandan una sola orden', pedidos('set_app_icon').length === 1]);
  pruebas.push(['los controles con foco lo enseñan', getComputedStyle(document.documentElement).getPropertyValue('--accent').trim() !== '']);
});
"##;

/// Un escenario: cómo se preparan los postizos, qué se comprueba y con qué
/// ventana.
struct Escenario {
    nombre: String,
    /// JavaScript que ajusta `banco` antes de que cargue la página.
    preparacion: String,
    comprobaciones: String,
    ancho: i32,
    /// Escala del texto: 1.25 es el 125 % de las pruebas de anchura.
    escala_texto: f64,
}

impl Escenario {
    fn nuevo(nombre: &str, preparacion: &str, comprobaciones: &str) -> Self {
        Self {
            nombre: nombre.to_string(),
            preparacion: preparacion.to_string(),
            comprobaciones: comprobaciones.to_string(),
            ancho: 1000,
            escala_texto: 1.0,
        }
    }
}

fn escenarios() -> Vec<Escenario> {
    let mut lista = Vec::new();

    // ── Comprobación de actualizaciones ──────────────────────────────────
    // (nombre, versión instalada, sufijo del paquete, arquitectura, dirección
    // que debe pedirse al pulsar «Descargar»).
    let actualizaciones = [
        (
            "Fedora x86_64 con una versión vieja",
            "0.4.15",
            ".rpm",
            "x86_64",
            "https://github.com/Aleixenandros/Wrusp/releases/download/v0.4.16/Wrusp-0.4.16-1.x86_64.rpm",
        ),
        (
            "Debian x86_64: el mismo aviso ofrece el .deb",
            "0.4.15",
            ".deb",
            "x86_64",
            "https://github.com/Aleixenandros/Wrusp/releases/download/v0.4.16/Wrusp_0.4.16_amd64.deb",
        ),
        (
            "Arch x86_64: ofrece el paquete de pacman",
            "0.4.15",
            ".pkg.tar.zst",
            "x86_64",
            "https://github.com/Aleixenandros/Wrusp/releases/download/v0.4.16/Wrusp-0.4.16-1-x86_64.pkg.tar.zst",
        ),
        // El caso que justifica la comprobación de arquitectura: en un Fedora
        // de ARM el único `.rpm` publicado es de x86_64. Ofrecerlo sería peor
        // que no ofrecer nada, así que se cae a la lista de la versión.
        (
            "Fedora aarch64: no hay .rpm de su arquitectura, así que no lo ofrece",
            "0.4.15",
            ".rpm",
            "aarch64",
            "https://github.com/Aleixenandros/Wrusp/releases",
        ),
        (
            "Ya estamos en la última: ni pregunta ni abre nada",
            "0.4.16",
            ".rpm",
            "x86_64",
            "",
        ),
        (
            "Una versión más nueva que la publicada tampoco pregunta",
            "0.5.0",
            ".rpm",
            "x86_64",
            "",
        ),
    ];
    for (nombre, version, sufijo, arch, esperada) in actualizaciones {
        lista.push(Escenario::nuevo(
            nombre,
            &format!(
                "banco.about.version = '{version}'; banco.about.packageSuffix = '{sufijo}'; banco.about.arch = '{arch}';"
            ),
            &ACTUALIZACION.replace("ESPERADA", &format!("'{esperada}'")),
        ));
    }

    lista.push(Escenario::nuevo(
        "La página entera, sin que nada falle",
        "window.__wruspQuiereAlta = true;",
        PAGINA_ENTERA,
    ));

    lista.push(Escenario::nuevo(
        "Las cuentas no esperan al diagnóstico ni al catálogo de iconos (A12)",
        "banco.cuentas = [cuenta('a1', 'Personal', { first: true })];
         banco.demora.get_diagnostics = 10000;
         banco.catalogoFalla = true;
         try { localStorage.setItem('wrusp-panel', 'diagnostico'); } catch (e) {}",
        CUENTAS_SIN_ESPERAR,
    ));

    lista.push(Escenario::nuevo(
        "Una lista de cuentas que no se pudo leer no es una lista vacía (A12)",
        "banco.cuentas = [cuenta('a1', 'Personal', { first: true })];
         banco.falla.list_accounts = (args, vez) => (vez === 1 ? 'disco ocupado' : null);",
        LISTA_QUE_FALLA,
    ));

    // D01: los cuatro anchos del criterio, con el texto al 125 %.
    for ancho in [580, 680, 681, 900] {
        let mut escenario = Escenario::nuevo(
            &format!("La tarjeta de cuenta a {ancho} px con el texto al 125 % (D01, F01, A17)"),
            "banco.cuentas = [
               cuenta('a1', 'Despacho de abogados de la calle Mayor 4', { first: true, state: 'open', unread: 3, initials: 'DA' }),
               cuenta('a2', '😃 Trabajo', { initials: '😃T', color: '#f59e0b' }),
               cuenta('a3', 'Familia', { state: 'error', error: 'no hay conexión con web.whatsapp.com', muted: true }),
             ];",
            TARJETA_DE_CUENTA,
        );
        escenario.ancho = ancho;
        escenario.escala_texto = 1.25;
        lista.push(escenario);
    }

    lista.push(Escenario::nuevo(
        "Altas y bajas que se quedan a medias (A11)",
        "banco.demora.add_account = 250;
         banco.responde.add_account = () => {
           banco.cuentas = [cuenta('n1', 'Nueva', { first: true, state: 'error', error: 'fallo simulado' })];
           return { id: 'n1', name: 'Nueva', opened: false, error: 'fallo simulado' };
         };
         banco.responde.open_account = () => { banco.cuentas[0].state = 'open'; banco.cuentas[0].error = ''; return null; };
         banco.responde.get_pending_cleanups = { count: 1, errors: ['el perfil está en uso'] };
         banco.responde.retry_profile_cleanups = () => {
           banco.responde.get_pending_cleanups = { count: 0, errors: [] };
           return { count: 0, errors: [] };
         };",
        ALTAS_Y_BAJAS,
    ));

    lista.push(Escenario::nuevo(
        "La configuración no se pudo leer (A01, F03)",
        "banco.salud = false;
         banco.responde.get_config_health = () => (banco.salud
           ? { ok: true, reason: '', rescue: '', rescueError: '', backup: [], canOverwrite: false }
           : {
               ok: false,
               reason: 'config.json no es JSON válido: se esperaba una coma en la línea 12.',
               rescue: '/home/u/.local/share/wrusp/config.json.ilegible-1',
               rescueError: '',
               backup: ['2 cuentas: Personal, Trabajo', 'Tema oscuro'],
               canOverwrite: true,
             });
         banco.falla.retry_config_load = 'config.json sigue sin poder leerse';
         banco.responde.restore_config_backup = () => { banco.salud = true; return null; };",
        CONFIGURACION_ILEGIBLE,
    ));

    lista.push(Escenario::nuevo(
        "Un tema que no se pudo guardar no se queda puesto (A09)",
        "banco.responde.get_theme = 'light'; banco.falla.set_theme = 'disco lleno';",
        TEMA_QUE_NO_SE_GUARDA,
    ));

    lista.push(Escenario::nuevo(
        "Si el navegador no se abre, «Descargar» sigue ahí (A13)",
        "banco.falla.open_external = (args, vez) => (vez === 1 ? 'no hay navegador' : null);",
        DESCARGA_QUE_NO_ABRE,
    ));

    lista.push(Escenario::nuevo(
        "El diagnóstico y la limpieza dicen lo que ha pasado (A14)",
        "banco.falla.get_diagnostics = 'gst no responde';
         banco.falla.clear_gstreamer_cache = 'Permiso denegado';",
        DIAGNOSTICO_QUE_FALLA,
    ));

    lista.push(Escenario::nuevo(
        "Carpetas: la activa, la pendiente y lo que no se guardó (A02, A15, A16)",
        "banco.responde.get_folders = Object.assign(porDefecto.get_folders(), {
           logDir: '/nuevo/registro', logActive: '/viejo/registro',
         });
         banco.falla.set_temp_dir = 'La carpeta no se puede escribir';",
        CARPETAS_Y_REGISTRO,
    ));

    lista.push(Escenario::nuevo(
        "Interruptores que dicen la verdad (A16, D03)",
        "banco.responde.get_toggles = Object.assign(porDefecto.get_toggles(), { autostartSupported: false });
         banco.falla.set_toggle = 'el disco está en solo lectura';",
        INTERRUPTORES,
    ));

    lista.push(Escenario::nuevo(
        "Versiones de prueba con guiones en la etiqueta (A17)",
        "",
        VERSIONES,
    ));

    lista.push(Escenario::nuevo(
        "Cuánto enseña un aviso y cuándo se calla (F02)",
        "banco.cuentas = [cuenta('a1', 'Personal', { first: true }), cuenta('a2', 'Trabajo')];
         banco.responde.get_notification_settings = {
           detail: 'hide-message',
           quietHours: [{ days: [5, 6], start: 1350, end: 540, accounts: [] }],
           status: 'En silencio ahora: todas las cuentas, hasta mañana a las 07:00.',
         };",
        AVISOS,
    ));

    lista.push(Escenario::nuevo(
        "Exportar e importar preferencias, con vista previa (F03)",
        "banco.responde.pick_folder = '/home/u/Documentos';
         banco.responde.export_preferences = (args) => args.dir + '/wrusp-preferencias.json';
         banco.responde.pick_preferences_file = '/home/u/copia.json';
         banco.responde.preview_preferences_import = {
           token: 'huella-1', exportedWith: '0.4.27',
           changes: ['Tema: claro → oscuro', 'Cuenta nueva: Trabajo'],
           notes: ['«Vieja» no se importa: su perfil pendiente de borrar sigue en el disco'],
         };",
        COPIA,
    ));

    lista.push(Escenario::nuevo(
        "Los medios de diagnóstico: cuántos, cuánto ocupan y borrar algunos (F04)",
        "const medio = (name, bytes) => ({ name, bytes, modified: '2026-12-09 18:30', age: 'hace 3 días' });
         const medios = (files) => ({
           enabled: false, forced: true, variable: 'WRUSP_GUARDAR_MEDIOS_FALLIDOS',
           dir: '/home/u/.local/state/wrusp/logs/medios-fallidos', saved: 2, max: 5,
           files, totalBytes: files.reduce((suma, f) => suma + f.bytes, 0),
         });
         const todos = [medio('1765000000-1-f1.mp4', 4 * 1048576), medio('1765000000-2-f2.mp4', 2 * 1048576)];
         banco.responde.get_failed_media = medios(todos);
         banco.responde.delete_failed_media = (args) => ({
           deleted: args.names.length, errors: [],
           state: medios(todos.filter((f) => !args.names.includes(f.name))),
         });",
        MEDIOS,
    ));

    lista.push(Escenario::nuevo(
        "Integración con IA, permisos independientes y copia",
        "banco.cuentas = [cuenta('a1','<b>Personal</b>'), cuenta('a2','Trabajo')];
         const access = porDefecto.get_ai_settings();
         banco.responde.get_ai_settings = () => access;
         banco.responde.set_ai_enabled = ({channel,enabled}) => {
           access[channel] = enabled; access[channel + 'Running'] = enabled;
         };
         banco.responde.set_ai_account = ({id,enabled,kind}) => {
           const a = banco.cuentas.find(a => a.id === id);
           if (kind === 'send') a.aiSend = enabled;
           else if (kind === 'download') a.aiDownload = enabled;
           else if (kind) a.aiMedia = enabled ? [kind] : [];
           else { a.aiRead = enabled; a.aiMedia = []; a.aiSend = a.aiDownload = false; }
         };",
        INTEGRACION_IA,
    ));

    lista.push(Escenario::nuevo(
        "Pestañas con teclado y órdenes que no se repiten (D03)",
        "banco.demora.set_app_icon = 250;",
        TECLADO,
    ));

    lista
}

/// La página de ajustes con los postizos delante de su propio guion.
fn pagina(escenario: &Escenario) -> String {
    let postizos = POSTIZOS.replace("RELEASE_JSON", RELEASE);
    // La página real, con su hoja de estilos y su guion dentro: así el banco
    // mide lo que se publica y no una copia.
    INDEX
        .replace(
            r#"<link rel="stylesheet" href="style.css" />"#,
            &format!("<style>{STYLE}</style>"),
        )
        .replace(
            r#"<script src="main.js"></script>"#,
            &format!(
                // La preparación va en su propio bloque: los `const` de primer
                // nivel de un guion son de toda la página, y uno que se llame
                // como otro de `main.js` impide que este cargue.
                "<script>{postizos}\n{{\n{}\n}}</script><script>{MAIN_JS}</script><script>{UTILES}\n{}</script>",
                escenario.preparacion, escenario.comprobaciones
            ),
        )
}

fn correr(escenario: &Escenario, fallos: std::rc::Rc<std::cell::Cell<u32>>) {
    let sin_respuesta = fallos.clone();
    let ventana = gtk::Window::new(gtk::WindowType::Toplevel);
    ventana.set_default_size(escenario.ancho, 700);
    let vista = WebView::new();
    if let Some(ajustes) = WebViewExt::settings(&vista) {
        ajustes.set_enable_write_console_messages_to_stdout(true);
        // Sin aceleración: el banco no dibuja nada que la necesite y en
        // sesiones sin GL el motor aborta el proceso entero.
        ajustes.set_hardware_acceleration_policy(webkit2gtk::HardwareAccelerationPolicy::Never);
        if escenario.escala_texto != 1.0 {
            ajustes.set_zoom_text_only(true);
        }
    }
    if escenario.escala_texto != 1.0 {
        vista.set_zoom_level(escenario.escala_texto);
    }
    ventana.add(&vista);
    ventana.show_all();

    // El temporizador se retira en cuanto el escenario informa, y la ventana
    // se destruye al terminar: si no, el de uno que acaba pronto sigue vivo y
    // salta en mitad de otro (un `main_quit` a destiempo, y un «FALLO» que no
    // es de quien parece).
    let temporizador: std::rc::Rc<std::cell::Cell<Option<gtk::glib::SourceId>>> =
        std::rc::Rc::new(std::cell::Cell::new(None));

    let nombre = escenario.nombre.clone();
    let temporizador_informe = temporizador.clone();
    vista.connect_title_notify(move |v| {
        let Some(titulo) = v.title() else { return };
        let Some(msg) = titulo.strip_prefix("WRUSP:") else {
            return;
        };
        println!("\n── {nombre}");
        for parte in msg.split(" :: ").nth(1).unwrap_or("").split(" | ") {
            println!("   {parte}");
        }
        if msg.starts_with("HAY FALLOS") {
            fallos.set(fallos.get() + 1);
        }
        if let Some(id) = temporizador_informe.take() {
            id.remove();
        }
        gtk::main_quit();
    });
    vista.load_html(&pagina(escenario), Some("http://localhost/"));

    let nombre_tiempo = escenario.nombre.clone();
    let temporizador_vencido = temporizador.clone();
    temporizador.set(Some(gtk::glib::timeout_add_seconds_local(15, move || {
        // Al vencer, GLib retira la fuente por su cuenta.
        temporizador_vencido.set(None);
        // Que el escenario no conteste es un fallo como cualquier otro: casi
        // siempre significa que el guion lanzó y no llegó a informar.
        println!("\n── {nombre_tiempo}");
        println!("   FALLO (tiempo agotado: el escenario no llegó a informar)");
        sin_respuesta.set(sin_respuesta.get() + 1);
        gtk::main_quit();
        gtk::glib::ControlFlow::Break
    })));
    gtk::main();
    if let Some(id) = temporizador.take() {
        id.remove();
    }
    vista.load_html("", None);
    unsafe {
        ventana.destroy();
    }
}

fn main() {
    gtk::init().expect("no hay sesión gráfica");
    let solo = std::env::var("WRUSP_BANCO_SOLO").ok();
    let fallos = std::rc::Rc::new(std::cell::Cell::new(0));
    let mut corridos = 0;
    for escenario in escenarios() {
        if solo.as_ref().is_some_and(|s| !escenario.nombre.contains(s)) {
            continue;
        }
        correr(&escenario, fallos.clone());
        corridos += 1;
    }
    println!();
    if fallos.get() > 0 {
        println!("{} de {corridos} escenario(s) con fallos", fallos.get());
        std::process::exit(1);
    }
    println!("Todo bien ({corridos} escenarios).");
}
