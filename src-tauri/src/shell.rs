//! Ventana única con una pila de webviews.
//!
//! Wrusp tiene **una sola ventana**. Dentro viven varios webviews hijos: el de
//! ajustes (nuestro HTML) y uno por cuenta (WhatsApp Web). Solo uno está
//! visible; cambiar de cuenta es ocultar el actual y mostrar el destino, sin
//! recargar la sesión. La de ajustes solo existe mientras se usa: se crea al
//! abrirla y se cierra un rato después de dejar de verse (ADR-047).
//!
//! En Linux, desde Tauri 2.13, los webviews hijos van a un `GtkFixed` de Tauri
//! que les da justo el tamaño que se les pide: se crean con el de su hueco y
//! con reajuste automático, y Tauri los sigue al hueco cada vez que GTK lo
//! reparte (`views_room`). En Windows y macOS tienen dimensiones propias y
//! `sync_bounds` las actualiza al redimensionar.

use crate::config::{Account, ConfigState};
use crate::runtime::AppHandle;
use crate::{browser, rail, theme};
use std::sync::Mutex;
use tauri::{
    webview::WebviewBuilder, window::WindowBuilder, LogicalPosition, LogicalSize, Manager,
    WebviewUrl,
};

pub const MAIN_WINDOW: &str = "main";

/// Tamaño de la ventana la primera vez, en píxeles lógicos.
const DEFAULT_SIZE: (f64, f64) = (1100.0, 720.0);
pub const SETTINGS_VIEW: &str = "settings";

const WHATSAPP_URL: &str = "https://web.whatsapp.com";

/// WhatsApp Web rechaza navegadores que no reconoce; nos presentamos como
/// Chrome estable de la plataforma. Junto con `browser::disguise_script()`
/// completa el disfraz (ver ADR-006).
#[cfg(target_os = "linux")]
const CHROME_UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
#[cfg(target_os = "windows")]
const CHROME_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
#[cfg(target_os = "macos")]
const CHROME_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// Vista visible ahora mismo: `settings` o el id de una cuenta.
pub struct ActiveView(pub Mutex<String>);

/// Mensajes sin leer por cuenta, según el título de WhatsApp Web.
pub struct Unread(pub Mutex<std::collections::HashMap<String, u32>>);

/// En qué está la vista de una cuenta (F01). Sin esto, en Ajustes una cuenta
/// que no se había abierto en esta sesión era indistinguible de una abierta
/// sin mensajes nuevos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewState {
    /// Sin vista: no se ha abierto en esta sesión (o se cerró).
    Closed,
    /// Con vista, cargando WhatsApp.
    Loading,
    /// Cargada.
    Open,
    /// No se pudo crear la vista o la página no cargó.
    Error,
}

/// Estado de la vista de cada cuenta, con el motivo si es un error. La que no
/// está, está sin abrir.
pub struct Views(pub Mutex<std::collections::HashMap<String, (ViewState, String)>>);

/// Estado de la vista de una cuenta y, si falló, por qué.
pub fn view_state(app: &AppHandle, account_id: &str) -> (ViewState, String) {
    app.try_state::<Views>()
        .and_then(|v| v.0.lock().unwrap().get(account_id).cloned())
        .unwrap_or((ViewState::Closed, String::new()))
}

/// Anota el estado de una vista y, si cambia, avisa a la página de ajustes.
fn set_view_state(app: &AppHandle, account_id: &str, state: ViewState, error: &str) {
    let Some(views) = app.try_state::<Views>() else {
        return;
    };
    let nuevo = (state, error.to_string());
    {
        let mut views = views.0.lock().unwrap();
        if state == ViewState::Closed {
            if views.remove(account_id).is_none() {
                return;
            }
        } else if views.insert(account_id.to_string(), nuevo.clone()) == Some(nuevo) {
            return;
        }
    }
    notify_settings(app);
}

/// La página terminó de cargar. Si la carga había fallado, el motor enseña su
/// página de error y también «termina»: eso no es estar abierta.
fn view_loaded(app: &AppHandle, account_id: &str) {
    if view_state(app, account_id).0 == ViewState::Error {
        return;
    }
    set_view_state(app, account_id, ViewState::Open, "");
    static PRIMERA: std::sync::Once = std::sync::Once::new();
    PRIMERA.call_once(|| {
        if let Some(inicio) = ARRANQUE.get() {
            eprintln!(
                "wrusp: primera vista utilizable a los {} ms de crear la ventana",
                inicio.elapsed().as_millis()
            );
        }
    });
}

/// Cuándo se creó la ventana, para medir lo que tarda la primera vista (F01).
static ARRANQUE: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

/// Le dice a la página de ajustes, si está abierta, que las cuentas o su
/// estado han cambiado, para que vuelva a pedir la lista.
pub fn notify_settings(app: &AppHandle) {
    if let Some(view) = app.get_webview(SETTINGS_VIEW) {
        let _ = view.eval("window.__wruspCuentasCambian && window.__wruspCuentasCambian()");
    }
}

/// Límites del zoom, para no dejar la vista inservible.
pub(crate) const ZOOM_MIN: f64 = 0.5;
pub(crate) const ZOOM_MAX: f64 = 2.5;
const ZOOM_STEP: f64 = 0.1;

/// Lo que se espera entre una cuenta y la siguiente al conectar las marcadas
/// para abrirse al iniciar: cada una arranca un proceso web y carga WhatsApp
/// entero, y todas a la vez es justo el pico que se quiere evitar.
const STAGGER: std::time::Duration = std::time::Duration::from_millis(2500);

pub fn view_label(account_id: &str) -> String {
    format!("account-{account_id}")
}

pub(crate) fn account_url() -> tauri::Url {
    // En builds de depuración se puede apuntar el webview a un servidor local
    // para inspeccionar qué ve la página. Nunca se compila en release.
    #[cfg(debug_assertions)]
    let target = std::env::var("WRUSP_TEST_URL").unwrap_or_else(|_| WHATSAPP_URL.to_string());
    #[cfg(not(debug_assertions))]
    let target = WHATSAPP_URL.to_string();

    target.parse().expect("URL de WhatsApp inválida")
}

/// Limita las navegaciones principales de una vista de cuenta. Los recursos
/// internos de WhatsApp siguen pudiendo venir de sus CDNs; lo que se impide es
/// convertir una vista con cámara/micrófono concedidos en un navegador general.
pub(crate) fn account_navigation_allowed(url: &tauri::Url) -> bool {
    if url.as_str() == "about:blank" {
        return true;
    }
    // Descargar un fichero de un chat es, para el motor, navegar a un `blob:`
    // con atributo `download`: WhatsApp descifra el adjunto en memoria y lo
    // entrega así. El interior del blob es el origen que lo creó
    // (`blob:https://web.whatsapp.com/<uuid>`): se aceptan solo los de la
    // propia página, y WebKit convierte esa navegación en una descarga que
    // acaba en `on_download` en vez de sustituir la vista.
    if url.scheme() == "blob" {
        return url
            .path()
            .parse::<tauri::Url>()
            .is_ok_and(|origen| origen.scheme() != "blob" && account_navigation_allowed(&origen));
    }
    if url.scheme() == "https" && url.port_or_known_default() == Some(443) {
        let host = url.host_str().unwrap_or_default();
        // La página en sí, y la infraestructura que carga dentro en iframes:
        // el visor de PDF vive en `webtp.whatsapp.net` y el mantenimiento de
        // caché en `flows.whatsapp.net`. Tratarlos como enlaces externos los
        // cancelaba y los abría en el navegador, así que los PDF no se veían y
        // salían pestañas solas cada poco.
        if host == "web.whatsapp.com" || host.ends_with(".whatsapp.net") {
            return true;
        }
    }

    #[cfg(debug_assertions)]
    if let Ok(test) = std::env::var("WRUSP_TEST_URL") {
        if let Ok(test) = test.parse::<tauri::Url>() {
            return url.scheme() == test.scheme()
                && url.host_str() == test.host_str()
                && url.port_or_known_default() == test.port_or_known_default();
        }
    }

    false
}

/// Aísla un script de arranque para que un fallo suyo no deje la vista a medias
/// ni impida ejecutar los siguientes.
///
/// Estos scripts corren antes de que exista el documento, así que es fácil que
/// uno lance —tocar `document.body` cuando todavía es `null`, por ejemplo— y el
/// fallo no deja rastro: no hay consola donde mirarlo. Ha pasado de verdad, y
/// costó encontrarlo.
fn aislado(script: String) -> String {
    if script.is_empty() {
        return script;
    }
    format!("try {{\n{script}\n}} catch (e) {{ console.error('wrusp: falló un script de arranque', e); }}")
}

/// Extrae el contador inicial del título que publica WhatsApp, por ejemplo
/// `(12) WhatsApp`. Cualquier otro título equivale a cero no leídos.
fn unread_count_from_title(title: &str) -> u32 {
    title
        .strip_prefix('(')
        .and_then(|tail| tail.split_once(')'))
        .and_then(|(number, _)| number.parse().ok())
        .unwrap_or(0)
}

/// Punto de entrada del esquema `wrusp://` registrado en `main`. `origin` es la
/// etiqueta de la webview que emitió la orden, y la pone el motor, no la
/// página: es lo único del mensaje que la página no puede falsear.
pub fn handle_uri(app: &AppHandle, origin: &str, uri: &tauri::http::Uri) {
    match uri.to_string().parse::<tauri::Url>() {
        Ok(url) => handle_command(app, origin, &url),
        Err(err) => eprintln!("wrusp: URL de orden ilegible ({err})"),
    }
}

