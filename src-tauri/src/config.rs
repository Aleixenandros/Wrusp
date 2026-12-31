//! Modelo de configuración y persistencia en JSON.
//!
//! Todos los datos viven bajo `~/.local/share/wrusp/`: la configuración en
//! `config.json` y los perfiles de webview (sesión de WhatsApp de cada cuenta)
//! en `profiles/<id>/`.

use crate::runtime::AppHandle;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::Manager;

fn default_zoom() -> f64 {
    1.0
}

/// Categorías que se pueden autorizar por separado en cada cuenta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Image,
    Video,
    Audio,
    Document,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub name: String,
    /// Factor de zoom de la vista, recordado por cuenta.
    #[serde(default = "default_zoom")]
    pub zoom: f64,
    /// Color de acento personalizado para la barra lateral (ej. "#1fa855").
    #[serde(default)]
    pub color: Option<String>,
    /// ¿Notificaciones silenciadas para esta cuenta?
    #[serde(default)]
    pub muted: bool,
    /// Conectar esta cuenta al iniciar Wrusp, además de la primera (F01). La
    /// primera se abre siempre: es la que se ve al arrancar.
    #[serde(default)]
    pub open_at_start: bool,
    /// Permiso local explícito. No viaja en las copias de preferencias.
    #[serde(default)]
    pub ai_read: bool,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub ai_media: BTreeSet<MediaKind>,
    /// Bajar de WhatsApp un adjunto que se pida y no esté cargado. Solo de los
    /// tipos de `ai_media`. Exige además `ai_read`.
    #[serde(default)]
    pub ai_download: bool,
    /// Enviar mensajes en nombre del usuario. Exige además `ai_read`.
    #[serde(default)]
    pub ai_send: bool,
}

impl Account {
    /// Una cuenta recién creada, con los valores de fábrica.
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            zoom: default_zoom(),
            color: None,
            muted: false,
            open_at_start: false,
            ai_read: false,
            ai_media: BTreeSet::new(),
            ai_download: false,
            ai_send: false,
        }
    }
}

/// Cuánto enseña un aviso de escritorio (F02).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NotificationDetail {
    /// Remitente, cuenta y mensaje.
    #[default]
    All,
    /// Remitente y cuenta, con «Nuevo mensaje» en lugar del texto.
    HideMessage,
    /// Solo «Wrusp · Nuevo mensaje»: ni remitente ni cuenta.
    AppOnly,
}

/// Una franja de silencio (F02): en esos días y horas no se avisa.
///
/// Las horas son minutos desde medianoche en hora local. Si `end` no es mayor
/// que `start`, la franja cruza la medianoche y termina al día siguiente;
/// `days` dice en qué días **empieza**.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuietRule {
    /// 0 = lunes … 6 = domingo.
    pub days: Vec<u8>,
    pub start: u16,
    pub end: u16,
    /// Cuentas a las que se aplica; vacío = todas.
    #[serde(default)]
    pub accounts: Vec<String>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

/// Icono por defecto de la aplicación (decisión del usuario: el naranja).
pub const DEFAULT_ICON: &str = "whatsapp-logo-2449-orange";

fn default_icon() -> String {
    DEFAULT_ICON.to_string()
}

#[derive(Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub ai_cli: bool,
    #[serde(default)]
    pub ai_mcp: bool,
    #[serde(default)]
    pub accounts: Vec<Account>,
    #[serde(default)]
    pub theme: ThemeMode,
    /// Nombre (sin extensión) del icono elegido dentro de `appicons/`.
    #[serde(default = "default_icon")]
    pub icon: String,
    /// Carpeta de descargas. Vacío = la del sistema (XDG_DOWNLOAD_DIR).
    #[serde(default)]
    pub download_dir: String,
    /// Carpeta de temporales. Vacío = la del sistema (TMPDIR, normalmente /tmp).
    #[serde(default)]
    pub temp_dir: String,
    /// Carpeta de registros. Vacío = XDG state (~/.local/state/wrusp/logs).
    #[serde(default)]
    pub log_dir: String,
    /// Al cerrar la ventana, ¿seguir vivo en la bandeja? Si es `false`, cerrar
    /// termina la aplicación.
    #[serde(default = "default_true")]
    pub close_to_tray: bool,
    /// Avisar con una notificación del escritorio al llegar un mensaje.
    #[serde(default = "default_true")]
    pub notifications: bool,
    /// Ocultar contenido del mensaje en notificaciones para mayor privacidad.
    /// Desde la 0.4.27 manda `notification_detail`; este campo se sigue
    /// escribiendo (`true` si se oculta algo) para que una versión anterior
    /// que lea el mismo fichero no enseñe lo que el usuario pidió ocultar.
    #[serde(default)]
    pub notification_privacy: bool,
    /// Cuánto enseñan los avisos (F02). Ausente en los ficheros anteriores a
    /// la 0.4.27: entonces se deduce de `notification_privacy`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notification_detail: Option<NotificationDetail>,
    /// Franjas de silencio por días y cuenta (F02).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quiet_hours: Vec<QuietRule>,
    /// Perfiles de cuentas borradas que aún no se han podido eliminar del
    /// disco (A11): se reintenta al arrancar y desde Ajustes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending_profile_cleanups: Vec<String>,
    /// Iniciar automáticamente al encender el equipo.
    #[serde(default)]
    pub autostart: bool,
    /// Diagnóstico: guardar en la carpeta de registros los vídeos que no se
    /// reproducen (hasta cinco por sesión), para poder analizarlos.
    #[serde(default)]
    pub save_failed_media: bool,
    /// Dónde y cómo estaba la ventana la última vez.
    #[serde(default)]
    pub window: WindowGeometry,
    /// Corrector ortográfico en la caja de escribir de WhatsApp.
    #[serde(default = "default_true")]
    pub spell_check: bool,
}

/// Posición, tamaño y estado de la ventana principal, para devolverla donde
/// estaba en el arranque siguiente.
///
/// Todo en píxeles **físicos**: son los que hablan los monitores. En logicos
/// no se puede: cada pantalla tiene su factor de escala y la misma coordenada
/// significa sitios distintos según dónde caiga.
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub struct WindowGeometry {
    /// Posición exterior (la que fija el gestor de ventanas).
    #[serde(default)]
    pub x: Option<i32>,
    #[serde(default)]
    pub y: Option<i32>,
    /// Tamaño interior, que es el que se restaura.
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    /// Maximizada. Se guarda aparte del tamaño: al maximizar **no** se pisa el
    /// tamaño anterior, o al restaurar la ventana volvería del tamaño de la
    /// pantalla entera y el usuario perdería el suyo.
    #[serde(default)]
    pub maximized: bool,
    /// Lo que el motor añade por su cuenta al tamaño que se le pide: la
    /// sombra de la decoración y la barra de título.
    ///
    /// Medido en este equipo (GNOME sobre Wayland, escala 1): pedir 900×600
    /// devuelve 1070×808, o sea 170 y 208 de más. Sin esto, guardar lo que
    /// informa el motor y volver a pedirlo **hace crecer la ventana en cada
    /// arranque**, que es el fallo clásico de recordar la geometría. Se
    /// aprende sola en cada sesión: depende del tema del escritorio, no de
    /// Wrusp, y puede cambiar sin que cambie nada aquí.
    #[serde(default)]
    pub deco_w: u32,
    #[serde(default)]
    pub deco_h: u32,
}

/// Rectángulo en píxeles físicos: `(x, y, ancho, alto)`.
pub type Rect = (i32, i32, u32, u32);

/// Lo que se solapan dos rectángulos, como `(ancho, alto)` en píxeles.
///
/// Las dos medidas por separado, no el área: una franja de 50 px de ancho por
/// 720 de alto da un área enorme y no deja nada que agarrar con el ratón.
fn overlap(a: Rect, b: Rect) -> (i32, i32) {
    let ancho = (a.0 + a.2 as i32).min(b.0 + b.2 as i32) - a.0.max(b.0);
    let alto = (a.1 + a.3 as i32).min(b.1 + b.3 as i32) - a.1.max(b.1);
    (ancho.max(0), alto.max(0))
}

/// Ancho y alto mínimos que tienen que quedar dentro de una pantalla para dar
/// la posición por buena: un trozo agarrable con el ratón.
const MIN_VISIBLE: (u32, u32) = (200, 80);

/// ¿Se vería la ventana donde se guardó?
///
/// Si se desconecta la pantalla en la que estaba, sus coordenadas quedan
/// apuntando a un sitio que ya no existe y la ventana nace fuera de la vista,
/// sin forma de alcanzarla con el ratón. Cuando eso pasa se conserva el
/// tamaño y se deja que el sistema decida dónde ponerla.
pub fn geometry_on_screen(ventana: Rect, monitores: &[Rect]) -> bool {
    monitores.iter().any(|m| {
        let (ancho, alto) = overlap(ventana, *m);
        ancho >= MIN_VISIBLE.0 as i32 && alto >= MIN_VISIBLE.1 as i32
    })
}

fn default_true() -> bool {
    true
}

/// Los valores de una instalación nueva.
///
/// A mano, y no derivado: derivarlo daba `false` en todo y `""` en el icono,
/// que **no** es lo que dicen los `#[serde(default = …)]` de arriba. Se
/// notaba solo donde no hay `config.json` que leer —una instalación recién
/// hecha, o una a la que se le apartó el fichero por ilegible—: arrancaba sin
/// notificaciones, sin icono elegido y cerrando la ventana en vez de irse a
/// la bandeja, que es justo lo contrario de lo documentado. La prueba de
/// abajo compara los dos caminos para que no puedan volver a separarse.
impl Default for AppConfig {
    fn default() -> Self {
        Self {
            accounts: Vec::new(),
            ai_cli: false,
            ai_mcp: false,
            theme: ThemeMode::default(),
            icon: default_icon(),
            download_dir: String::new(),
            temp_dir: String::new(),
            log_dir: String::new(),
            close_to_tray: default_true(),
            notifications: default_true(),
            notification_privacy: false,
            notification_detail: None,
            quiet_hours: Vec::new(),
            pending_profile_cleanups: Vec::new(),
            autostart: false,
            save_failed_media: false,
            window: WindowGeometry::default(),
            spell_check: default_true(),
        }
    }
}

impl AppConfig {
    /// Cuánto enseñan los avisos, venga del campo nuevo o del interruptor de
    /// las versiones anteriores.
    pub fn detail(&self) -> NotificationDetail {
        self.notification_detail
            .unwrap_or(if self.notification_privacy {
                NotificationDetail::HideMessage
            } else {
                NotificationDetail::All
            })
    }

    /// Fija el nivel y mantiene en paso el interruptor antiguo.
    pub fn set_detail(&mut self, detail: NotificationDetail) {
        self.notification_detail = Some(detail);
        self.notification_privacy = detail != NotificationDetail::All;
    }
}

/// Carpetas efectivas mostradas en ajustes: el valor configurado y el que se
/// usa de verdad cuando ese valor está vacío.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Folders {
    pub download_dir: String,
    pub download_default: String,
    pub temp_dir: String,
    pub temp_default: String,
    /// La que usa esta ejecución: los temporales y los registros se fijan al
    /// arrancar, así que un cambio queda pendiente hasta reiniciar (A15).
    pub temp_active: String,
    pub log_dir: String,
    pub log_default: String,
    pub log_active: String,
}

/// La carpeta de temporales del sistema, tal como estaba antes de que
/// `apply_temp_dir_env` pusiera la configurada en `TMPDIR`.
static SYSTEM_TMP: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

fn system_temp_dir() -> PathBuf {
    SYSTEM_TMP.get().cloned().unwrap_or_else(std::env::temp_dir)
}

fn system_download_dir() -> PathBuf {
    // La carpeta traducida del escritorio sale de `user-dirs.dirs`, que es lo
    // que lee `xdg-user-dir`. Lanzar ese programa costaba un proceso por
    // descarga en el hilo de GTK (ADR-048); `dirs` lee el mismo fichero.
    dirs::download_dir()
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Downloads")))
        .unwrap_or_else(std::env::temp_dir)
}

/// Carpeta de descargas efectiva (configurada o la del sistema).
pub fn download_dir(app: &AppHandle) -> PathBuf {
    let configured = app
        .state::<ConfigState>()
        .0
        .lock()
        .unwrap()
        .download_dir
        .clone();
    if configured.is_empty() {
        system_download_dir()
    } else {
        PathBuf::from(configured)
    }
}

/// Exporta `TMPDIR` con la carpeta de temporales configurada.
///
/// Se llama antes de construir la app: WebKit lee `TMPDIR` al lanzar sus
/// procesos auxiliares, así que cambiarlo después no tendría efecto. Por eso
/// lee el JSON directamente en vez de usar el estado de Tauri, que aún no
/// existe.
/// Variables de entorno que Wrusp fija para los procesos del motor (ver
/// `main.rs` y `logs::init`). Los procesos web las heredan, que es para lo que
/// están; los programas que se abren desde la aplicación no deben: el
/// navegador o el gestor de ficheros, si no estaban abiertos ya, arrancarían
/// con los ajustes de GStreamer y de `malloc` pensados para WebKit (ADR-047).
static VARIABLES_DEL_MOTOR: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

/// Fija una variable para los procesos del motor, salvo que el usuario traiga
/// la suya, y la anota para no pasársela a nadie más.
pub fn fijar_para_el_motor(variable: &'static str, valor: &str) {
    if std::env::var_os(variable).is_some() {
        return;
    }
    std::env::set_var(variable, valor);
    VARIABLES_DEL_MOTOR.lock().unwrap().push(variable);
}

/// El abridor del escritorio (`xdg-open`), sin las variables del motor.
fn abridor() -> std::process::Command {
    comando_del_escritorio(ABRIDOR)
}

