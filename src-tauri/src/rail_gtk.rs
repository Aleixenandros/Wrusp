//! Barra lateral nativa (GTK), fuera de las páginas. Solo en Linux.
//!
//! Hasta la 0.4.24 la barra era HTML inyectado en cada vista: `#app` de
//! WhatsApp se desplazaba 60 px con CSS, un observador sobre todo el `body`
//! recolocaba las capas a pantalla completa y `innerWidth` se falseaba para
//! que los menús flotantes no se saliesen (ADR-051). Todo lo que WhatsApp
//! mide contra su ventana salía 60 px desplazado, y cada mutación del DOM
//! pasaba por nuestro observador.
//!
//! Aquí la barra es un widget GTK a la izquierda de las vistas. La ventana
//! de tao trae una caja vertical donde wry empaqueta los webviews (uno
//! visible cada vez, que se queda con todo el espacio); se saca esa caja de
//! la ventana, se mete en una horizontal junto a la barra y se vuelve a
//! colgar. Las páginas no saben que existe: su `innerWidth` es su anchura.
//!
//! La barra son tres piezas: la lista de cuentas, que se desplaza cuando no
//! caben, y debajo «+» y Ajustes, que no se mueven de su sitio (D02). Los
//! colores, las etiquetas y los nombres accesibles salen de `rail`, los
//! mismos que usa la barra inyectada.
//!
//! El foco vive en la página, que es donde están los atajos: un clic en la
//! barra no se lo lleva y el tabulador no entra en ella. Se entra con F6
//! (`enfocar`), y dentro mandan las flechas, Inicio y Fin; Intro abre la
//! cuenta y Escape devuelve el foco al chat.
//!
//! Solo se toca GTK desde el hilo principal: el estado vive en un
//! `thread_local` y `refrescar` se llama desde `shell::refresh_rails`, que
//! siempre llega por ese hilo. Si algo falla al instalarla, `activa()`
//! devuelve `false` y las vistas vuelven a dibujar la barra inyectada; con
//! `WRUSP_BARRA_INYECTADA=1` en el entorno se fuerza ese modo.

use crate::config::ConfigState;
use crate::runtime::AppHandle;
use gtk::glib;
use gtk::prelude::*;
use std::cell::RefCell;
use tauri::Manager;

/// Ancho de la barra en píxeles lógicos (el mismo que la inyectada).
const ANCHO: i32 = crate::rail::WIDTH as i32;

struct Barra {
    caja: gtk::Box,
    /// La lista de cuentas y la ventana por la que se desplaza.
    rodillo: gtk::ScrolledWindow,
    lista: gtk::Box,
    alta: gtk::Button,
    ajustes: gtk::Button,
    marca_ajustes: gtk::Box,
    estilo: gtk::CssProvider,
    /// Botones de cuenta, en orden. Con «+» y Ajustes detrás son el recorrido
    /// de las flechas.
    cuentas: RefCell<Vec<gtk::Button>>,
    /// La vista activa del último pintado: solo se trae a la vista al cambiar.
    activa: RefCell<String>,
}

thread_local! {
    static BARRA: RefCell<Option<Barra>> = const { RefCell::new(None) };
}

/// ¿Está instalada la barra nativa? Solo tiene sentido en el hilo principal.
pub fn activa() -> bool {
    BARRA.with(|b| b.borrow().is_some())
}

