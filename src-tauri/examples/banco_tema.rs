//! Banco del tema de las vistas de WhatsApp (A09, ADR-073).
//!
//! WhatsApp Web lee su tema de `localStorage` al arrancar, así que Wrusp se lo
//! deja escrito con un guion que corre antes que la página. Ese guion se
//! registra **una vez**, al crear la vista, con el tema de ese momento; hasta
//! la 0.4.26, si el tema se cambiaba después, la primera recarga —un F5—
//! volvía a escribir el del arranque. Y hasta la 0.7.3 cada cambio recargaba
//! la vista, también con la copia del historial a medias.
//!
//! Este banco usa los guiones de verdad, sacados de `theme.rs`, contra una
//! página con las piezas del tema de WhatsApp, en tres situaciones:
//!
//! - **chats**: la pantalla de chats atiende el aviso `applyTheme`.
//! - **qr**: nadie lo atiende; Wrusp llama a las funciones de WhatsApp.
//! - **sin piezas**: WhatsApp ha cambiado por dentro. El tema no se ve hasta
//!   la próxima carga, pero tampoco se recarga nada.
//!
//! En cada una: claro → (cambio) oscuro → (F5) → (cambio) automático → (F5) →
//! (cambio) claro → (F5). Se comprueba el tema que hay puesto y que **solo F5
//! recarga**.
//!
//! La página se sirve desde un puerto local —una recarga necesita una
//! dirección a la que volver— y no sale nada a la red. Necesita sesión
//! gráfica y tarda unos veinte segundos:
//!
//! ```sh
//! cargo run --example banco_tema
//! ```

use gtk::prelude::*;
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::rc::Rc;
use webkit2gtk::{
    SettingsExt, UserContentInjectedFrames, UserContentManager, UserContentManagerExt, UserScript,
    UserScriptInjectionTime, WebView, WebViewExt,
};

/// Un guion del tema tal cual lo usa Wrusp, sacado de su fuente.
fn guion(nombre: &str) -> String {
    let fuente = include_str!("../src/theme.rs");
    let marca = format!("const {nombre}: &str = r#\"");
    let inicio = fuente.find(&marca).expect("el guion cambió de sitio") + marca.len();
    let resto = &fuente[inicio..];
    // Las formas en que `theme.rs` los rellena. Si cambian, este banco tiene
    // que cambiar con ellas.
    assert!(
        fuente.contains(r#".replace("__CAMBIO__", "null")"#)
            && fuente.contains("[THEME_JS, HOT_THEME_JS]"),
        "theme.rs ya no rellena los guiones como aquí"
    );
    resto[..resto.find("\"#;").expect("sin cierre")].to_string()
}

/// Como `theme::whatsapp_init_script`: el que se registra al crear la vista.
fn de_inicio(tema: &str) -> String {
    guion("THEME_JS")
        .replace("__CAMBIO__", "null")
        .replace("__TEMA__", &format!("'{tema}'"))
}

/// Como `theme::whatsapp_change_script`: el que se evalúa al cambiar de tema.
fn de_cambio(tema: &str) -> String {
    let tema = format!("'{tema}'");
    [guion("THEME_JS"), guion("HOT_THEME_JS")]
        .join("\n")
        .replace("__CAMBIO__", &tema)
        .replace("__TEMA__", &tema)
}

/// Las piezas del tema de WhatsApp, con sus nombres y su forma de guardar. El
/// título dice cuántas cargas van y qué tema hay puesto.
const PAGINA: &str = r#"<!doctype html><meta charset="utf-8"><title>cargando</title><body>
<script>
  const modo = location.pathname.slice(1);
  // Como WhatsApp, lee cada ajuste del disco una vez y luego lo tiene en memoria.
  const memoria = {};
  const leer = (k) => {
    if (!(k in memoria)) memoria[k] = JSON.parse(localStorage.getItem(k));
    return memoria[k];
  };
  const guardar = (k, v) => { memoria[k] = v; localStorage.setItem(k, JSON.stringify(v)); };
  const cargas = (Number(sessionStorage.getItem('cargas')) || 0) + 1;
  sessionStorage.setItem('cargas', cargas);
  const sistema = { getCurrentTheme: () => matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light' };
  const prefs = {
    getSystemThemeMode: () => leer('system-theme-mode') !== false,
    setSystemThemeMode: (v) => guardar('system-theme-mode', v),
    getTheme: () => leer('theme') || 'light',
  };
  const contexto = {
    getTheme: () => prefs.getSystemThemeMode() ? sistema.getCurrentTheme() : prefs.getTheme(),
    setTheme: (t) => { guardar('theme', t); pintar(t); },
  };
  const pintar = (t) => {
    document.body.classList.toggle('dark', t === 'dark');
    document.title = `WRUSP:${cargas}:${prefs.getSystemThemeMode() ? 'automático' : t}`;
  };
  let espera;
  const emisor = { trigger: (que, valor) => {
    if (modo !== 'chats' || que !== 'applyTheme') return;
    clearTimeout(espera);
    espera = setTimeout(() => {
      prefs.setSystemThemeMode(valor === 0);
      contexto.setTheme(valor === 0 ? sistema.getCurrentTheme() : valor === 1 ? 'light' : 'dark');
    }, 1000);
  } };
  const piezas = {
    WAWebThemeContext: contexto, WAWebUserPrefsGeneral: prefs,
    WAWebSystemTheme: { default: sistema }, WAWebSettingsSyncEventEmitter: { default: emisor },
  };
  window.require = (n) => {
    if (modo === 'sin-piezas' || !piezas[n]) throw new Error('Requiring unknown module "' + n + '"');
    return piezas[n];
  };
  pintar(contexto.getTheme());
</script>"#;

fn servir(pagina: &'static str) -> u16 {
    let oyente = std::net::TcpListener::bind("127.0.0.1:0").expect("sin puerto local");
    let puerto = oyente.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for conexion in oyente.incoming().flatten() {
            let mut lector = BufReader::new(&conexion);
            let mut linea = String::new();
            while lector.read_line(&mut linea).is_ok_and(|n| n > 2) {
                linea.clear();
            }
            let mut salida = &conexion;
            let _ = write!(
                salida,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{pagina}",
                pagina.len()
            );
        }
    });
    puerto
}

