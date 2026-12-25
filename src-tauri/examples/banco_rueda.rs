//! Banco de la rueda: subir por una conversación mientras se cargan mensajes
//! antiguos, ¿deja la vista donde estaba?
//!
//! La maqueta hace lo que `WAWebConversationMsgs`: a menos de 300 px del borde
//! superior pide un bloque, lo pone delante y recoloca `scrollTop` a mano. La
//! rueda son eventos GTK de verdad, porque el fallo está en la animación del
//! motor y un `scrollTo` desde la página no lo reproduce (ADR-071).
//!
//! Cien pasos de rueda recorren como mucho 7.800 px. Cada salto añade un
//! bloque entero, unos 5.000 px, así que basta mirar el recorrido total.
//!
//! ```sh
//! cargo run --example banco_rueda
//! ```
//!
//! `wrusp` usa los ajustes de la aplicación y tiene que pasar. `motor` deja el
//! anclaje puesto y es el control: si deja de saltar, WebKitGTK lo ha
//! arreglado y `src/anclaje.rs` sobra. Necesita sesión gráfica; sin molestar:
//! `dbus-run-session -- mutter --headless --wayland --no-x11
//! --virtual-monitor 1920x1080 -- cargo run --example banco_rueda`.

#[cfg(target_os = "linux")]
#[path = "../src/anclaje.rs"]
mod anclaje;

#[cfg(target_os = "linux")]
mod banco {
    use gtk::prelude::*;
    use std::time::Duration;
    use webkit2gtk::{SettingsExt, WebView, WebViewExt};

    const PASOS: u32 = 100;
    /// 78 px por paso, más holgura para la inercia.
    const TOPE: i64 = 8_600;
    const ESPERAS: [u32; 3] = [60, 120, 300];