/// ¿Puede la vista `origin` actualizar el contador de la cuenta `id`? Solo la
/// propia: sin esto, cualquier vista podía atribuir no leídos —y con ellos una
/// notificación— a otra cuenta.
fn unread_order_authorized(origin: &str, id: &str) -> bool {
    origin == view_label(id)
}

/// Maneja las órdenes que las vistas envían como `wrusp://…`.
///
/// Es el único canal entre las páginas y Rust: a las webviews de cuenta no se
/// les concede IPC de Tauri (ver `capabilities/default.json`). La acción viaja
/// como **host** (`wrusp://switch/<id>`) y los datos largos, como los de una
/// notificación, en la cadena de consulta.
fn handle_command(app: &AppHandle, origin: &str, url: &tauri::Url) {
    let app = app.clone();
    let origin = origin.to_string();
    let url = url.clone();
    // La orden llega desde el hilo del webview; tocar ventanas exige el
    // principal.
    let _ = app.clone().run_on_main_thread(move || {
        let action = url.host_str().unwrap_or_default().to_string();
        let arg = url.path().trim_start_matches('/').to_string();
        let (action, arg) = (action.as_str(), arg.as_str());
        #[cfg(debug_assertions)]
        println!("wrusp: orden de la barra: {action} {arg}");
        match action {
            "switch" => {
                if let Err(err) = show_account(&app, arg) {
                    eprintln!("wrusp: no se pudo cambiar de cuenta: {err}");
                }
            }
            "settings" => show_settings(&app),
            "add" => abrir_alta(&app),
            "hide" => {
                if let Some(window) = app.get_window(MAIN_WINDOW) {
                    let _ = window.hide();
                }
            }
            "quit" => app.exit(0),
            "zoom" => apply_zoom_step(&app, arg),
            // F6: el foco del teclado pasa a la barra de cuentas. Con la barra
            // inyectada lo resuelve la propia página y esta orden no llega.
            "rail" => {
                #[cfg(target_os = "linux")]
                crate::rail_gtk::enfocar(&app);
            }
            // La página cuenta cómo le ha ido una entrega de ficheros: es la
            // única que ve si WhatsApp la acepta, y sin esto el fallo no dejaba
            // rastro ninguno (ver `filedrop`).
            "log" => {
                let mensaje: String = url
                    .query_pairs()
                    .find(|(clave, _)| clave == "m")
                    .map(|(_, valor)| {
                        valor
                            .chars()
                            .filter(|c| !c.is_control())
                            .take(300)
                            .collect()
                    })
                    .unwrap_or_default();
                if !mensaje.is_empty() {
                    eprintln!("wrusp: página: {mensaje}");
                }
            }
            // Lo pegado, cuando el motor no se lo entrega a la página (ver
            // `filedrop`). Va a la vista visible, no a la que diga la página.
            "pegar" => {
                let etiqueta = active_view_label(&app);
                if etiqueta != SETTINGS_VIEW {
                    crate::filedrop::pegar(&app, &etiqueta);
                }
            }
            // Un medio que falló y que la página ofrece volcar a disco (solo
            // con el interruptor de ajustes o `WRUSP_GUARDAR_MEDIOS_FALLIDOS`,
            // y con plaza en el cupo de la sesión: ver `diagnostico`). Se lee
            // de la vista que lo ofrece, que es la que lo tiene.
            "medio-fallido" => crate::diagnostico::guardar_medio_fallido(&app, &origin, arg),
            // `unread/<id>/<n>`: lo emite el observador del título. El id
            // viaja en la orden, pero manda la vista emisora: solo puede
            // actualizar su propio contador.
            "unread" => {
                if let Some((id, count)) = arg.split_once('/') {
                    if unread_order_authorized(&origin, id) {
                        set_unread(&app, id, count.parse().unwrap_or(0));
                    } else {
                        eprintln!("wrusp: orden unread de {origin} atribuida a {id}: rechazada");
                    }
                }
            }
            other => eprintln!("wrusp: orden desconocida de la barra: {other}"),
        }
    });
}

/// Abre los ajustes con el campo de alta enfocado: el «+» de la barra.
///
/// La página de ajustes enfoca el campo al recibir la marca. Con la vista
/// recién creada, esto llega antes que su `main.js`: la marca queda puesta y
/// la página la atiende al arrancar.
pub fn abrir_alta(app: &AppHandle) {
    show_settings(app);
    if let Some(view) = app.get_webview(SETTINGS_VIEW) {
        let _ = view.eval(
            "window.__wruspQuiereAlta = true; window.__wruspFocusAdd && window.__wruspFocusAdd()",
        );
    }
}

