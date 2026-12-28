//! Banco del historial que se pierde al vincular (ADR-074).
//!
//! WhatsApp Web guarda cada bloque del historial en una sola transacción, y un
//! mensaje con un `_` en su identificador la tumba entera sin avisar. Wrusp
//! corrige el identificador antes, con `historial.js`.
//!
//! La página hace de WhatsApp: las piezas que envuelve el guion con sus mismos
//! nombres, que además tardan en cargar; un worker de verdad al que se le
//! *transfiere* el bloque comprimido, y un guardado de todo o nada que lee las
//! claves como WhatsApp. Se monta dos veces a la vez, **sin** el guion —el
//! bloque tiene que perderse, o el banco no estaría probando nada— y **con** él.
//!
//! Necesita sesión gráfica y tarda unos segundos:
//!
//! ```sh
//! cargo run --example banco_historial
//! ```

use gtk::prelude::*;
use javascriptcore::ValueExt;
use std::cell::Cell;
use std::rc::Rc;
use webkit2gtk::{
    SettingsExt, UserContentInjectedFrames, UserContentManager, UserContentManagerExt, UserScript,
    UserScriptInjectionTime, WebView, WebViewExt,
};

const PAGINA: &str = r#"<!doctype html><meta charset="utf-8"><title>cargando</title><body>
<script id="comun">
  // Lo justo de protobuf para escribir y leer un HistorySync.
  const varint = (n) => { const o = []; while (n > 127) { o.push((n % 128) | 128); n = Math.floor(n / 128); } o.push(n); return o; };
  const campo = (n, v) => typeof v === 'number' ? [...varint(n * 8), ...varint(v)] : [...varint(n * 8 + 2), ...varint(v.length), ...v];
  const letras = (t) => [...new TextEncoder().encode(t)];
  const leer = (b) => {
    const campos = [];
    let i = 0;
    const numero = () => { let v = 0, p = 1, o; do { o = b[i++]; v += (o & 127) * p; p *= 128; } while (o > 127); return v; };
    while (i < b.length) {
      const clave = numero();
      const n = numero();
      if (clave % 8 === 2) { campos.push([Math.floor(clave / 8), b.subarray(i, i + n)]); i += n; }
      else campos.push([Math.floor(clave / 8), n]);
    }
    return campos;
  };
  const todos = (b, n) => leer(b).filter((c) => c[0] === n).map((c) => c[1]);
  const uno = (b, n) => todos(b, n)[0];
  const cadena = (b) => b && new TextDecoder().decode(b);

  // Las claves de los mensajes, escritas como las escribe WhatsApp.
  const claves = (historial) => todos(historial, 2).flatMap((c) => todos(c, 2)).map((m) => {
    const info = uno(m, 1);
    const clave = uno(info, 1);
    const chat = cadena(uno(clave, 1));
    const mio = uno(clave, 2) === 1;
    const autor = cadena(uno(clave, 4)) ?? (chat.endsWith('@g.us') ? (mio ? 'yo@lid' : cadena(uno(info, 5))) : undefined);
    return [mio, chat, cadena(uno(clave, 3)), ...(autor ? [autor] : [])].join('_');
  });
  // Y guardadas como las guarda: si una se lee mal, no se guarda ninguna.
  const guardar = (historial) => {
    const leidas = claves(historial);
    for (const c of leidas) {
      const p = c.split('_');
      const autor = p.length === 4 ? p[3] : p.length === 5 ? p[4] : undefined;
      if (autor !== undefined && !autor.includes('@')) throw new Error('InvalidWidError');
    }
    return leidas;
  };
  const inflar = async (datos) => new Uint8Array(await new Response(
    new Blob([datos]).stream().pipeThrough(new DecompressionStream(new Uint8Array(datos)[0] === 31 ? 'gzip' : 'deflate'))).arrayBuffer());