fn comando_del_escritorio(programa: &str) -> std::process::Command {
    let mut orden = std::process::Command::new(programa);
    for variable in VARIABLES_DEL_MOTOR.lock().unwrap().iter() {
        orden.env_remove(variable);
    }
    #[cfg(target_os = "linux")]
    crate::mpris::restaurar_bus(&mut orden);
    orden
}

pub fn apply_temp_dir_env() {
    let _ = SYSTEM_TMP.set(std::env::temp_dir());
    let Some(cfg) = load_from_disk() else {
        return;
    };
    if cfg.temp_dir.is_empty() {
        return;
    }
    if fs::create_dir_all(&cfg.temp_dir).is_ok() {
        std::env::set_var("TMPDIR", &cfg.temp_dir);
    }
}

/// Configuración leída directamente del disco, para lo que corre antes de que
/// exista la aplicación de Tauri (temporales, registros).
pub fn load_from_disk() -> Option<AppConfig> {
    let raw = fs::read_to_string(data_config_file()?).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Identificador del bundle. Tauri nombra con él los directorios de datos y de
/// configuración, así que **debe coincidir con `identifier` de
/// tauri.conf.json**; `debug_assert_identifier` lo comprueba al arrancar.
pub const APP_IDENTIFIER: &str = "wrusp";

/// Raíz de los perfiles de webview, uno por cuenta. Se resuelve sin pasar por
/// Tauri para poder usarla antes de que exista la aplicación.
pub fn profiles_root_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join(APP_IDENTIFIER)
        .join("profiles")
}

/// Aborta en depuración si el identificador de arriba se desincroniza del real.
/// Sin esto, `apply_temp_dir_env` leería un fichero que no existe y la carpeta
/// de temporales se ignoraría en silencio (ya pasó una vez).
pub fn debug_assert_identifier(app: &AppHandle) {
    debug_assert_eq!(
        app.config().identifier,
        APP_IDENTIFIER,
        "APP_IDENTIFIER no coincide con tauri.conf.json"
    );
    let _ = app;
}

/// Ruta del config.json sin pasar por Tauri (ver `apply_temp_dir_env`).
fn data_config_file() -> Option<PathBuf> {
    dirs::data_dir().map(|base| base.join(APP_IDENTIFIER).join("config.json"))
}

#[tauri::command]
pub fn get_folders(state: tauri::State<'_, ConfigState>) -> Folders {
    let cfg = state.0.lock().unwrap();
    Folders {
        download_dir: cfg.download_dir.clone(),
        download_default: system_download_dir().display().to_string(),
        temp_dir: cfg.temp_dir.clone(),
        temp_default: system_temp_dir().display().to_string(),
        temp_active: std::env::temp_dir().display().to_string(),
        log_dir: cfg.log_dir.clone(),
        log_default: crate::logs::default_dir().display().to_string(),
        log_active: crate::logs::active_dir().display().to_string(),
    }
}

/// Valida que la ruta sea utilizable como destino: absoluta y escribible.
///
/// La sonda de escritura lleva un nombre que nadie más puede tener —proceso,
/// reloj y un contador— y se crea en exclusiva (`create_new`): hasta la
/// 0.4.26 se llamaba siempre `.wrusp-write-test`, se escribía con `fs::write`
/// y se borraba después, así que un fichero del usuario con ese nombre
/// desaparecía al validar la carpeta (A02). Solo se borra la sonda que esta
/// llamada ha creado.
fn validate_dir(path: &str) -> Result<(), String> {
    static SONDA: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    if path.is_empty() {
        return Ok(()); // vacío = usar la del sistema
    }
    let p = PathBuf::from(path);
    if !p.is_absolute() {
        return Err("La ruta debe ser absoluta".into());
    }
    fs::create_dir_all(&p).map_err(|e| format!("No se pudo crear la carpeta: {e}"))?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let mut ultimo = None;
    for _ in 0..8 {
        let n = SONDA.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let probe = p.join(format!(
            ".wrusp-sonda-{}-{nanos}-{n}.tmp",
            std::process::id()
        ));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)
        {
            Ok(_) => {
                let _ = fs::remove_file(&probe);
                return Ok(());
            }
            // Ese nombre ya existe y no es nuestro: no se toca, se prueba otro.
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => ultimo = Some(e),
            Err(e) => return Err(format!("La carpeta no es escribible: {e}")),
        }
    }
    Err(format!(
        "La carpeta no es escribible: {}",
        ultimo.map(|e| e.to_string()).unwrap_or_default()
    ))
}

#[tauri::command]
pub fn set_download_dir(app: AppHandle, path: String) -> Result<(), String> {
    validate_dir(&path)?;
    mutate(&app, |cfg| {
        cfg.download_dir = path;
        Ok(())
    })
}

#[tauri::command]
pub fn set_temp_dir(app: AppHandle, path: String) -> Result<(), String> {
    validate_dir(&path)?;
    mutate(&app, |cfg| {
        cfg.temp_dir = path;
        Ok(())
    })
}

#[tauri::command]
pub fn set_log_dir(app: AppHandle, path: String) -> Result<(), String> {
    validate_dir(&path)?;
    mutate(&app, |cfg| {
        cfg.log_dir = path;
        Ok(())
    })
}

/// Abre la carpeta de registros en el gestor de ficheros.
#[tauri::command]
pub fn open_log_dir() -> Result<(), String> {
    // La carpeta en la que se está escribiendo ahora, no la que se acabe de
    // elegir en ajustes: esa no se usa hasta reiniciar (A15).
    open_folder(&crate::logs::active_dir())
}

/// Abre una carpeta en el gestor de ficheros, creándola si hace falta.
pub fn open_folder(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("No se pudo crear la carpeta: {e}"))?;
    abridor()
        .arg(dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("No se pudo abrir la carpeta: {e}"))
}

/// Interruptores simples de la página de ajustes.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Toggles {
    pub close_to_tray: bool,
    pub notifications: bool,
    pub autostart: bool,
    /// ¿Sabe Wrusp arrancar con el equipo en este sistema? Donde no, la
    /// página esconde el interruptor en vez de enseñar uno que no hace nada.
    pub autostart_supported: bool,
    pub save_failed_media: bool,
    pub spell_check: bool,
}

#[tauri::command]
pub fn get_toggles(state: tauri::State<'_, ConfigState>) -> Toggles {
    let cfg = state.0.lock().unwrap();
    Toggles {
        close_to_tray: cfg.close_to_tray,
        notifications: cfg.notifications,
        // Lo que hay de verdad en el escritorio, no lo que se guardó: si
        // alguien borró el fichero a mano, o no se pudo escribir, el
        // interruptor lo dice (A16).
        autostart: autostart_actual().unwrap_or(cfg.autostart),
        autostart_supported: autostart_actual().is_some(),
        save_failed_media: cfg.save_failed_media,
        spell_check: cfg.spell_check,
    }
}

#[cfg(target_os = "linux")]
fn autostart_desktop_file() -> Option<PathBuf> {
    dirs::config_dir().map(|base| base.join("autostart").join("wrusp.desktop"))
}

/// ¿Está puesto el autoarranque en el escritorio? `None` donde no se sabe
/// poner.
#[cfg(target_os = "linux")]
fn autostart_actual() -> Option<bool> {
    autostart_desktop_file().map(|ruta| ruta.is_file())
}

#[cfg(not(target_os = "linux"))]
fn autostart_actual() -> Option<bool> {
    None
}

/// La orden con la que el escritorio debe lanzar Wrusp al iniciar sesión.
///
/// El ejecutable en marcha no siempre vale: dentro de un AppImage es una ruta
/// de un montaje temporal que no existirá en el arranque siguiente, y en
/// Flatpak, una ruta de dentro del sandbox. Ambos dicen cómo se les lanza.
#[cfg(target_os = "linux")]
fn autostart_exec(appimage: Option<&str>, flatpak_id: Option<&str>, exe: Option<&Path>) -> String {
    let entre_comillas = |ruta: &str| {
        // Las reglas de `Exec=` de la especificación de entradas de escritorio.
        let mut salida = String::from("\"");
        for c in ruta.chars() {
            if matches!(c, '"' | '`' | '$' | '\\') {
                salida.push('\\');
            }
            salida.push(c);
        }
        salida.push('"');
        salida
    };
    if let Some(id) = flatpak_id.filter(|id| !id.is_empty()) {
        return format!("flatpak run {id} --hidden");
    }
    if let Some(ruta) = appimage.filter(|ruta| !ruta.is_empty()) {
        return format!("{} --hidden", entre_comillas(ruta));
    }
    match exe {
        Some(ruta) => format!("{} --hidden", entre_comillas(&ruta.display().to_string())),
        None => "wrusp --hidden".to_string(),
    }
}

/// Escribe o quita la entrada de autoarranque en `ruta`, y dice si lo logró.
#[cfg(target_os = "linux")]
fn write_autostart(ruta: &Path, enabled: bool, exec: &str) -> Result<(), String> {
    if !enabled {
        return match fs::remove_file(ruta) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("No se pudo quitar el inicio automático: {e}")),
        };
    }
    if let Some(parent) = ruta.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("No se pudo crear la carpeta de inicio automático: {e}"))?;
    }
    let desktop = format!(
        "[Desktop Entry]\nType=Application\nName=Wrusp\nComment=Cliente no oficial de WhatsApp\nExec={exec}\nIcon=wrusp\nTerminal=false\nCategories=Network;InstantMessaging;\n"
    );
    fs::write(ruta, desktop).map_err(|e| format!("No se pudo activar el inicio automático: {e}"))
}

/// Pone o quita el arranque con el equipo. Hasta la 0.4.26 los fallos se
/// tragaban: con la ruta ocupada o sin permiso, el interruptor quedaba
/// encendido y Wrusp no arrancaba (A16).
#[cfg(target_os = "linux")]
pub fn set_autostart_enabled(enabled: bool) -> Result<(), String> {
    let ruta = autostart_desktop_file()
        .ok_or_else(|| "No se encontró la carpeta de configuración del escritorio".to_string())?;
    let exec = autostart_exec(
        std::env::var("APPIMAGE").ok().as_deref(),
        std::env::var("FLATPAK_ID").ok().as_deref(),
        std::env::current_exe().ok().as_deref(),
    );
    write_autostart(&ruta, enabled, &exec)
}

#[cfg(not(target_os = "linux"))]
pub fn set_autostart_enabled(_enabled: bool) -> Result<(), String> {
    Err("El inicio automático no está disponible en este sistema".into())
}

#[tauri::command]
pub fn set_toggle(app: AppHandle, name: String, enabled: bool) -> Result<(), String> {
    let anterior = mutate(&app, |cfg| {
        let campo = match name.as_str() {
            "closeToTray" => &mut cfg.close_to_tray,
            "notifications" => &mut cfg.notifications,
            "autostart" => &mut cfg.autostart,
            "saveFailedMedia" => &mut cfg.save_failed_media,
            "spellCheck" => &mut cfg.spell_check,
            other => return Err(format!("Ajuste desconocido: {other}")),
        };
        Ok(std::mem::replace(campo, enabled))
    })?;
    // El fichero de autoarranque se toca solo cuando el ajuste ya quedó
    // persistido; si el guardado falla, escritorio y configuración no
    // divergen. Y si lo que falla es el fichero, el ajuste vuelve a como
    // estaba y el error llega a la página.
    if name == "autostart" {
        if let Err(err) = set_autostart_enabled(enabled) {
            let _ = mutate(&app, |cfg| {
                cfg.autostart = anterior;
                Ok(())
            });
            return Err(err);
        }
    }
    Ok(())
}

/// Lo que se sabe de un decodificador. «No comprobado» no es «no está»: sin
/// `gst-inspect-1.0` en el sistema no hay forma de mirar, y decir «no
/// detectado» mandaba a instalar códecs que ya estaban (A14).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Presence {
    Ok,
    Missing,
    Unchecked,
}

/// Diagnóstico del sistema y estado de los componentes.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemDiagnostics {
    pub webkit_version: String,
    pub h264: Presence,
    /// Nombre del decodificador de H.264 encontrado; vacío si no hay.
    pub h264_decoder_name: String,
    pub aac: Presence,
    /// Nombre del decodificador de AAC encontrado; vacío si no hay.
    pub aac_decoder_name: String,
    pub gstreamer_cache_size: u64,
    pub profiles_size: u64,
    pub log_size: u64,
    pub os_info: String,
}

fn dir_size(path: &std::path::Path) -> u64 {
    let mut total = 0;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    total += meta.len();
                } else if meta.is_dir() {
                    total += dir_size(&entry.path());
                }
            }
        }
    }
    total
}

#[tauri::command]
pub async fn get_diagnostics() -> Result<SystemDiagnostics, String> {
    Ok(collect_diagnostics())
}

/// Pregunta a `gst-inspect-1.0` por un elemento.
fn gst_inspect(elemento: &str) -> Presence {
    match std::process::Command::new("gst-inspect-1.0")
        .arg(elemento)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
    {
        Ok(estado) if estado.success() => Presence::Ok,
        Ok(_) => Presence::Missing,
        // No se pudo ni lanzar: no está instalado, y no se sabe nada.
        Err(_) => Presence::Unchecked,
    }
}

/// Decodificadores de H.264, del mejor al peor, y de AAC.
const H264_DECODERS: [(&str, &str); 2] = [
    ("avdec_h264", "avdec_h264 (FFmpeg / libavcodec)"),
    ("openh264dec", "openh264dec (Baseline)"),
];
const AAC_DECODERS: [(&str, &str); 3] = [
    ("avdec_aac", "avdec_aac (FFmpeg / libavcodec)"),
    ("fdkaacdec", "fdkaacdec (Fraunhofer FDK)"),
    ("faad", "faad (FAAD2)"),
];