/// Lo que se hace en cada paso.
#[derive(Clone, Copy)]
enum Paso {
    Nada,
    Cambiar(&'static str),
    Recargar,
}

/// Qué se hace, qué tema tiene que haber después y cuántas cargas van.
const PASOS: [(&str, Paso, &str, u32); 7] = [
    ("la vista nace en claro", Paso::Nada, "light", 1),
    ("se cambia a oscuro", Paso::Cambiar("dark"), "dark", 1),
    ("F5: sigue en oscuro", Paso::Recargar, "dark", 2),
    (
        "se cambia a automático",
        Paso::Cambiar("system"),
        "automático",
        2,
    ),
    ("F5: sigue en automático", Paso::Recargar, "automático", 3),
    ("se cambia a claro", Paso::Cambiar("light"), "light", 3),
    ("F5: sigue en claro", Paso::Recargar, "light", 4),
];

/// Lo que se espera tras cada paso. Wrusp comprueba a los dos segundos si
/// WhatsApp ha atendido el aviso.
const ESPERA_MS: u64 = 2600;

fn main() {
    gtk::init().expect("no hay sesión gráfica");
    let puerto = servir(PAGINA);
    let modos = ["chats", "qr", "sin-piezas"];
    let vistos: Rc<RefCell<Vec<Vec<String>>>> =
        Rc::new(RefCell::new(vec![Vec::new(); modos.len()]));

    // Las tres situaciones a la vez, cada una con su sesión.
    for (i, modo) in modos.iter().enumerate() {
        // La vista nace con el tema claro, como una cuenta abierta al arrancar.
        let inyectados = UserContentManager::new();
        inyectados.add_script(&UserScript::new(
            &de_inicio("light"),
            UserContentInjectedFrames::TopFrame,
            UserScriptInjectionTime::Start,
            &[],
            &[],
        ));
        let ventana = gtk::Window::new(gtk::WindowType::Toplevel);
        ventana.set_default_size(480, 160);
        let vista: WebView = gtk::glib::Object::builder()
            .property("web-context", webkit2gtk::WebContext::new_ephemeral())
            .property("user-content-manager", &inyectados)
            .build();
        if let Some(ajustes) = WebViewExt::settings(&vista) {
            ajustes.set_enable_write_console_messages_to_stdout(true);
            ajustes.set_hardware_acceleration_policy(webkit2gtk::HardwareAccelerationPolicy::Never);
        }
        ventana.add(&vista);
        ventana.show_all();
        vista.load_uri(&format!("http://127.0.0.1:{puerto}/{modo}"));

        let vistos = vistos.clone();
        let mut paso = 0;
        gtk::glib::timeout_add_local(std::time::Duration::from_millis(ESPERA_MS), move || {
            vistos.borrow_mut()[i].push(vista.title().map(String::from).unwrap_or_default());
            paso += 1;
            match PASOS.get(paso).map(|p| p.1) {
                Some(Paso::Cambiar(tema)) => {
                    // Lo que hace `theme::apply_theme` con cada vista abierta.
                    vista.evaluate_javascript(
                        &de_cambio(tema),
                        None,
                        None,
                        gtk::gio::Cancellable::NONE,
                        |_| {},
                    );
                }
                Some(Paso::Recargar) => vista.reload(),
                Some(Paso::Nada) => {}
                None => {
                    if vistos.borrow().iter().all(|v| v.len() >= PASOS.len()) {
                        gtk::main_quit();
                    }
                    return gtk::glib::ControlFlow::Break;
                }
            }
            gtk::glib::ControlFlow::Continue
        });
    }

    gtk::glib::timeout_add_seconds_local(40, || {
        gtk::main_quit();
        gtk::glib::ControlFlow::Break
    });
    gtk::main();

    let vistos = vistos.borrow();
    let mut fallos = 0;
    for (modo, vistos) in modos.iter().zip(vistos.iter()) {
        println!("\n{modo}");
        let mut anterior = "light";
        for (i, (que, paso, tema, cargas)) in PASOS.iter().enumerate() {
            // Sin piezas, un cambio no se ve hasta que se recarga.
            let tema = match paso {
                Paso::Cambiar(_) if *modo == "sin-piezas" => anterior,
                _ => tema,
            };
            anterior = tema;
            let esperado = format!("WRUSP:{cargas}:{tema}");
            match vistos.get(i) {
                Some(visto) if *visto == esperado => println!("   OK {que}"),
                visto => {
                    fallos += 1;
                    println!(
                        "   FALLO {que}: «{}» y se esperaba «{esperado}» (cargas y tema)",
                        visto.map_or("nada", |v| v)
                    );
                }
            }
        }
    }
    println!();
    let pasos = PASOS.len() * modos.len();
    if fallos > 0 {
        println!("{fallos} de {pasos} paso(s) con fallos");
        std::process::exit(1);
    }
    println!("Todo bien ({pasos} pasos).");
}
