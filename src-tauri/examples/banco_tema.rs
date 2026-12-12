//! Banco del tema de las vistas de WhatsApp (A09).
//!
//! WhatsApp Web lee su tema de `localStorage` al arrancar, así que Wrusp se lo
//! deja escrito con un guion que corre antes que la página. Ese guion se
//! registra **una vez**, al crear la vista, con el tema de ese momento; hasta
//! la 0.4.26, si el tema se cambiaba después, la primera recarga —un F5—
//! volvía a escribir el del arranque. Se pasaba a oscuro y, al recargar,
//! WhatsApp amanecía en claro.
//!
//! Este banco hace justo eso con el guion de verdad, sacado de `theme.rs`: una
//! vista que nace en claro, a la que se le cambia el tema como lo cambia
//! Ajustes y que luego se recarga. Tras cada carga la página dice qué tema
//! encontró, y tiene que ser siempre el último elegido:
//!
//! claro → (cambio) oscuro → (F5) oscuro → (cambio) automático → (F5)
//! automático → (cambio) claro → (F5) claro.
//!
//! La página se sirve desde un puerto local —una recarga necesita una
//! dirección a la que volver— y no sale nada a la red. Necesita sesión
//! gráfica:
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

/// El guion del tema tal cual lo inyecta Wrusp, sacado de su fuente.
fn guion() -> String {
    let fuente = include_str!("../src/theme.rs");
    let marca = "const THEME_JS: &str = r#\"";
    let inicio = fuente.find(marca).expect("THEME_JS cambió de sitio") + marca.len();
    let resto = &fuente[inicio..];
    // Las dos formas en que `theme.rs` lo rellena. Si cambian, este banco
    // tiene que cambiar con ellas.
    assert!(
        fuente.contains(r#".replace("__CAMBIO__", "null")"#),
        "whatsapp_init_script ya no rellena el guion como aquí"
    );
    resto[..resto.find("\"#;").expect("sin cierre")].to_string()
}

/// Como `theme::whatsapp_init_script`: el que se registra al crear la vista.
fn de_inicio(tema: &str) -> String {
    guion()
        .replace("__CAMBIO__", "null")
        .replace("__TEMA__", &format!("'{tema}'"))
}

/// Como `theme::whatsapp_change_script`: el que se evalúa al cambiar de tema.
fn de_cambio(tema: &str) -> String {
    let tema = format!("'{tema}'");
    guion()
        .replace("__CAMBIO__", &tema)
        .replace("__TEMA__", &tema)
}

/// Lo que haría WhatsApp: leer su tema al arrancar. Lo dice por el título.
const PAGINA: &str = r#"<!doctype html><meta charset="utf-8"><title>cargando</title>
<script>
  let tema = localStorage.getItem('theme');
  tema = tema === null ? 'automático' : JSON.parse(tema);
  document.title = 'WRUSP:' + tema;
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

/// Qué se hace tras cada carga, y qué tema tiene que haber encontrado.
enum Paso {
    Cambiar(&'static str),
    Recargar,
    Terminar,
}

fn main() {
    gtk::init().expect("no hay sesión gráfica");
    let puerto = servir(PAGINA);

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
    let vista = WebView::with_user_content_manager(&inyectados);
    if let Some(ajustes) = WebViewExt::settings(&vista) {
        ajustes.set_enable_write_console_messages_to_stdout(true);
        ajustes.set_hardware_acceleration_policy(webkit2gtk::HardwareAccelerationPolicy::Never);
    }
    ventana.add(&vista);
    ventana.show_all();

    let guion_de_pasos = [
        ("la vista nace en claro", "light", Paso::Cambiar("dark")),
        ("se cambia a oscuro", "dark", Paso::Recargar),
        ("F5: sigue en oscuro", "dark", Paso::Cambiar("system")),
        ("se cambia a automático", "automático", Paso::Recargar),
        (
            "F5: sigue en automático",
            "automático",
            Paso::Cambiar("light"),
        ),
        ("se cambia a claro", "light", Paso::Recargar),
        ("F5: sigue en claro", "light", Paso::Terminar),
    ];
    let vistos: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let vistos_carga = vistos.clone();
    let pasos = Rc::new(guion_de_pasos);
    let pasos_carga = pasos.clone();
    vista.connect_title_notify(move |v| {
        let Some(titulo) = v.title() else { return };
        let Some(tema) = titulo.strip_prefix("WRUSP:") else {
            return;
        };
        let hechos = {
            let mut vistos = vistos_carga.borrow_mut();
            vistos.push(tema.to_string());
            vistos.len()
        };
        match pasos_carga.get(hechos - 1).map(|p| &p.2) {
            Some(Paso::Cambiar(tema)) => {
                // Lo que hace `theme::apply_theme` con cada vista abierta.
                v.evaluate_javascript(
                    &de_cambio(tema),
                    None,
                    None,
                    gtk::gio::Cancellable::NONE,
                    |_| {},
                );
            }
            Some(Paso::Recargar) => v.reload(),
            Some(Paso::Terminar) | None => gtk::main_quit(),
        }
    });
    vista.load_uri(&format!("http://127.0.0.1:{puerto}/"));

    gtk::glib::timeout_add_seconds_local(20, || {
        gtk::main_quit();
        gtk::glib::ControlFlow::Break
    });
    gtk::main();

    let vistos = vistos.borrow();
    let mut fallos = 0;
    println!();
    for (i, (que, esperado, _)) in pasos.iter().enumerate() {
        match vistos.get(i) {
            Some(tema) if tema == esperado => println!("   OK {que}"),
            Some(tema) => {
                fallos += 1;
                println!("   FALLO {que}: WhatsApp encontró «{tema}» y se esperaba «{esperado}»");
            }
            None => {
                fallos += 1;
                println!("   FALLO {que}: la página no llegó a cargar");
            }
        }
    }
    println!();
    if fallos > 0 {
        println!("{fallos} de {} paso(s) con fallos", pasos.len());
        std::process::exit(1);
    }
    println!("Todo bien ({} pasos).", pasos.len());
}