/// ¿Dibujan las páginas la barra? Solo cuando no hay barra nativa.
fn barra_en_pagina() -> bool {
    #[cfg(target_os = "linux")]
    {
        !crate::rail_gtk::activa()
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

/// Geometría de la ventana vista en el último evento, y cuándo se vio.
///
/// Redimensionar con el ratón dispara decenas de eventos por segundo, y cada
/// uno escribiría `config.json` entero. Aquí solo se anota lo último; un hilo
/// aparte lo guarda cuando el usuario suelta (ver `start_geometry_writer`).
pub struct PendingGeometry {
    pub pendiente: Mutex<Option<(crate::config::WindowGeometry, std::time::Instant)>>,
    /// Lo que se le pidió a la ventana al arrancar, mientras no se haya
    /// comparado con lo que el motor acabó informando. Se consume en el
    /// primer guardado de la sesión, que es cuando la ventana ya está quieta
    /// y la comparación vale (ver `deco_w` en la configuración).
    pub pedido: Mutex<Option<(u32, u32)>>,
}

/// Cuánto hay que estar quieto para dar el movimiento por terminado.
const GEOMETRY_QUIET: std::time::Duration = std::time::Duration::from_millis(250);

/// Ritmo al que se mira si hay algo que guardar cuando nadie toca la ventana.
const GEOMETRY_IDLE: std::time::Duration = std::time::Duration::from_secs(2);

/// Anota dónde está la ventana. Se llama desde el hilo de la interfaz, así que
/// solo lee y apunta: el disco es cosa del hilo escritor.
pub fn note_geometry(window: &tauri::Window<crate::runtime::Runtime>) {
    if window.label() != MAIN_WINDOW {
        return;
    }
    let Some(estado) = window.app_handle().try_state::<PendingGeometry>() else {
        return;
    };
    let maximizada = window.is_maximized().unwrap_or(false);
    let previa = window
        .app_handle()
        .try_state::<ConfigState>()
        .map(|c| c.0.lock().unwrap().window)
        .unwrap_or_default();

    let mut geom = crate::config::WindowGeometry {
        maximized: maximizada,
        ..previa
    };
    // Maximizada se guarda el hecho, no las medidas: si se guardara el tamaño
    // de la pantalla entera, al restaurar la ventana ya no volvería al suyo.
    // Tampoco se guarda nada si está oculta o minimizada, que es cuando el
    // gestor de ventanas devuelve tamaños de juguete o coordenadas absurdas.
    if !maximizada {
        let visible =
            window.is_visible().unwrap_or(true) && !window.is_minimized().unwrap_or(false);
        let tamano = window.inner_size().ok();
        let posicion = window.outer_position().ok();
        if let (true, Some(tamano), Some(posicion)) = (visible, tamano, posicion) {
            if tamano.width >= 200 && tamano.height >= 200 {
                geom.width = Some(tamano.width);
                geom.height = Some(tamano.height);
                geom.x = Some(posicion.x);
                geom.y = Some(posicion.y);
            }
        }
    }
    *estado.pendiente.lock().unwrap() = Some((geom, std::time::Instant::now()));
}

/// Hilo que guarda la geometría cuando la ventana lleva un rato quieta.
///
/// Uno solo para toda la ejecución: el alternativo era lanzar un hilo por
/// evento, y un arrastre de dos segundos son más de cien.
pub fn start_geometry_writer(app: &AppHandle) {
    let app = app.clone();
    std::thread::Builder::new()
        .name("wrusp-geometria".into())
        .spawn(move || loop {
            let Some(estado) = app.try_state::<PendingGeometry>() else {
                std::thread::sleep(GEOMETRY_IDLE);
                continue;
            };
            let (pendiente, espera) = {
                let mut guard = estado.pendiente.lock().unwrap();
                match *guard {
                    // Quieta el tiempo suficiente: se guarda.
                    Some((geom, visto)) if visto.elapsed() >= GEOMETRY_QUIET => {
                        *guard = None;
                        (Some(geom), GEOMETRY_IDLE)
                    }
                    // Todavía moviéndose: se espera lo que le falte.
                    Some((_, visto)) => (None, GEOMETRY_QUIET - visto.elapsed()),
                    // Nada que guardar: se duerme de verdad. Sin esto el hilo
                    // despertaría cuatro veces por segundo toda la sesión.
                    None => (None, GEOMETRY_IDLE),
                }
            };
            let Some(mut geom) = pendiente else {
                std::thread::sleep(espera);
                continue;
            };
            // Con `config.json` ilegible y sin resolver no se guarda nada: este
            // hilo era el que, sin que nadie tocara nada, escribía una
            // configuración vacía encima de la que no se había podido leer
            // (A01). La geometría de esta sesión se pierde, que es lo de menos.
            if crate::config::writes_blocked(&app) {
                std::thread::sleep(espera);
                continue;
            }
            // Primera vez que la ventana se queda quieta en esta sesión: ya
            // se puede medir cuánto añade el motor a lo que se le pidió.
            if let Some((pedido_w, pedido_h)) = estado.pedido.lock().unwrap().take() {
                if let (Some(w), Some(h)) = (geom.width, geom.height) {
                    geom.deco_w = w.saturating_sub(pedido_w);
                    geom.deco_h = h.saturating_sub(pedido_h);
                }
            }
            if let Err(err) = crate::config::mutate(&app, |cfg| {
                cfg.window = geom;
                Ok(())
            }) {
                eprintln!("wrusp: no se pudo guardar la geometría de la ventana: {err}");
            }
            std::thread::sleep(espera);
        })
        .ok();
}

/// Devuelve la ventana a donde estaba, si allí se sigue viendo algo.
fn restore_geometry(
    window: &tauri::Window<crate::runtime::Runtime>,
    geom: crate::config::WindowGeometry,
) -> Option<(u32, u32)> {
    use tauri::{PhysicalPosition, PhysicalSize};

    let mut pedido = None;
    // Sin nada guardado se pide igualmente el tamaño por defecto, y por esta
    // misma vía. No es un capricho: lo que el motor añade a un `set_size` no
    // es lo mismo que añade al tamaño del constructor (38 px de barra de
    // título de diferencia), así que pidiéndolo aquí la medida de la primera
    // sesión ya sirve para la segunda y la ventana no da ningún salto.
    if geom.width.is_none() || geom.height.is_none() {
        let escala = window.scale_factor().unwrap_or(1.0);
        let ancho = (DEFAULT_SIZE.0 * escala).round() as u32;
        let alto = (DEFAULT_SIZE.1 * escala).round() as u32;
        let _ = window.set_size(PhysicalSize::new(ancho, alto));
        return Some((ancho, alto));
    }
    if let (Some(width), Some(height)) = (geom.width, geom.height) {
        // Lo guardado es lo que informó el motor, que trae dentro la sombra
        // de la decoración y la barra de título; se le pide descontándolas, o
        // la ventana crecería un poco en cada arranque.
        let pide_w = width.saturating_sub(geom.deco_w).max(320);
        let pide_h = height.saturating_sub(geom.deco_h).max(240);
        pedido = Some((pide_w, pide_h));
        let _ = window.set_size(PhysicalSize::new(pide_w, pide_h));
        if let (Some(x), Some(y)) = (geom.x, geom.y) {
            let monitores: Vec<crate::config::Rect> = window
                .available_monitors()
                .unwrap_or_default()
                .iter()
                .map(|m| {
                    let p = m.position();
                    let s = m.size();
                    (p.x, p.y, s.width, s.height)
                })
                .collect();
            if crate::config::geometry_on_screen((x, y, width, height), &monitores) {
                let _ = window.set_position(PhysicalPosition::new(x, y));
            } else {
                eprintln!(
                    "wrusp: la ventana estaba en ({x}, {y}), que ya no cae en ninguna pantalla: se deja donde el sistema la ponga"
                );
            }
        }
    }
    if geom.maximized {
        let _ = window.maximize();
    }
    pedido
}

/// Crea la ventana y la vista de ajustes. El resto de vistas son perezosas.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let window = WindowBuilder::new(app, MAIN_WINDOW)
        .title("Wrusp")
        .inner_size(DEFAULT_SIZE.0, DEFAULT_SIZE.1)
        .min_inner_size(640.0, 480.0)
        .build()?;

    // Antes de medir nada: el tamaño con el que se reparte el espacio entre
    // las vistas tiene que ser ya el definitivo.
    app.manage(PendingGeometry {
        pendiente: Mutex::new(None),
        pedido: Mutex::new(None),
    });
    let recordada = app.state::<ConfigState>().0.lock().unwrap().window;
    let pedido = restore_geometry(&window, recordada);
    *app.state::<PendingGeometry>().pedido.lock().unwrap() = pedido;
    start_geometry_writer(app);

    let _ = ARRANQUE.set(std::time::Instant::now());
    app.manage(ActiveView(Mutex::new(SETTINGS_VIEW.to_string())));
    app.manage(Unread(Mutex::new(std::collections::HashMap::new())));
    app.manage(Views(Mutex::new(std::collections::HashMap::new())));
    app.manage(SettingsGeneration(std::sync::atomic::AtomicU64::new(0)));

    // La barra lateral, fuera de las páginas (ADR-052). Si no se puede, las
    // vistas la dibujan dentro, como hasta la 0.4.24.
    #[cfg(target_os = "linux")]
    match crate::rail_gtk::instalar(app, &window) {
        Ok(()) => eprintln!("wrusp: barra lateral nativa"),
        Err(err) => eprintln!("wrusp: barra lateral inyectada en las páginas ({err})"),
    }

    // Al abrir se entra en la primera cuenta: lo que quieres ver al arrancar
    // una app de mensajería son tus mensajes, no los ajustes. Sin cuentas, la
    // pantalla de ajustes es justo lo que hace falta para crear la primera.
    // Con cuentas, la vista de ajustes ni se crea hasta que alguien la abra
    // (ver `create_settings_view`).
    let (primera, marcadas) = {
        let state = app.state::<ConfigState>();
        let cfg = state.0.lock().unwrap();
        (
            cfg.accounts.first().map(|a| a.id.clone()),
            accounts_to_open_at_start(&cfg.accounts),
        )
    };
    // Con la configuración sin resolver (A01) se va derecho a Ajustes, que es
    // donde se resuelve.
    let abierta = match primera.filter(|_| !crate::config::writes_blocked(app)) {
        Some(id) => match show_account(app, &id) {
            Ok(()) => true,
            // Que la primera cuenta no abra no impide arrancar: sin ventana
            // no habría ni dónde leer por qué.
            Err(err) => {
                eprintln!("wrusp: la primera cuenta no se pudo abrir: {err}");
                false
            }
        },
        None => false,
    };
    if !abierta {
        show_settings(app);
    }
    open_in_background(app, marcadas);
    #[cfg(debug_assertions)]
    test_settings_lifecycle(app);
    Ok(())
}

/// Las cuentas que se conectan solas al iniciar, además de la primera (F01).
/// La primera no entra: es la que se enseña, y se abre siempre.
fn accounts_to_open_at_start(accounts: &[Account]) -> Vec<String> {
    accounts
        .iter()
        .skip(1)
        .filter(|a| a.open_at_start)
        .map(|a| a.id.clone())
        .collect()
}

/// Abre de una en una, sin enseñarlas, las vistas de estas cuentas.
fn open_in_background(app: &AppHandle, ids: Vec<String>) {
    if ids.is_empty() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        for id in ids {
            std::thread::sleep(STAGGER);
            let (handle, cuenta) = (app.clone(), id.clone());
            let _ = app.run_on_main_thread(move || {
                match ensure_account_view(&handle, &cuenta) {
                    Ok(true) => eprintln!("wrusp: cuenta conectada en segundo plano"),
                    Ok(false) => {}
                    Err(err) => {
                        eprintln!("wrusp: una cuenta no se pudo conectar al iniciar: {err}")
                    }
                }
                settle_visibility(&handle);
            });
        }
    });
}

/// Deja visible solo la vista activa, ahora y un instante después: una vista
/// recién creada aparece visible por su cuenta al terminar de montarse.
fn settle_visibility(app: &AppHandle) {
    apply_visibility(app);
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(200));
        let app = handle.clone();
        let _ = handle.run_on_main_thread(move || apply_visibility(&app));
    });
}

/// Cuántas veces se ha abierto la vista de ajustes. El cierre diferido de la
/// vista oculta solo actúa si nadie la ha vuelto a abrir entretanto.
pub struct SettingsGeneration(pub std::sync::atomic::AtomicU64);

/// Lo que sigue viva la vista de ajustes oculta antes de cerrarse.
const SETTINGS_HIDDEN_TTL: std::time::Duration = std::time::Duration::from_secs(60);

