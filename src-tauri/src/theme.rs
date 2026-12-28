//! Tema claro/oscuro/sistema.
//!
//! - Ventana: `set_theme()` de Tauri (afecta a `prefers-color-scheme`).
//! - Ajustes: la propia página aplica `data-theme` en JS.
//! - WhatsApp Web: la web lee su tema de localStorage al arrancar, así que se
//!   fija en un script de inicialización. Al cambiarlo con la cuenta abierta se
//!   le pide a WhatsApp que lo cambie él, como desde sus propios ajustes. **Las
//!   vistas no se recargan**: corta lo que la cuenta esté haciendo, como la
//!   copia del historial o un envío (ADR-073).

use crate::config::{ConfigState, ThemeMode};
use crate::runtime::AppHandle;
use crate::shell;
use tauri::Manager;

pub fn to_tauri_theme(mode: ThemeMode) -> Option<tauri::Theme> {
    match mode {
        ThemeMode::System => None,
        ThemeMode::Light => Some(tauri::Theme::Light),
        ThemeMode::Dark => Some(tauri::Theme::Dark),
    }
}

/// ¿El tema efectivo es oscuro? Con `System`, lo que prefiera el escritorio.
pub fn is_dark(app: &AppHandle, mode: ThemeMode) -> bool {
    match mode {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => system_is_dark(app),
    }
}

// En Linux no se le pregunta a la ventana. Con el tema del sistema,
// `Window::theme()` de tao abre una conexión nueva al bus de sesión y consulta
// el portal de forma síncrona (25 s de plazo para conectar y 5 para la
// respuesta), y aquí se llega desde `refresh_rails`, en el hilo de GTK, con
// cada cambio de no leídos: entrar en un chat. Era el único D-Bus síncrono de
// Wrusp en ese hilo, y el 28-09-2026 la ventana se quedó 30 s sin atender nada
// al entrar en uno (ADR-048). La preferencia la trae `watch_system_theme`
// desde su propio hilo.
#[cfg(target_os = "linux")]
static SYSTEM_DARK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(target_os = "linux")]
fn system_is_dark(_app: &AppHandle) -> bool {
    SYSTEM_DARK.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(not(target_os = "linux"))]
fn system_is_dark(app: &AppHandle) -> bool {
    app.get_window(shell::MAIN_WINDOW)
        .and_then(|w| w.theme().ok())
        .map(|t| t == tauri::Theme::Dark)
        .unwrap_or(false)
}

/// Sigue la preferencia del portal sin bloquear el hilo de GTK.
#[cfg(target_os = "linux")]
pub fn watch_system_theme(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = follow_portal(&app).await {
            eprintln!(
                "wrusp: no se pudo seguir el tema del sistema ({err}); la barra usa el claro"
            );
        }
    });
}

#[cfg(not(target_os = "linux"))]
pub fn watch_system_theme(_app: &AppHandle) {}

#[cfg(target_os = "linux")]
async fn follow_portal(app: &AppHandle) -> zbus::Result<()> {
    use futures_lite::StreamExt;
    use zbus::wire::OwnedVariant;

    const NAMESPACE: &str = "org.freedesktop.appearance";
    const KEY: &str = "color-scheme";

    let conn = crate::mpris::conexion_sesion().await?;
    // La suscripción va antes que la lectura, para no perder un cambio que
    // llegue entre las dos.
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.portal.Settings")
        .member("SettingChanged")
        .add_arg(NAMESPACE)
        .add_arg(KEY)
        .build()?;
    let mut changes = zbus::MessageStream::for_match_rule(rule, &conn, None).await?;

    let reply = conn
        .call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.Settings"),
            "Read",
            &(NAMESPACE, KEY),
        )
        .await?;
    let (value,): (OwnedVariant,) = reply.body().deserialize()?;
    apply_color_scheme(app, &value);

    while let Some(msg) = changes.next().await {
        let Ok(msg) = msg else { continue };
        if let Ok((_, _, value)) = msg.body().deserialize::<(String, String, OwnedVariant)>() {
            apply_color_scheme(app, &value);
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn apply_color_scheme(app: &AppHandle, value: &zbus::wire::Variant) {
    use zbus::wire::Variant;
    // `Read`, el método antiguo del portal, envuelve el valor en otra variante.
    let mut value = value;
    while let Variant::Variant(inner) = value {
        value = inner;
    }
    // 1 es «prefiere oscuro»; 0 (sin preferencia) y 2, claro. Como tao.
    let dark = matches!(value, Variant::U32(1));
    if SYSTEM_DARK.swap(dark, std::sync::atomic::Ordering::Relaxed) != dark {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || shell::refresh_rails(&handle));
    }
}

/// Nombre del tema tal como viaja a la página.
fn mode_name(mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::Dark => "dark",
        ThemeMode::Light => "light",
        ThemeMode::System => "system",
    }
}

/// Fija la preferencia de tema de WhatsApp Web **con el tema vigente**.
///
/// El script de arranque de una vista se registra una sola vez, al crearla,
/// así que lo que lleve escrito es para siempre. El tema que manda es el que
/// Wrusp deja en `sessionStorage`, que sobrevive a las recargas de la vista (F5
/// incluido) y muere con ella; el que va escrito en el script solo vale para la
/// primera carga (A09). `__TEMA__` se sustituye por el tema con el que se crea
/// la vista y `__CAMBIO__`, al cambiarlo con la cuenta abierta, por el nuevo.
///
/// Son las dos claves que usa WhatsApp. Sin la segunda, un «automático» puesto
/// con la cuenta cerrada no quitaba el tema fijo que hubiera guardado.
const THEME_JS: &str = r#"(function () {
  try {
    var cambio = __CAMBIO__;
    var tema = cambio;
    try {
      if (cambio) sessionStorage.setItem('wrusp-tema', cambio);
      else tema = sessionStorage.getItem('wrusp-tema');
    } catch (e) { /* sin almacenamiento de sesión: vale el del script */ }
    if (tema !== 'dark' && tema !== 'light' && tema !== 'system') tema = __TEMA__;
    if (tema === 'system') localStorage.removeItem('theme');
    else localStorage.setItem('theme', JSON.stringify(tema));
    localStorage.setItem('system-theme-mode', JSON.stringify(tema === 'system'));
  } catch (e) { /* sin almacenamiento aún */ }
})();"#;