/// El primero de `candidatos` que esté. Con el inspector como parámetro para
/// poder probar los tres desenlaces sin depender de lo instalado.
fn find_decoder(
    candidatos: &[(&str, &str)],
    inspect: &dyn Fn(&str) -> Presence,
) -> (Presence, String) {
    for (elemento, nombre) in candidatos {
        match inspect(elemento) {
            Presence::Ok => return (Presence::Ok, (*nombre).to_string()),
            Presence::Unchecked => return (Presence::Unchecked, String::new()),
            Presence::Missing => {}
        }
    }
    (Presence::Missing, String::new())
}

/// Lanza `gst-inspect-1.0` varias veces y recorre la carpeta de perfiles: por
/// eso los comandos que la usan son asíncronos y no la llaman con el cerrojo
/// de la configuración cogido (ADR-028, ADR-048).
fn collect_diagnostics() -> SystemDiagnostics {
    let (h264, h264_decoder_name) = find_decoder(&H264_DECODERS, &gst_inspect);
    let (aac, aac_decoder_name) = find_decoder(&AAC_DECODERS, &gst_inspect);

    // Tamaño de caché de GStreamer
    let gst_cache_dir = dirs::cache_dir()
        .map(|c| c.join("gstreamer-1.0"))
        .unwrap_or_default();
    let gst_cache_size = dir_size(&gst_cache_dir);

    // Tamaño de perfiles
    let prof_dir = profiles_root_dir();
    let profiles_size = dir_size(&prof_dir);

    // Tamaño del registro en el que se está escribiendo (A15).
    let log_path = crate::logs::active_dir().join("wrusp.log");
    let log_size = fs::metadata(&log_path).map(|m| m.len()).unwrap_or(0);

    #[cfg(target_os = "linux")]
    let webkit_version = unsafe {
        format!(
            "WebKitGTK {}.{}.{}",
            webkit2gtk::ffi::webkit_get_major_version(),
            webkit2gtk::ffi::webkit_get_minor_version(),
            webkit2gtk::ffi::webkit_get_micro_version()
        )
    };
    #[cfg(not(target_os = "linux"))]
    let webkit_version = "Nativo de la plataforma".to_string();

    let os_info = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);

    SystemDiagnostics {
        webkit_version,
        h264,
        h264_decoder_name,
        aac,
        aac_decoder_name,
        gstreamer_cache_size: gst_cache_size,
        profiles_size,
        log_size,
        os_info,
    }
}

/// Últimas `lines` líneas del registro, para el visor de Ajustes → Diagnóstico.
///
/// El registro llega a varios megas, así que no se lee entero: se salta al
/// final y se retrocede a trozos hasta juntar los saltos de línea que hagan
/// falta. Leer 5 MB para enseñar 300 líneas es trabajo y memoria por nada.
#[tauri::command]
pub fn get_log_tail(lines: usize) -> Result<String, String> {
    // El fichero en el que se escribe en esta ejecución: tras cambiar la
    // carpeta en ajustes, el escritor sigue en la anterior hasta reiniciar, y
    // el visor leía una carpeta en la que no había nada (A15).
    tail_of_file(&crate::logs::active_dir().join("wrusp.log"), lines)
}

/// Cuánto se lee de golpe al retroceder desde el final del fichero.
const TAIL_CHUNK: u64 = 64 * 1024;
/// Tope duro de líneas, para que la petición de la página no pueda pedir el
/// fichero entero por la puerta de atrás.
const TAIL_MAX_LINES: usize = 2000;

fn tail_of_file(path: &Path, lines: usize) -> Result<String, String> {
    use std::io::{Read, Seek, SeekFrom};

    let lines = lines.clamp(1, TAIL_MAX_LINES);
    let mut fichero =
        fs::File::open(path).map_err(|e| format!("No se pudo abrir el registro: {e}"))?;
    let total = fichero
        .metadata()
        .map_err(|e| format!("No se pudo medir el registro: {e}"))?
        .len();

    let mut desde = total;
    let mut buffer: Vec<u8> = Vec::new();
    // Hacia atrás a trozos, hasta tener una línea de más: la primera puede
    // venir cortada por la mitad y se descarta.
    while desde > 0 && buffer.iter().filter(|b| **b == b'\n').count() <= lines {
        let paso = TAIL_CHUNK.min(desde);
        desde -= paso;
        fichero
            .seek(SeekFrom::Start(desde))
            .map_err(|e| format!("No se pudo recorrer el registro: {e}"))?;
        let mut trozo = vec![0u8; paso as usize];
        fichero
            .read_exact(&mut trozo)
            .map_err(|e| format!("No se pudo leer el registro: {e}"))?;
        trozo.extend_from_slice(&buffer);
        buffer = trozo;
    }

    // El registro trae salida de WebKit y de GStreamer, que no siempre es
    // UTF-8 válido: se sustituye en vez de fallar.
    let texto = String::from_utf8_lossy(&buffer);
    let ultimas: Vec<&str> = texto.lines().rev().take(lines).collect();
    Ok(ultimas.into_iter().rev().collect::<Vec<_>>().join("\n"))
}

/// Informe de diagnóstico en Markdown, listo para pegar en una incidencia.
///
/// Lo que lleva es lo que se pide en cada incidencia de vídeo o de medios, y
/// nada más. **No lleva** nombres de cuentas, identificadores de cuenta,
/// números de teléfono ni una sola línea del registro: son mensajes del
/// usuario. Las rutas del home se acortan a `~`, porque el nombre de la
/// cuenta del sistema suele ser el nombre real de la persona.
#[tauri::command]
pub async fn diagnostic_report(
    app: AppHandle,
    state: tauri::State<'_, ConfigState>,
) -> Result<String, String> {
    let cuentas = state.0.lock().unwrap().accounts.len();
    let diag = collect_diagnostics();
    // La ventana de Wrusp es una `Window` con vistas hijas, no una
    // `WebviewWindow`: buscándola como lo segundo no se encontraba nunca y el
    // informe decía siempre «sin ventana» (A18).
    let pantalla = match app.get_window(crate::shell::MAIN_WINDOW) {
        Some(w) => match (w.inner_size(), w.scale_factor()) {
            (Ok(size), Ok(escala)) => format!("{}×{} px, escala {escala}", size.width, size.height),
            _ => "desconocida".to_string(),
        },
        None => "sin ventana".to_string(),
    };
    Ok(report_markdown(
        &diag,
        cuentas,
        &pantalla,
        &sistema_operativo(),
        &variables_multimedia(),
        &audio_del_escritorio(),
    ))
}

/// Lo que el escritorio sabe del audio de Wrusp (ADR-051): lo que WirePlumber
/// tiene guardado para los flujos de esta aplicación, si los flujos nuevos
/// quedan fuera de esa restauración, y el silencio y el volumen de los que
/// estén sonando ahora. Solo esos campos: la salida entera de `pactl` trae el
/// nombre de la máquina y el del usuario, y el nombre del dispositivo, la
/// dirección Bluetooth.
#[cfg(target_os = "linux")]
fn audio_del_escritorio() -> Vec<(String, String)> {
    let mut filas = Vec::new();
    let guardado = dirs::state_dir()
        .map(|d| d.join("wireplumber").join("stream-properties"))
        .and_then(|ruta| fs::read_to_string(ruta).ok())
        .and_then(|texto| {
            texto
                .lines()
                .find(|l| l.contains("application.name:wrusp="))
                .map(|l| format!("`{}`", l.trim()))
        });
    filas.push((
        "guardado por WirePlumber".to_string(),
        guardado.unwrap_or_else(|| "nada".to_string()),
    ));
    filas.push((
        "fuera de la restauración".to_string(),
        match std::env::var("PULSE_PROP_state.restore-props") {
            Ok(valor) => format!("sí (`state.restore-props={valor}`)"),
            Err(_) => "no: la variable no está en el entorno".to_string(),
        },
    ));
    let flujos = std::process::Command::new("pactl")
        .env("LC_ALL", "C")
        .args(["list", "sink-inputs"])
        .output()
        .ok()
        .filter(|salida| salida.status.success())
        .map(|salida| {
            let texto = String::from_utf8_lossy(&salida.stdout).into_owned();
            let mut lista = Vec::new();
            for bloque in texto.split("Sink Input #") {
                if !bloque.contains("application.name = \"wrusp\"") {
                    continue;
                }
                let campo = |clave: &str| {
                    bloque
                        .lines()
                        .find_map(|l| l.trim().strip_prefix(clave))
                        .map(|v| v.trim().trim_matches('"').to_string())
                        .unwrap_or_else(|| "?".to_string())
                };
                let volumen = campo("Volume:");
                let volumen = volumen.split('/').nth(1).unwrap_or("?").trim().to_string();
                lista.push(format!(
                    "silencio {}, volumen {volumen}, restore-props {}",
                    campo("Mute:"),
                    campo("state.restore-props = ")
                ));
            }
            if lista.is_empty() {
                "ninguno".to_string()
            } else {
                lista.join("; ")
            }
        })
        .unwrap_or_else(|| "pactl no disponible".to_string());
    filas.push(("flujos de Wrusp ahora".to_string(), flujos));
    filas
}

#[cfg(not(target_os = "linux"))]
fn audio_del_escritorio() -> Vec<(String, String)> {
    Vec::new()
}

/// Nombre de la distribución, de `/etc/os-release`. Es lo primero que se
/// pregunta en una incidencia de Linux.
fn sistema_operativo() -> String {
    #[cfg(target_os = "linux")]
    {
        let contenido = fs::read_to_string("/etc/os-release").unwrap_or_default();
        for linea in contenido.lines() {
            if let Some(valor) = linea.strip_prefix("PRETTY_NAME=") {
                return valor.trim().trim_matches(['"', '\'']).to_string();
            }
        }
        "Linux".to_string()
    }
    #[cfg(not(target_os = "linux"))]
    {
        std::env::consts::OS.to_string()
    }
}

/// Las variables del entorno que cambian cómo se decodifica el vídeo. Solo
/// estas: el entorno entero lleva de todo, incluido el nombre del usuario.
fn variables_multimedia() -> Vec<(String, String)> {
    [
        "GST_PLUGIN_FEATURE_RANK",
        "WEBKIT_GST_DISABLE_GL_SINK",
        "WEBKIT_DISABLE_DMABUF_RENDERER",
        "WEBKIT_DISABLE_COMPOSITING_MODE",
        "GST_DEBUG",
        "WRUSP_GUARDAR_MEDIOS_FALLIDOS",
    ]
    .iter()
    .filter_map(|k| std::env::var(k).ok().map(|v| ((*k).to_string(), v)))
    .collect()
}

/// Sustituye la carpeta personal por `~`.
///
/// El nombre de la cuenta del sistema suele ser el nombre real de quien la
/// usa, y aparece en todas las rutas que enseña el informe.
fn anonymize_path(texto: &str, home: &str) -> String {
    if home.is_empty() || home == "/" {
        return texto.to_string();
    }
    texto.replace(home, "~")
}

fn megas(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
}

/// Arma el informe. Aparte de `diagnostic_report` para poder probarlo sin
/// aplicación ni ventana.
fn report_markdown(
    diag: &SystemDiagnostics,
    cuentas: usize,
    pantalla: &str,
    sistema: &str,
    variables: &[(String, String)],
    audio: &[(String, String)],
) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut salida = String::from("### Diagnóstico de Wrusp\n\n");
    let mut fila = |clave: &str, valor: String| {
        salida.push_str(&format!(
            "- **{clave}:** {}\n",
            anonymize_path(&valor, &home)
        ));
    };
    fila("Wrusp", env!("CARGO_PKG_VERSION").to_string());
    fila("Sistema", format!("{sistema} ({})", diag.os_info));
    fila("Motor", diag.webkit_version.clone());
    // Las mismas tres respuestas que da el panel de ajustes, con las mismas
    // palabras: el informe y la pantalla no pueden contar cosas distintas.
    let decodificador = |estado: Presence, nombre: &str| match estado {
        Presence::Ok => nombre.to_string(),
        Presence::Missing => "no detectado".to_string(),
        Presence::Unchecked => "no comprobado (falta gst-inspect-1.0)".to_string(),
    };
    fila(
        "Decodificador H.264",
        decodificador(diag.h264, &diag.h264_decoder_name),
    );
    fila(
        "Decodificador AAC",
        decodificador(diag.aac, &diag.aac_decoder_name),
    );
    fila("Ventana", pantalla.to_string());
    fila("Cuentas configuradas", cuentas.to_string());
    fila(
        "En disco",
        format!(
            "perfiles {}, caché de GStreamer {}, registro {}",
            megas(diag.profiles_size),
            megas(diag.gstreamer_cache_size),
            megas(diag.log_size)
        ),
    );
    if variables.is_empty() {
        fila("Variables multimedia", "ninguna".to_string());
    } else {
        let lista = variables
            .iter()
            .map(|(k, v)| format!("`{k}={v}`"))
            .collect::<Vec<_>>()
            .join(", ");
        fila("Variables multimedia", lista);
    }
    for (clave, valor) in audio {
        fila(&format!("Audio, {clave}"), valor.clone());
    }
    salida.push_str(
        "\n_Sin nombres de cuenta, identificadores ni contenido de mensajes. Las rutas personales aparecen como `~`._\n",
    );
    salida
}

/// Borra los ficheros de caché del registro de GStreamer para forzar su
/// reescaneo al reiniciar. Devuelve cuántos ha borrado.
#[tauri::command]
pub fn clear_gstreamer_cache() -> Result<usize, String> {
    let Some(gst_cache_dir) = dirs::cache_dir().map(|c| c.join("gstreamer-1.0")) else {
        return Err("No se encontró la carpeta de caché".into());
    };
    clear_registry_cache(&gst_cache_dir)
}