/// Crea la vista de ajustes, que es nuestra página estática con IPC de Tauri.
///
/// Solo existe mientras hace falta (ADR-047). Antes se creaba al arrancar y se
/// quedaba oculta toda la sesión, y oculta no es gratis: en la instalación del
/// usuario, su proceso web tenía 163 MB de RSS y 118 MB de memoria gráfica,
/// más un proceso de red de 44 MB, para una página que se abre de vez en
/// cuando. Ahora se crea al abrirla y se cierra un minuto después de dejar
/// de verse; recrearla cuesta medio segundo, que es lo que tarda en cargar
/// `index.html`, y la página no tiene nada que hacer en segundo plano.
fn create_settings_view(app: &AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_window(MAIN_WINDOW) else {
        return Ok(());
    };
    let size = views_room(&window)?;
    let handle = app.clone();
    // El origen de la vista de ajustes lo decide Tauri y cambia con la
    // plataforma (`tauri://localhost`, `http://tauri.localhost`…), así que no
    // se escribe aquí: se aprende de la primera navegación, que es la carga de
    // `index.html`, y a partir de ahí solo se admite ese mismo origen. Antes
    // se admitía cualquier cosa que no fuera `wrusp://`, y esta vista es la
    // única que tiene IPC de Tauri: una navegación a un sitio remoto la
    // convertiría en un navegador con acceso a las órdenes (SEC-02).
    let origen_propio: Mutex<Option<(String, Option<String>)>> = Mutex::new(None);
    let settings = WebviewBuilder::new(SETTINGS_VIEW, WebviewUrl::App("index.html".into()))
        .on_navigation(move |url| {
            if url.scheme() == "wrusp" {
                handle_command(&handle, SETTINGS_VIEW, url);
                return false;
            }
            let suyo = (url.scheme().to_string(), url.host_str().map(str::to_string));
            let mut propio = origen_propio.lock().unwrap();
            match propio.as_ref() {
                None => {
                    *propio = Some(suyo);
                    true
                }
                Some(esperado) if *esperado == suyo => true,
                Some(_) => {
                    eprintln!("wrusp: la vista de ajustes no navega fuera de su origen: {url}");
                    // Un enlace del proyecto no se pierde: se abre fuera, como
                    // hacen las vistas de cuenta. El resto, ni eso.
                    if matches!(url.scheme(), "http" | "https") {
                        crate::config::open_in_browser(url);
                    }
                    false
                }
            }
        })
        .initialization_script(aislado(rail::mode_script(barra_en_pagina())))
        .initialization_script(aislado(rail::runtime_script(SETTINGS_VIEW)));
    #[cfg(target_os = "linux")]
    let settings = settings.auto_resize();

    let vista = window.add_child(
        settings,
        LogicalPosition::new(0.0, 0.0),
        LogicalSize::new(size.width, size.height),
    )?;
    // Su consola, al registro como la de las cuentas: un eslabón roto del
    // arranque de `main.js` no dejaba más rastro que un error en ella
    // (ADR-045), y lo que bloquee su CSP tampoco (ADR-048).
    #[cfg(target_os = "linux")]
    let _ = vista.with_webview(|plataforma| {
        use webkit2gtk::{SettingsExt, WebViewExt};
        if let Some(ajustes) = WebViewExt::settings(&plataforma.inner()) {
            ajustes.set_enable_write_console_messages_to_stdout(true);
        }
    });
    #[cfg(not(target_os = "linux"))]
    let _ = vista;
    Ok(())
}

/// Cierra la vista de ajustes cuando lleva `SETTINGS_HIDDEN_TTL` sin verse.
/// Si se vuelve a abrir antes, la generación ha cambiado y no se toca.
fn close_settings_later(app: &AppHandle) {
    use std::sync::atomic::Ordering;
    let generacion = app.state::<SettingsGeneration>().0.load(Ordering::SeqCst);
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(SETTINGS_HIDDEN_TTL);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if handle
                .state::<SettingsGeneration>()
                .0
                .load(Ordering::SeqCst)
                != generacion
            {
                return;
            }
            if *handle.state::<ActiveView>().0.lock().unwrap() == SETTINGS_VIEW {
                return;
            }
            if let Some(view) = handle.get_webview(SETTINGS_VIEW) {
                let _ = view.close();
                eprintln!(
                    "wrusp: vista de ajustes cerrada tras {} s oculta",
                    SETTINGS_HIDDEN_TTL.as_secs()
                );
            }
        });
    });
}

/// Arnés de pruebas: abrir y dejar los ajustes exige una mano en el ratón, así
/// que con `WRUSP_TEST_AJUSTES=1` se abren a los 4 s y se vuelve a la primera
/// cuenta a los 8 s; la vista debe cerrarse sola un minuto después. Nunca se
/// compila en release.
#[cfg(debug_assertions)]
fn test_settings_lifecycle(app: &AppHandle) {
    if std::env::var_os("WRUSP_TEST_AJUSTES").is_none() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(4));
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || show_settings(&handle));
        std::thread::sleep(std::time::Duration::from_secs(4));
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let primera = {
                let state = handle.state::<ConfigState>();
                let cfg = state.0.lock().unwrap();
                cfg.accounts.first().map(|a| a.id.clone())
            };
            if let Some(id) = primera {
                let _ = show_account(&handle, &id);
            }
        });
    });
}

/// Script con los datos actuales de la barra (cuentas, vista activa, tema y
/// no leídos).
fn rail_state(app: &AppHandle) -> String {
    let (accounts, mode) = {
        let cfg = app.state::<ConfigState>();
        let cfg = cfg.0.lock().unwrap();
        (cfg.accounts.clone(), cfg.theme)
    };
    let active = app.state::<ActiveView>().0.lock().unwrap().clone();
    let unread = app.state::<Unread>().0.lock().unwrap().clone();
    rail::state_script(&accounts, &active, theme::is_dark(app, mode), &unread)
}

/// Zoom guardado de una cuenta.
fn account_zoom(app: &AppHandle, account_id: &str) -> f64 {
    let cfg = app.state::<ConfigState>();
    let cfg = cfg.0.lock().unwrap();
    cfg.accounts
        .iter()
        .find(|a| a.id == account_id)
        .map(|a| a.zoom)
        .unwrap_or(1.0)
}

/// Aplica un paso de zoom (`in`, `out`, `reset`) a la vista activa y lo
/// recuerda. La página de ajustes no se amplía: no le hace falta.
fn apply_zoom_step(app: &AppHandle, step: &str) {
    let active = app.state::<ActiveView>().0.lock().unwrap().clone();
    if active == SETTINGS_VIEW {
        return;
    }
    let current = account_zoom(app, &active);
    let zoom = match step {
        "in" => (current + ZOOM_STEP).min(ZOOM_MAX),
        "out" => (current - ZOOM_STEP).max(ZOOM_MIN),
        _ => 1.0,
    };
    let guardado = crate::config::mutate(app, |cfg| {
        if let Some(account) = cfg.accounts.iter_mut().find(|a| a.id == active) {
            account.zoom = zoom;
        }
        Ok(())
    });
    if let Err(err) = guardado {
        eprintln!("wrusp: el zoom no se pudo guardar: {err}");
        return;
    }
    if let Some(view) = app.get_webview(&view_label(&active)) {
        let _ = view.set_zoom(zoom);
    }
}

/// Entrada de las notificaciones que WebKit nos entrega, tanto las que nacen en
/// la página como las del service worker —la vía real de WhatsApp—. Salta al
/// hilo principal porque la señal llega desde el suyo.
#[cfg(target_os = "linux")]
pub fn notify_from_webkit(app: &AppHandle, account_id: &str, title: &str, body: &str) {
    let app = app.clone();
    let (account_id, title, body) = (account_id.to_string(), title.to_string(), body.to_string());
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        notify(&handle, &account_id, &title, &body);
    });
}

/// Un aviso solo es redundante si el usuario está mirando ahora mismo la
/// cuenta que lo produjo. «Ventana visible» no basta: puede estar tapada, en
/// segundo plano o en otro escritorio.
#[cfg(any(target_os = "linux", test))]
fn notification_is_redundant(window_focused: bool, active_account: &str, account_id: &str) -> bool {
    window_focused && active_account == account_id
}

/// Lanza una notificación de escritorio por un mensaje nuevo.
///
/// El título que manda WhatsApp Web es el nombre del contacto y el cuerpo, el
/// mensaje. No se avisa de la cuenta que estás mirando: ya la tienes delante.
#[cfg(target_os = "linux")]
fn notify(app: &AppHandle, account_id: &str, title: &str, body: &str) {
    let (enabled, detail, accounts, franja) = {
        let state = app.state::<ConfigState>();
        let cfg = state.0.lock().unwrap();
        (
            cfg.notifications,
            cfg.detail(),
            cfg.accounts.clone(),
            crate::prefs::quiet_now(&cfg, account_id),
        )
    };
    if !enabled {
        eprintln!("wrusp: notificación descartada: están desactivadas en ajustes");
        return;
    }
    if let Some(hasta) = franja {
        eprintln!("wrusp: notificación descartada: franja de silencio hasta {hasta}");
        return;
    }
    if let Some(hasta) = crate::tray::no_molestar() {
        eprintln!(
            "wrusp: notificación descartada: no molestar hasta las {}",
            crate::logs::hora_minutos(hasta)
        );
        return;
    }

    if let Some(account) = accounts.iter().find(|a| a.id == account_id) {
        if account.muted {
            eprintln!(
                "wrusp: notificación descartada: cuenta «{}» silenciada",
                account.name
            );
            return;
        }
    }

    let focused = app
        .get_window(MAIN_WINDOW)
        .and_then(|w| w.is_focused().ok())
        .unwrap_or(false);
    let active = app.state::<ActiveView>().0.lock().unwrap().clone();
    if notification_is_redundant(focused, &active, account_id) {
        // A propósito: la conversación la tienes delante.
        eprintln!("wrusp: notificación descartada: esa cuenta tiene el foco");
        return;
    }

    // Con varias cuentas conviene saber a cuál llega.
    let cuenta = accounts
        .iter()
        .find(|a| a.id == account_id)
        .filter(|_| accounts.len() > 1)
        .map(|a| a.name.as_str());
    let (title, body_text) = notification_text(detail, title, body, cuenta);

    // El módulo conserva una sola conexión D-Bus y atiende su propia cola fuera
    // del hilo de GTK. Además de no congelar la interfaz si el servidor tarda,
    // esto es imprescindible en GNOME: liga la fuente del aviso al emisor y la
    // destruye en cuanto desaparece su nombre D-Bus.
    crate::notifications::show(account_id.to_string(), title, body_text);
}