    const PAGINA: &str = r#"<!doctype html><meta charset="utf-8"><style>
body { margin: 0 } #c { position: absolute; inset: 0; overflow-y: auto }
.m { margin: 6px; background: #cfe; box-sizing: border-box }
</style><div id="c"><div id="l"></div></div><script>
const c = document.getElementById('c'), l = document.getElementById('l');
let n = 0, cargando = false, cargas = 0;
function bloque() {
  const nuevos = [];
  for (let i = 0; i < 40; i++, n++) {
    const d = document.createElement('div');
    d.className = 'm'; d.textContent = 'mensaje ' + n;
    d.style.height = (40 + (n * 73) % 160) + 'px';
    nuevos.unshift(d);
  }
  l.prepend(...nuevos);
}
bloque();
c.scrollTop = c.scrollHeight;
const inicio = c.scrollHeight - c.scrollTop;
c.addEventListener('scroll', () => {
  if (cargando || c.scrollTop >= 300) return;
  cargando = true;
  setTimeout(() => {
    const a = l.firstChild;
    const bajo = c.scrollTop + c.clientHeight - (a.offsetTop + a.clientHeight);
    bloque();
    c.scrollTop = a.offsetTop + a.clientHeight + bajo - c.clientHeight;
    cargas++; cargando = false;
  }, ESPERA);
});
window.fin = () => { document.title = 'FIN:' + Math.round(c.scrollHeight - c.scrollTop - inicio) + '|' + cargas; };
</script>"#;

    fn paso_de_rueda(vista: &WebView) {
        use gtk::gdk::ffi;
        use gtk::glib::translate::ToGlibPtr;
        let Some(ventana) = vista.window() else {
            return;
        };
        let Some(puntero) = gtk::gdk::Display::default()
            .and_then(|d| d.default_seat())
            .and_then(|s| s.pointer())
        else {
            return;
        };
        // SAFETY: `gdk_event_new` reserva el evento; la referencia de la
        // ventana pasa a él y `gdk_event_free` suelta ambos.
        unsafe {
            let evento = ffi::gdk_event_new(ffi::GDK_SCROLL);
            let rueda = evento as *mut ffi::GdkEventScroll;
            (*rueda).window = ventana.to_glib_full();
            (*rueda).time = (gtk::glib::monotonic_time() / 1000) as u32;
            (*rueda).x = 400.0;
            (*rueda).y = 350.0;
            (*rueda).x_root = 400.0;
            (*rueda).y_root = 350.0;
            (*rueda).direction = ffi::GDK_SCROLL_SMOOTH;
            (*rueda).delta_y = -1.0;
            ffi::gdk_event_set_device(evento, puntero.to_glib_none().0);
            gtk::ffi::gtk_main_do_event(evento);
            ffi::gdk_event_free(evento);
        }
    }

    fn hija(con_arreglo: bool, espera: &str) {
        gtk::init().expect("no hay sesión gráfica");
        let vista = WebView::new();
        let ajustes = WebViewExt::settings(&vista).expect("sin ajustes");
        ajustes.set_enable_smooth_scrolling(true);
        if con_arreglo && !super::anclaje::apagar(&ajustes) {
            println!("SIN-ANCLAJE");
        }
        let ventana = gtk::Window::new(gtk::WindowType::Toplevel);
        ventana.set_default_size(900, 700);
        ventana.add(&vista);
        ventana.show_all();
        vista.connect_title_notify(|v| {
            if let Some(t) = v.title().filter(|t| t.starts_with("FIN:")) {
                println!("{t}");
                gtk::main_quit();
            }
        });
        vista.load_html(&PAGINA.replace("ESPERA", espera), Some("http://127.0.0.1/"));
        gtk::glib::timeout_add_local_once(Duration::from_millis(1500), move || {
            let mut dados = 0;
            gtk::glib::timeout_add_local(Duration::from_millis(50), move || {
                paso_de_rueda(&vista);
                dados += 1;
                if dados < PASOS {
                    return gtk::glib::ControlFlow::Continue;
                }
                let vista = vista.clone();
                gtk::glib::timeout_add_local_once(Duration::from_millis(1500), move || {
                    vista.evaluate_javascript(
                        "fin()",
                        None,
                        None,
                        gtk::gio::Cancellable::NONE,
                        |_| {},
                    );
                });
                gtk::glib::ControlFlow::Break
            });
        });
        gtk::glib::timeout_add_seconds_local_once(25, gtk::main_quit);
        gtk::main();
    }

    pub fn main() {
        if let Ok(orden) = std::env::var("WRUSP_BANCO_RUEDA_HIJA") {
            let (variante, espera) = orden.split_once(':').expect("variante:espera");
            hija(variante == "wrusp", espera);
            return;
        }
        let yo = std::env::current_exe().expect("sin ejecutable");
        let mut hijas = Vec::new();
        for variante in ["wrusp", "motor"] {
            for espera in ESPERAS {
                let proceso = std::process::Command::new(&yo)
                    .env("WRUSP_BANCO_RUEDA_HIJA", format!("{variante}:{espera}"))
                    .stdout(std::process::Stdio::piped())
                    .spawn()
                    .expect("no arranca la variante");
                hijas.push((variante, espera, proceso));
            }
        }
        let mut fallos = 0;
        for (variante, espera, proceso) in hijas {
            let salida = proceso.wait_with_output().expect("sin salida");
            let texto = String::from_utf8_lossy(&salida.stdout);
            let medido = texto
                .lines()
                .find_map(|l| l.strip_prefix("FIN:"))
                .and_then(|l| l.split_once('|'))
                .and_then(|(r, c)| Some((r.parse::<i64>().ok()?, c.parse::<u32>().ok()?)));
            // Sin recorrido o sin cargas, la prueba no ha probado nada.
            let bien = matches!(medido, Some((r, c)) if r > 0 && r <= TOPE && c > 0);
            let veredicto = match (variante, bien) {
                (_, true) => "bien",
                ("motor", false) => "salta (control)",
                _ => {
                    fallos += 1;
                    "FALLO"
                }
            };
            println!("{variante:<6} carga en {espera:>3} ms · recorrido y cargas {medido:?} · {veredicto}");
        }
        std::process::exit(i32::from(fallos > 0));
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    banco::main();
}