/// Borra los `registry.*` de `dir`. Hasta la 0.4.26 cualquier fallo se daba
/// por bueno: una ruta que era un fichero, una carpeta sin permiso o un
/// borrado a medias acababan en «Caché borrada con éxito» (A14).
fn clear_registry_cache(dir: &Path) -> Result<usize, String> {
    let meta = match fs::symlink_metadata(dir) {
        Ok(meta) => meta,
        // Sin carpeta no hay caché que borrar: es un éxito, y se dice que no
        // había nada.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(format!("No se pudo consultar la carpeta de caché: {e}")),
    };
    if !meta.is_dir() {
        return Err(format!(
            "{} no es una carpeta: no se ha tocado",
            dir.display()
        ));
    }
    let entradas =
        fs::read_dir(dir).map_err(|e| format!("No se pudo leer la carpeta de caché: {e}"))?;
    let (mut borrados, mut fallidos) = (0usize, Vec::new());
    for entrada in entradas {
        let entrada = entrada.map_err(|e| format!("No se pudo leer la carpeta de caché: {e}"))?;
        let nombre = entrada.file_name().to_string_lossy().into_owned();
        if !nombre.starts_with("registry.") {
            continue;
        }
        match fs::remove_file(entrada.path()) {
            Ok(()) => borrados += 1,
            Err(e) => fallidos.push(format!("{nombre} ({e})")),
        }
    }
    if fallidos.is_empty() {
        Ok(borrados)
    } else {
        Err(format!(
            "Se borraron {borrados} de {} ficheros; no se pudo con: {}",
            borrados + fallidos.len(),
            fallidos.join(", ")
        ))
    }
}

/// Resultado de intentar reservar un destino en exclusiva.
enum Reserva {
    /// El fichero se creó vacío: el nombre es nuestro.
    Hecha,
    /// Ya existe: probar el siguiente.
    Ocupada,
    /// El sistema de ficheros no deja reservar (permisos, carpeta ausente…):
    /// no tiene sentido seguir probando nombres.
    Imposible,
}

fn reservar(path: &Path) -> Reserva {
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(_) => Reserva::Hecha,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Reserva::Ocupada,
        Err(_) => Reserva::Imposible,
    }
}

/// Evita pisar un fichero ya descargado: `foto.jpg` → `foto (2).jpg`.
///
/// El nombre no se elige mirando si existe —dos descargas a la vez pasaban
/// ambas esa comprobación y acababan en el mismo fichero—: se **reserva**
/// creándolo vacío en exclusiva (`create_new`), que es una sola operación
/// atómica del sistema de ficheros. La descarga escribe después encima de su
/// reserva. Y nunca se vuelve a una ruta ocupada: si se agotan los sufijos
/// numerados, el último recurso es un sufijo de reloj, no pisar la original.
pub fn unique_path(path: PathBuf) -> PathBuf {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()));
    let ext = ext.as_deref().unwrap_or("");
    let parent = path.parent().map(PathBuf::from).unwrap_or_default();

    match reservar(&path) {
        Reserva::Hecha => return path,
        Reserva::Imposible => return path, // el error real saldrá al escribir
        Reserva::Ocupada => {}
    }
    for n in 2..1000 {
        let candidate = parent.join(format!("{stem} ({n}){ext}"));
        match reservar(&candidate) {
            Reserva::Hecha => return candidate,
            Reserva::Imposible => return candidate,
            Reserva::Ocupada => {}
        }
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let candidate = parent.join(format!("{stem} ({nanos}){ext}"));
    let _ = reservar(&candidate);
    candidate
}

/// Idiomas para el corrector ortográfico, sacados del entorno del escritorio.
///
/// El motor los quiere como `es_ES`, que es como se llaman los diccionarios de
/// hunspell. Las variables del sistema traen cosas como
/// `es_ES.UTF-8`, `ca_ES@valencia` o la lista `LANGUAGE=es:en`, así que se
/// limpian y se quitan los repetidos conservando el orden de preferencia.
/// Inglés se añade al final: casi siempre está instalado y es el idioma en el
/// que se escriben la mitad de los mensajes técnicos.
#[cfg(target_os = "linux")]
pub fn spell_check_languages() -> Vec<String> {
    let mut crudos = Vec::new();
    // `LANGUAGE` trae una lista de preferencias separada por `:`; el resto,
    // un idioma cada una. La limpieza se encarga de partirlas.
    for variable in ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(valor) = std::env::var(variable) {
            crudos.push(valor);
        }
    }
    crudos.push("en_US".to_string());
    normalize_languages(&crudos)
}

/// Limpia una lista de valores de locale y deja los nombres de diccionario.
///
/// Parte también por `:`, que es como `LANGUAGE` separa sus preferencias: así
/// da igual de qué variable venga cada valor.
#[cfg(any(target_os = "linux", test))]
fn normalize_languages(crudos: &[String]) -> Vec<String> {
    let mut salida: Vec<String> = Vec::new();
    for crudo in crudos.iter().flat_map(|c| c.split(':')) {
        // `es_ES.UTF-8@euro` → `es_ES`; `es-ES` → `es_ES`.
        let limpio = crudo
            .split(['.', '@'])
            .next()
            .unwrap_or_default()
            .trim()
            .replace('-', "_");
        // `C` y `POSIX` no son idiomas, son la ausencia de uno.
        if limpio.is_empty() || limpio == "C" || limpio == "POSIX" {
            continue;
        }
        if !limpio
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            continue;
        }
        if !salida.contains(&limpio) {
            salida.push(limpio);
        }
    }
    salida
}

/// Datos del «Acerca de».
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct About {
    pub version: String,
    pub repository: String,
    pub releases: String,
    pub issues: String,
    pub license: String,
    /// Final del nombre del fichero que le sirve a este sistema, para que la
    /// comprobación de actualizaciones ofrezca el paquete correcto y no una
    /// lista de nueve. Ver `package_suffix`.
    pub package_suffix: String,
    /// Arquitectura de este binario (`x86_64`, `aarch64`…). Dos paquetes
    /// pueden compartir extensión y diferenciarse solo en esto.
    pub arch: String,
}

#[tauri::command]
pub fn get_about() -> About {
    let repo = env!("CARGO_PKG_REPOSITORY").to_string();
    About {
        version: env!("CARGO_PKG_VERSION").to_string(),
        releases: format!("{repo}/releases"),
        issues: format!("{repo}/issues"),
        license: format!("{repo}/blob/main/LICENSE"),
        package_suffix: package_suffix().to_string(),
        arch: std::env::consts::ARCH.to_string(),
        repository: repo,
    }
}

/// Qué paquete de los publicados le sirve a este sistema, por el final de su
/// nombre (`Wrusp-0.4.17-1.x86_64.rpm` → `.rpm`).
///
/// Cada versión publica nueve ficheros y solo uno se instala aquí. Sin esto,
/// ofrecer la descarga sería abrir la lista entera y que el usuario adivine.
/// Si no se reconoce el sistema, no se adivina: quien pregunta se lleva la
/// cadena vacía y ofrece la página de la versión, que los lista todos.
#[cfg(target_os = "linux")]
fn package_suffix() -> &'static str {
    let os_release = fs::read_to_string("/etc/os-release").unwrap_or_default();
    package_suffix_from(&os_release)
}

#[cfg(target_os = "windows")]
fn package_suffix() -> &'static str {
    "-setup.exe"
}

#[cfg(target_os = "macos")]
fn package_suffix() -> &'static str {
    ".dmg"
}

/// La familia de la distribución, leída de `/etc/os-release`.
///
/// `ID` es la distribución e `ID_LIKE` su familia (una lista separada por
/// espacios): Ubuntu declara `ID=ubuntu` con `ID_LIKE=debian`, y así una
/// derivada que nadie ha visto nunca cae en el paquete de su familia en vez
/// de en el genérico. Los valores pueden venir entrecomillados.
///
/// El AppImage no es el último recurso por comodidad: es el único que funciona
/// sin gestor de paquetes, así que es la respuesta correcta para lo que no se
/// reconoce.
#[cfg(target_os = "linux")]
fn package_suffix_from(os_release: &str) -> &'static str {
    let mut familias = Vec::new();
    for linea in os_release.lines() {
        let Some((clave, valor)) = linea.split_once('=') else {
            continue;
        };
        let clave = clave.trim();
        if clave != "ID" && clave != "ID_LIKE" {
            continue;
        }
        let valor = valor.trim().trim_matches(['"', '\'']);
        familias.extend(valor.split_whitespace().map(str::to_ascii_lowercase));
    }
    // El orden es el del fichero: primero `ID`, que es más específico que la
    // familia, salvo que se hayan escrito al revés.
    for familia in &familias {
        match familia.as_str() {
            "fedora" | "rhel" | "centos" | "almalinux" | "rocky" | "opensuse" | "suse"
            | "mageia" => return ".rpm",
            "debian" | "ubuntu" | "linuxmint" | "pop" | "raspbian" => return ".deb",
            "arch" | "archlinux" | "manjaro" | "endeavouros" | "cachyos" => return ".pkg.tar.zst",
            _ => {}
        }
    }
    ".AppImage"
}

/// Programa que abre direcciones en cada sistema.
#[cfg(target_os = "linux")]
const ABRIDOR: &str = "xdg-open";
#[cfg(target_os = "macos")]
const ABRIDOR: &str = "open";
#[cfg(target_os = "windows")]
const ABRIDOR: &str = "explorer";

/// Abre en el navegador del sistema un enlace de un chat.
///
/// Solo `http` y `https`: la URL viene de una página remota, así que esquemas
/// como `file://` o `javascript:` no deben llegar nunca al escritorio.
pub fn open_in_browser(url: &tauri::Url) {
    if !matches!(url.scheme(), "http" | "https") {
        eprintln!("wrusp: enlace ignorado por su esquema: {url}");
        return;
    }
    if let Err(err) = abridor().arg(url.as_str()).spawn() {
        eprintln!("wrusp: no se pudo abrir el enlace: {err}");
    }
}

/// Abre un fichero local con la aplicación del escritorio. Solo lo llama el
/// aviso de descarga terminada, con la ruta que eligió el propio usuario.
pub fn open_path(path: &Path) {
    if let Err(err) = abridor().arg(path).spawn() {
        eprintln!("wrusp: no se pudo abrir {} ({err})", path.display());
    }
}

/// ¿Puede la página de ajustes pedir que se abra esta dirección?
///
/// Restringido al repositorio del proyecto: esa página es nuestra, pero un
/// comando que abra cualquier cosa es una puerta que no hace falta dejar
/// abierta, y por ella pasan direcciones que vienen de la API de GitHub (la
/// descarga de una versión, sus notas).
///
/// Se compara **la dirección entendida**, no su principio. Un `starts_with`
/// sobre `https://github.com/Aleixenandros/Wrusp` aceptaba
/// `…/Wrusp-falso/algo` y `…/Wrusp.evil.com`, que son otro sitio: el nombre
/// del repositorio tiene que acabar donde acaba, y el anfitrión tiene que ser
/// `github.com` exactamente, no algo que termine en eso.
fn external_url_allowed(url: &str) -> bool {
    let Ok(url) = url.parse::<tauri::Url>() else {
        return false;
    };
    if url.scheme() != "https" || url.port_or_known_default() != Some(443) {
        return false;
    }
    // Sin credenciales incrustadas: `https://github.com@otro.sitio/` tiene
    // anfitrión `otro.sitio`, pero aun así no hay por qué llevarlas.
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    if url.host_str() != Some("github.com") {
        return false;
    }
    let ruta = url.path();
    ruta == "/Aleixenandros/Wrusp" || ruta.starts_with("/Aleixenandros/Wrusp/")
}

/// Abre una dirección del proyecto desde la página de ajustes.
#[tauri::command]
pub fn open_external(url: String) -> Result<(), String> {
    if !external_url_allowed(&url) {
        eprintln!("wrusp: dirección no permitida desde ajustes: {url}");
        return Err("Dirección no permitida".into());
    }
    abridor()
        .arg(&url)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("No se pudo abrir el navegador: {e}"))
}

/// Qué se le pide al selector del escritorio.
#[derive(Clone, Copy)]
enum Pick {
    Folder,
    /// Un fichero de preferencias exportado (F03).
    PreferencesFile,
}

/// Los selectores que se prueban, en orden, con sus argumentos.
fn pickers(what: Pick) -> Vec<(&'static str, Vec<&'static str>)> {
    match what {
        Pick::Folder => vec![
            (
                "zenity",
                vec!["--file-selection", "--directory", "--title=Elegir carpeta"],
            ),
            (
                "kdialog",
                vec!["--getexistingdirectory", "--title", "Elegir carpeta"],
            ),
            (
                "qarma",
                vec!["--file-selection", "--directory", "--title=Elegir carpeta"],
            ),
        ],
        Pick::PreferencesFile => vec![
            (
                "zenity",
                vec![
                    "--file-selection",
                    "--title=Elegir fichero de preferencias",
                    "--file-filter=Preferencias de Wrusp | *.json",
                ],
            ),
            (
                "kdialog",
                vec![
                    "--getopenfilename",
                    ".",
                    "*.json",
                    "--title",
                    "Elegir fichero de preferencias",
                ],
            ),
            (
                "qarma",
                vec!["--file-selection", "--title=Elegir fichero de preferencias"],
            ),
        ],
    }
}

/// Recorre los selectores hasta dar con uno que exista y devuelve lo que
/// diga: una ruta, o `None` si el usuario canceló.
///
/// Solo se pasa al siguiente cuando el programa **no existe**. Hasta la
/// 0.4.26 también se pasaba cuando el usuario cancelaba, así que en un equipo
/// con zenity y kdialog cerrar el primer diálogo abría el segundo (A16).
/// Con el lanzador como parámetro para poder probarlo sin diálogos.
fn pick_with(
    candidatos: &[(&str, Vec<&str>)],
    lanzar: &mut dyn FnMut(&str, &[&str]) -> io::Result<std::process::Output>,
) -> Result<Option<String>, String> {
    for (programa, argumentos) in candidatos {
        let salida = match lanzar(programa, argumentos) {
            Ok(salida) => salida,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("No se pudo abrir {programa}: {e}")),
        };
        if !salida.status.success() {
            return Ok(None); // cancelado: aquí acaba la operación
        }
        let ruta = String::from_utf8_lossy(&salida.stdout).trim().to_string();
        return Ok((!ruta.is_empty()).then_some(ruta));
    }
    Err(
        "No hay selector de ficheros instalado (zenity, kdialog o qarma): escribe la ruta a mano"
            .into(),
    )
}