/// Lo que enseña un aviso según lo que el usuario haya pedido ocultar (F02).
///
/// Con «solo Wrusp» no sale ni el remitente ni la cuenta: hasta la 0.4.26 el
/// modo privado cambiaba el texto del mensaje y dejaba a la vista quién
/// escribía y a qué cuenta. El aviso sigue sabiendo de qué cuenta es —al
/// pulsarlo se abre esa—, pero no lo dice.
#[cfg(any(target_os = "linux", test))]
fn notification_text(
    detail: crate::config::NotificationDetail,
    title: &str,
    body: &str,
    cuenta: Option<&str>,
) -> (String, String) {
    use crate::config::NotificationDetail;
    const NUEVO: &str = "Nuevo mensaje";
    let con_cuenta = || match cuenta {
        Some(nombre) => format!("{title} · {nombre}"),
        None => title.to_string(),
    };
    match detail {
        NotificationDetail::All => (con_cuenta(), body.to_string()),
        NotificationDetail::HideMessage => (con_cuenta(), NUEVO.to_string()),
        NotificationDetail::AppOnly => ("Wrusp".to_string(), NUEVO.to_string()),
    }
}

/// Registra los no leídos de una cuenta y refresca bandeja, título y barra.
fn set_unread(app: &AppHandle, account_id: &str, count: u32) {
    {
        let state = app.state::<Unread>();
        let mut unread = state.0.lock().unwrap();
        if unread.get(account_id) == Some(&count) {
            return;
        }
        unread.insert(account_id.to_string(), count);
    }

    // Aquí NO se notifica: Chromium ya entrega al escritorio el aviso web con
    // remitente y mensaje. Emitir además uno propio y genérico duplicaba cada
    // aviso, con la versión peor llegando la segunda.
    refresh_unread_indicators(app);
    crate::icon::apply(app); // la insignia del icono depende del total
    refresh_rails_soon(app);
}

/// Refresca la barra tras un instante.
///
/// Las órdenes llegan cancelando una navegación, y el `eval` inmediato sobre la
/// vista que la originó se pierde (las demás sí lo reciben). Con una espera
/// corta la vista ya está asentada y recibe el estado.
fn refresh_rails_soon(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(150));
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || refresh_rails(&handle));
    });
}

/// Total de mensajes sin leer sumando todas las cuentas.
pub fn total_unread(app: &AppHandle) -> u32 {
    let accounts = {
        let cfg = app.state::<ConfigState>();
        let cfg = cfg.0.lock().unwrap();
        cfg.accounts.clone()
    };
    let state = app.state::<Unread>();
    let unread = state.0.lock().unwrap();
    sum_unread(&accounts, &unread)
}

/// Suma saturada: el contador de cada cuenta lo manda su página, y dos
/// cuentas con un número absurdo desbordaban un `u32` (en depuración, `panic`).
fn sum_unread(
    accounts: &[crate::config::Account],
    unread: &std::collections::HashMap<String, u32>,
) -> u32 {
    accounts.iter().fold(0u32, |total, a| {
        total.saturating_add(unread.get(&a.id).copied().unwrap_or(0))
    })
}

/// Título de la ventana y texto de la bandeja para estos no leídos.
fn unread_texts(
    accounts: &[crate::config::Account],
    unread: &std::collections::HashMap<String, u32>,
) -> (String, String) {
    let total = sum_unread(accounts, unread);
    let title = if total > 0 {
        format!("({total}) Wrusp")
    } else {
        "Wrusp".to_string()
    };
    let detail: Vec<String> = accounts
        .iter()
        .filter_map(|a| {
            let n = unread.get(&a.id).copied().unwrap_or(0);
            (n > 0).then(|| format!("{}: {n}", a.name))
        })
        .collect();
    let tooltip = if detail.is_empty() {
        "Wrusp — sin mensajes nuevos".to_string()
    } else {
        format!("Wrusp — {}", detail.join(" · "))
    };
    (title, tooltip)
}

/// Escribe el total de no leídos en el título de la ventana y en el tooltip de
/// la bandeja, con el desglose por cuenta.
fn refresh_unread_indicators(app: &AppHandle) {
    let accounts = {
        let cfg = app.state::<ConfigState>();
        let cfg = cfg.0.lock().unwrap();
        cfg.accounts.clone()
    };
    let unread = app.state::<Unread>().0.lock().unwrap().clone();
    let (title, tooltip) = unread_texts(&accounts, &unread);

    if let Some(window) = app.get_window(MAIN_WINDOW) {
        let _ = window.set_title(&title);
    }
    if let Some(tray) = app.tray_by_id(crate::tray::TRAY_ID) {
        let _ = tray.set_tooltip(Some(&tooltip));
    }
    crate::tray::refresh_counts(app);
}

/// Quita del mapa de no leídos lo que no sea de una cuenta que exista.
fn prune_unread(
    accounts: &[crate::config::Account],
    unread: &mut std::collections::HashMap<String, u32>,
) {
    unread.retain(|id, _| accounts.iter().any(|a| &a.id == id));
}

/// Las cuentas han cambiado (alta, baja, nombre, color, silencio, orden): se
/// pone al día **todo** lo que las enseña. Hasta la 0.4.26 cada orden
/// refrescaba lo que se acordaba —el menú y la barra— y el título de la
/// ventana, el texto de la bandeja y la insignia del icono se quedaban con la
/// cuenta borrada o con el nombre viejo hasta que llegaba otro mensaje (A10).
pub fn accounts_changed(app: &AppHandle) {
    let accounts = app
        .state::<ConfigState>()
        .0
        .lock()
        .unwrap()
        .accounts
        .clone();
    prune_unread(&accounts, &mut app.state::<Unread>().0.lock().unwrap());
    if let Some(views) = app.try_state::<Views>() {
        views
            .0
            .lock()
            .unwrap()
            .retain(|id, _| accounts.iter().any(|a| &a.id == id));
    }
    crate::tray::rebuild_menu(app);
    refresh_unread_indicators(app);
    crate::icon::apply(app);
    refresh_rails(app);
    notify_settings(app);
}

/// La configuración entera ha cambiado de golpe: se recuperó la copia, se
/// importaron preferencias o se empezó de cero. Cierra las vistas de las
/// cuentas que ya no existen y repinta todo con lo nuevo.
pub fn config_replaced(app: &AppHandle) {
    let ids: Vec<String> = {
        let cfg = app.state::<ConfigState>();
        let cfg = cfg.0.lock().unwrap();
        cfg.accounts.iter().map(|a| a.id.clone()).collect()
    };
    if let Some(window) = app.get_window(MAIN_WINDOW) {
        for view in window.webviews() {
            let huerfana = view
                .label()
                .strip_prefix("account-")
                .is_some_and(|id| !ids.iter().any(|i| i == id));
            if huerfana {
                let _ = view.close();
            }
        }
    }
    let activa = app.state::<ActiveView>().0.lock().unwrap().clone();
    if activa != SETTINGS_VIEW && !ids.contains(&activa) {
        show_settings(app);
    }
    theme::apply_theme(app);
    accounts_changed(app);
}

/// Etiqueta de la vista que debería verse ahora mismo.
pub fn active_view_label(app: &AppHandle) -> String {
    let active = app.state::<ActiveView>().0.lock().unwrap().clone();
    if active == SETTINGS_VIEW {
        SETTINGS_VIEW.to_string()
    } else {
        view_label(&active)
    }
}

/// Deja visible solo la vista activa. Es la única función que decide qué se ve.
pub fn apply_visibility(app: &AppHandle) {
    let Some(window) = app.get_window(MAIN_WINDOW) else {
        return;
    };
    let target = active_view_label(app);
    for view in window.webviews() {
        let _ = if view.label() == target {
            view.show()
        } else {
            view.hide()
        };
    }
}

/// Da el foco del teclado a la vista que se está viendo. Al cambiar de vista
/// la anterior se oculta y GTK deja la ventana sin foco: la siguiente tecla
/// —un atajo, casi siempre— no llegaba a ninguna página. También es por donde
/// se vuelve al chat desde la barra de cuentas.
pub fn focus_active_view(app: &AppHandle) {
    if let Some(view) = app.get_webview(&active_view_label(app)) {
        let _ = view.set_focus();
    }
}

/// Trae la ventana al frente sin destapar las vistas ocultas.
pub fn focus_window(app: &AppHandle) {
    let Some(window) = app.get_window(MAIN_WINDOW) else {
        return;
    };
    // Solo se muestra si hacía falta; evita trabajo y parpadeos innecesarios.
    let hidden = !window.is_visible().unwrap_or(true);
    if hidden {
        let _ = window.show();
    }
    let _ = window.unminimize();
    let _ = window.set_focus();
    if hidden {
        // Se reafirma la visibilidad tras procesar el cambio de ventana.
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(120));
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || apply_visibility(&handle));
        });
    }
}

pub fn show_settings(app: &AppHandle) {
    app.state::<SettingsGeneration>()
        .0
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let nueva = app.get_webview(SETTINGS_VIEW).is_none();
    if nueva {
        if let Err(err) = create_settings_view(app) {
            eprintln!("wrusp: no se pudo abrir la vista de ajustes: {err}");
        }
    }
    *app.state::<ActiveView>().0.lock().unwrap() = SETTINGS_VIEW.to_string();
    focus_window(app);
    apply_visibility(app);
    focus_active_view(app);
    if nueva {
        // Como las cuentas: una vista recién creada aparece visible por su
        // cuenta un instante después, y hay que recolocar la visibilidad.
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            let app = handle.clone();
            let _ = handle.run_on_main_thread(move || apply_visibility(&app));
        });
    }
    refresh_rails(app);
}