</script>
<script>
  const trabajador = new Worker(URL.createObjectURL(new Blob([document.getElementById('comun').textContent, `
    onmessage = async ({ data: { turno, carga } }) => {
      let r;
      try { r = guardar(await inflar(carga.data)); } catch (e) { r = String(e.message); }
      postMessage({ turno, r });
    };`])));
  const esperas = [];
  trabajador.onmessage = ({ data }) => esperas[data.turno](data.r);
  const puente = { sendAndReceive: (espacio, orden, carga, _a, _b, _c, transferir) => new Promise((ok) => {
    trabajador.postMessage({ turno: esperas.push(ok) - 1, carga }, transferir);
  }) };
  const piezas = {
    WAWebBackendWorkerClient: { getBackendWorkerBridge: () => Promise.resolve(puente) },
    decodeProtobuf: { decodeProtobuf: (formato, datos) => guardar(datos) },
  };
  // Como WhatsApp, las piezas no están desde el principio.
  const nacida = performance.now();
  window.require = (n) => {
    if (performance.now() - nacida < 400 || !piezas[n]) throw new Error('Requiring unknown module "' + n + '"');
    return piezas[n];
  };
  const notas = [];
  window.__wruspOrden = (o) => notas.push(decodeURIComponent(o));

  const PERSONA = '34600000000@s.whatsapp.net', GRUPO = '1203630000@g.us', HEX = '_abc0123456789def';
  const mensaje = (chat, id, { mio = 0, autor, suelto, texto = 'hola_mundo' } = {}) => campo(2, campo(1, [
    ...campo(1, [...campo(1, letras(chat)), ...campo(2, mio), ...campo(3, letras(id)), ...(autor ? campo(4, letras(autor)) : [])]),
    ...campo(2, campo(1, letras(texto))), ...campo(3, 1766900000), ...(suelto ? campo(5, letras(suelto)) : []),
  ]));
  const chat = (id, ...mensajes) => campo(2, [...campo(1, letras(id)), ...mensajes.flat()]);
  const bloque = (...chats) => new Uint8Array([...campo(1, 3), ...chats.flat(), ...campo(5, 1)]);
  const SANO = bloque(chat(PERSONA, mensaje(PERSONA, 'NORMAL0000000001')),
    chat(GRUPO, mensaje(GRUPO, 'CONAUTOR00000001' + HEX, { suelto: PERSONA }), mensaje(GRUPO, 'MIO0000000000001' + HEX, { mio: 1 })));
  const MALO = bloque(
    chat(PERSONA, mensaje(PERSONA, 'NORMAL0000000001'), mensaje(PERSONA, 'PERSONA000000001' + HEX),
      mensaje(PERSONA, 'CITA000000000001', { texto: 'cita a PERSONA000000001' + HEX })),
    chat(GRUPO, mensaje(GRUPO, 'AVISO00000000001' + HEX), mensaje(GRUPO, 'CONAUTOR00000001' + HEX, { autor: PERSONA })));

  const enviar = async (datos, formato = 'deflate') => {
    const data = await new Response(new Blob([datos]).stream().pipeThrough(new CompressionStream(formato))).arrayBuffer();
    return puente.sendAndReceive('historySync', 'processV2', { data, chunkInfo: { chunkOrder: 1 } }, false, undefined, undefined, [data]);
  };
  const intentar = (f) => { try { return f(); } catch (e) { return e.message; } };
  // Un fallo de la propia página también tiene que verse.
  const acabar = (r) => { window.resultado = r; document.title = 'listo'; };
  onunhandledrejection = (e) => acabar({ error: String(e.reason), notas });
  setTimeout(async () => {
    const r = {
      sano: await enviar(SANO), zlib: await enviar(MALO), gzip: await enviar(MALO, 'gzip'),
      pagina: intentar(() => piezas.decodeProtobuf.decodeProtobuf({ name: 'HistorySync' }, MALO.slice())),
      otro: intentar(() => piezas.decodeProtobuf.decodeProtobuf({ name: 'Otro' }, MALO.slice())),
      notas,
    };
    const cita = MALO.slice();
    intentar(() => piezas.decodeProtobuf.decodeProtobuf({ name: 'HistorySync' }, cita));
    r.cita = cadena(cita).includes('cita a PERSONA000000001' + HEX.replace('_', '-'));
    r.texto = cadena(cita).split('hola_mundo').length - 1;
    acabar(r);
  }, 1500);
</script>"#;