fn pick(what: Pick) -> Result<Option<String>, String> {
    pick_with(&pickers(what), &mut |programa, argumentos| {
        comando_del_escritorio(programa).args(argumentos).output()
    })
}

/// Abre el selector de carpetas del escritorio y devuelve la ruta elegida.
///
/// Prueba en cascada: zenity (GTK), kdialog (KDE/Qt) o qarma; si no hay
/// selector disponible, la UI permite escribir la ruta a mano.
///
/// Asíncrona para que Tauri la corra fuera del hilo de GTK: esperar a que el
/// usuario elija dejaba la ventana sin atender mientras el selector estaba
/// abierto (ADR-028).
#[tauri::command]
pub async fn pick_folder() -> Result<Option<String>, String> {
    pick(Pick::Folder)
}

/// Lo mismo para elegir el fichero de preferencias que se quiere importar.
#[tauri::command]
pub async fn pick_preferences_file() -> Result<Option<String>, String> {
    pick(Pick::PreferencesFile)
}

/// Estado global gestionado por Tauri.
pub struct ConfigState(pub Mutex<AppConfig>);

fn config_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|dir| dir.join("config.json"))
}

pub fn profiles_dir(app: &AppHandle) -> PathBuf {
    let path = profiles_root_dir();
    debug_assert_eq!(
        app.path()
            .app_data_dir()
            .ok()
            .map(|dir| dir.join("profiles")),
        Some(path.clone()),
        "la raíz manual de perfiles no coincide con la de Tauri"
    );
    path
}

/// Qué pasó al leer `config.json` cuando no se pudo usar (A01).
#[derive(Clone, Debug)]
pub struct ConfigProblem {
    /// El motivo, para Ajustes y para el registro.
    pub reason: String,
    /// Copia comprobada, byte a byte, del fichero que no se pudo leer.
    pub rescue: Option<PathBuf>,
    /// Por qué no hay copia, si no la hay.
    pub rescue_error: Option<String>,
}

/// `Some` mientras la configuración del disco esté sin resolver: con ella
/// puesta, **nada se escribe en `config.json`**. Hasta la 0.4.26, un fichero
/// ilegible se trataba como una instalación nueva, y a los pocos segundos el
/// guardado de la geometría de la ventana escribía encima la configuración
/// vacía: la lista de cuentas y las preferencias desaparecían sin copia y
/// sin que nadie tocara nada (A01).
pub struct ConfigHealth(pub Mutex<Option<ConfigProblem>>);

/// Lo que da de sí la lectura de `config.json`.
enum Loaded {
    /// No hay fichero (o está vacío): primera ejecución.
    Fresh,
    /// Leído y entendido, con sus bytes para la copia de seguridad.
    Read(Box<AppConfig>, Vec<u8>),
    /// Está, pero no se puede usar. Con los bytes, si se llegaron a leer.
    Unreadable {
        reason: String,
        bytes: Option<Vec<u8>>,
    },
}

/// Lee la configuración del disco. **Solo un fichero que no existe** es una
/// primera ejecución; cualquier otro fallo —permiso denegado, un byte que no
/// es UTF-8, un JSON cortado— es un fichero que hay que conservar.
fn read_config_file(path: &Path) -> Loaded {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Loaded::Fresh,
        Err(e) => {
            return Loaded::Unreadable {
                reason: format!("no se pudo leer ({e})"),
                bytes: None,
            }
        }
    };
    // Vacío no lleva nada que perder: es lo mismo que no tenerlo.
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Loaded::Fresh;
    }
    match serde_json::from_slice::<AppConfig>(&bytes) {
        Ok(cfg) => Loaded::Read(Box::new(cfg), bytes),
        Err(e) => Loaded::Unreadable {
            reason: format!("su contenido no es una configuración válida ({e})"),
            bytes: Some(bytes),
        },
    }
}

/// Resultado de cargar: la configuración con la que se arranca, el problema
/// si lo hubo y, si se leyó bien, sus bytes para la copia de seguridad.
struct LoadOutcome {
    cfg: AppConfig,
    problem: Option<ConfigProblem>,
    good_bytes: Option<Vec<u8>>,
}

fn load_config_file(path: &Path) -> LoadOutcome {
    match read_config_file(path) {
        Loaded::Fresh => LoadOutcome {
            cfg: AppConfig::default(),
            problem: None,
            good_bytes: None,
        },
        Loaded::Read(cfg, bytes) => LoadOutcome {
            cfg: *cfg,
            problem: None,
            good_bytes: Some(bytes),
        },
        Loaded::Unreadable { reason, bytes } => {
            let (rescue, rescue_error) = match bytes {
                Some(bytes) => match rescue_copy(path, &bytes) {
                    Ok(copia) => (Some(copia), None),
                    Err(err) => (None, Some(err)),
                },
                None => (
                    None,
                    Some("no se pudo leer, así que no hay nada que copiar: el original sigue en su sitio".to_string()),
                ),
            };
            match (&rescue, &rescue_error) {
                (Some(copia), _) => eprintln!(
                    "wrusp: config.json no se puede usar: {reason}. El original no se toca, hay copia comprobada en {} y no se guardará nada hasta resolverlo en Ajustes",
                    copia.display()
                ),
                (None, error) => eprintln!(
                    "wrusp: config.json no se puede usar: {reason}. No hay copia ({}); el original no se toca y no se guardará nada hasta resolverlo en Ajustes",
                    error.as_deref().unwrap_or("motivo desconocido")
                ),
            }
            LoadOutcome {
                cfg: AppConfig::default(),
                problem: Some(ConfigProblem {
                    reason,
                    rescue,
                    rescue_error,
                }),
                good_bytes: None,
            }
        }
    }
}

/// Copia los bytes del fichero ilegible a `config.json.corrupto` y comprueba,
/// releyéndola, que la copia es idéntica. El original **no se mueve**: antes
/// se renombraba, y si el renombrado fallaba se seguía adelante igual.
///
/// Si ya hay una copia con ese mismo contenido —el arranque anterior, con el
/// fichero todavía sin arreglar—, vale esa: no se deja una por arranque.
fn rescue_copy(path: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    let dir = path
        .parent()
        .ok_or_else(|| "ruta de configuración sin carpeta".to_string())?;
    let base = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Ok(entradas) = fs::read_dir(dir) {
        for entrada in entradas.flatten() {
            let nombre = entrada.file_name().to_string_lossy().into_owned();
            if nombre.starts_with(&base)
                && nombre.ends_with(".corrupto")
                && fs::read(entrada.path()).is_ok_and(|previa| previa == bytes)
            {
                return Ok(entrada.path());
            }
        }
    }

    // `unique_path` reserva el nombre creando el fichero vacío en exclusiva.
    // Aquí se abre **sin** crear: si la reserva no se pudo hacer, no hay
    // fichero que abrir y el fallo sale ahora, en vez de escribir sobre algo
    // que no es nuestro.
    let copia = unique_path(path.with_extension("json.corrupto"));
    let escribir = || -> io::Result<()> {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&copia)?;
        f.write_all(bytes)?;
        f.sync_all()
    };
    if let Err(e) = escribir() {
        let _ = fs::remove_file(&copia);
        return Err(format!("no se pudo escribir la copia ({e})"));
    }
    match fs::read(&copia) {
        Ok(releida) if releida == bytes => Ok(copia),
        Ok(_) => {
            let _ = fs::remove_file(&copia);
            Err("la copia no coincide con el original".to_string())
        }
        Err(e) => Err(format!("no se pudo comprobar la copia ({e})")),
    }
}

/// `config.json.bak`: la última configuración que Wrusp leyó o escribió bien.
fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("json.bak")
}

/// Deja en `config.json.bak` estos bytes, que son una configuración válida.
/// Por temporal y renombrado, como el fichero principal.
fn refresh_backup(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let bak = backup_path(path);
    if fs::read(&bak).is_ok_and(|previa| previa == bytes) {
        return Ok(());
    }
    let tmp = path.with_extension("json.bak.tmp");
    let escribir = || -> io::Result<()> {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&tmp, &bak)
    };
    escribir().map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("no se pudo actualizar la copia de seguridad ({e})")
    })
}

/// La copia de seguridad se escribe fuera del hilo que guarda: son otro
/// `fsync`, y quien guarda suele ser el hilo de GTK (ADR-048). Si llegan
/// varias seguidas, solo se escribe la última.
fn backup_later(path: PathBuf, bytes: Vec<u8>) {
    use std::sync::mpsc;
    /// La copia que toca escribir: dónde y qué.
    type Copia = (PathBuf, Vec<u8>);
    static COLA: std::sync::OnceLock<Option<mpsc::Sender<Copia>>> = std::sync::OnceLock::new();
    let cola = COLA.get_or_init(|| {
        let (envio, recepcion) = mpsc::channel::<Copia>();
        std::thread::Builder::new()
            .name("wrusp-copia".into())
            .spawn(move || {
                while let Ok(mut pendiente) = recepcion.recv() {
                    while let Ok(mas_nueva) = recepcion.try_recv() {
                        pendiente = mas_nueva;
                    }
                    if let Err(err) = refresh_backup(&pendiente.0, &pendiente.1) {
                        eprintln!("wrusp: {err}");
                    }
                }
            })
            .ok()
            .map(|_| envio)
    });
    if let Some(cola) = cola {
        let _ = cola.send((path, bytes));
    }
}

/// Lee `config.json.bak`.
fn read_backup(path: &Path) -> Result<AppConfig, String> {
    let bak = backup_path(path);
    let bytes = fs::read(&bak).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => "No hay copia de seguridad".to_string(),
        _ => format!("No se pudo leer la copia de seguridad: {e}"),
    })?;
    let mut cfg: AppConfig = serde_json::from_slice(&bytes)
        .map_err(|e| format!("La copia de seguridad tampoco se puede leer: {e}"))?;
    sanitize_accounts(&mut cfg.accounts);
    Ok(cfg)
}

/// Carga la configuración al arrancar y dice si hubo un problema con ella.
pub fn load(app: &AppHandle) -> (AppConfig, Option<ConfigProblem>) {
    let Some(path) = config_path(app) else {
        return (AppConfig::default(), None);
    };
    let mut cargada = load_config_file(&path);
    sanitize_accounts(&mut cargada.cfg.accounts);
    if let Some(bytes) = cargada.good_bytes {
        backup_later(path, bytes);
    }
    (cargada.cfg, cargada.problem)
}

/// Lo que la página de ajustes necesita saber de la salud de la configuración.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigHealthInfo {
    pub ok: bool,
    pub reason: String,
    /// Dónde quedó la copia del fichero ilegible; vacío si no hay.
    pub rescue: String,
    pub rescue_error: String,
    /// Qué hay en la copia de seguridad, en frases; vacío si no hay copia que
    /// se pueda recuperar.
    pub backup: Vec<String>,
    /// Solo con copia comprobada del original se deja escribir encima.
    pub can_overwrite: bool,
}

fn problem_of(app: &AppHandle) -> Option<ConfigProblem> {
    app.try_state::<ConfigHealth>()
        .and_then(|salud| salud.0.lock().unwrap().clone())
}

#[tauri::command]
pub fn get_config_health(app: AppHandle) -> ConfigHealthInfo {
    let Some(problema) = problem_of(&app) else {
        return ConfigHealthInfo {
            ok: true,
            reason: String::new(),
            rescue: String::new(),
            rescue_error: String::new(),
            backup: Vec::new(),
            can_overwrite: true,
        };
    };
    let backup = config_path(&app)
        .and_then(|path| {
            let cfg = read_backup(&path).ok()?;
            let mut frases = Vec::new();
            if let Some(fecha) = fs::metadata(backup_path(&path))
                .and_then(|m| m.modified())
                .ok()
                .map(crate::logs::fecha_local)
            {
                frases.push(format!("Guardada el {fecha}"));
            }
            frases.extend(crate::prefs::summarize(&cfg));
            Some(frases)
        })
        .unwrap_or_default();
    ConfigHealthInfo {
        ok: false,
        reason: problema.reason,
        can_overwrite: problema.rescue.is_some(),
        rescue: problema
            .rescue
            .map(|r| r.display().to_string())
            .unwrap_or_default(),
        rescue_error: problema.rescue_error.unwrap_or_default(),
        backup,
    }
}

/// Deja `cfg` como configuración vigente, en memoria y en lo que se ve.
fn adopt(app: &AppHandle, mut cfg: AppConfig) {
    sanitize_accounts(&mut cfg.accounts);
    *app.state::<ConfigState>().0.lock().unwrap() = cfg;
    if let Some(salud) = app.try_state::<ConfigHealth>() {
        *salud.0.lock().unwrap() = None;
    }
    crate::shell::config_replaced(app);
    crate::ai::sync(app);
}

/// «Reintentar»: vuelve a leer `config.json`, por si ya se ha arreglado desde
/// fuera (permisos, una edición a mano).
#[tauri::command]
pub fn retry_config_load(app: AppHandle) -> Result<(), String> {
    if problem_of(&app).is_none() {
        return Ok(());
    }
    let path =
        config_path(&app).ok_or_else(|| "No se pudo resolver la carpeta de datos".to_string())?;
    match read_config_file(&path) {
        Loaded::Fresh => {
            adopt(&app, AppConfig::default());
            Ok(())
        }
        Loaded::Read(cfg, bytes) => {
            backup_later(path, bytes);
            adopt(&app, *cfg);
            Ok(())
        }
        Loaded::Unreadable { reason, .. } => Err(format!("Sigue sin poder usarse: {reason}")),
    }
}