/// Crea la vista de una cuenta si no existe, sin enseñarla. Devuelve si la ha
/// creado. Si no se puede, la cuenta queda en estado de error con el motivo,
/// que es lo que enseña Ajustes junto a «Reintentar» (A11).
pub fn ensure_account_view(app: &AppHandle, account_id: &str) -> Result<bool, String> {
    let account = {
        let state = app.state::<ConfigState>();
        let cfg = state.0.lock().unwrap();
        cfg.accounts.iter().find(|a| a.id == account_id).cloned()
    };
    let Some(account) = account else {
        return Err("Cuenta no encontrada".into());
    };
    if app.get_webview(&view_label(&account.id)).is_some() {
        return Ok(false);
    }
    match create_account_view(app, &account) {
        Ok(()) => {
            set_view_state(app, &account.id, ViewState::Loading, "");
            Ok(true)
        }
        Err(err) => {
            eprintln!("wrusp: no se pudo crear la vista de una cuenta: {err}");
            set_view_state(app, &account.id, ViewState::Error, &err);
            Err(err)
        }
    }
}

/// Muestra la cuenta indicada, creando su webview la primera vez.
pub fn show_account(app: &AppHandle, account_id: &str) -> Result<(), String> {
    let existe = app
        .state::<ConfigState>()
        .0
        .lock()
        .unwrap()
        .accounts
        .iter()
        .any(|a| a.id == account_id);
    if !existe {
        return Ok(()); // cuenta borrada entre el clic y ahora
    }
    ensure_account_view(app, account_id)?;

    let antes = std::mem::replace(
        &mut *app.state::<ActiveView>().0.lock().unwrap(),
        account_id.to_string(),
    );
    // Se sale de los ajustes: su vista se cierra si no se vuelve pronto.
    if antes == SETTINGS_VIEW && app.get_webview(SETTINGS_VIEW).is_some() {
        close_settings_later(app);
    }
    focus_window(app);
    // Una vista recién creada aparece visible por su cuenta un instante
    // después, así que se recoloca la visibilidad cuando ya está montada.
    settle_visibility(app);
    focus_active_view(app);
    refresh_rails(app);
    Ok(())
}

/// Vuelve a cargar WhatsApp en la vista de una cuenta: el «Reintentar» de una
/// que se quedó en error.
pub fn reload_account(app: &AppHandle, account_id: &str) -> Result<(), String> {
    if ensure_account_view(app, account_id)? {
        settle_visibility(app);
        return Ok(());
    }
    let Some(view) = app.get_webview(&view_label(account_id)) else {
        return Err("La vista de la cuenta no existe".into());
    };
    set_view_state(app, account_id, ViewState::Loading, "");
    view.navigate(account_url())
        .map_err(|e| format!("No se pudo recargar la cuenta: {e}"))
}

/// Arnés de pruebas: `WRUSP_TEST_FALLO_VISTA=N` hace fallar las N primeras
/// creaciones de vista, para comprobar sin manos que una cuenta que no abre
/// se queda creada, en error y con reintento (A11). Nunca en release.
#[cfg(debug_assertions)]
fn fallo_de_prueba() -> Option<String> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static HECHOS: AtomicU32 = AtomicU32::new(0);
    let pedidos: u32 = std::env::var("WRUSP_TEST_FALLO_VISTA").ok()?.parse().ok()?;
    (HECHOS.fetch_add(1, Ordering::Relaxed) < pedidos)
        .then(|| "fallo simulado por WRUSP_TEST_FALLO_VISTA".to_string())
}

fn create_account_view(app: &AppHandle, account: &Account) -> Result<(), String> {
    #[cfg(debug_assertions)]
    if let Some(fallo) = fallo_de_prueba() {
        return Err(fallo);
    }
    let Some(window) = app.get_window(MAIN_WINDOW) else {
        return Err("No hay ventana en la que abrir la cuenta".into());
    };
    let size = views_room(&window).map_err(|e| format!("No se pudo medir la ventana: {e}"))?;
    let mode = app.state::<ConfigState>().0.lock().unwrap().theme;
    let handle = app.clone();

    let origen = view_label(&account.id);
    let builder = WebviewBuilder::new(view_label(&account.id), WebviewUrl::External(account_url()))
        .on_navigation(move |url| {
            if url.scheme() == "wrusp" {
                handle_command(&handle, &origen, url);
                return false;
            }
            let allowed = account_navigation_allowed(url);
            if !allowed {
                // La vista sigue sin convertirse en un navegador general, pero
                // el enlace no se pierde: se abre fuera, como haría cualquier
                // aplicación de escritorio.
                crate::config::open_in_browser(url);
            }
            allowed
        })
        .on_new_window(|url, _features| {
            // WhatsApp abre los enlaces de los chats como ventana emergente.
            crate::config::open_in_browser(&url);
            tauri::webview::NewWindowResponse::Deny
        })
        .on_document_title_changed(|webview, title| {
            let account_id = webview.label().strip_prefix("account-").unwrap_or_default();
            let count = unread_count_from_title(&title);
            set_unread(webview.app_handle(), account_id, count);
        })
        .user_agent(CHROME_UA)
        .initialization_script(aislado(browser::disguise_script()))
        .initialization_script(aislado(browser::hide_webcodecs_script()))
        .initialization_script(aislado(browser::fix_large_mp4_blobs_script()))
        .initialization_script(aislado(browser::quiet_idle_audio_script()))
        .initialization_script(aislado(browser::hide_native_app_promo_script()))
        .initialization_script(aislado(theme::whatsapp_init_script(mode)))
        .initialization_script(aislado(rail::mode_script(barra_en_pagina())))
        .initialization_script(aislado(rail::runtime_script(&account.id)))
        .initialization_script(aislado(crate::filedrop::SCRIPT.to_owned()))
        .initialization_script(aislado(crate::clipboard::SCRIPT.to_owned()))
        // Cada descarga pregunta dónde guardarse; la carpeta configurada en
        // ajustes es el punto de partida del diálogo. El motor no escribe en
        // el destino, sino en un temporal propio de la operación, que solo
        // pasa a su sitio cuando la descarga ha terminado bien (`downloads`).
        .on_download(|webview, event| {
            let (url, destination) = match event {
                tauri::webview::DownloadEvent::Requested { url, destination } => (url, destination),
                // Al terminar, un aviso con «Abrir» y «Mostrar en la carpeta»:
                // con el diálogo cerrado no había forma de saber cuándo estaba
                // lista (PROD-12). Si los avisos están apagados, tampoco este.
                tauri::webview::DownloadEvent::Finished { url, path, success } => {
                    let avisos = webview
                        .app_handle()
                        .state::<ConfigState>()
                        .0
                        .lock()
                        .unwrap()
                        .notifications
                        && crate::tray::no_molestar().is_none();
                    match crate::downloads::terminar(
                        webview.label(),
                        url.as_str(),
                        path.as_deref(),
                        success,
                    ) {
                        crate::downloads::Final::Completa(ruta) => {
                            eprintln!("wrusp: descarga terminada: {}", ruta.display());
                            if avisos {
                                crate::notifications::show_download(ruta);
                            }
                        }
                        crate::downloads::Final::Fallida { destino, motivo } => {
                            eprintln!(
                                "wrusp: descarga sin terminar ({motivo}): {}",
                                destino.display()
                            );
                            if avisos {
                                let nombre = destino
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_default();
                                crate::notifications::show(
                                    webview
                                        .label()
                                        .strip_prefix("account-")
                                        .unwrap_or_default()
                                        .to_string(),
                                    "Descarga sin terminar".to_string(),
                                    format!("{nombre} no se pudo descargar. Vuelve a intentarlo desde el chat."),
                                );
                            }
                        }
                        crate::downloads::Final::Desconocida => {
                            eprintln!("wrusp: descarga cancelada antes de empezar");
                        }
                    }
                    return true;
                }
                _ => return true, // el resto de eventos no piden decisión
            };
            // wry propone «Descargas del sistema + nombre sugerido»; de la
            // propuesta solo interesa el nombre.
            let nombre = destination
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| String::from("descarga"));
            let dir = crate::config::download_dir(webview.app_handle());
            let _ = std::fs::create_dir_all(&dir);
            match elegir_destino_descarga(&webview, &dir, &nombre) {
                Some((ruta, marcador)) => {
                    eprintln!("wrusp: descarga aceptada en {}", ruta.display());
                    *destination =
                        crate::downloads::solicitar(webview.label(), url.as_str(), ruta, marcador);
                    true
                }
                None => {
                    eprintln!("wrusp: descarga cancelada");
                    false
                }
            }
        });

    // En Windows y macOS el estado de la vista sale del evento de carga de
    // Tauri. En Linux se escucha al motor directamente (`watch_loading`), que
    // además dice cuándo una carga ha fallado.
    #[cfg(not(target_os = "linux"))]
    let builder = builder.on_page_load(|webview, payload| {
        let id = webview
            .label()
            .strip_prefix("account-")
            .unwrap_or_default()
            .to_string();
        match payload.event() {
            tauri::webview::PageLoadEvent::Started => {
                set_view_state(webview.app_handle(), &id, ViewState::Loading, "")
            }
            tauri::webview::PageLoadEvent::Finished => view_loaded(webview.app_handle(), &id),
        }
    });

    // Aislamiento de sesión por cuenta: en Linux, Tauri crea un `WebContext` de
    // WebKitGTK distinto por cada directorio de datos, así que cookies,
    // localStorage e IndexedDB quedan separados. La ruta pasa por la misma
    // validación de confinamiento que el borrado: una cuenta con id inválido no
    // debe abrir vista (ni caer a un perfil compartido).
    let builder = {
        let profile = crate::config::profile_path(app, &account.id)?;
        std::fs::create_dir_all(&profile)
            .map_err(|e| format!("No se pudo crear la carpeta del perfil: {e}"))?;
        builder.data_directory(profile)
    };

    #[cfg(target_os = "linux")]
    let builder = builder.auto_resize();
    let view = window
        .add_child(
            builder,
            LogicalPosition::new(0.0, 0.0),
            LogicalSize::new(size.width, size.height),
        )
        .map_err(|e| format!("No se pudo crear la vista: {e}"))?;
    let _ = view.set_zoom(account_zoom(app, &account.id));
    #[cfg(target_os = "linux")]
    watch_loading(app, &view, &account.id);
    crate::downloads::vigilar(&view);
    // Sin esto WebKitGTK no expone las APIs de medios —WhatsApp diría que el
    // navegador no admite notas de voz ni cámara— ni nos entrega las
    // notificaciones del service worker.
    crate::permissions::configure(app, &view, &account.id);
    crate::clipboard::configure(&view);

    // El motor entrega el soltado con la ruta del fichero, pero sin construir
    // el `File` que espera la página, así que arrastrar algo a un chat no hacía
    // nada. Aquí se recogen las rutas y se le pasan a la vista (ver `filedrop`).
    let handle = app.clone();
    let etiqueta = view_label(&account.id);
    view.on_webview_event(move |event| {
        let tauri::WebviewEvent::DragDrop(tauri::DragDropEvent::Drop { paths, position }) = event
        else {
            return;
        };
        // La posición viene en píxeles físicos y la página razona en CSS.
        let escala = handle
            .get_window(MAIN_WINDOW)
            .and_then(|w| w.scale_factor().ok())
            .unwrap_or(1.0);
        let x = (position.x / escala).round() as i64;
        let y = (position.y / escala).round() as i64;
        crate::filedrop::soltar(&handle, &etiqueta, paths.clone(), x, y);
    });

    // Arnés de pruebas: soltar de verdad exige una mano en el ratón, así que
    // con `WRUSP_TEST_DROP=/ruta[:/otra]` se simula el soltado en cuanto la
    // vista está en pie. Es justo lo que se rompió en silencio, y así se puede
    // comprobar sin manos. Nunca se compila en release.
    #[cfg(debug_assertions)]
    if let Ok(rutas) = std::env::var("WRUSP_TEST_DROP") {
        let rutas: Vec<std::path::PathBuf> =
            rutas.split(':').map(std::path::PathBuf::from).collect();
        let handle = app.clone();
        let etiqueta = view_label(&account.id);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(4));
            let app = handle.clone();
            let _ = handle.run_on_main_thread(move || {
                crate::filedrop::soltar(&app, &etiqueta, rutas, 100, 100);
            });
        });
    }

    Ok(())
}