/// Le pide a WhatsApp que cambie de tema sin recargar.
///
/// `applyTheme` es el aviso con el que WhatsApp aplica un tema que le llega de
/// fuera de su pantalla de ajustes; sus valores son los de `WAWebThemeType`. Lo
/// atiende la pantalla de chats, con un segundo de espera, así que varios
/// cambios seguidos se quedan en uno. Donde no está, como en la del código QR,
/// se llama a las funciones que usaría ella.
///
/// Devuelve `caliente` si WhatsApp tiene las piezas. Si no, el tema ya está
/// guardado y se verá en la próxima carga.
const HOT_THEME_JS: &str = r#"(function (tema) {
  try {
    var pieza = function (nombre) {
      var m = window.require(nombre);
      return m && m.default ? m.default : m;
    };
    var contexto = pieza('WAWebThemeContext');
    var ajustes = pieza('WAWebUserPrefsGeneral');
    var sistema = pieza('WAWebSystemTheme');
    var turno = window.__wruspTema = (window.__wruspTema || 0) + 1;
    var efectivo = function () { return tema === 'system' ? sistema.getCurrentTheme() : tema; };
    var puesto = function () {
      return ajustes.getSystemThemeMode() === (tema === 'system')
        && contexto.getTheme() === efectivo()
        && document.body.classList.contains('dark') === (efectivo() === 'dark');
    };
    var aMano = function () {
      if (window.__wruspTema !== turno || puesto()) return;
      ajustes.setSystemThemeMode(tema === 'system');
      contexto.setTheme(efectivo());
    };
    try {
      pieza('WAWebSettingsSyncEventEmitter')
        .trigger('applyTheme', { system: 0, light: 1, dark: 2 }[tema]);
      setTimeout(aMano, 2000);
    } catch (e) { aMano(); }
    return 'caliente';
  } catch (e) { return String(e); }
})(__TEMA__)"#;

/// Script que se ejecuta antes de que cargue WhatsApp Web.
pub fn whatsapp_init_script(mode: ThemeMode) -> String {
    THEME_JS
        .replace("__CAMBIO__", "null")
        .replace("__TEMA__", &format!("'{}'", mode_name(mode)))
}

/// Script que cambia el tema de una vista ya abierta, sin recargarla.
fn whatsapp_change_script(mode: ThemeMode) -> String {
    let tema = format!("'{}'", mode_name(mode));
    [THEME_JS, HOT_THEME_JS]
        .join("\n")
        .replace("__CAMBIO__", &tema)
        .replace("__TEMA__", &tema)
}

/// El tema que tienen puesto las vistas, para no cambiarlo por nada.
static APPLIED: std::sync::Mutex<Option<ThemeMode>> = std::sync::Mutex::new(None);

#[tauri::command]
pub fn get_theme(state: tauri::State<'_, ConfigState>) -> ThemeMode {
    state.0.lock().unwrap().theme
}

#[tauri::command]
pub fn set_theme(app: AppHandle, theme: ThemeMode) -> Result<(), String> {
    crate::config::mutate(&app, |cfg| {
        cfg.theme = theme;
        Ok(())
    })?;
    apply_theme(&app);
    Ok(())
}

/// Aplica el tema a la ventana, sin tocar las vistas. Es lo que hace falta al
/// arrancar: la vista de cuenta ya nace con el tema puesto por su script de
/// inicialización, y recargarla aquí hacía que la primera cuenta cargase
/// WhatsApp tres veces seguidas (creación, reinicio del proceso web y esta
/// recarga).
pub fn apply_window_theme(app: &AppHandle) {
    let mode = app.state::<ConfigState>().0.lock().unwrap().theme;
    *APPLIED.lock().unwrap() = Some(mode);
    if let Some(window) = app.get_window(shell::MAIN_WINDOW) {
        let _ = window.set_theme(to_tauri_theme(mode));
    }
}

/// Aplica el tema actual a la ventana y a las vistas de WhatsApp abiertas, sin
/// recargarlas. Si el tema no ha cambiado desde la última vez, no las toca.
pub fn apply_theme(app: &AppHandle) {
    let mode = app.state::<ConfigState>().0.lock().unwrap().theme;

    let Some(window) = app.get_window(shell::MAIN_WINDOW) else {
        return;
    };
    let _ = window.set_theme(to_tauri_theme(mode));

    if APPLIED.lock().unwrap().replace(mode) != Some(mode) {
        let script = whatsapp_change_script(mode);
        for view in window.webviews() {
            if view.label() != shell::SETTINGS_VIEW {
                let _ = view.eval_with_callback(&script, |respuesta| {
                    if !respuesta.contains("caliente") {
                        let motivo: String = respuesta.chars().take(120).collect();
                        eprintln!(
                            "wrusp: WhatsApp no ha cambiado de tema en caliente ({motivo}); se verá en la próxima carga"
                        );
                    }
                });
            }
        }
    }

    // Los colores de la barra lateral dependen del tema.
    shell::refresh_rails(app);
}
