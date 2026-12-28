//! Vigila que la carga de WhatsApp deje algo en la vista de cada cuenta.
//!
//! El motor da una carga por «terminada» también cuando se ha cortado o
//! cancelado a medias: queda un documento sin `<body>`, la ventana entera en
//! blanco y ningún aviso. El 28-12-2026 pasó tras una recarga y Wrusp daba la
//! cuenta por abierta. Aquí se mira si hay algo en la página; si no, se recarga
//! una vez y, si sigue igual, se dice en la propia vista con un botón para
//! reintentar (ADR-072).
//!
//! Comprobado de punta a punta con `scripts/prueba-carga.sh`.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib::{self, object::ObjectExt, WeakRef};
use tauri::Manager;
use webkit2gtk::{LoadEvent, NetworkError, WebView, WebViewExt};

use crate::config::ConfigState;
use crate::runtime::{AppHandle, Runtime};
use crate::shell::{self, ViewState};
use crate::theme;

/// Lo que se espera tras una carga antes de mirar la página, y entre una
/// mirada y la siguiente. WhatsApp puede vaciar el árbol un momento al
/// arrancar, así que solo cuenta si está vacía las dos veces.
const SETTLE: Duration = Duration::from_millis(1500);

/// A partir de cuándo una carga que no termina, y de la que no ha llegado
/// nada, se da por atascada.
const STUCK: Duration = Duration::from_secs(45);

/// ¿Está la página vacía? La de error del motor también cuenta: es texto
/// suelto, sin un solo elemento.
const IS_BLANK: &str = r#"(() => {
  const invisibles = ['SCRIPT', 'STYLE', 'LINK', 'META', 'NOSCRIPT', 'TEMPLATE'];
  return !document.body
    || ![...document.body.children].some((e) => !invisibles.includes(e.tagName));
})()"#;

/// Por dónde va la carga de una vista.
#[derive(Default)]
struct Load {
    /// Número de carga: una comprobación de la anterior ya no vale.
    turn: u64,
    finished: bool,
    /// Ya se recargó sola y todavía no se ha visto una página buena.
    retried: bool,
    /// Lo último que dijo el motor de esta carga, para el registro.
    reason: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
enum Remedy {
    Reload,
    Notice,
}

impl Load {
    fn start(&mut self) -> u64 {
        self.turn += 1;
        self.finished = false;
        self.turn
    }

    /// Qué hacer con una página vacía: recargar una sola vez, para no entrar
    /// en bucle si el fallo sigue ahí.
    fn blank(&mut self) -> Remedy {
        if std::mem::replace(&mut self.retried, true) {
            Remedy::Notice
        } else {
            Remedy::Reload
        }
    }

    fn good(&mut self) {
        self.retried = false;
        self.reason = None;
    }
}

/// Sigue la carga de la vista de una cuenta con las señales del motor.
///
/// `load-failed` es la única forma de saber que WhatsApp no ha cargado: el
/// motor enseña entonces su página de error y da la carga por «terminada».
/// Que una navegación se convierta en descarga, o que se cancele, también
/// pasa por esa señal y no tiene por qué ser un fallo: ahí se anota el motivo
/// y decide lo que quede en la página.
pub fn watch(app: &AppHandle, view: &tauri::Webview<Runtime>, account_id: &str) {
    let (app, id) = (app.clone(), account_id.to_string());
    let _ = view.with_webview(move |platform| {
        let native = platform.inner();
        let watcher = Watcher {
            app,
            id,
            view: native.downgrade(),
            load: Rc::default(),
        };
        let on_change = watcher.clone();
        native.connect_load_changed(move |_, event| match event {
            LoadEvent::Started => {
                shell::set_view_state(&on_change.app, &on_change.id, ViewState::Loading, "");
                let turn = on_change.load.borrow_mut().start();
                on_change.check_in(stuck_after(), turn, true);
            }
            LoadEvent::Finished => {
                shell::view_loaded(&on_change.app, &on_change.id);
                let turn = {
                    let mut load = on_change.load.borrow_mut();
                    load.finished = true;
                    load.turn
                };
                on_change.check_in(SETTLE, turn, false);
            }
            _ => {}
        });
        native.connect_load_failed(move |_, _, _, error| {
            watcher.load.borrow_mut().reason = Some(error.message().to_string());
            if error
                .kind::<NetworkError>()
                .is_some_and(|kind| kind != NetworkError::Cancelled)
            {
                eprintln!("wrusp: una cuenta no ha cargado: {}", error.message());
                shell::set_view_state(&watcher.app, &watcher.id, ViewState::Error, error.message());
            }
            false // la página de error del motor se enseña igual
        });
    });
}

/// Todo corre en el hilo de la interfaz: ni se espera ni se bloquea en él.
#[derive(Clone)]
struct Watcher {
    app: AppHandle,
    id: String,
    view: WeakRef<WebView>,
    load: Rc<RefCell<Load>>,
}

impl Watcher {
    /// Programa la comprobación de una carga. `stuck` es la de una que no
    /// termina: si para entonces ha terminado, no pinta nada.
    fn check_in(&self, wait: Duration, turn: u64, stuck: bool) {
        let watcher = self.clone();
        glib::timeout_add_local_once(wait, move || {
            if stuck && watcher.load.borrow().finished {
                return;
            }
            let again = watcher.clone();
            watcher.if_blank(turn, move || {
                let last = again.clone();
                glib::timeout_add_local_once(SETTLE, move || {
                    let act = last.clone();
                    last.if_blank(turn, move || act.remedy(stuck));
                });
            });
        });
    }

