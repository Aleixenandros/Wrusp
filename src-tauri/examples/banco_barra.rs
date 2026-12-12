//! Banco de la barra de cuentas inyectada en las páginas.
//!
//! En Linux la barra es nativa (`rail_gtk`) y esta solo se ve si aquella no
//! se puede instalar; en Windows y macOS es la única. Por eso mismo se
//! estropea sin que nadie lo note, y este banco la carga tal cual sale de
//! `rail.rs` —el guion y el estado, no una copia— en una ventana de 640 × 480
//! con doce cuentas, que es el caso de D02:
//!
//! - la lista se desplaza y «+» y Ajustes no se mueven de su sitio;
//! - la cuenta activa se reconoce sin color, por su marca lateral;
//! - dos cuentas con las mismas iniciales llevan etiquetas distintas;
//! - el número de no leídos y las iniciales se leen sobre su fondo, en claro
//!   y en oscuro, con el color que sea;
//! - el nombre accesible dice nombre, silencio y no leídos;
//! - con F6 se entra en la barra, se recorre con las flechas, se abre una
//!   cuenta y se vuelve al chat con Escape;
//! - con la barra nativa, la página no pinta nada y F6 le pasa la orden a
//!   Rust.
//!
//! No toca la red ni crea ningún `<video>`. Necesita sesión gráfica:
//!
//! ```sh
//! cargo run --example banco_barra
//! ```

use gtk::prelude::*;
use std::collections::HashMap;
use webkit2gtk::{SettingsExt, WebView, WebViewExt};

/// Lo que la barra lee de una cuenta. La de verdad (`src/config.rs`) trae
/// más campos y arrastra medio programa; si `rail.rs` pasa a leer otro, este
/// banco deja de compilar, que es el aviso de que hay que ponerlo al día.
mod config {
    pub struct Account {
        pub id: String,
        pub name: String,
        pub color: Option<String>,
        pub muted: bool,
    }
}

// La barra tal cual la inyecta Wrusp, no una copia.
#[allow(dead_code)]
#[path = "../src/rail.rs"]
mod rail;

/// Doce cuentas: dos con las mismas iniciales, una silenciada con mensajes,
/// una con más de 99 y colores que ponen a prueba el contraste (el amarillo
/// sobre blanco, el azul noche sobre el botón oscuro).
fn cuentas() -> (Vec<config::Account>, HashMap<String, u32>) {
    let datos: [(&str, Option<&str>, bool, u32); 12] = [
        ("Personal", None, false, 0),
        ("Trabajo", Some("#3b82f6"), true, 3),
        ("Juan Pérez", Some("#facc15"), false, 7),
        ("Julia Pons", Some("#ec4899"), false, 0),
        ("Tienda", Some("#1e293b"), false, 120),
        ("😃 Familia", Some("#f97316"), false, 0),
        ("Club de lectura", Some("#a855f7"), true, 0),
        ("Soporte", Some("#14b8a6"), false, 1),
        ("Vecinos", Some("#ef4444"), false, 2),
        ("Gimnasio", Some("#eab308"), false, 0),
        // La vista del banco es la de esta cuenta, y sus no leídos los
        // cuenta ella misma por el título del documento: ninguno.
        ("Proveedores", Some("#22c55e"), false, 0),
        ("Antiguos alumnos", Some("#64748b"), false, 0),
    ];
    let mut sin_leer = HashMap::new();
    let cuentas = datos
        .iter()
        .enumerate()
        .map(|(i, (nombre, color, silenciada, n))| {
            let id = format!("c{}", i + 1);
            if *n > 0 {
                sin_leer.insert(id.clone(), *n);
            }
            config::Account {
                id,
                name: nombre.to_string(),
                color: color.map(str::to_string),
                muted: *silenciada,
            }
        })
        .collect();
    (cuentas, sin_leer)
}

const PAGINA: &str = r##"<!doctype html><html><head><meta charset="utf-8">
<script>
  window.ordenes = [];
  window.fetch = (url) => { window.ordenes.push(String(url).replace('wrusp://', '')); return Promise.resolve({ ok: true }); };
  window.errores = [];
  window.addEventListener('error', (e) => window.errores.push(String(e.message)));