/// Sigue la carga de la vista de una cuenta con las señales del motor.
///
/// `load-failed` es la única forma de saber que WhatsApp no ha cargado: el
/// motor enseña entonces su página de error y da la carga por «terminada».
/// Que una navegación se convierta en descarga, o que se cancele, también
/// pasa por esa señal y no es un fallo de la página: solo cuentan los errores
/// de red.
#[cfg(target_os = "linux")]
fn watch_loading(
    app: &AppHandle,
    view: &tauri::Webview<crate::runtime::Runtime>,
    account_id: &str,
) {
    let (app, id) = (app.clone(), account_id.to_string());
    let _ = view.with_webview(move |plataforma| {
        use webkit2gtk::{LoadEvent, NetworkError, WebViewExt};
        let nativa = plataforma.inner();
        let (handle, cuenta) = (app.clone(), id.clone());
        nativa.connect_load_changed(move |_, evento| match evento {
            LoadEvent::Started => set_view_state(&handle, &cuenta, ViewState::Loading, ""),
            LoadEvent::Finished => view_loaded(&handle, &cuenta),
            _ => {}
        });
        nativa.connect_load_failed(move |_, _, _, error| {
            if error
                .kind::<NetworkError>()
                .is_some_and(|tipo| tipo != NetworkError::Cancelled)
            {
                eprintln!("wrusp: una cuenta no ha cargado: {}", error.message());
                set_view_state(&app, &id, ViewState::Error, error.message());
            }
            false // la página de error del motor se enseña igual
        });
    });
}