/// Lo que hace falta para escribir encima de un `config.json` ilegible: que
/// sus bytes estén a salvo en una copia comprobada.
fn overwrite_allowed(app: &AppHandle) -> Result<PathBuf, String> {
    let path =
        config_path(app).ok_or_else(|| "No se pudo resolver la carpeta de datos".to_string())?;
    match problem_of(app) {
        None => Ok(path),
        Some(problema) if problema.rescue.is_some() => Ok(path),
        Some(problema) => Err(format!(
            "No hay copia del fichero original ({}): no se escribe encima. Corrige el acceso y pulsa «Reintentar»",
            problema.rescue_error.unwrap_or_default()
        )),
    }
}

/// «Recuperar copia»: vuelve a la última configuración que se leyó o se
/// guardó bien.
#[tauri::command]
pub fn restore_config_backup(app: AppHandle) -> Result<(), String> {
    let path = overwrite_allowed(&app)?;
    let mut cfg = read_backup(&path)?;
    // Una copia antigua no debe volver a conceder un acceso revocado.
    cfg.ai_cli = false;
    cfg.ai_mcp = false;
    for account in &mut cfg.accounts {
        account.ai_read = false;
        account.ai_media.clear();
        account.ai_download = false;
        account.ai_send = false;
    }
    write_config_atomic(&path, &cfg)?;
    eprintln!("wrusp: configuración recuperada de la copia de seguridad");
    adopt(&app, cfg);
    Ok(())
}

/// «Empezar de cero»: configuración nueva, con el fichero ilegible a salvo.
#[tauri::command]
pub fn start_fresh_config(app: AppHandle) -> Result<(), String> {
    let path = overwrite_allowed(&app)?;
    let cfg = AppConfig::default();
    write_config_atomic(&path, &cfg)?;
    eprintln!("wrusp: configuración nueva; la anterior queda en su copia");
    adopt(&app, cfg);
    Ok(())
}

/// Descarta cuentas cuyo id no sea un UUID canónico o repita uno anterior.
///
/// El id nombra el directorio del perfil (`profiles/<id>`), así que un id
/// manipulado con `../` o una ruta absoluta podría sacar el borrado de una
/// cuenta fuera de `profiles/`; los duplicados romperían el aislamiento de
/// sesiones. La app siempre generó UUIDs, de modo que aquí solo cae lo que
/// alguien haya editado a mano en config.json.
fn sanitize_accounts(accounts: &mut Vec<Account>) {
    let mut vistos = std::collections::HashSet::new();
    accounts.retain(|a| {
        if !valid_account_id(&a.id) {
            eprintln!(
                "wrusp: cuenta {:?} descartada: su id {:?} no es un UUID válido",
                a.name, a.id
            );
            return false;
        }
        if !vistos.insert(a.id.clone()) {
            eprintln!(
                "wrusp: cuenta {:?} descartada: id {:?} duplicado",
                a.name, a.id
            );
            return false;
        }
        true
    });
}

/// ¿Es el id un UUID en su forma canónica (minúsculas, con guiones)?
/// Es la única forma que genera `add_account`, y no contiene separadores de
/// ruta ni nada que pueda escapar de `profiles/`.
pub fn valid_account_id(id: &str) -> bool {
    uuid::Uuid::try_parse(id).is_ok_and(|u| u.as_hyphenated().to_string() == id)
}

/// Ruta del perfil de una cuenta, validando el id y que el resultado quede
/// confinado como hijo directo de la raíz de perfiles.
pub fn profile_path(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    profile_path_in(&profiles_dir(app), id)
}

/// Lo mismo, sobre una raíz dada: para lo que corre sin la aplicación delante
/// (la limpieza de perfiles pendientes y sus pruebas).
pub fn profile_path_in(root: &Path, id: &str) -> Result<PathBuf, String> {
    if !valid_account_id(id) {
        return Err(format!("Identificador de cuenta no válido: {id:?}"));
    }
    let path = root.join(id);
    // Con el id ya validado no puede escapar, pero comprobarlo cuesta poco y
    // aguanta aunque la validación de arriba cambie algún día.
    if path.parent() != Some(root) || path.file_name() != Some(std::ffi::OsStr::new(id)) {
        return Err(format!("Ruta de perfil fuera de profiles/: {id:?}"));
    }
    Ok(path)
}

pub fn save(app: &AppHandle, cfg: &AppConfig) -> Result<(), String> {
    let path =
        config_path(app).ok_or_else(|| "No se pudo resolver la carpeta de datos".to_string())?;
    let bytes = write_config_atomic(&path, cfg)?;
    backup_later(path, bytes);
    Ok(())
}

/// Escribe la configuración a un temporal del mismo directorio, lo sincroniza
/// y lo renombra sobre el definitivo. Un cierre a mitad de escritura deja el
/// `config.json` anterior intacto, nunca uno truncado. Devuelve lo escrito.
fn write_config_atomic(path: &Path, cfg: &AppConfig) -> Result<Vec<u8>, String> {
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("No se pudo serializar la configuración: {e}"))?;
    let dir = path
        .parent()
        .ok_or_else(|| "Ruta de configuración sin carpeta".to_string())?;
    fs::create_dir_all(dir).map_err(|e| format!("No se pudo crear la carpeta de datos: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    let escribir = |tmp: &Path| -> io::Result<()> {
        let mut f = fs::File::create(tmp)?;
        f.write_all(json.as_bytes())?;
        f.sync_all()
    };
    escribir(&tmp).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("No se pudo guardar la configuración: {e}")
    })?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("No se pudo guardar la configuración: {e}")
    })?;
    Ok(json.into_bytes())
}

/// Lo que se le dice a quien intenta guardar con la configuración sin
/// resolver.
pub const BLOCKED: &str =
    "La configuración guardada no se pudo leer y no se escribirá nada encima hasta resolverlo en Ajustes";

/// ¿Está el guardado bloqueado por un `config.json` ilegible?
pub fn writes_blocked(app: &AppHandle) -> bool {
    problem_of(app).is_some()
}