/// Cuelga la barra a la izquierda de las vistas. Antes de crear ningún
/// webview y en el hilo principal.
pub fn instalar(
    app: &AppHandle,
    window: &tauri::Window<crate::runtime::Runtime>,
) -> Result<(), String> {
    if std::env::var_os("WRUSP_BARRA_INYECTADA").is_some() {
        return Err("WRUSP_BARRA_INYECTADA en el entorno".into());
    }
    if activa() {
        return Ok(());
    }
    let vbox = window.default_vbox().map_err(|e| e.to_string())?;
    // La caja vertical cuelga directamente de la ventana (tao, `window.rs`).
    let padre = vbox
        .parent()
        .and_then(|p| p.downcast::<gtk::Container>().ok())
        .ok_or("la caja de la ventana no cuelga de un contenedor")?;

    let caja = gtk::Box::new(gtk::Orientation::Vertical, 8);
    caja.set_widget_name("wrusp-barra");
    caja.set_size_request(ANCHO, -1);
    if let Some(accesible) = caja.accessible() {
        accesible.set_name("Cuentas de Wrusp");
    }
    let estilo = gtk::CssProvider::new();
    let pantalla = gtk::gdk::Screen::default().ok_or("sin pantalla GDK")?;
    gtk::StyleContext::add_provider_for_screen(
        &pantalla,
        &estilo,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

    // La lista se desplaza con la rueda y con el foco, sin barra a la vista:
    // en 60 px no cabe. Pide la altura de lo que lleva dentro y, si la
    // ventana no da para tanto, es lo único que encoge.
    let lista = gtk::Box::new(gtk::Orientation::Vertical, 8);
    lista.set_margin_top(3);
    lista.set_margin_bottom(3);
    let rodillo = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    rodillo.set_policy(gtk::PolicyType::Never, gtk::PolicyType::External);
    rodillo.set_propagate_natural_height(true);
    rodillo.set_shadow_type(gtk::ShadowType::None);
    rodillo.add(&lista);
    caja.pack_start(&rodillo, false, true, 0);

    let alta = gtk::Button::with_label("+");
    nombrar(&alta, "Añadir cuenta  (Ctrl+U)");
    alta.set_focus_on_click(false);
    let app_alta = app.clone();
    alta.connect_clicked(move |_| crate::shell::abrir_alta(&app_alta));
    let app_tecla = app.clone();
    alta.connect_key_press_event(move |boton, ev| tecla(&app_tecla, boton, ev));
    caja.pack_start(&articulo(&alta).0, false, false, 0);

    let hueco = gtk::Box::new(gtk::Orientation::Vertical, 0);
    caja.pack_start(&hueco, true, true, 0);

    let ajustes = gtk::Button::with_label("⚙");
    nombrar(&ajustes, "Ajustes  (Ctrl+P)");
    ajustes.set_focus_on_click(false);
    let app_ajustes = app.clone();
    ajustes.connect_clicked(move |_| crate::shell::show_settings(&app_ajustes));
    let app_tecla = app.clone();
    ajustes.connect_key_press_event(move |boton, ev| tecla(&app_tecla, boton, ev));
    let (capa_ajustes, marca_ajustes) = articulo(&ajustes);
    caja.pack_start(&capa_ajustes, false, false, 0);

    let hbox = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    padre.remove(&vbox);
    hbox.pack_start(&caja, false, false, 0);
    hbox.pack_start(&vbox, true, true, 0);
    fuera_del_tabulador(&hbox, &vbox);
    padre.add(&hbox);
    hbox.show_all();

    BARRA.with(|b| {
        *b.borrow_mut() = Some(Barra {
            caja,
            rodillo,
            lista,
            alta,
            ajustes,
            marca_ajustes,
            estilo,
            cuentas: RefCell::new(Vec::new()),
            activa: RefCell::new(String::new()),
        })
    });
    refrescar(app);

    #[cfg(debug_assertions)]
    arnes::programar(app, &vbox);
    Ok(())
}

/// El tabulador no pasa por la barra: quien recorre la página con él no tiene
/// por qué atravesar una docena de botones. A la barra se entra adrede, con
/// F6.
///
/// GTK 3.24 —la última serie de GTK 3— da por obsoleta la cadena de foco en
/// favor de redefinir `focus` en una clase propia. Para dos cajas no compensa
/// una subclase, y la función sigue ahí mientras haya GTK 3.
#[allow(deprecated)]
fn fuera_del_tabulador(caja: &gtk::Box, vistas: &gtk::Box) {
    caja.set_focus_chain(&[vistas.clone().upcast::<gtk::Widget>()]);
}

/// Texto de ayuda y nombre accesible de un botón: el mismo.
fn nombrar(boton: &gtk::Button, titulo: &str) {
    boton.set_tooltip_text(Some(titulo));
    if let Some(accesible) = boton.accessible() {
        accesible.set_name(titulo);
    }
}

/// El botón dentro de su capa, con la marca lateral que lleva el de la vista
/// activa: se reconoce sin color (D02). La marca nace oculta y fuera de
/// `show_all`: la enseña quien sabe qué vista se está viendo.
fn articulo(boton: &gtk::Button) -> (gtk::Overlay, gtk::Box) {
    let capa = gtk::Overlay::new();
    capa.add(boton);
    let marca = gtk::Box::new(gtk::Orientation::Vertical, 0);
    marca.style_context().add_class("marca");
    marca.set_size_request(4, -1);
    marca.set_halign(gtk::Align::Start);
    marca.set_valign(gtk::Align::Fill);
    marca.set_margin_top(8);
    marca.set_margin_bottom(8);
    marca.set_no_show_all(true);
    capa.add_overlay(&marca);
    capa.set_overlay_pass_through(&marca, true);
    (capa, marca)
}

/// El símbolo de «silenciada»: el icono del tema, que toma el color del
/// texto, y si el tema no lo trae, la campana tachada.
fn simbolo_de_silencio() -> gtk::Widget {
    const ICONO: &str = "notifications-disabled-symbolic";
    let hay = gtk::IconTheme::default().is_some_and(|tema| tema.has_icon(ICONO));
    let simbolo: gtk::Widget = if hay {
        let imagen = gtk::Image::from_icon_name(Some(ICONO), gtk::IconSize::Menu);
        imagen.set_pixel_size(11);
        imagen.upcast()
    } else {
        gtk::Label::new(Some("🔕")).upcast()
    };
    simbolo.style_context().add_class("silenciada");
    simbolo.set_halign(gtk::Align::End);
    simbolo.set_valign(gtk::Align::End);
    simbolo
}

/// Los botones de la barra en el orden en que se ven.
fn recorrido() -> Vec<gtk::Button> {
    BARRA.with(|b| {
        let b = b.borrow();
        let Some(barra) = b.as_ref() else {
            return Vec::new();
        };
        let mut botones = barra.cuentas.borrow().clone();
        botones.push(barra.alta.clone());
        botones.push(barra.ajustes.clone());
        botones
    })
}

/// Lleva el foco del teclado a la barra: al botón de la vista que se está
/// viendo. Es la orden de F6.
pub fn enfocar(app: &AppHandle) {
    let ajustes = crate::shell::active_view_label(app) == crate::shell::SETTINGS_VIEW;
    let destino = BARRA.with(|b| {
        let b = b.borrow();
        let barra = b.as_ref()?;
        // Entrar con el teclado es querer ver por dónde se anda.
        if let Some(ventana) = barra
            .caja
            .toplevel()
            .and_then(|w| w.downcast::<gtk::Window>().ok())
        {
            ventana.set_focus_visible(true);
        }
        if ajustes {
            return Some(barra.ajustes.clone());
        }
        let cuentas = barra.cuentas.borrow();
        cuentas
            .iter()
            .find(|boton| boton.style_context().has_class("activa"))
            .or(cuentas.first())
            .cloned()
            .or_else(|| Some(barra.alta.clone()))
    });
    if let Some(boton) = destino {
        boton.grab_focus();
    }
}

/// Teclas con el foco en la barra. Las flechas, Inicio y Fin recorren los
/// botones; Escape, el tabulador y F6 devuelven el foco al chat. Intro y
/// Espacio los atiende el propio botón.
fn tecla(app: &AppHandle, boton: &gtk::Button, ev: &gtk::gdk::EventKey) -> glib::Propagation {
    use gtk::gdk::keys::constants as k;
    let botones = recorrido();
    let Some(aqui) = botones.iter().position(|b| b == boton) else {
        return glib::Propagation::Proceed;
    };
    let ultimo = botones.len() - 1;
    let pulsada = ev.keyval();
    let destino = if pulsada == k::Up || pulsada == k::KP_Up {
        aqui.checked_sub(1).unwrap_or(ultimo)
    } else if pulsada == k::Down || pulsada == k::KP_Down {
        if aqui == ultimo {
            0
        } else {
            aqui + 1
        }
    } else if pulsada == k::Home || pulsada == k::KP_Home {
        0
    } else if pulsada == k::End || pulsada == k::KP_End {
        ultimo
    } else if pulsada == k::Escape
        || pulsada == k::Tab
        || pulsada == k::ISO_Left_Tab
        || pulsada == k::F6
    {
        crate::shell::focus_active_view(app);
        return glib::Propagation::Stop;
    } else {
        return glib::Propagation::Proceed;
    };
    botones[destino].grab_focus();
    glib::Propagation::Stop
}

/// Vuelve a pintar la barra con el estado actual: cuentas, vista activa, no
/// leídos y tema. Hilo principal.
pub fn refrescar(app: &AppHandle) {
    BARRA.with(|b| {
        let b = b.borrow();
        let Some(barra) = b.as_ref() else { return };
        pintar(app, barra);
    });
}

fn pintar(app: &AppHandle, barra: &Barra) {
    let (accounts, mode) = {
        let cfg = app.state::<ConfigState>();
        let cfg = cfg.0.lock().unwrap();
        (cfg.accounts.clone(), cfg.theme)
    };
    let active = app
        .state::<crate::shell::ActiveView>()
        .0
        .lock()
        .unwrap()
        .clone();
    let unread = app
        .state::<crate::shell::Unread>()
        .0
        .lock()
        .unwrap()
        .clone();
    let dark = crate::theme::is_dark(app, mode);

    let [fondo, borde, boton, texto, hover] = crate::rail::palette(dark);
    let mut css = format!(
        "#wrusp-barra {{ background-color: {fondo}; border-right: 1px solid {borde}; padding: 10px 0; }}\n\
         #wrusp-barra scrolledwindow, #wrusp-barra viewport {{ background-color: transparent; border: none; }}\n\
         #wrusp-barra button {{ min-width: 36px; min-height: 36px; padding: 0; margin: 0 9px; \
           border-radius: 20px; border: 2px solid transparent; background-image: none; \
           background-color: {boton}; color: {texto}; font-weight: 700; font-size: 14px; \
           box-shadow: none; outline-width: 0; }}\n\
         #wrusp-barra button:hover {{ background-color: {hover}; }}\n\
         #wrusp-barra button.activa {{ border-color: {texto}; }}\n\
         #wrusp-barra button:focus {{ border-color: {texto}; outline: 2px solid {texto}; \
           outline-offset: 2px; -gtk-outline-radius: 22px; }}\n\
         #wrusp-barra .marca {{ background-color: {texto}; border-radius: 0 3px 3px 0; min-width: 4px; }}\n\
         #wrusp-barra .insignia {{ border-radius: 9px; border: 1px solid {fondo}; \
           min-width: 9px; min-height: 13px; padding: 1px 4px; margin: 0 2px 0 0; \
           font-size: 10px; font-weight: 700; }}\n\
         #wrusp-barra .silenciada {{ background-color: {fondo}; color: {texto}; border-radius: 8px; \
           min-width: 16px; min-height: 16px; margin: 0 5px 0 0; font-size: 10px; }}\n"
    );

    // Si el teclado andaba por una cuenta, vuelve a la misma posición: la
    // lista se rehace entera con cada cambio de no leídos.
    let enfocada = barra.cuentas.borrow().iter().position(|b| b.is_focus());

    for hijo in barra.lista.children() {
        barra.lista.remove(&hijo);
    }

    let nombres: Vec<&str> = accounts.iter().map(|a| a.name.as_str()).collect();
    let etiquetas = crate::rail::labels(&nombres);
    let mut botones = Vec::with_capacity(accounts.len());
    let mut capa_activa = None;
    for (i, (acc, etiqueta)) in accounts.iter().zip(&etiquetas).enumerate() {
        let acento = crate::rail::accent(acc.color.as_deref());
        let es_activa = acc.id == active;
        let n = unread.get(&acc.id).copied().unwrap_or(0);
        let nombre = format!("wrusp-cuenta-{i}");
        if es_activa {
            css.push_str(&format!(
                "#wrusp-barra #{nombre} {{ border-color: {acento}; }}\n"
            ));
        } else {
            let color = crate::rail::button_text(acc.color.as_deref(), dark);
            css.push_str(&format!("#wrusp-barra #{nombre} {{ color: {color}; }}\n"));
        }
        css.push_str(&format!(
            "#wrusp-barra #wrusp-insignia-{i} {{ background-color: {acento}; color: {}; }}\n",
            crate::rail::text_on(acento)
        ));

        let boton = gtk::Button::with_label(etiqueta);
        boton.set_widget_name(&nombre);
        nombrar(
            &boton,
            &crate::rail::account_title(&acc.name, acc.muted, n, i),
        );
        if es_activa {
            boton.style_context().add_class("activa");
            if let Some(accesible) = boton.accessible() {
                accesible.set_description("Cuenta activa");
            }
        }
        // El foco se queda en la página: los atajos de teclado viven allí.
        boton.set_focus_on_click(false);
        let (app_clic, id) = (app.clone(), acc.id.clone());
        boton.connect_clicked(move |_| {
            if let Err(err) = crate::shell::show_account(&app_clic, &id) {
                eprintln!("wrusp: no se pudo cambiar de cuenta: {err}");
            }
        });
        let app_tecla = app.clone();
        boton.connect_key_press_event(move |boton, ev| tecla(&app_tecla, boton, ev));

        let (capa, marca) = articulo(&boton);
        marca.set_visible(es_activa);
        if n > 0 {
            let insignia = gtk::Label::new(Some(&if n > 99 {
                "99+".to_string()
            } else {
                n.to_string()
            }));
            insignia.set_widget_name(&format!("wrusp-insignia-{i}"));
            insignia.style_context().add_class("insignia");
            insignia.set_halign(gtk::Align::End);
            insignia.set_valign(gtk::Align::Start);
            capa.add_overlay(&insignia);
            capa.set_overlay_pass_through(&insignia, true);
        }
        if acc.muted {
            let simbolo = simbolo_de_silencio();
            capa.add_overlay(&simbolo);
            capa.set_overlay_pass_through(&simbolo, true);
        }
        barra.lista.pack_start(&capa, false, false, 0);
        if es_activa {
            capa_activa = Some(capa);
        }
        botones.push(boton);
    }

    let en_ajustes = active == crate::shell::SETTINGS_VIEW;
    let estilo_ajustes = barra.ajustes.style_context();
    if en_ajustes {
        estilo_ajustes.add_class("activa");
    } else {
        estilo_ajustes.remove_class("activa");
    }
    barra.marca_ajustes.set_visible(en_ajustes);

    if let Err(err) = barra.estilo.load_from_data(css.as_bytes()) {
        eprintln!("wrusp: la hoja de estilo de la barra no se aplicó ({err})");
    }
    barra.caja.show_all();

    if let Some(i) = enfocada {
        let destino = botones.get(i).or(botones.last()).unwrap_or(&barra.alta);
        destino.grab_focus();
    }
    *barra.cuentas.borrow_mut() = botones;

    // Al cambiar de cuenta —con Ctrl+Tab, por ejemplo—, la activa se trae a
    // la vista si había quedado fuera. Hay que esperar a que tenga sitio.
    if *barra.activa.borrow() != active {
        barra.activa.replace(active);
        if let Some(capa) = capa_activa {
            let ajuste = barra.rodillo.vadjustment();
            capa.connect_size_allocate(move |_, sitio| {
                let arriba = f64::from(sitio.y());
                ajuste.clamp_page(arriba, arriba + f64::from(sitio.height()));
            });
        }
    }
}

/// Arnés de pruebas de la barra, solo en depuración y con perfil desechable.
/// `WRUSP_PRUEBA_BARRA=1` escribe en el registro, a los tres segundos, dónde
/// queda cada cosa; con `WRUSP_PRUEBA_BARRA=teclas` además se recorre con el
/// teclado, y `WRUSP_PRUEBA_BARRA_CAPTURA=/ruta.png` guarda cómo se ve.
#[cfg(debug_assertions)]
mod arnes {
    use super::*;
    use gtk::glib::translate::{IntoGlib, ToGlibPtr, ToGlibPtrMut};
    use std::time::Duration;

    pub fn programar(app: &AppHandle, vistas: &gtk::Box) {
        let Some(modo) = std::env::var_os("WRUSP_PRUEBA_BARRA") else {
            return;
        };
        let vistas = vistas.clone();
        let vistas_ventana = vistas.clone();
        glib::timeout_add_local_once(Duration::from_secs(3), move || {
            geometria(&vistas);
            if let Some(ruta) = std::env::var_os("WRUSP_PRUEBA_BARRA_CAPTURA") {
                capturar(std::path::Path::new(&ruta));
            }
        });
        if modo == "ventana" {
            redimensionar(app, vistas_ventana);
            return;
        }
        if modo != "teclas" {
            return;
        }
        let app_teclas = app.clone();
        glib::timeout_add_local_once(Duration::from_secs(4), move || {
            let app = app_teclas;
            decir(&format!("antes de F6, el foco está en {}", foco()));
            enfocar(&app);
            decir(&format!("F6: el foco pasa a {}", foco()));
            for _ in 0..10 {
                pulsar(gtk::gdk::keys::constants::Down);
            }
            decir(&format!("diez veces flecha abajo: {}", foco()));
            let app_despues = app.clone();
            // Un respiro para que la lista se desplace hasta el botón.
            glib::timeout_add_local_once(Duration::from_millis(300), move || {
                let app = app_despues;
                decir(&format!(
                    "el botón con el foco está {}",
                    a_la_vista(&foco_boton())
                ));
                pulsar(gtk::gdk::keys::constants::Return);
                // Un botón activado con el teclado se enseña pulsado un
                // cuarto de segundo antes de dar el clic.
                glib::timeout_add_local_once(Duration::from_millis(600), move || {
                    decir(&format!(
                        "Intro: se ve {} y el foco está en {}",
                        crate::shell::active_view_label(&app),
                        foco()
                    ));
                    enfocar(&app);
                    decir(&format!("F6 otra vez: {}", foco()));
                    pulsar(gtk::gdk::keys::constants::End);
                    decir(&format!("Fin: {}", foco()));
                    pulsar(gtk::gdk::keys::constants::Home);
                    decir(&format!("Inicio: {}", foco()));
                    pulsar(gtk::gdk::keys::constants::Up);
                    decir(&format!("flecha arriba desde la primera: {}", foco()));
                    pulsar(gtk::gdk::keys::constants::Escape);
                    decir(&format!("Escape: el foco vuelve a {}", foco()));
                    // Y un cambio de cuenta que no viene de la barra (Ctrl+Tab,
                    // un aviso): la última, que ahora mismo queda fuera.
                    let ultima = app
                        .state::<ConfigState>()
                        .0
                        .lock()
                        .unwrap()
                        .accounts
                        .last()
                        .map(|a| a.id.clone());
                    if let Some(id) = ultima {
                        let _ = crate::shell::show_account(&app, &id);
                    }
                    glib::timeout_add_local_once(Duration::from_millis(400), move || {
                        BARRA.with(|b| {
                            if let Some(barra) = b.borrow().as_ref() {
                                let activa = barra
                                    .cuentas
                                    .borrow()
                                    .iter()
                                    .find(|boton| boton.style_context().has_class("activa"))
                                    .cloned();
                                decir(&format!(
                                    "al cambiar de cuenta desde fuera, la activa queda {}",
                                    a_la_vista(&activa)
                                ));
                                geometria_de_cuentas(barra);
                            }
                        });
                        if let Some(ruta) = std::env::var_os("WRUSP_PRUEBA_BARRA_CAPTURA") {
                            let ruta = std::path::PathBuf::from(ruta).with_extension("teclas.png");
                            capturar(&ruta);
                        }
                    });
                });
            });
        });
    }

    fn decir(texto: &str) {
        eprintln!("wrusp: prueba de la barra: {texto}");
    }

    fn ventana() -> Option<gtk::Window> {
        BARRA.with(|b| {
            b.borrow()
                .as_ref()?
                .caja
                .toplevel()?
                .downcast::<gtk::Window>()
                .ok()
        })
    }

    fn foco_boton() -> Option<gtk::Button> {
        ventana()?.focused_widget()?.downcast::<gtk::Button>().ok()
    }

    /// Quién tiene el foco, dicho con su nombre accesible si es de la barra.
    fn foco() -> String {
        let Some(widget) = ventana().and_then(|v| v.focused_widget()) else {
            return "ningún sitio".into();
        };
        match widget.clone().downcast::<gtk::Button>() {
            Ok(boton) => format!(
                "el botón «{}»",
                boton
                    .accessible()
                    .and_then(|a| a.name())
                    .unwrap_or_default()
            ),
            Err(_) => format!("un {}", widget.type_().name()),
        }
    }

    /// Una pulsación de tecla, por el mismo camino que una de verdad: llega a
    /// la ventana, que se la ofrece al widget con el foco (`key-press-event`)
    /// y, si este no la quiere, la atiende ella —Intro y Espacio activan el
    /// botón enfocado desde ahí, no desde el botón—.
    fn pulsar(tecla: gtk::gdk::keys::Key) {
        let Some(ventana) = ventana() else { return };
        let Some(pantalla) = gtk::gdk::Display::default() else {
            return;
        };
        // Las teclas propias de GTK se buscan por el código físico de la
        // tecla, no por su símbolo: sin él, Intro no activa nada.
        let fisica = gtk::gdk::Keymap::for_display(&pantalla)
            .map(|mapa| mapa.entries_for_keyval(tecla.into_glib()))
            .and_then(|teclas| teclas.first().map(|t| (t.keycode(), t.group())));
        let mut evento = gtk::gdk::Event::new(gtk::gdk::EventType::KeyPress);
        // SAFETY: un evento recién creado de tipo `KeyPress` es un
        // `GdkEventKey`; la ventana se le entrega con su propia referencia,
        // que es la que suelta `gdk_event_free`.
        unsafe {
            let crudo: *mut gtk::gdk::ffi::GdkEvent = evento.to_glib_none_mut().0;
            let tecla_cruda = crudo.cast::<gtk::gdk::ffi::GdkEventKey>();
            (*tecla_cruda).window = ventana.window().to_glib_full();
            (*tecla_cruda).send_event = 1;
            (*tecla_cruda).keyval = tecla.into_glib();
            if let Some((codigo, grupo)) = fisica {
                (*tecla_cruda).hardware_keycode = codigo as u16;
                (*tecla_cruda).group = grupo as u8;
            }
        }
        // Con su teclado, como las de verdad: GDK protesta si no lo trae.
        let teclado = pantalla.default_seat().and_then(|puesto| puesto.keyboard());
        evento.set_device(teclado.as_ref());
        ventana.event(&evento);
    }

    /// ¿Cae entero dentro de la ventana de la lista?
    fn a_la_vista(boton: &Option<gtk::Button>) -> &'static str {
        let dentro = BARRA.with(|b| {
            let b = b.borrow();
            let (barra, boton) = (b.as_ref()?, boton.as_ref()?);
            let (_, y) = boton.translate_coordinates(&barra.rodillo, 0, 0)?;
            Some(y >= 0 && y + boton.allocated_height() <= barra.rodillo.allocated_height())
        });
        match dentro {
            Some(true) => "a la vista",
            Some(false) => "fuera de la vista",
            None => "sin medir",
        }
    }

    /// `WRUSP_PRUEBA_BARRA=ventana`: sale de maximizada a 1100 × 760, pasa a
    /// la segunda cuenta, mide, vuelve a maximizar y mide otra vez. Las vistas
    /// tienen que seguir a su hueco en los dos sentidos, también la que estaba
    /// oculta mientras cambiaba.
    fn redimensionar(app: &AppHandle, vistas: gtk::Box) {
        let Some(ventana) = app.get_window(crate::shell::MAIN_WINDOW) else {
            return;
        };
        let (v1, v2) = (ventana.clone(), ventana);
        glib::timeout_add_local_once(Duration::from_secs(4), move || {
            decir("se quita la maximización y se pide 1100 × 760");
            let _ = v1.unmaximize();
            let _ = v1.set_size(tauri::LogicalSize::new(1100.0, 760.0));
        });
        // Con la ventana ya en otro tamaño, a la segunda cuenta: si estaba
        // abierta y oculta, tiene que salir con el hueco de ahora.
        let app_cambio = app.clone();
        glib::timeout_add_local_once(Duration::from_millis(5500), move || {
            let segunda = app_cambio
                .state::<ConfigState>()
                .0
                .lock()
                .unwrap()
                .accounts
                .get(1)
                .map(|a| a.id.clone());
            if let Some(id) = segunda {
                decir("se pasa a la segunda cuenta");
                let _ = crate::shell::show_account(&app_cambio, &id);
            }
        });
        let medir = vistas.clone();
        glib::timeout_add_local_once(Duration::from_secs(7), move || geometria(&medir));
        glib::timeout_add_local_once(Duration::from_secs(8), move || {
            decir("se vuelve a maximizar");
            let _ = v2.maximize();
        });
        glib::timeout_add_local_once(Duration::from_secs(11), move || geometria(&vistas));
    }

    /// Cada vista frente a su hueco: si alguna mide más, la página se sale.
    fn geometria_de_vistas(vistas: &gtk::Box) {
        for contenedor in vistas.children() {
            let Ok(contenedor) = contenedor.downcast::<gtk::Container>() else {
                continue;
            };
            let hueco = contenedor.allocation();
            for (i, vista) in contenedor.children().iter().enumerate() {
                let a = vista.allocation();
                let cabe = a.width() <= hueco.width() && a.height() <= hueco.height();
                decir(&format!(
                    "vista {}: {}×{} en un hueco de {}×{}{} · {}",
                    i + 1,
                    a.width(),
                    a.height(),
                    hueco.width(),
                    hueco.height(),
                    if vista.is_visible() {
                        " · visible"
                    } else {
                        ""
                    },
                    if cabe { "cabe" } else { "NO CABE" }
                ));
            }
        }
    }

    fn geometria(vistas: &gtk::Box) {
        BARRA.with(|b| {
            let b = b.borrow();
            let Some(barra) = b.as_ref() else { return };
            let (a, v) = (barra.caja.allocation(), vistas.allocation());
            decir(&format!(
                "barra x={} y={} {}×{} · vistas x={} y={} {}×{}",
                a.x(),
                a.y(),
                a.width(),
                a.height(),
                v.x(),
                v.y(),
                v.width(),
                v.height()
            ));
            geometria_de_vistas(vistas);
            geometria_de_cuentas(barra);
        });
    }

    fn geometria_de_cuentas(barra: &Barra) {
        let alto = barra.caja.allocated_height();
        for (i, boton) in barra.cuentas.borrow().iter().enumerate() {
            let y = boton
                .translate_coordinates(&barra.caja, 0, 0)
                .map_or(-1, |(_, y)| y);
            decir(&format!(
                "cuenta {}: «{}» · {} · y={y} · {}{}",
                i + 1,
                boton.label().unwrap_or_default(),
                boton
                    .accessible()
                    .and_then(|a| a.name())
                    .unwrap_or_default(),
                a_la_vista(&Some(boton.clone())),
                if boton.style_context().has_class("activa") {
                    " · activa"
                } else {
                    ""
                }
            ));
        }
        for (nombre, boton) in [("«+»", &barra.alta), ("Ajustes", &barra.ajustes)] {
            let y = boton
                .translate_coordinates(&barra.caja, 0, 0)
                .map_or(-1, |(_, y)| y);
            let cabe = y >= 0 && y + boton.allocated_height() <= alto;
            decir(&format!(
                "{nombre}: y={y} de {alto} · {}",
                if cabe {
                    "a la vista"
                } else {
                    "fuera de la vista"
                }
            ));
        }
        let ajuste = barra.rodillo.vadjustment();
        decir(&format!(
            "la lista mide {} y se ven {}; desplazada {}",
            ajuste.upper(),
            ajuste.page_size(),
            ajuste.value()
        ));
    }

    /// Dibuja la barra en un PNG: lo que se vería, sin depender de la pantalla.
    fn capturar(ruta: &std::path::Path) {
        BARRA.with(|b| {
            let b = b.borrow();
            let Some(barra) = b.as_ref() else { return };
            let (ancho, alto) = (barra.caja.allocated_width(), barra.caja.allocated_height());
            let Ok(lienzo) =
                gtk::cairo::ImageSurface::create(gtk::cairo::Format::Rgb24, ancho, alto)
            else {
                return;
            };
            let Ok(pincel) = gtk::cairo::Context::new(&lienzo) else {
                return;
            };
            barra.caja.draw(&pincel);
            drop(pincel);
            let guardada = gtk::gdk::pixbuf_get_from_surface(&lienzo, 0, 0, ancho, alto)
                .ok_or_else(|| "sin imagen".to_string())
                .and_then(|imagen| imagen.savev(ruta, "png", &[]).map_err(|e| e.to_string()));
            match guardada {
                Ok(()) => decir(&format!("captura en {}", ruta.display())),
                Err(err) => decir(&format!("no se pudo guardar la captura ({err})")),
            }
        });
    }
}