    /// Mira la página y, si sigue siendo la misma carga y está vacía, sigue.
    fn if_blank(&self, turn: u64, then: impl FnOnce() + 'static) {
        let current = move |watcher: &Watcher| {
            watcher.load.borrow().turn == turn
                && shell::view_state(&watcher.app, &watcher.id).0 != ViewState::Closed
        };
        let Some(view) = self.view.upgrade().filter(|_| current(self)) else {
            return;
        };
        let watcher = self.clone();
        view.evaluate_javascript(
            IS_BLANK,
            None,
            None,
            gtk::gio::Cancellable::NONE,
            move |r| {
                if !current(&watcher) {
                    return;
                }
                match r {
                    Ok(value) if javascriptcore::ValueExt::to_boolean(&value) => then(),
                    Ok(_) => watcher.load.borrow_mut().good(),
                    // Sin respuesta no se sabe nada: mejor no tocar la página.
                    Err(_) => {}
                }
            },
        );
    }

    fn remedy(&self, stuck: bool) {
        let Some(view) = self.view.upgrade() else {
            return;
        };
        let (remedy, reason) = {
            let mut load = self.load.borrow_mut();
            (load.blank(), load.reason.take())
        };
        let reason = reason.unwrap_or_else(|| {
            if stuck {
                "la carga no termina".into()
            } else {
                "el motor no dio ningún error".into()
            }
        });
        match remedy {
            Remedy::Reload => {
                eprintln!("wrusp: la página de una cuenta quedó vacía ({reason}): se recarga");
                view.reload_bypass_cache();
            }
            Remedy::Notice => {
                eprintln!("wrusp: la página de una cuenta sigue vacía ({reason}): se avisa");
                // Antes de parar: al parar, el motor da la carga por terminada.
                shell::set_view_state(&self.app, &self.id, ViewState::Error, &reason);
                if stuck {
                    view.stop_loading();
                }
                let mode = self.app.state::<ConfigState>().0.lock().unwrap().theme;
                view.evaluate_javascript(
                    &notice(theme::is_dark(&self.app, mode)),
                    None,
                    None,
                    gtk::gio::Cancellable::NONE,
                    |_| {},
                );
            }
        }
    }
}

/// Con el arnés de pruebas la espera se acorta con `WRUSP_TEST_CARGA_ATASCADA`
/// (segundos). Nunca en release.
fn stuck_after() -> Duration {
    #[cfg(debug_assertions)]
    if let Some(seconds) = std::env::var("WRUSP_TEST_CARGA_ATASCADA")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        return Duration::from_secs(seconds);
    }
    STUCK
}

/// El aviso, dentro de la propia vista. Los estilos van por `style` y el botón
/// con un escuchador porque la política de contenido de WhatsApp, que sigue en
/// vigor en un documento cortado, no deja pasar los que van en el HTML.
fn notice(dark: bool) -> String {
    let (background, text) = if dark {
        ("#161717", "#f7f8fa")
    } else {
        ("#ffffff", "#1c1e21")
    };
    format!(
        r#"(() => {{
  const raiz = document.documentElement || document.appendChild(document.createElement('html'));
  const cuerpo = document.body || raiz.appendChild(document.createElement('body'));
  const crear = (etiqueta, texto, estilo) => {{
    const e = document.createElement(etiqueta);
    e.textContent = texto;
    Object.assign(e.style, estilo);
    return e;
  }};
  const caja = crear('main', '', {{
    position: 'fixed', inset: '0', display: 'flex', flexDirection: 'column', gap: '12px',
    alignItems: 'center', justifyContent: 'center', padding: '24px', textAlign: 'center',
    background: '{background}', color: '{text}', font: '15px/1.5 system-ui, sans-serif',
  }});
  caja.id = 'wrusp-carga';
  caja.setAttribute('role', 'alert');
  const boton = crear('button', 'Reintentar', {{
    padding: '10px 24px', border: '0', borderRadius: '24px', font: 'inherit',
    fontWeight: '600', cursor: 'pointer', background: '#1b7f4b', color: '#ffffff',
  }});
  boton.type = 'button';
  boton.addEventListener('click', () => location.reload());
  caja.append(
    crear('h1', 'WhatsApp no ha terminado de cargar', {{ font: 'inherit', fontSize: '20px', fontWeight: '600', margin: '0' }}),
    crear('p', 'Comprueba la conexión y vuelve a intentarlo.', {{ margin: '0 0 8px', maxWidth: '42ch' }}),
    boton,
  );
  cuerpo.replaceChildren(caja);
  boton.focus();
}})()"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn una_pagina_vacia_se_recarga_una_vez_y_luego_se_avisa() {
        let mut load = Load::default();
        load.start();
        assert_eq!(load.blank(), Remedy::Reload);
        load.start();
        assert_eq!(load.blank(), Remedy::Notice);
        // Reintentar a mano y que siga igual no vuelve a recargar sola.
        load.start();
        assert_eq!(load.blank(), Remedy::Notice);
    }

    #[test]
    fn una_pagina_buena_devuelve_la_recarga_automatica() {
        let mut load = Load::default();
        load.start();
        load.blank();
        load.start();
        load.good();
        load.start();
        assert_eq!(load.blank(), Remedy::Reload);
    }
}