/// Aplica una mutación a la configuración y la persiste. Si la mutación o la
/// escritura fallan, la configuración en memoria vuelve a como estaba: lo que
/// la UI da por hecho y lo que hay en disco no se separan.
///
/// Con la configuración del disco sin resolver (`ConfigHealth`), no se muta
/// ni se escribe nada: se devuelve `BLOCKED`.
///
/// El `fsync` se hace **sin** el cerrojo de `ConfigState`: el hilo de GTK lo
/// coge con cada cambio de no leídos para pintar la barra, y con el disco
/// ocupado (swap en fichero, por ejemplo) un `fsync` dura segundos (ADR-048).
/// Las escrituras van en fila por su propio cerrojo, así que lo que queda en
/// disco sigue el orden de los cambios, y solo `mutate` modifica la
/// configuración, así que deshacer no pisa a nadie.
pub fn mutate<R>(
    app: &AppHandle,
    f: impl FnOnce(&mut AppConfig) -> Result<R, String>,
) -> Result<R, String> {
    static ESCRITURA: Mutex<()> = Mutex::new(());
    let _en_fila = ESCRITURA.lock().unwrap_or_else(|e| e.into_inner());
    if writes_blocked(app) {
        return Err(BLOCKED.to_string());
    }
    let state = app.state::<ConfigState>();
    let (out, backup, nueva) = {
        let mut cfg = state.0.lock().unwrap();
        let backup = cfg.clone();
        match f(&mut cfg) {
            Ok(out) => (out, backup, cfg.clone()),
            Err(err) => {
                *cfg = backup;
                return Err(err);
            }
        }
    };
    if let Err(err) = save(app, &nueva) {
        *state.0.lock().unwrap() = backup;
        return Err(err);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_variables_del_motor_no_llegan_a_los_programas_externos() {
        let quitada = |orden: &std::process::Command, variable: &str| {
            orden
                .get_envs()
                .any(|(clave, valor)| clave == variable && valor.is_none())
        };
        std::env::remove_var("WRUSP_PRUEBA_MOTOR");
        fijar_para_el_motor("WRUSP_PRUEBA_MOTOR", "1");
        assert_eq!(std::env::var("WRUSP_PRUEBA_MOTOR").as_deref(), Ok("1"));
        assert!(quitada(&abridor(), "WRUSP_PRUEBA_MOTOR"));

        // La que ya traía el usuario ni se pisa ni se le quita a nadie.
        std::env::set_var("WRUSP_PRUEBA_USUARIO", "suya");
        fijar_para_el_motor("WRUSP_PRUEBA_USUARIO", "nuestra");
        assert_eq!(std::env::var("WRUSP_PRUEBA_USUARIO").as_deref(), Ok("suya"));
        assert!(!abridor()
            .get_envs()
            .any(|(clave, _)| clave == "WRUSP_PRUEBA_USUARIO"));
    }

    #[test]
    fn deserializar_config_antigua_con_valores_por_defecto() {
        let json_antiguo = r#"{
            "accounts": [
                { "id": "123", "name": "Personal", "zoom": 1.0 }
            ],
            "theme": "system",
            "close_to_tray": true,
            "notifications": true
        }"#;

        let cfg: AppConfig = serde_json::from_str(json_antiguo).expect("deserializar");
        assert_eq!(cfg.accounts.len(), 1);
        assert_eq!(cfg.accounts[0].color, None);
        assert!(!cfg.accounts[0].muted);
        assert!(!cfg.notification_privacy);
        assert!(!cfg.autostart);
    }

    #[test]
    fn serializar_y_deserializar_cuenta_completa() {
        let cuenta = Account {
            zoom: 1.2,
            color: Some("#3b82f6".into()),
            muted: true,
            ..Account::new("abc", "Trabajo")
        };
        let raw = serde_json::to_string(&cuenta).unwrap();
        let vuelta: Account = serde_json::from_str(&raw).unwrap();
        assert_eq!(vuelta.color, Some("#3b82f6".into()));
        assert!(vuelta.muted);
        assert_eq!(vuelta.zoom, 1.2);
    }

    /// Carpeta temporal propia de cada test: se ejecutan en paralelo y no
    /// deben pisarse entre sí.
    fn carpeta_de_prueba(nombre: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wrusp-test-{nombre}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("crear carpeta de prueba");
        dir
    }

    #[test]
    fn ruta_unica_no_pisa_ficheros() {
        let dir = carpeta_de_prueba("unique");
        let temp = dir.join("fichero.txt");
        fs::write(&temp, b"test").unwrap();
        let unica = unique_path(temp.clone());
        assert_ne!(unica, temp);
        assert!(unica.display().to_string().contains("(2)"));
        assert_eq!(
            fs::read(&temp).unwrap(),
            b"test",
            "el original queda intacto"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn descargas_concurrentes_reciben_destinos_distintos() {
        let dir = carpeta_de_prueba("unique-concurrente");
        fs::write(dir.join("descarga.pdf"), b"contenido previo").unwrap();

        let mut hilos = Vec::new();
        for _ in 0..8 {
            let destino = dir.join("descarga.pdf");
            hilos.push(std::thread::spawn(move || unique_path(destino)));
        }
        let rutas: Vec<PathBuf> = hilos.into_iter().map(|h| h.join().unwrap()).collect();

        let unicas: std::collections::HashSet<&PathBuf> = rutas.iter().collect();
        assert_eq!(
            unicas.len(),
            rutas.len(),
            "cada descarga con su ruta: {rutas:?}"
        );
        assert!(!rutas.contains(&dir.join("descarga.pdf")));
        assert_eq!(
            fs::read(dir.join("descarga.pdf")).unwrap(),
            b"contenido previo",
            "nadie pisa el fichero preexistente"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn ids_de_cuenta_solo_uuid_canonico() {
        assert!(valid_account_id("3f0a2b9c-1234-4abc-8def-0123456789ab"));

        assert!(!valid_account_id(""));
        assert!(!valid_account_id("../otro"));
        assert!(!valid_account_id("/etc/passwd"));
        assert!(!valid_account_id("3F0A2B9C-1234-4ABC-8DEF-0123456789AB")); // mayúsculas
        assert!(!valid_account_id("{3f0a2b9c-1234-4abc-8def-0123456789ab}")); // con llaves
        assert!(!valid_account_id("3f0a2b9c12344abc8def0123456789ab")); // sin guiones
    }

    #[test]
    fn el_saneado_descarta_ids_invalidos_y_duplicados() {
        let cuenta = |id: &str, name: &str| Account::new(id, name);
        let valida = "3f0a2b9c-1234-4abc-8def-0123456789ab";
        let mut accounts = vec![
            cuenta(valida, "buena"),
            cuenta(valida, "duplicada"),
            cuenta("../fuera", "escapista"),
            cuenta("/etc", "absoluta"),
            cuenta("", "vacía"),
        ];
        sanitize_accounts(&mut accounts);
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].name, "buena");
    }

    #[test]
    fn la_ruta_de_perfil_queda_confinada() {
        let root = carpeta_de_prueba("perfiles");
        let id = "3f0a2b9c-1234-4abc-8def-0123456789ab";

        let ruta = profile_path_in(&root, id).expect("UUID válido");
        assert_eq!(ruta, root.join(id));
        assert_eq!(ruta.parent(), Some(root.as_path()));

        assert!(profile_path_in(&root, "../fuera").is_err());
        assert!(profile_path_in(&root, "/etc/passwd").is_err());
        assert!(profile_path_in(&root, "").is_err());
        assert!(profile_path_in(&root, "no-un-uuid").is_err());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn guardado_atomico_y_recarga() {
        let dir = carpeta_de_prueba("guardado");
        let path = dir.join("config.json");
        let cfg = AppConfig {
            download_dir: "/tmp/descargas".into(),
            ..Default::default()
        };

        write_config_atomic(&path, &cfg).expect("guardar");
        assert!(
            !path.with_extension("json.tmp").exists(),
            "sin temporal residual"
        );

        let releida = load_config_file(&path);
        assert!(releida.problem.is_none());
        assert_eq!(releida.cfg.download_dir, "/tmp/descargas");
        let _ = fs::remove_dir_all(dir);
    }

    // ── A01: la configuración que no se puede leer no se pierde ──────────

    /// Lo que no es «el fichero no existe» no es una primera ejecución.
    #[test]
    fn solo_un_fichero_ausente_o_vacio_es_una_instalacion_nueva() {
        let dir = carpeta_de_prueba("a01-ausente");
        let path = dir.join("config.json");

        let nueva = load_config_file(&path);
        assert!(nueva.problem.is_none(), "sin fichero no hay problema");
        assert!(nueva.cfg.accounts.is_empty());

        fs::write(&path, " \n").unwrap();
        assert!(
            load_config_file(&path).problem.is_none(),
            "vacío es lo mismo que ausente"
        );
        assert!(
            !dir.join("config.json.corrupto").exists(),
            "y no hay nada que rescatar"
        );
        let _ = fs::remove_dir_all(dir);
    }

    /// Un byte que no es UTF-8 y un JSON cortado: los dos casos que antes
    /// acababan en una configuración vacía escrita encima.
    #[test]
    fn un_fichero_ilegible_se_queda_en_su_sitio_con_copia_comprobada() {
        let casos: [(&str, &[u8]); 2] = [
            ("utf8", b"{\"accounts\": [], \"icon\": \"\xff\xfe\"}"),
            ("truncado", b"{\"accounts\": ["),
        ];
        for (nombre, bytes) in casos {
            let dir = carpeta_de_prueba(&format!("a01-{nombre}"));
            let path = dir.join("config.json");
            fs::write(&path, bytes).unwrap();

            let cargada = load_config_file(&path);
            let problema = cargada.problem.expect("hay un problema que resolver");
            assert!(cargada.cfg.accounts.is_empty(), "se arranca con defaults");
            assert_eq!(
                fs::read(&path).unwrap(),
                bytes,
                "{nombre}: el original no se toca"
            );
            let copia = problema.rescue.expect("y hay copia");
            assert_eq!(copia, dir.join("config.json.corrupto"));
            assert_eq!(fs::read(&copia).unwrap(), bytes, "{nombre}: idéntica");

            // El arranque siguiente, con el fichero igual de roto, no deja
            // otra copia: vale la que hay.
            let otra_vez = load_config_file(&path).problem.unwrap();
            assert_eq!(otra_vez.rescue, Some(copia));
            let copias = fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().ends_with(".corrupto"))
                .count();
            assert_eq!(copias, 1, "{nombre}: una sola copia");
            let _ = fs::remove_dir_all(dir);
        }
    }

    /// Sin permiso de lectura no hay bytes que copiar: el original se queda
    /// donde está y nada dice que se pueda escribir encima.
    #[cfg(unix)]
    #[test]
    fn una_lectura_denegada_no_es_una_instalacion_nueva() {
        use std::os::unix::fs::PermissionsExt;
        let dir = carpeta_de_prueba("a01-denegada");
        let path = dir.join("config.json");
        fs::write(&path, b"{\"accounts\": []}").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        // Con privilegios de administrador el permiso no impide leer: la
        // prueba no tendría nada que comprobar.
        if fs::read(&path).is_ok() {
            let _ = fs::remove_dir_all(dir);
            return;
        }

        let cargada = load_config_file(&path);
        let problema = cargada.problem.expect("lectura denegada es un problema");
        assert!(problema.rescue.is_none(), "sin bytes no hay copia");
        assert!(problema.rescue_error.is_some());
        assert!(path.exists(), "el original sigue en su sitio");

        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(
            load_config_file(&path).problem.is_none(),
            "arreglado el permiso, «Reintentar» lo lee"
        );
        let _ = fs::remove_dir_all(dir);
    }

    /// Lo que antes era «fallo al renombrar»: si la copia no se puede hacer,
    /// se dice, y el original sigue intacto.
    #[cfg(unix)]
    #[test]
    fn si_la_copia_no_se_puede_hacer_el_original_sigue_intacto() {
        use std::os::unix::fs::PermissionsExt;
        let dir = carpeta_de_prueba("a01-sin-copia");
        let path = dir.join("config.json");
        let bytes = b"{\"accounts\": [";
        fs::write(&path, bytes).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
        if fs::write(dir.join("sonda"), b"").is_ok() {
            // Administrador: la carpeta sigue siendo escribible.
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
            let _ = fs::remove_dir_all(dir);
            return;
        }

        let problema = load_config_file(&path).problem.expect("problema");
        assert!(problema.rescue.is_none(), "no se pudo copiar");
        assert!(problema.rescue_error.is_some(), "y se dice por qué");
        assert_eq!(fs::read(&path).unwrap(), bytes, "el original, intacto");

        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        let _ = fs::remove_dir_all(dir);
    }

    /// «Recuperar copia»: lo último que se leyó o guardó bien.
    #[test]
    fn la_copia_de_seguridad_devuelve_la_ultima_configuracion_buena() {
        let dir = carpeta_de_prueba("a01-copia");
        let path = dir.join("config.json");
        let id = "3f0a2b9c-1234-4abc-8def-0123456789ab";
        let buena = AppConfig {
            accounts: vec![Account::new(id, "Personal")],
            ..Default::default()
        };
        let bytes = write_config_atomic(&path, &buena).expect("guardar");
        refresh_backup(&path, &bytes).expect("copia");
        assert_eq!(fs::read(dir.join("config.json.bak")).unwrap(), bytes);

        // El fichero se estropea entre una ejecución y la siguiente.
        fs::write(&path, b"\xff\xfe basura").unwrap();
        assert!(load_config_file(&path).problem.is_some());
        let recuperada = read_backup(&path).expect("la copia se lee");
        assert_eq!(recuperada.accounts.len(), 1);
        assert_eq!(recuperada.accounts[0].name, "Personal");

        // Sin copia, se dice que no la hay.
        fs::remove_file(dir.join("config.json.bak")).unwrap();
        assert!(read_backup(&path).is_err());
        let _ = fs::remove_dir_all(dir);
    }

    // ── A02: validar una carpeta no borra nada de lo que hay en ella ─────

    #[test]
    fn validar_una_carpeta_no_toca_los_ficheros_que_ya_tiene() {
        let dir = carpeta_de_prueba("a02");
        // El nombre que usaba la sonda hasta la 0.4.26, con contenido propio.
        let previo = dir.join(".wrusp-write-test");
        fs::write(&previo, b"esto es del usuario").unwrap();
        let ruta = dir.display().to_string();

        // Dos a la vez, como al perder el foco dos campos seguidos.
        let hilos: Vec<_> = (0..2)
            .map(|_| {
                let ruta = ruta.clone();
                std::thread::spawn(move || validate_dir(&ruta))
            })
            .collect();
        for hilo in hilos {
            assert_eq!(hilo.join().unwrap(), Ok(()));
        }

        assert_eq!(
            fs::read(&previo).unwrap(),
            b"esto es del usuario",
            "el fichero previo conserva su contenido"
        );
        let nombres: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(nombres, [".wrusp-write-test"], "no quedan sondas");

        assert!(validate_dir("relativa/ruta").is_err());
        assert_eq!(validate_dir(""), Ok(()), "vacío = la del sistema");
        let _ = fs::remove_dir_all(dir);
    }

    // ── A14: el diagnóstico y la limpieza dicen lo que ha pasado ─────────

    #[test]
    fn un_decodificador_sin_comprobar_no_es_uno_que_falta() {
        let sin_gst = |_: &str| Presence::Unchecked;
        assert_eq!(
            find_decoder(&AAC_DECODERS, &sin_gst),
            (Presence::Unchecked, String::new()),
            "sin gst-inspect no se sabe nada"
        );
        let sin_aac = |_: &str| Presence::Missing;
        assert_eq!(
            find_decoder(&AAC_DECODERS, &sin_aac),
            (Presence::Missing, String::new())
        );
        let solo_openh264 = |elemento: &str| match elemento {
            "openh264dec" => Presence::Ok,
            _ => Presence::Missing,
        };
        let (estado, nombre) = find_decoder(&H264_DECODERS, &solo_openh264);
        assert_eq!(estado, Presence::Ok);
        assert!(nombre.starts_with("openh264dec"));
    }

    #[test]
    fn limpiar_la_cache_de_gstreamer_cuenta_lo_que_borra_y_dice_lo_que_no() {
        let dir = carpeta_de_prueba("a14-cache");
        let cache = dir.join("gstreamer-1.0");

        assert_eq!(clear_registry_cache(&cache), Ok(0), "sin carpeta, nada");

        // Una ruta que es un fichero no es una caché borrada con éxito.
        fs::write(&cache, b"no soy una carpeta").unwrap();
        assert!(clear_registry_cache(&cache).is_err());
        assert!(cache.is_file(), "y no se toca");
        fs::remove_file(&cache).unwrap();

        fs::create_dir_all(&cache).unwrap();
        fs::write(cache.join("registry.x86_64.bin"), b"a").unwrap();
        fs::write(cache.join("registry.i686.bin"), b"b").unwrap();
        fs::write(cache.join("otra-cosa.txt"), b"c").unwrap();
        assert_eq!(clear_registry_cache(&cache), Ok(2));
        assert!(cache.join("otra-cosa.txt").exists(), "solo los registry.*");

        // Borrado parcial: uno de los dos no se deja borrar.
        fs::write(cache.join("registry.x86_64.bin"), b"a").unwrap();
        fs::create_dir_all(cache.join("registry.atascado")).unwrap();
        let error = clear_registry_cache(&cache).expect_err("uno no se pudo");
        assert!(error.contains("1 de 2"), "{error}");
        assert!(error.contains("registry.atascado"), "{error}");
        let _ = fs::remove_dir_all(dir);
    }

    // ── A16: autoarranque y selector de carpetas ─────────────────────────

    #[cfg(target_os = "linux")]
    #[test]
    fn el_autoarranque_dice_si_no_se_pudo_poner() {
        let dir = carpeta_de_prueba("a16-autostart");
        let ruta = dir.join("autostart").join("wrusp.desktop");

        write_autostart(&ruta, true, "\"/usr/bin/wrusp\" --hidden").expect("se escribe");
        let contenido = fs::read_to_string(&ruta).unwrap();
        assert!(contenido.contains("Exec=\"/usr/bin/wrusp\" --hidden\n"));
        write_autostart(&ruta, false, "").expect("se quita");
        assert!(!ruta.exists());
        write_autostart(&ruta, false, "").expect("quitar lo que no está no es un fallo");

        // La ruta ocupada por una carpeta: antes no se creaba nada y nadie
        // se enteraba.
        fs::create_dir_all(&ruta).unwrap();
        assert!(write_autostart(&ruta, true, "wrusp --hidden").is_err());
        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn el_autoarranque_lanza_lo_que_seguira_existiendo() {
        let exe = Path::new("/tmp/.mount_WruspAbCd/usr/bin/wrusp");
        assert_eq!(
            autostart_exec(None, None, Some(exe)),
            "\"/tmp/.mount_WruspAbCd/usr/bin/wrusp\" --hidden"
        );
        assert_eq!(
            autostart_exec(Some("/home/ana/Apps/Wrusp 1.AppImage"), None, Some(exe)),
            "\"/home/ana/Apps/Wrusp 1.AppImage\" --hidden",
            "en un AppImage, el fichero y no su montaje temporal"
        );
        assert_eq!(
            autostart_exec(None, Some("org.wrusp.Wrusp"), Some(exe)),
            "flatpak run org.wrusp.Wrusp --hidden"
        );
        assert_eq!(autostart_exec(None, None, None), "wrusp --hidden");
        assert_eq!(
            autostart_exec(Some("/raro/con\"comilla"), None, None),
            "\"/raro/con\\\"comilla\" --hidden"
        );
    }

    #[cfg(unix)]
    #[test]
    fn cancelar_el_primer_selector_no_abre_el_segundo() {
        use std::os::unix::process::ExitStatusExt;
        let salida = |codigo: i32, texto: &str| std::process::Output {
            status: std::process::ExitStatus::from_raw(codigo << 8),
            stdout: texto.as_bytes().to_vec(),
            stderr: Vec::new(),
        };
        let candidatos = pickers(Pick::Folder);

        // Los dos presentes y el usuario cancela el primero.
        let mut lanzados = Vec::new();
        let elegido = pick_with(&candidatos, &mut |programa, _| {
            lanzados.push(programa.to_string());
            Ok(salida(1, ""))
        });
        assert_eq!(elegido, Ok(None));
        assert_eq!(lanzados, ["zenity"], "cancelar cierra la operación");

        // Sin zenity se pasa a kdialog, que es para lo que está la cascada.
        let mut lanzados = Vec::new();
        let elegido = pick_with(&candidatos, &mut |programa, _| {
            lanzados.push(programa.to_string());
            if programa == "zenity" {
                Err(io::Error::from(io::ErrorKind::NotFound))
            } else {
                Ok(salida(0, "/home/ana/Descargas\n"))
            }
        });
        assert_eq!(elegido, Ok(Some("/home/ana/Descargas".to_string())));
        assert_eq!(lanzados, ["zenity", "kdialog"]);

        // Sin ninguno, se dice: no es lo mismo que cancelar.
        let ninguno = pick_with(&candidatos, &mut |_, _| {
            Err(io::Error::from(io::ErrorKind::NotFound))
        });
        assert!(ninguno.is_err());
    }

    // ── F02: nivel de detalle de los avisos ──────────────────────────────

    #[test]
    fn el_detalle_de_los_avisos_se_deduce_del_interruptor_antiguo() {
        let vieja: AppConfig = serde_json::from_str(r#"{"notification_privacy": true}"#).unwrap();
        assert_eq!(vieja.detail(), NotificationDetail::HideMessage);
        let sin_nada: AppConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(sin_nada.detail(), NotificationDetail::All);

        let mut cfg = AppConfig::default();
        cfg.set_detail(NotificationDetail::AppOnly);
        let json = serde_json::to_string(&cfg).unwrap();
        // Una versión anterior que lea este fichero solo entiende el
        // interruptor: tiene que seguir ocultando.
        assert!(json.contains("\"notification_privacy\":true"), "{json}");
        assert!(
            json.contains("\"notification_detail\":\"app-only\""),
            "{json}"
        );
        let vuelta: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(vuelta.detail(), NotificationDetail::AppOnly);

        cfg.set_detail(NotificationDetail::All);
        assert!(!cfg.notification_privacy);
    }

    /// El paquete que se ofrece al actualizar sale de `/etc/os-release`, y
    /// equivocarse ahí es ofrecerle un `.deb` a quien usa Fedora.
    #[cfg(target_os = "linux")]
    #[test]
    fn el_paquete_ofrecido_es_el_de_la_familia_de_la_distribucion() {
        let casos = [
            (
                "ID=fedora\nVERSION_ID=44\n",
                ".rpm",
                "Fedora, el equipo de desarrollo",
            ),
            ("ID=debian\n", ".deb", "Debian"),
            // Una derivada se reconoce por su familia, no por su nombre.
            (
                "ID=ubuntu\nID_LIKE=debian\n",
                ".deb",
                "Ubuntu declara su familia",
            ),
            (
                "ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n",
                ".rpm",
                "los valores pueden venir entrecomillados y la familia traer varios",
            ),
            ("ID=manjaro\nID_LIKE=arch\n", ".pkg.tar.zst", "Manjaro"),
            ("ID=arch\n", ".pkg.tar.zst", "Arch"),
            // Sin familia conocida, el AppImage: es el único que no necesita
            // gestor de paquetes.
            (
                "ID=void\n",
                ".AppImage",
                "una distribución que no está en la lista",
            ),
            ("", ".AppImage", "sin fichero que leer"),
            (
                "PRETTY_NAME=\"Algo\"\n# ID=fedora comentado\n",
                ".AppImage",
                "nada que parsear",
            ),
        ];
        for (os_release, esperado, caso) in casos {
            assert_eq!(package_suffix_from(os_release), esperado, "{caso}");
        }
    }

    /// Sin `config.json` se arranca con `AppConfig::default()`, y eso tiene
    /// que valer lo mismo que leer un JSON vacío: es la misma frase dicha en
    /// dos sitios, y se separaron.
    #[test]
    fn la_configuracion_de_una_instalacion_nueva_es_la_documentada() {
        let por_defecto = AppConfig::default();
        let desde_json: AppConfig = serde_json::from_str("{}").unwrap();

        for (nombre, a, b) in [
            (
                "bandeja al cerrar",
                por_defecto.close_to_tray,
                desde_json.close_to_tray,
            ),
            (
                "notificaciones",
                por_defecto.notifications,
                desde_json.notifications,
            ),
            (
                "privacidad",
                por_defecto.notification_privacy,
                desde_json.notification_privacy,
            ),
            ("autoarranque", por_defecto.autostart, desde_json.autostart),
            (
                "volcado de medios",
                por_defecto.save_failed_media,
                desde_json.save_failed_media,
            ),
            ("corrector", por_defecto.spell_check, desde_json.spell_check),
        ] {
            assert_eq!(a, b, "{nombre}: los dos caminos deben coincidir");
        }
        assert_eq!(por_defecto.icon, desde_json.icon, "icono");
        assert_eq!(
            por_defecto.icon, DEFAULT_ICON,
            "y es el icono elegido por defecto"
        );

        // Y lo que de verdad importa de esos valores:
        assert!(
            por_defecto.close_to_tray,
            "cerrar la ventana deja la app en la bandeja"
        );
        assert!(por_defecto.notifications, "una app de mensajería avisa");
        assert!(por_defecto.spell_check, "el corrector viene puesto");
        assert!(
            !por_defecto.autostart,
            "pero no se cuela en el arranque del equipo"
        );
        assert!(
            !por_defecto.save_failed_media,
            "ni guarda vídeos de nadie sin que se lo pidan"
        );
    }

    /// El visor de ajustes enseña el final del registro, que llega a varios
    /// megas: ni se lee entero ni se devuelve más de lo pedido.
    #[test]
    fn la_cola_del_registro_devuelve_las_ultimas_lineas() {
        let dir = carpeta_de_prueba("cola");
        let path = dir.join("wrusp.log");
        let contenido: String = (1..=500).map(|n| format!("línea {n}\n")).collect();
        fs::write(&path, &contenido).unwrap();

        let cola = tail_of_file(&path, 3).unwrap();
        assert_eq!(cola, "línea 498\nlínea 499\nlínea 500");

        // Más líneas de las que hay: se devuelve lo que hay, entero y en orden.
        let todo = tail_of_file(&path, 10_000).unwrap();
        assert_eq!(todo.lines().count(), 500, "no se pierde ninguna");
        assert!(todo.starts_with("línea 1\n"), "empieza por el principio");

        // Un fichero más grande que el trozo de lectura obliga a retroceder
        // varias veces: es el caso que tiene el registro real.
        let gordo = dir.join("gordo.log");
        let relleno: String = (1..=20_000).map(|n| format!("ruido {n}\n")).collect();
        fs::write(&gordo, &relleno).unwrap();
        assert!(
            relleno.len() as u64 > TAIL_CHUNK,
            "el banco tiene que cruzar un trozo"
        );
        let cola = tail_of_file(&gordo, 2).unwrap();
        assert_eq!(cola, "ruido 19999\nruido 20000");

        assert!(tail_of_file(&dir.join("no-existe.log"), 5).is_err());
        let _ = fs::remove_dir_all(dir);
    }

    /// El informe se pega en incidencias públicas: lo que no puede llevar es
    /// tan importante como lo que lleva.
    #[test]
    fn el_informe_de_diagnostico_no_lleva_datos_personales() {
        let mut diag = SystemDiagnostics {
            webkit_version: "WebKitGTK 2.52.5".into(),
            h264: Presence::Ok,
            h264_decoder_name: "avdec_h264 (FFmpeg / libavcodec)".into(),
            aac: Presence::Ok,
            aac_decoder_name: "avdec_aac (FFmpeg / libavcodec)".into(),
            gstreamer_cache_size: 1024 * 1024,
            profiles_size: 300 * 1024 * 1024,
            log_size: 5 * 1024 * 1024,
            os_info: "linux x86_64".into(),
        };
        let variables = [(
            "GST_PLUGIN_FEATURE_RANK".to_string(),
            "vah264dec:0".to_string(),
        )];
        let informe = report_markdown(
            &diag,
            2,
            "1100×720 px, escala 1",
            "Fedora Linux 44",
            &variables,
            &[("guardado por WirePlumber".to_string(), "nada".to_string())],
        );

        for esperado in [
            env!("CARGO_PKG_VERSION"),
            "Fedora Linux 44",
            "WebKitGTK 2.52.5",
            "avdec_h264",
            "GST_PLUGIN_FEATURE_RANK",
            "300.0 MiB",
        ] {
            assert!(informe.contains(esperado), "debería informar de {esperado}");
        }
        assert!(!informe.contains('@'), "nada que parezca un correo");

        // Sin `gst-inspect-1.0` no se dice «no detectado», que es otra cosa.
        diag.aac = Presence::Unchecked;
        diag.aac_decoder_name.clear();
        diag.h264 = Presence::Missing;
        diag.h264_decoder_name.clear();
        let informe = report_markdown(&diag, 2, "sin ventana", "Fedora Linux 44", &[], &[]);
        assert!(
            informe.contains("**Decodificador AAC:** no comprobado"),
            "{informe}"
        );
        assert!(
            informe.contains("**Decodificador H.264:** no detectado"),
            "{informe}"
        );

        // La carpeta personal lleva el nombre de quien usa el equipo.
        let con_home = anonymize_path(
            "perfiles en /home/aleixenandros/.local/share/wrusp/profiles",
            "/home/aleixenandros",
        );
        assert_eq!(con_home, "perfiles en ~/.local/share/wrusp/profiles");
        // Sin HOME que sustituir, el texto se queda como está en vez de
        // llenarse de tildes.
        assert_eq!(anonymize_path("/usr/share", ""), "/usr/share");
        assert_eq!(anonymize_path("/usr/share", "/"), "/usr/share");
    }

    /// Los idiomas del corrector salen de variables que traen de todo.
    #[test]
    fn los_idiomas_del_corrector_se_limpian_y_no_se_repiten() {
        let casos: [(&[&str], &[&str], &str); 6] = [
            (&["es_ES.UTF-8"], &["es_ES"], "la codificación sobra"),
            (&["ca_ES@valencia"], &["ca_ES"], "la variante también"),
            (&["es-ES"], &["es_ES"], "el guion se normaliza"),
            (
                &["es:en", "es_ES.UTF-8", "en_US"],
                &["es", "en", "es_ES", "en_US"],
                "se conserva el orden de preferencia y no se repite",
            ),
            (&["C", "POSIX", ""], &[], "eso no son idiomas"),
            (
                &["es_ES; rm -rf /", "en_US"],
                &["en_US"],
                "lo que no parece un idioma no llega al motor",
            ),
        ];
        for (entrada, esperado, caso) in casos {
            let crudos: Vec<String> = entrada.iter().map(|s| (*s).to_string()).collect();
            assert_eq!(normalize_languages(&crudos), esperado, "{caso}");
        }
    }

    /// Una ventana recordada en una pantalla que ya no está no puede
    /// restaurarse donde estaba: nacería fuera de la vista.
    #[test]
    fn la_posicion_guardada_solo_vale_si_se_ve_en_alguna_pantalla() {
        // Portátil (0,0 1920x1080) con una pantalla externa a su derecha.
        let dos = [(0, 0, 1920, 1080), (1920, 0, 2560, 1440)];
        let solo_portatil = [(0, 0, 1920, 1080)];

        let casos: [(Rect, &[Rect], bool, &str); 7] = [
            ((100, 100, 1100, 720), &dos, true, "dentro del portátil"),
            ((2200, 300, 1100, 720), &dos, true, "dentro de la externa"),
            (
                (2200, 300, 1100, 720),
                &solo_portatil,
                false,
                "en la externa, que ya no está conectada",
            ),
            (
                (1870, 200, 1100, 720),
                &solo_portatil,
                false,
                "a caballo, pero solo asoman 50 px: no hay de dónde agarrarla",
            ),
            (
                (1600, 200, 1100, 720),
                &solo_portatil,
                true,
                "a caballo con un trozo suficiente dentro",
            ),
            (
                (-1100, 0, 1100, 720),
                &dos,
                false,
                "justo a la izquierda de todo",
            ),
            ((0, 0, 1100, 720), &[], false, "sin pantallas que consultar"),
        ];
        for (ventana, monitores, esperado, caso) in casos {
            assert_eq!(geometry_on_screen(ventana, monitores), esperado, "{caso}");
        }
    }

    /// Por este comando pasan direcciones que vienen de la API de GitHub, así
    /// que la comprobación es la única frontera entre «abrir el proyecto» y
    /// «abrir lo que sea».
    #[test]
    fn open_external_solo_abre_el_repositorio_del_proyecto() {
        let permitidas = [
            "https://github.com/Aleixenandros/Wrusp",
            "https://github.com/Aleixenandros/Wrusp/releases",
            "https://github.com/Aleixenandros/Wrusp/releases/tag/v0.4.17",
            "https://github.com/Aleixenandros/Wrusp/releases/download/v0.4.17/Wrusp-0.4.17-1.x86_64.rpm",
            "https://github.com/Aleixenandros/Wrusp/blob/main/LICENSE",
        ];
        for url in permitidas {
            assert!(external_url_allowed(url), "debería permitirse: {url}");
        }

        let prohibidas = [
            // Las dos que colaba el `starts_with` anterior: otro repositorio y
            // otro anfitrión que empiezan igual.
            "https://github.com/Aleixenandros/Wrusp-falso/releases",
            "https://github.com/Aleixenandros/Wruspicito",
            "https://github.com.evil.example/Aleixenandros/Wrusp",
            "https://github.com@otro.example/Aleixenandros/Wrusp",
            // Otro dueño, otro esquema, otro puerto.
            "https://github.com/otro/Wrusp/releases",
            "http://github.com/Aleixenandros/Wrusp",
            "https://github.com:8443/Aleixenandros/Wrusp",
            // Esquemas que no deberían llegar nunca al escritorio.
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,<h1>hola",
            "",
            "no es una dirección",
        ];
        for url in prohibidas {
            assert!(!external_url_allowed(url), "no debería permitirse: {url}");
        }
    }

    /// El nombre de los ficheros publicados tiene que seguir acabando como
    /// dice `package_suffix`, o la descarga que se ofrece no existirá.
    #[cfg(target_os = "linux")]
    #[test]
    fn los_sufijos_casan_con_los_nombres_que_publica_el_empaquetado() {
        let publicados = [
            "Wrusp-0.4.16-1.x86_64.rpm",
            "Wrusp_0.4.16_amd64.deb",
            "Wrusp-0.4.16-1-x86_64.pkg.tar.zst",
            "Wrusp_0.4.16_amd64.AppImage",
        ];
        for sufijo in [".rpm", ".deb", ".pkg.tar.zst", ".AppImage"] {
            let casan = publicados.iter().filter(|n| n.ends_with(sufijo)).count();
            assert_eq!(
                casan, 1,
                "{sufijo} tiene que casar con un fichero y solo uno"
            );
        }
    }
}