/// Lo que tiene que quedar guardado de cada bloque.
fn comprobar(con_guion: bool, visto: &serde_json::Value) -> u32 {
    let sano = serde_json::json!([
        "false_34600000000@s.whatsapp.net_NORMAL0000000001",
        "false_1203630000@g.us_CONAUTOR00000001_abc0123456789def_34600000000@s.whatsapp.net",
        "true_1203630000@g.us_MIO0000000000001_abc0123456789def_yo@lid"
    ]);
    let corregido = serde_json::json!([
        "false_34600000000@s.whatsapp.net_NORMAL0000000001",
        "false_34600000000@s.whatsapp.net_PERSONA000000001-abc0123456789def",
        "false_34600000000@s.whatsapp.net_CITA000000000001",
        "false_1203630000@g.us_AVISO00000000001-abc0123456789def",
        "false_1203630000@g.us_CONAUTOR00000001_abc0123456789def_34600000000@s.whatsapp.net"
    ]);
    let perdido = serde_json::json!("InvalidWidError");
    let malo = if con_guion { &corregido } else { &perdido };
    let anotado = visto["notas"].as_array().is_some_and(|notas| {
        let hay = |t: &str| {
            notas
                .iter()
                .any(|n| n.as_str().is_some_and(|n| n.contains(t)))
        };
        if con_guion {
            hay("bloque 1 revisado; identificadores corregidos: 0")
                && hay("bloque 1 revisado; identificadores corregidos: 2")
                && hay("en la página")
        } else {
            notas.is_empty()
        }
    });
    let casos = [
        ("un bloque sano se guarda igual", visto["sano"] == sano),
        ("bloque con ids ilegibles (zlib)", visto["zlib"] == *malo),
        ("bloque con ids ilegibles (gzip)", visto["gzip"] == *malo),
        ("el que descodifica la página", visto["pagina"] == *malo),
        ("otro protobuf no se toca", visto["otro"] == perdido),
        ("la cita sigue al mensaje", visto["cita"] == con_guion),
        ("los textos no cambian", visto["texto"] == 4),
        ("el registro lo cuenta", anotado),
    ];
    for (que, bien) in casos {
        println!("   {} {que}", if bien { "OK" } else { "FALLO" });
    }
    casos.iter().filter(|(_, bien)| !bien).count() as u32
}

fn main() {
    gtk::init().expect("no hay sesión gráfica");
    let fallos = Rc::new(Cell::new(0));
    let faltan = Rc::new(Cell::new(2));
    for con_guion in [false, true] {
        let inyectados = UserContentManager::new();
        if con_guion {
            inyectados.add_script(&UserScript::new(
                include_str!("../src/historial.js"),
                UserContentInjectedFrames::TopFrame,
                UserScriptInjectionTime::Start,
                &[],
                &[],
            ));
        }
        let vista: WebView = gtk::glib::Object::builder()
            .property("web-context", webkit2gtk::WebContext::new_ephemeral())
            .property("user-content-manager", &inyectados)
            .build();
        if let Some(ajustes) = WebViewExt::settings(&vista) {
            ajustes.set_enable_write_console_messages_to_stdout(true);
            ajustes.set_hardware_acceleration_policy(webkit2gtk::HardwareAccelerationPolicy::Never);
        }
        let ventana = gtk::Window::new(gtk::WindowType::Toplevel);
        ventana.set_default_size(320, 120);
        ventana.add(&vista);
        ventana.show_all();
        let (fallos, faltan) = (fallos.clone(), faltan.clone());
        vista.connect_title_notify(move |vista| {
            if vista.title().as_deref() != Some("listo") {
                return;
            }
            let (fallos, faltan) = (fallos.clone(), faltan.clone());
            // Por el título no cabe: WebKit lo recorta.
            vista.evaluate_javascript(
                "JSON.stringify(resultado)",
                None,
                None,
                gtk::gio::Cancellable::NONE,
                move |r| {
                    let texto = r.map(|v| v.to_str().to_string()).unwrap_or_default();
                    let visto = serde_json::from_str(&texto).unwrap_or_default();
                    println!(
                        "\n{} el guion de Wrusp",
                        if con_guion { "Con" } else { "Sin" }
                    );
                    let malos = comprobar(con_guion, &visto);
                    if malos > 0 {
                        println!("   {texto}");
                    }
                    fallos.set(fallos.get() + malos);
                    faltan.set(faltan.get() - 1);
                    if faltan.get() == 0 {
                        gtk::main_quit();
                    }
                },
            );
        });
        vista.load_html(PAGINA, Some("https://wrusp.invalid/"));
    }
    gtk::glib::timeout_add_seconds_local(30, || {
        gtk::main_quit();
        gtk::glib::ControlFlow::Break
    });
    gtk::main();

    println!();
    if faltan.get() > 0 {
        println!("{} página(s) sin respuesta", faltan.get());
    }
    if fallos.get() > 0 {
        println!("{} comprobación(es) con fallos", fallos.get());
    }
    if faltan.get() > 0 || fallos.get() > 0 {
        std::process::exit(1);
    }
    println!("Todo bien.");
}