/// Destino de una descarga: diálogo nativo de «guardar como», partiendo de la
/// carpeta configurada y con el nombre que sugiere la página. `None` = el
/// usuario canceló y la descarga no ocurre. El segundo valor dice si el
/// destino es un fichero vacío que se acaba de crear para reservar el nombre.
///
/// Corre dentro de la señal con la que WebKit espera el destino, en el hilo
/// principal: `run()` abre un bucle GTK anidado, así que la ventana sigue
/// respondiendo mientras el diálogo está abierto.
#[cfg(target_os = "linux")]
fn elegir_destino_descarga(
    webview: &tauri::Webview<crate::runtime::Runtime>,
    dir: &std::path::Path,
    nombre: &str,
) -> Option<(std::path::PathBuf, bool)> {
    use gtk::prelude::{FileChooserExt, NativeDialogExt};

    // Arnés de pruebas: sin nadie delante que pulse botones, la descarga se
    // acepta sola en la carpeta configurada. Con un número de segundos se
    // bombea antes el bucle GTK ese tiempo, que es lo que hace el diálogo
    // mientras espera al usuario: comprueba que WebKit aguanta la espera
    // dentro de su señal. Nunca se compila en release.
    #[cfg(debug_assertions)]
    if let Ok(valor) = std::env::var("WRUSP_TEST_AUTOSAVE") {
        let fin =
            std::time::Instant::now() + std::time::Duration::from_secs(valor.parse().unwrap_or(0));
        while std::time::Instant::now() < fin {
            while gtk::events_pending() {
                gtk::main_iteration_do(false);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        return Some((crate::config::unique_path(dir.join(nombre)), true));
    }

    let Ok(ventana) = webview.window().gtk_window() else {
        // Sin ventana GTK no hay diálogo posible: a la carpeta configurada.
        return Some((crate::config::unique_path(dir.join(nombre)), true));
    };
    let dialogo = gtk::FileChooserNative::new(
        Some("Guardar fichero"),
        Some(&ventana),
        gtk::FileChooserAction::Save,
        Some("Guardar"),
        Some("Cancelar"),
    );
    dialogo.set_modal(true);
    dialogo.set_do_overwrite_confirmation(true);
    let _ = dialogo.set_current_folder(dir);
    dialogo.set_current_name(nombre);
    let respuesta = dialogo.run();
    // Lo que elige el usuario puede ser un fichero suyo que ha aceptado
    // sobrescribir: no es un marcador, y si la descarga falla no se toca.
    (respuesta == gtk::ResponseType::Accept)
        .then(|| dialogo.filename())
        .flatten()
        .map(|ruta| (ruta, false))
}

/// En Windows y macOS se conserva el comportamiento de siempre —a la carpeta
/// configurada, sin preguntar— hasta que esas builds se verifiquen.
#[cfg(not(target_os = "linux"))]
fn elegir_destino_descarga(
    _webview: &tauri::Webview<crate::runtime::Runtime>,
    dir: &std::path::Path,
    nombre: &str,
) -> Option<(std::path::PathBuf, bool)> {
    Some((crate::config::unique_path(dir.join(nombre)), true))
}

/// Destruye la vista de una cuenta (al borrarla).
pub fn close_account_view(app: &AppHandle, account_id: &str) {
    if let Some(view) = app.get_webview(&view_label(account_id)) {
        let _ = view.close();
    }
    set_view_state(app, account_id, ViewState::Closed, "");
}

/// Redibuja la barra lateral en todas las vistas: se llama al añadir, renombrar
/// o borrar cuentas, al cambiar de vista y al cambiar el tema.
pub fn refresh_rails(app: &AppHandle) {
    #[cfg(target_os = "linux")]
    crate::rail_gtk::refrescar(app);
    let Some(window) = app.get_window(MAIN_WINDOW) else {
        return;
    };
    let script = rail_state(app);
    for view in window.webviews() {
        let _ = view.eval(&script);
    }
}

/// El hueco de las vistas, en píxeles lógicos: lo que se le pasa a Tauri al
/// crear cada una.
///
/// En Linux, desde Tauri 2.13 (con `unstable`), las vistas hijas no van en
/// una caja que les reparta el espacio, sino en un `GtkFixed` de Tauri que les
/// da **exactamente** el tamaño pedido y recorta lo que sobre. Hasta la 0.4.26
/// pedir el tamaño interior de la ventana no hacía daño, porque la caja lo
/// ignoraba; con el contenedor nuevo, en la 0.4.27 la página se creía de
/// 1920 × 1080 en un hueco de 1860 × 1052 —le faltaban la barra lateral y la
/// barra de título— y se salía por la derecha y por abajo, con la caja de
/// escribir fuera de la ventana.
///
/// Con reajuste automático, Tauri guarda la proporción entre el tamaño pedido
/// y el hueco, y la mantiene cada vez que GTK reparte el espacio: por eso el
/// tamaño pedido tiene que ser **el hueco**, para que la proporción sea 1. El
/// hueco es lo que GTK le ha dado al contenedor; antes de repartir nada, el
/// tamaño interior de la ventana, que es lo mismo que supone Tauri.
fn views_room(window: &tauri::Window<crate::runtime::Runtime>) -> tauri::Result<LogicalSize<f64>> {
    #[cfg(target_os = "linux")]
    if gtk::is_initialized_main_thread() {
        use gtk::prelude::*;
        if let Ok(vbox) = window.default_vbox() {
            let hueco = vbox
                .children()
                .iter()
                .find(|hijo| hijo.is::<gtk::Fixed>())
                .map(|contenedor| contenedor.allocation())
                .filter(|a| a.width() > 1 && a.height() > 1);
            if let Some(a) = hueco {
                return Ok(LogicalSize::new(a.width() as f64, a.height() as f64));
            }
        }
    }
    let scale = window.scale_factor()?;
    Ok(window.inner_size()?.to_logical::<f64>(scale))
}

/// Ajusta el tamaño de las vistas al de la ventana.
///
/// En Windows y macOS los webviews hijos tienen dimensiones propias que hay
/// que refrescar al redimensionar. En Linux no se toca: las vistas siguen
/// solas a su hueco (`views_room`), y fijarles aquí el tamaño interior de la
/// ventana —que cuenta la barra de título y no descuenta la barra lateral—
/// les cambiaría la proporción y volverían a salirse.
pub fn sync_bounds(app: &AppHandle) {
    if cfg!(target_os = "linux") {
        return;
    }
    let Some(window) = app.get_window(MAIN_WINDOW) else {
        return;
    };
    let Ok(scale) = window.scale_factor() else {
        return;
    };
    let Ok(size) = window.inner_size() else {
        return;
    };
    let size = size.to_logical::<f64>(scale);
    for view in window.webviews() {
        let _ = view.set_position(LogicalPosition::new(0.0, 0.0));
        let _ = view.set_size(LogicalSize::new(size.width, size.height));
    }
}

#[cfg(test)]
mod tests {
    use super::{
        account_navigation_allowed, accounts_to_open_at_start, notification_is_redundant,
        notification_text, prune_unread, sum_unread, unread_count_from_title,
        unread_order_authorized, unread_texts,
    };
    use crate::config::{Account, NotificationDetail};

    #[test]
    fn al_borrar_una_cuenta_sus_no_leidos_dejan_de_contar() {
        // A=3 y B=2: cinco en total.
        let mut cuentas = vec![Account::new("a", "Personal"), Account::new("b", "Trabajo")];
        let mut no_leidos = std::collections::HashMap::new();
        no_leidos.insert("a".to_string(), 3);
        no_leidos.insert("b".to_string(), 2);
        let (titulo, bandeja) = unread_texts(&cuentas, &no_leidos);
        assert_eq!(titulo, "(5) Wrusp");
        assert_eq!(bandeja, "Wrusp — Personal: 3 · Trabajo: 2");

        // Renombrar A: el desglose lleva el nombre nuevo sin esperar a nadie.
        cuentas[0].name = "Casa".into();
        assert_eq!(
            unread_texts(&cuentas, &no_leidos).1,
            "Wrusp — Casa: 3 · Trabajo: 2"
        );

        // Borrar A: de cinco a dos, y su contador sale del mapa.
        cuentas.remove(0);
        prune_unread(&cuentas, &mut no_leidos);
        assert_eq!(no_leidos.len(), 1);
        assert_eq!(unread_texts(&cuentas, &no_leidos).0, "(2) Wrusp");

        // Borrar B: cero, y el título vuelve a ser el nombre a secas.
        cuentas.clear();
        prune_unread(&cuentas, &mut no_leidos);
        assert!(no_leidos.is_empty());
        let (titulo, bandeja) = unread_texts(&cuentas, &no_leidos);
        assert_eq!(titulo, "Wrusp");
        assert_eq!(bandeja, "Wrusp — sin mensajes nuevos");
    }

    #[test]
    fn el_aviso_mas_privado_no_dice_ni_quien_ni_a_que_cuenta() {
        let aviso =
            |detalle, cuenta| notification_text(detalle, "Ana", "¿Quedamos a las 8?", cuenta);
        assert_eq!(
            aviso(NotificationDetail::All, Some("Trabajo")),
            (
                "Ana · Trabajo".to_string(),
                "¿Quedamos a las 8?".to_string()
            )
        );
        assert_eq!(
            aviso(NotificationDetail::All, None),
            ("Ana".to_string(), "¿Quedamos a las 8?".to_string())
        );
        assert_eq!(
            aviso(NotificationDetail::HideMessage, Some("Trabajo")),
            ("Ana · Trabajo".to_string(), "Nuevo mensaje".to_string())
        );
        for cuenta in [Some("Trabajo"), None] {
            let (titulo, cuerpo) = aviso(NotificationDetail::AppOnly, cuenta);
            assert_eq!(
                (titulo.as_str(), cuerpo.as_str()),
                ("Wrusp", "Nuevo mensaje")
            );
        }
    }

    #[test]
    fn al_iniciar_solo_se_conectan_las_cuentas_marcadas() {
        let mut cuentas = vec![
            Account::new("a", "Personal"),
            Account::new("b", "Trabajo"),
            Account::new("c", "Familia"),
        ];
        // Por defecto, como siempre: solo la primera, que no va en esta lista.
        assert!(accounts_to_open_at_start(&cuentas).is_empty());
        // La marca de la primera no la duplica; la de la tercera la añade.
        cuentas[0].open_at_start = true;
        cuentas[2].open_at_start = true;
        assert_eq!(accounts_to_open_at_start(&cuentas), ["c".to_string()]);
    }

    #[test]
    fn el_total_de_no_leidos_no_desborda() {
        let cuenta = |id: &str| Account::new(id, id);
        let cuentas = [cuenta("a"), cuenta("b"), cuenta("c")];
        let mut no_leidos = std::collections::HashMap::new();
        no_leidos.insert("a".to_string(), 3);
        no_leidos.insert("b".to_string(), 4);
        assert_eq!(sum_unread(&cuentas, &no_leidos), 7, "la que falta cuenta 0");
        no_leidos.insert("c".to_string(), u32::MAX);
        assert_eq!(sum_unread(&cuentas, &no_leidos), u32::MAX);
    }

    #[test]
    fn una_vista_solo_actualiza_su_propio_contador() {
        assert!(unread_order_authorized("account-personal", "personal"));

        assert!(!unread_order_authorized("account-trabajo", "personal"));
        assert!(!unread_order_authorized("settings", "personal"));
        assert!(!unread_order_authorized("personal", "personal")); // sin prefijo
    }

    #[test]
    fn notifications_are_only_redundant_for_the_focused_account() {
        assert!(notification_is_redundant(true, "personal", "personal"));
        assert!(!notification_is_redundant(false, "personal", "personal"));
        assert!(!notification_is_redundant(true, "personal", "trabajo"));
    }

    #[test]
    fn account_views_only_accept_whatsapp_origins() {
        let whatsapp = "https://web.whatsapp.com/".parse().unwrap();
        // Infraestructura que la propia página carga en iframes.
        let pdf = "https://webtp.whatsapp.net/pdf-viewer/?locale=es_ES"
            .parse()
            .unwrap();
        let flows = "https://flows.whatsapp.net/flows/cache_management/"
            .parse()
            .unwrap();

        let subdomain = "https://assets.web.whatsapp.com/".parse().unwrap();
        let lookalike = "https://web.whatsapp.com.example.org/".parse().unwrap();
        // No basta con que el dominio termine parecido.
        let net_lookalike = "https://malo.whatsapp.net.example.org/".parse().unwrap();
        // La web pública no es la aplicación: sus enlaces se abren fuera.
        let publica = "https://www.whatsapp.com/".parse().unwrap();
        let insecure = "http://web.whatsapp.com/".parse().unwrap();
        let custom_port = "https://web.whatsapp.com:444/".parse().unwrap();

        assert!(account_navigation_allowed(&whatsapp));
        assert!(account_navigation_allowed(&pdf));
        assert!(account_navigation_allowed(&flows));

        assert!(!account_navigation_allowed(&subdomain));
        assert!(!account_navigation_allowed(&lookalike));
        assert!(!account_navigation_allowed(&net_lookalike));
        assert!(!account_navigation_allowed(&publica));
        assert!(!account_navigation_allowed(&insecure));
        assert!(!account_navigation_allowed(&custom_port));
    }

    #[test]
    fn blob_downloads_only_from_the_page_itself() {
        // Así entrega WhatsApp los ficheros de un chat: navegación a un blob
        // creado por la propia página, que WebKit convierte en descarga.
        let propio = "blob:https://web.whatsapp.com/3f0a2b9c".parse().unwrap();

        let ajeno = "blob:https://ejemplo.org/3f0a2b9c".parse().unwrap();
        let publico = "blob:https://www.whatsapp.com/3f0a2b9c".parse().unwrap();
        let anidado = "blob:blob:https://web.whatsapp.com/x".parse().unwrap();
        let ilegible = "blob:no-es-una-url".parse().unwrap();

        assert!(account_navigation_allowed(&propio));

        assert!(!account_navigation_allowed(&ajeno));
        assert!(!account_navigation_allowed(&publico));
        assert!(!account_navigation_allowed(&anidado));
        assert!(!account_navigation_allowed(&ilegible));
    }

    #[test]
    fn unread_count_only_comes_from_the_title_prefix() {
        assert_eq!(unread_count_from_title("(12) WhatsApp"), 12);
        assert_eq!(unread_count_from_title("WhatsApp (12)"), 0);
        assert_eq!(unread_count_from_title("(no) WhatsApp"), 0);
        assert_eq!(unread_count_from_title("WhatsApp"), 0);
    }
}