</script>
<script>MODO</script>
<script>BARRA</script>
<script>ESTADO</script>
</head><body>
<div id="app" style="position:fixed;top:0;left:0;width:100vw;height:100vh"><textarea id="caja"></textarea></div>
<script>
const informe = (pruebas, nota) => {
  if (window.errores.length) pruebas.push(['la página no lanza errores: ' + window.errores.join(' ; ').slice(0, 200), false]);
  let partes = pruebas.map(([q, ok]) => (ok ? 'OK' : 'FALLO') + ' ' + q);
  // El título del documento es el canal con Rust y tiene su tope: si no cabe
  // todo, se cuentan las que van bien y se detallan las que no.
  if (partes.join(' | ').length > 700) {
    const fallos = pruebas.filter(([, ok]) => !ok);
    partes = [`OK ${pruebas.length - fallos.length} comprobaciones`].concat(fallos.map(([q]) => 'FALLO ' + q));
  }
  document.title = 'WRUSP:' + (pruebas.every(([, ok]) => ok) ? 'TODO BIEN' : 'HAY FALLOS') + ' :: '
    + partes.join(' | ') + (nota ? ' | ' + nota : '');
};
const luminancia = (color) => {
  const [r, g, b] = color.match(/[\d.]+/g).slice(0, 3).map(Number).map((c) => {
    c /= 255;
    return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const contraste = (a, b) => {
  const [x, y] = [luminancia(a), luminancia(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
};
const caja = document.getElementById('caja');
const tecla = (key, donde) => {
  const e = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true });
  (donde || document.activeElement || document.body).dispatchEvent(e);
  return e;
};
const nombre = (el) => (el && el.getAttribute && el.getAttribute('aria-label')) || '';
setTimeout(() => {
  const pruebas = [];
  let nota = innerWidth + ' × ' + innerHeight;
  try { COMPROBACIONES } catch (e) { pruebas.push(['el guion del banco termina: ' + ((e && e.message) || e), false]); }
  informe(pruebas, nota);
}, 300);
</script></body></html>"##;

/// La barra inyectada, con doce cuentas y la undécima a la vista.
const INYECTADA: &str = r##"
  const barra = document.getElementById('wrusp-rail');
  const lista = document.getElementById('wrusp-rail-list');
  const botones = [...barra.querySelectorAll('.wrusp-btn')];
  const articulos = [...lista.querySelectorAll('.wrusp-item')];
  const estado = window.__wruspState;
  const dentro = (el, marco) => {
    const [a, b] = [el.getBoundingClientRect(), marco.getBoundingClientRect()];
    return a.top >= b.top - 0.5 && a.bottom <= b.bottom + 0.5;
  };
  pruebas.push(['la barra es una zona de navegación con nombre', barra.getAttribute('role') === 'navigation' && nombre(barra) === 'Cuentas de Wrusp']);
  pruebas.push(['están las doce cuentas, «+» y Ajustes', articulos.length === 12 && botones.length === 14]);
  pruebas.push(['la página le deja sus 60 px', getComputedStyle(document.body).paddingLeft === '60px'
    && Math.round(document.getElementById('app').getBoundingClientRect().left) === 60]);

  // Doce cuentas no caben en 480 px: la lista se desplaza y lo demás no.
  pruebas.push(['la lista no cabe y se desplaza', lista.scrollHeight > lista.clientHeight + 40]);
  const [alta, ajustes] = botones.slice(-2);
  pruebas.push(['«+» y Ajustes siguen a la vista', nombre(alta).startsWith('Añadir cuenta') && nombre(ajustes).startsWith('Ajustes')
    && alta.getBoundingClientRect().bottom <= innerHeight && ajustes.getBoundingClientRect().bottom <= innerHeight
    && alta.getBoundingClientRect().top >= lista.getBoundingClientRect().bottom - 0.5]);

  // La activa es la undécima: se trae a la vista y lleva su marca lateral,
  // del color del texto y no del de la cuenta.
  const conMarca = articulos.filter((a) => getComputedStyle(a, '::before').content !== 'none');
  const activa = articulos[10];
  const marca = getComputedStyle(activa, '::before');
  pruebas.push(['solo la activa lleva marca lateral', conMarca.length === 1 && conMarca[0] === activa]);
  pruebas.push(['la marca se distingue sin color: 4 px del color del texto', marca.width === '4px'
    && contraste(marca.backgroundColor, getComputedStyle(barra).backgroundColor) >= 7]);
  pruebas.push(['la activa está a la vista', dentro(activa, lista) && lista.scrollTop > 0]);
  pruebas.push(['y lo dice también a quien no la ve', botones[10].getAttribute('aria-current') === 'true'
    && botones.filter((b) => b.getAttribute('aria-current')).length === 1]);

  // Etiquetas y nombres.
  const etiqueta = (b) => b.firstChild.textContent;
  pruebas.push(['dos cuentas con las mismas iniciales no llevan la misma etiqueta', etiqueta(botones[2]) === 'JP¹' && etiqueta(botones[3]) === 'JP²'
    && new Set(botones.slice(0, 12).map(etiqueta)).size === 12]);
  pruebas.push(['un emoji no se parte', etiqueta(botones[5]) === '😃F']);
  pruebas.push(['el nombre accesible dice nombre, silencio, no leídos y atajo', nombre(botones[1]) === 'Trabajo, silenciada, 3 mensajes sin leer  (Ctrl+2)'
    && nombre(botones[7]) === 'Soporte, 1 mensaje sin leer  (Ctrl+8)' && nombre(botones[11]) === 'Antiguos alumnos']);
  pruebas.push(['las silenciadas llevan su símbolo', botones.filter((b) => b.querySelector('.wrusp-muted')).length === 2
    && !!botones[1].querySelector('.wrusp-muted') && !!botones[6].querySelector('.wrusp-muted')]);

  // Contrastes: el número sobre su insignia y las iniciales sobre el botón.
  const insignias = [...barra.querySelectorAll('.wrusp-badge')];
  const peorInsignia = Math.min(...insignias.map((n) => contraste(getComputedStyle(n).color, getComputedStyle(n).backgroundColor)));
  pruebas.push(['hay una insignia por cuenta con mensajes, y la de 120 dice 99+', insignias.length === 5 && insignias.some((n) => n.textContent === '99+')]);
  pruebas.push(['el número se lee sobre cualquier color (' + peorInsignia.toFixed(1) + ':1)', peorInsignia >= 4.5]);
  const peorBoton = Math.min(...botones.map((b) => contraste(getComputedStyle(b).color, getComputedStyle(b).backgroundColor)));
  pruebas.push(['las iniciales se leen sobre el botón (' + peorBoton.toFixed(1) + ':1)', peorBoton >= 3]);

  // Con el teclado: F6 entra, las flechas recorren, Escape devuelve.
  caja.focus();
  // La vista ya le ha contado a Rust sus no leídos al cargar; lo que se mira
  // desde aquí son las órdenes del teclado.
  window.ordenes.length = 0;
  pruebas.push(['las flechas en el chat son del chat', !tecla('ArrowDown', caja).defaultPrevented && document.activeElement === caja]);
  const f6 = tecla('F6');
  pruebas.push(['F6 lleva el foco al botón de la cuenta activa', f6.defaultPrevented && document.activeElement === botones[10] && window.ordenes.length === 0]);
  for (let i = 0; i < 10; i++) tecla('ArrowUp');
  pruebas.push(['las flechas recorren las cuentas', document.activeElement === botones[0]]);
  pruebas.push(['y la lista acompaña al foco', dentro(botones[0], lista)]);
  nota += ' · lista en ' + lista.scrollTop;
  tecla('ArrowUp');
  pruebas.push(['desde la primera, arriba va a Ajustes', document.activeElement === ajustes]);
  tecla('ArrowDown');
  tecla('End');
  pruebas.push(['Fin va al último', document.activeElement === ajustes]);
  tecla('Home');
  pruebas.push(['Inicio, al primero', document.activeElement === botones[0]]);
  // Llega un mensaje mientras se anda por la barra: se repinta entera.
  estado.accounts[0].unread = 5;
  window.__wruspRender();
  const repintado = document.activeElement;
  pruebas.push(['un repintado no le quita el foco al teclado', repintado !== botones[0] && repintado.isConnected
    && repintado === barra.querySelector('.wrusp-btn') && !!repintado.querySelector('.wrusp-badge')]);
  tecla('ArrowDown');
  tecla('ArrowDown');
  document.activeElement.click();
  pruebas.push(['Intro en un botón abre esa cuenta', window.ordenes.join(',') === 'switch/c3']);
  tecla('Escape');
  pruebas.push(['Escape devuelve el foco al chat', document.activeElement === caja]);
  tecla('F6');
  tecla('F6');
  pruebas.push(['y F6 otra vez, también', document.activeElement === caja]);
"##;

/// Con la barra nativa la página no dibuja nada: solo pasa la orden.
const NATIVA: &str = r##"
  pruebas.push(['la página no pinta la barra', !document.getElementById('wrusp-rail')]);
  pruebas.push(['ni se aparta para dejarle sitio', getComputedStyle(document.body).paddingLeft !== '60px'
    && Math.round(document.getElementById('app').getBoundingClientRect().left) === 0]);
  caja.focus();
  window.ordenes.length = 0;
  const f6 = tecla('F6');
  pruebas.push(['F6 le pasa la orden a Rust', f6.defaultPrevented && window.ordenes.join(',') === 'rail']);
  pruebas.push(['y las flechas siguen siendo de la página', !tecla('ArrowDown', caja).defaultPrevented && !tecla('Escape', caja).defaultPrevented]);
"##;

fn pagina(en_pagina: bool, oscuro: bool, comprobaciones: &str) -> String {
    let (cuentas, sin_leer) = cuentas();
    PAGINA
        .replace("MODO", &rail::mode_script(en_pagina))
        .replace("BARRA", &rail::runtime_script("c11"))
        .replace(
            "ESTADO",
            &rail::state_script(&cuentas, "c11", oscuro, &sin_leer),
        )
        .replace("COMPROBACIONES", comprobaciones)
}

fn correr(nombre: &str, html: &str, fallos: std::rc::Rc<std::cell::Cell<u32>>) {
    let sin_respuesta = fallos.clone();
    let ventana = gtk::Window::new(gtk::WindowType::Toplevel);
    ventana.set_default_size(640, 480);
    let vista = WebView::new();
    if let Some(ajustes) = WebViewExt::settings(&vista) {
        ajustes.set_enable_write_console_messages_to_stdout(true);
        ajustes.set_hardware_acceleration_policy(webkit2gtk::HardwareAccelerationPolicy::Never);
    }
    ventana.add(&vista);
    ventana.show_all();

    let temporizador: std::rc::Rc<std::cell::Cell<Option<gtk::glib::SourceId>>> =
        std::rc::Rc::new(std::cell::Cell::new(None));
    let nombre_informe = nombre.to_string();
    let temporizador_informe = temporizador.clone();
    vista.connect_title_notify(move |v| {
        let Some(titulo) = v.title() else { return };
        let Some(msg) = titulo.strip_prefix("WRUSP:") else {
            return;
        };
        println!("\n── {nombre_informe}");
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
    vista.load_html(html, Some("http://localhost/"));

    let nombre_tiempo = nombre.to_string();
    let temporizador_vencido = temporizador.clone();
    temporizador.set(Some(gtk::glib::timeout_add_seconds_local(15, move || {
        temporizador_vencido.set(None);
        println!("\n── {nombre_tiempo}");
        println!("   FALLO (tiempo agotado: el caso no llegó a informar)");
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
    let fallos = std::rc::Rc::new(std::cell::Cell::new(0));
    let casos = [
        (
            "Doce cuentas en 640 × 480, tema claro",
            pagina(true, false, INYECTADA),
        ),
        (
            "Doce cuentas en 640 × 480, tema oscuro",
            pagina(true, true, INYECTADA),
        ),
        (
            "Con la barra nativa, la página solo pasa la orden",
            pagina(false, false, NATIVA),
        ),
    ];
    for (nombre, html) in &casos {
        correr(nombre, html, fallos.clone());
    }
    println!();
    if fallos.get() > 0 {
        println!("{} de {} caso(s) con fallos", fallos.get(), casos.len());
        std::process::exit(1);
    }
    println!("Todo bien ({} casos).", casos.len());
}
