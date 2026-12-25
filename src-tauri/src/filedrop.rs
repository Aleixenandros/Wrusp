//! Ficheros que entran en un chat: soltados sobre la vista o pegados.
//!
//! Son dos agujeros del motor con el mismo remedio. Medidos con banco de
//! pruebas propio (`WRUSP_TEST_URL`), no supuestos:
//!
//! - **Soltar**: WebKitGTK entrega el soltado con la ruta del fichero
//!   (`text/uri-list`) pero **no** construye el `File` que espera la página:
//!   `DROP ficheros=0 tipos=[text/uri-list|text/html]`.
//! - **Pegar**: con un PNG en el portapapeles, el evento `paste` le llega a la
//!   página vacío del todo —`tipos=[] ficheros=0 items=[]`— mientras el motor
//!   sí incrusta la imagen en el DOM como `<img src="blob:…">`. Con texto, en
//!   cambio, llega `tipos=[text/plain]`. WhatsApp escucha ese evento buscando
//!   un fichero y no encuentra nada que adjuntar.
//!
//! El puente lo pone Wrusp: Rust lee los bytes y **los empuja** a la vista con
//! `eval`, en trozos de base64, y la página arma los `File` y se los entrega a
//! WhatsApp como un soltado normal.
//!
//! Antes los bytes se servían por `wrusp://drop/…` y la página los pedía con
//! `fetch`; la CSP de WhatsApp lo bloquea (`connect-src` no admite esquemas
//! propios) y arrastrar dejó de funcionar sin decir nada. Empujar por `eval`
//! no depende de la CSP —comprobado reproduciendo la política en el banco de
//! pruebas— y de paso la página ya no puede *pedir* nada: solo recibe lo que
//! el usuario acaba de soltar o pegar.
//!
//! Cada gesto es un **lote** con su número, y dentro de él cada fichero tiene
//! un índice que no se reutiliza. Hasta la 0.4.26 solo había índice, y el de
//! un fichero que fallaba a medias —una lectura rota, un `eval` que no
//! llegaba— se le daba al siguiente: la página, que guardaba los trozos por
//! índice, pegaba el principio del primero al segundo y WhatsApp recibía un
//! adjunto con el nombre de uno y bytes de los dos (A03). Ahora lo que falla
//! se descarta en la página, el índice no vuelve a usarse y, al cerrar cada
//! fichero, la página comprueba que tiene exactamente los bytes que se leyeron.

use crate::runtime::AppHandle;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::Manager;

/// Bytes por `eval`; en base64 son algo más de 1 MB de script por viaje.
const TROZO: usize = 768 * 1024;

/// Tope por fichero: pasarlo por la vista cuesta memoria en el proceso web, y
/// más allá de esto no compensa. Lo que se descarte se dice en el registro.
const MAX_FICHERO: u64 = 256 * 1024 * 1024;
const MB: u64 = 1024 * 1024;

/// Punto de entrega «donde toque»: lo pegado no tiene coordenadas, así que va
/// al elemento con el foco (la caja del chat abierto).
#[cfg(target_os = "linux")]
const DONDE_TOCA: i64 = -1;

/// Número del lote siguiente. Uno por gesto, para toda la ejecución: la
/// página lo usa para no mezclar lo de un gesto con lo de otro.
static LOTE: AtomicU64 = AtomicU64::new(1);

/// Lo que se entrega a la vista: un fichero del disco o unos bytes en memoria.
enum Entrada {
    Ruta(PathBuf),
    #[cfg(any(target_os = "linux", test))]
    Bytes {
        nombre: String,
        tipo: String,
        datos: Vec<u8>,
    },
    /// Un origen cualquiera, para probar lecturas que fallan a medias.
    #[cfg(test)]
    Lector {
        nombre: String,
        origen: Box<dyn Read>,
    },
}

/// Entrega a la vista los ficheros soltados sobre ella, en el punto exacto
/// donde se soltaron (en píxeles CSS).
pub fn soltar(app: &AppHandle, etiqueta: &str, rutas: Vec<PathBuf>, x: i64, y: i64) {
    // Un directorio soltado no se puede adjuntar.
    let entradas: Vec<Entrada> = rutas
        .into_iter()
        .filter(|ruta| ruta.is_file())
        .map(Entrada::Ruta)
        .collect();
    entregar(app, etiqueta, entradas, x, y);
}

/// Entrega al chat lo que haya en el portapapeles: los ficheros copiados en el
/// gestor de ficheros o, si no los hay, la imagen.
///
/// Se pide por la vía asíncrona (`request_*`) y no por `wait_for_*`: esta
/// función corre en el hilo de GTK, y la espera síncrona lo deja parado hasta
/// que conteste el dueño del portapapeles —otra aplicación, que puede tardar o
/// no contestar—. Con la interfaz parada, el gestor de ventanas da la
/// aplicación por colgada y sus botones dejan de responder.
#[cfg(target_os = "linux")]
pub fn pegar(app: &AppHandle, etiqueta: &str) {
    use gtk::gdk;

    let Some(pantalla) = gdk::Display::default() else {
        return;
    };
    let Some(portapapeles) = gtk::Clipboard::default(&pantalla) else {
        return;
    };

    let app = app.clone();
    let etiqueta = etiqueta.to_string();

    // Un fichero copiado conserva nombre y tipo, así que tiene preferencia
    // sobre la imagen que el escritorio ofrezca del mismo contenido.
    portapapeles.request_contents(
        &gdk::Atom::intern("text/uri-list"),
        move |papeles, datos| {
            let rutas: Vec<Entrada> = datos
                .uris()
                .iter()
                .filter_map(|uri| uri.parse::<tauri::Url>().ok())
                .filter_map(|url| url.to_file_path().ok())
                .filter(|ruta| ruta.is_file())
                .map(Entrada::Ruta)
                .collect();
            if !rutas.is_empty() {
                entregar(&app, &etiqueta, rutas, DONDE_TOCA, DONDE_TOCA);
                return;
            }

            papeles.request_image(move |_, imagen| {
                let Some(imagen) = imagen else {
                    return; // no había nada que Wrusp pueda adjuntar
                };
                match imagen.save_to_bufferv("png", &[]) {
                    Ok(datos) => entregar(
                        &app,
                        &etiqueta,
                        vec![Entrada::Bytes {
                            nombre: "imagen-pegada.png".to_string(),
                            tipo: "image/png".to_string(),
                            datos,
                        }],
                        DONDE_TOCA,
                        DONDE_TOCA,
                    ),
                    Err(err) => eprintln!("wrusp: no se pudo convertir la imagen pegada ({err})"),
                }
            });
        },
    );
}

/// En Windows y macOS el motor sí le entrega a la página lo que se pega.
#[cfg(not(target_os = "linux"))]
pub fn pegar(_app: &AppHandle, _etiqueta: &str) {}

/// Empuja las entradas a la vista y le pide que las suelte sobre la página.
fn entregar(app: &AppHandle, etiqueta: &str, entradas: Vec<Entrada>, x: i64, y: i64) {
    if entradas.is_empty() {
        return;
    }
    let Some(vista) = app.get_webview(etiqueta) else {
        return;
    };

    let lote = LOTE.fetch_add(1, Ordering::Relaxed);
    let mut eval = |script: String| vista.eval(script).is_ok();
    let entregados = empujar_lote(&mut eval, lote, entradas);
    if entregados == 0 {
        eprintln!("wrusp: no se pudo preparar ningún fichero para la vista");
        // Nada entero: la página tira lo que le haya llegado de este lote.
        let _ = vista.eval(format!(
            "window.__wruspDescartar && window.__wruspDescartar({lote})"
        ));
        return;
    }
    eprintln!("wrusp: {entregados} fichero(s) empujados a la vista ({x}, {y})");
    let _ = vista.eval(format!(
        "window.__wruspEntregar && window.__wruspEntregar({x}, {y}, {lote})"
    ));
}

/// Empuja a la página las entradas de un lote y devuelve cuántas han llegado
/// enteras. `eval` ejecuta un script en la vista y dice si se pudo mandar.
///
/// El índice de cada fichero es su posición en el lote, **falle o no**: el de
/// uno que se queda a medias no pasa al siguiente, y lo que la página tuviera
/// de él se le manda descartar.
fn empujar_lote(eval: &mut dyn FnMut(String) -> bool, lote: u64, entradas: Vec<Entrada>) -> usize {
    let mut entregados = 0;
    for (indice, entrada) in entradas.into_iter().enumerate() {
        let (nombre, listo) = match entrada {
            Entrada::Ruta(ruta) => (
                ruta.display().to_string(),
                empujar_fichero(eval, lote, indice, &ruta),
            ),
            #[cfg(any(target_os = "linux", test))]
            Entrada::Bytes {
                nombre,
                tipo,
                datos,
            } => {
                let listo = empujar(eval, lote, indice, &nombre, &tipo, &mut datos.as_slice());
                (nombre, listo)
            }
            #[cfg(test)]
            Entrada::Lector { nombre, mut origen } => {
                let listo = empujar(eval, lote, indice, &nombre, "text/plain", &mut *origen);
                (nombre, listo)
            }
        };
        if listo {
            entregados += 1;
        } else {
            eprintln!("wrusp: «{nombre}» no se entrega: falló antes de llegar entero a la vista");
            let _ = eval(format!(
                "window.__wruspDescartar && window.__wruspDescartar({lote}, {indice})"
            ));
        }
    }
    entregados
}

/// Lee un fichero del disco y lo empuja a la vista.
fn empujar_fichero(
    eval: &mut dyn FnMut(String) -> bool,
    lote: u64,
    indice: usize,
    ruta: &Path,
) -> bool {
    let tamano = std::fs::metadata(ruta).map(|m| m.len()).unwrap_or_default();
    if tamano > MAX_FICHERO {
        eprintln!(
            "wrusp: {} ocupa {} MB y no se adjunta (tope {} MB)",
            ruta.display(),
            tamano / MB,
            MAX_FICHERO / MB
        );
        return false;
    }
    let mut fichero = match std::fs::File::open(ruta) {
        Ok(fichero) => fichero,
        Err(err) => {
            eprintln!("wrusp: no se pudo abrir {} ({err})", ruta.display());
            return false;
        }
    };
    let nombre = ruta
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "fichero".to_string());
    empujar(
        eval,
        lote,
        indice,
        &nombre,
        &mime_por_extension(ruta),
        &mut fichero,
    )
}

/// Manda el contenido en trozos de base64 y cierra el fichero en la página,
/// diciéndole cuántos bytes tiene que haber recibido.
fn empujar(
    eval: &mut dyn FnMut(String) -> bool,
    lote: u64,
    indice: usize,
    nombre: &str,
    tipo: &str,
    origen: &mut dyn Read,
) -> bool {
    let mut buffer = vec![0u8; TROZO];
    let mut total: u64 = 0;
    loop {
        let leidos = match origen.read(&mut buffer) {
            Ok(0) => break,
            Ok(leidos) => leidos,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => {
                eprintln!("wrusp: no se pudo leer «{nombre}» ({err})");
                return false;
            }
        };
        total += leidos as u64;
        // El base64 solo tiene caracteres seguros dentro de una cadena de JS.
        let trozo = base64(&buffer[..leidos]);
        if !eval(format!(
            "window.__wruspTrozo && window.__wruspTrozo({lote}, {indice}, \"{trozo}\")"
        )) {
            return false;
        }
    }
    let nombre = serde_json::to_string(nombre).unwrap_or_else(|_| "\"fichero\"".to_string());
    let tipo =
        serde_json::to_string(tipo).unwrap_or_else(|_| "\"application/octet-stream\"".into());
    eval(format!(
        "window.__wruspFichero && window.__wruspFichero({lote}, {indice}, {nombre}, {tipo}, {total})"
    ))
}

/// Base64 estándar (RFC 4648). A mano: son seis líneas y ahorra una
/// dependencia para lo único que hace falta, escribirlo.
pub(crate) fn base64(datos: &[u8]) -> String {
    const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut salida = String::with_capacity(datos.len().div_ceil(3) * 4);
    for grupo in datos.chunks(3) {
        let n = (u32::from(grupo[0]) << 16)
            | (u32::from(grupo.get(1).copied().unwrap_or(0)) << 8)
            | u32::from(grupo.get(2).copied().unwrap_or(0));
        let letra = |desplazamiento: u32| ALFABETO[((n >> desplazamiento) & 0x3F) as usize] as char;
        salida.push(letra(18));
        salida.push(letra(12));
        salida.push(if grupo.len() > 1 { letra(6) } else { '=' });
        salida.push(if grupo.len() > 2 { letra(0) } else { '=' });
    }
    salida
}

/// Tipo de contenido a ojo de la extensión. Solo para que la página vea algo
/// razonable: quien decide qué hacer con el fichero es WhatsApp.
fn mime_por_extension(ruta: &Path) -> String {
    let ext = ruta
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let tipo = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "mp3" => "audio/mpeg",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/opus",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "heic" => "image/heic",
        "avif" => "image/avif",
        "pdf" => "application/pdf",
        "txt" | "log" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "json" => "application/json",
        "xml" => "application/xml",
        "html" | "htm" => "text/html",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "zip" => "application/zip",
        "gz" | "tgz" => "application/gzip",
        "tar" => "application/x-tar",
        "7z" => "application/x-7z-compressed",
        "rar" => "application/vnd.rar",
        // Sin extensión conocida, WhatsApp lo trata como documento genérico.
        _ => "application/octet-stream",
    };
    tipo.to_string()
}

/// Script inyectado en las vistas de cuenta: recibe los ficheros que empuja
/// Rust, se los entrega a WhatsApp como un soltado, y avisa cuando lo pegado
/// no le ha llegado a la página.
pub const SCRIPT: &str = r#"(function () {
  // Cada gesto (un soltado, un pegado) es un lote, y cada fichero suyo tiene
  // un índice que no se repite. Lo que llega se guarda por «lote:índice».
  const partes = new Map();   // «lote:índice» → { trozos, bytes } a medio recibir
  const listos = new Map();   // lote → ficheros completos, a la espera de entregarse
  const clave = (lote, i) => lote + ':' + i;
  const loteDe = (k) => Number(k.slice(0, k.indexOf(':')));

  // Sin esto no hay forma de saber por qué falla una entrega: la página es la
  // única que ve si WhatsApp la acepta.
  const anotar = (texto) => {
    if (window.__wruspOrden) window.__wruspOrden('log/?m=' + encodeURIComponent(texto));
  };

  // Rust empuja los bytes en base64. La página no puede pedirlos (la CSP de
  // WhatsApp no admite `wrusp://` en connect-src), pero sí recibirlos: lo que
  // llega por `eval` no lo gobierna la CSP.
  window.__wruspTrozo = function (lote, i, b64) {
    const bruto = atob(b64);
    const bytes = new Uint8Array(bruto.length);
    for (let k = 0; k < bruto.length; k++) bytes[k] = bruto.charCodeAt(k);
    const parte = partes.get(clave(lote, i)) || { trozos: [], bytes: 0 };
    parte.trozos.push(bytes);
    parte.bytes += bytes.length;
    partes.set(clave(lote, i), parte);
  };

  // Rust no pudo terminar un fichero (o, sin índice, el lote entero): lo que
  // hubiera llegado de él se tira.
  window.__wruspDescartar = function (lote, i) {
    if (i !== undefined) {
      partes.delete(clave(lote, i));
      return;
    }
    for (const k of [...partes.keys()]) if (loteDe(k) === lote) partes.delete(k);
    listos.delete(lote);
  };

  // Cierra un fichero. `total` son los bytes que Rust leyó: si la página no
  // tiene exactamente esos, le falta un trozo o le sobra uno de otro, y un
  // adjunto incompleto o mezclado no se entrega.
  window.__wruspFichero = function (lote, i, nombre, tipo, total) {
    const parte = partes.get(clave(lote, i)) || { trozos: [], bytes: 0 };
    partes.delete(clave(lote, i));
    if (parte.bytes !== total) {
      anotar('«' + nombre + '» llegó con ' + parte.bytes + ' bytes de ' + total + ': descartado');
      return;
    }
    const lista = listos.get(lote) || [];
    lista.push(new File(parte.trozos, nombre, { type: tipo }));
    listos.set(lote, lista);
  };
  const esperar = (ms) => new Promise((listo) => setTimeout(listo, ms));

  const transporte = (ficheros) => {
    const datos = new DataTransfer();
    for (const f of ficheros) datos.items.add(f);
    return datos;
  };

  // ── ¿Ha aceptado WhatsApp el adjunto? ────────────────────────────────────
  // Un soltado no dice por sí solo si ha servido de algo: `preventDefault` lo
  // llama cualquiera que escuche `dragover` —WhatsApp el primero— para que el
  // navegador no abra el fichero en la vista. Lo que sí se ve es el efecto:
  // cuando WhatsApp acepta un adjunto abre su previsualizador, con el botón
  // de enviar.
  //
  // El marcado de ese botón ha cambiado más de una vez: la 0.4.3 buscaba
  // exactamente `data-icon="send"` y con la WhatsApp real no acertó ni una
  // vez (cero «aceptado» en el registro desde entonces). Al no verlo, Wrusp
  // seguía probando vía tras vía y cada una añadía la misma imagen al
  // previsualizador: de ahí las fotos que se enviaban por duplicado. Ahora se
  // buscan varias formas del botón y del panel y, sobre todo, se compara la
  // página de antes con la de después: si aparecen botones de enviar o
  // paneles, o desaparecen las entradas de fichero del menú de adjuntar
  // (WhatsApp las desmonta al abrir el previsualizador), es que lo ha tomado.
  const SELECTOR_ENVIAR = '[data-icon="send"], [data-icon^="send"], [data-icon*="-send"], [data-icon$="send-filled"], [data-testid="send"], button[aria-label="Enviar" i], div[role="button"][aria-label="Enviar" i], button[aria-label="Send" i], div[role="button"][aria-label="Send" i]';
  const SELECTOR_PANEL = '[data-animate-modal-body], [data-animate-modal-popup], [data-animate-media-viewer], [data-testid="media-editor"], [data-testid="media-caption-input-container"], [role="dialog"]';

  // `offsetParent` cubre lo que esté oculto por cualquier ancestro; la medida
  // cubre lo que va en capas fijas, que no tienen offsetParent.
  const visible = (nodo) => {
    if (nodo.offsetParent !== null) return true;
    const caja = nodo.getBoundingClientRect();
    return caja.width > 0 && caja.height > 0;
  };
  const cuantos = (selector) => Array.prototype.filter.call(document.querySelectorAll(selector), visible).length;
  const foto = () => ({
    enviar: cuantos(SELECTOR_ENVIAR),
    paneles: cuantos(SELECTOR_PANEL),
    entradas: document.querySelectorAll('input[type="file"]').length,
  });
  const haCambiado = (antes) => {
    const ahora = foto();
    if (ahora.enviar > antes.enviar) return 'botón de enviar';
    if (ahora.paneles > antes.paneles) return 'panel';
    if (antes.entradas > 0 && ahora.entradas < antes.entradas) return 'entradas desmontadas';
    return '';
  };
  // Un previsualizador abierto ahora mismo: un botón de enviar visible dentro
  // de un panel visible. El de la caja de escritura no está en ningún panel,
  // así que tener texto a medias no cuenta.
  const previsualizadorAbierto = () => Array.prototype.some.call(
    document.querySelectorAll(SELECTOR_PANEL),
    (panel) => visible(panel) && Array.prototype.some.call(panel.querySelectorAll(SELECTOR_ENVIAR), visible));

  const esperarConfirmacion = async (antes, ms) => {
    for (let esperado = 0; esperado < ms; esperado += 100) {
      await esperar(100);
      const señal = haCambiado(antes);
      if (señal) return señal;
      if (previsualizadorAbierto()) return 'previsualizador';
    }
    return '';
  };

  // ── Las tres vías ────────────────────────────────────────────────────────
  const eventoArrastre = (tipo, x, y, ficheros) => new DragEvent(tipo, {
    bubbles: true, cancelable: true, composed: true,
    clientX: x, clientY: y, dataTransfer: transporte(ficheros),
  });
  const nuestro = (nodo) => !!(nodo && nodo.closest && nodo.closest('#wrusp-rail'));

  // El `dragenter` va donde cayó el ratón; el `drop`, sobre lo que haya en
  // ese punto un instante después. WhatsApp monta su capa «Suelta aquí» al
  // entrar el arrastre, y es esa capa la que escucha el `drop`: soltarlo
  // sobre el elemento original —un enlace de un mensaje, en el registro real—
  // no llegaba a ninguna parte.
  const soltarEn = async (destino, x, y, ficheros) => {
    destino.dispatchEvent(eventoArrastre('dragenter', x, y, ficheros));
    await esperar(150); // WhatsApp decide con estado de React entre un evento y el siguiente
    let objetivo = document.elementFromPoint(x, y);
    if (!objetivo || nuestro(objetivo)) objetivo = destino;
    if (objetivo !== destino) {
      objetivo.dispatchEvent(eventoArrastre('dragenter', x, y, ficheros));
      await esperar(40);
    }
    for (const tipo of ['dragover', 'dragover', 'drop']) {
      objetivo.dispatchEvent(eventoArrastre(tipo, x, y, ficheros));
      await esperar(40);
    }
    return objetivo;
  };

  const pegarEn = (destino, ficheros) => {
    const evento = new ClipboardEvent('paste', {
      clipboardData: transporte(ficheros), bubbles: true, cancelable: true, composed: true
    });
    destino.dispatchEvent(evento);
    return evento.defaultPrevented;
  };

  // Respaldo cuando el soltado no cuaja: la misma entrada de fichero que hay
  // detrás del menú de adjuntar. Solo las que declaren aceptar lo que traemos
  // (o, si no hay ninguna que lo declare, la primera que haya): probar las
  // demás «por si acaso» es lo que adjuntaba por partida doble.
  const porEntradaDeFichero = async (ficheros, antes) => {
    const soloMedios = ficheros.every((f) => /^(image|video)\//.test(f.type));
    const entradas = [...document.querySelectorAll('input[type="file"]')];
    const declara = (e) => /image|video/.test((e.getAttribute('accept') || '').toLowerCase());
    let preferidas = entradas.filter((e) => (soloMedios ? declara(e) : !declara(e)));
    if (!preferidas.length && entradas.length) preferidas = [entradas[0]];
    for (const entrada of preferidas) {
      try {
        entrada.files = transporte(ficheros).files;
      } catch (e) {
        continue; // esa entrada no admite que le pongamos ficheros
      }
      entrada.dispatchEvent(new Event('change', { bubbles: true }));
      if (await esperarConfirmacion(antes, 1500)) return entrada.getAttribute('accept') || 'sin accept';
    }
    return null;
  };

  // ── Una entrega por gesto ────────────────────────────────────────────────
  // Mientras una entrega está en curso no se empieza otra: en el registro
  // real dos Ctrl+V seguidos se solapaban y las dos cascadas se pisaban.
  let entregando = false;

  // `x` negativa = viene del portapapeles y no hay punto donde soltarlo.
  // Entrega **solo** lo de su lote. Lo que quede a medias de él o de lotes
  // anteriores ya no se va a completar —Rust los manda en orden—: fuera.
  window.__wruspEntregar = async function (x, y, lote) {
    const ficheros = listos.get(lote) || [];
    listos.delete(lote);
    let restos = 0;
    for (const k of [...partes.keys()]) {
      if (loteDe(k) <= lote) { partes.delete(k); restos++; }
    }
    for (const viejo of [...listos.keys()]) {
      if (viejo < lote) { listos.delete(viejo); restos++; }
    }
    if (restos) anotar('se descartan ' + restos + ' resto(s) de entregas que no terminaron');
    if (!ficheros.length) return;
    const nombres = ficheros.map((f) => f.name).join(', ');
    if (entregando) {
      anotar('hay una entrega en curso: se descarta ' + nombres);
      return;
    }
    // Con el previsualizador ya abierto no hay forma de distinguir si lo que
    // se ve es de este adjunto o del anterior, así que no se toca nada.
    if (previsualizadorAbierto()) {
      anotar('hay un adjunto a medias sin enviar: no se entrega ' + nombres);
      return;
    }
    entregando = true;
    try {
      await entregar(x, y, ficheros, nombres);
    } catch (e) {
      anotar('la entrega de ' + nombres + ' falló: ' + ((e && e.message) || e));
    } finally {
      entregando = false;
    }
  };

  async function entregar(x, y, ficheros, nombres) {
    const antes = foto();
    const foco = document.activeElement;
    const chat = document.querySelector('#main, [role="region"], [data-testid="conversation-panel-wrapper"], footer, [contenteditable="true"]');

    // Lo pegado se entrega como pegado, que es lo que WhatsApp espera de una
    // captura, y una sola vez: si su manejador se lo queda (`preventDefault`)
    // ya está adjuntado, se vea o no el previsualizador. Volver a intentarlo
    // por otra vía es justo lo que duplicaba las imágenes.
    if (x < 0) {
      const destino = (foco && foco !== document.body && !nuestro(foco)) ? foco : (chat || document.body);
      if (pegarEn(destino, ficheros)) {
        const señal = await esperarConfirmacion(antes, 1500);
        anotar('pegado aceptado' + (señal ? ' (' + señal + ')' : ' (sin confirmación visual)') + ': ' + nombres);
        return;
      }
      anotar('nadie recogió el pegado de ' + nombres + ': se prueba como soltado');
    }

    // Soltado: en el punto del ratón o, para lo pegado, en el centro del
    // panel de conversación.
    const px = x < 0 ? Math.round(window.innerWidth / 2) : x;
    const py = x < 0 ? Math.round(window.innerHeight / 2) : y;
    let destino = document.elementFromPoint(px, py);
    if (!destino || nuestro(destino)) destino = chat || document.body;
    const objetivo = await soltarEn(destino, px, py, ficheros);
    let señal = await esperarConfirmacion(antes, 1500);
    if (señal) {
      anotar('soltado aceptado en ' + (objetivo.tagName || '?') + ' (' + señal + '): ' + nombres);
      return;
    }
    // Una sola vía de respaldo, y solo si el soltado no ha dejado rastro.
    const entrada = await porEntradaDeFichero(ficheros, antes);
    if (entrada) {
      anotar('adjuntado por la entrada de fichero [' + entrada + ']: ' + nombres);
      return;
    }
    señal = haCambiado(antes);
    anotar('nadie aceptó ' + ficheros.length + ' fichero(s): ' + nombres +
           ' · soltado en ' + (objetivo.tagName || '?') +
           ' · entradas=' + document.querySelectorAll('input[type=file]').length +
           (señal ? ' · cambio tardío: ' + señal : ''));
  }

  // Pegar: si el motor no le pasa nada a la página —ni tipos ni ficheros—, es
  // que lo del portapapeles no es texto y se lo ha guardado. Lo lee Rust.
  window.addEventListener('paste', function (evento) {
    const datos = evento.clipboardData;
    if (!datos) return;
    const tipos = datos.types || [];
    if (tipos.length || (datos.files && datos.files.length)) return;
    // Sin esto, WebKit incrusta la imagen en la caja de texto como <img blob:>.
    evento.preventDefault();
    anotar('pegado vacío: se lo pedimos a Rust');
    if (window.__wruspOrden) window.__wruspOrden('pegar');
  }, true);
})();"#;

#[cfg(test)]
mod tests {
    use super::{base64, empujar_lote, Entrada};
    use std::io::Read;

    /// Da «AAA» y, a la segunda lectura, falla: un fichero que se rompe a
    /// medias, con su primer trozo ya en la página.
    struct SeRompe(bool);
    impl Read for SeRompe {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            if std::mem::replace(&mut self.0, true) {
                return Err(std::io::Error::other("disco desconectado"));
            }
            buffer[..3].copy_from_slice(b"AAA");
            Ok(3)
        }
    }

    fn bytes(nombre: &str, datos: &[u8]) -> Entrada {
        Entrada::Bytes {
            nombre: nombre.into(),
            tipo: "text/plain".into(),
            datos: datos.to_vec(),
        }
    }

    #[test]
    fn un_fichero_que_falla_a_medias_no_le_deja_su_indice_al_siguiente() {
        let mut scripts = Vec::new();
        let mut eval = |script: String| {
            scripts.push(script);
            true
        };
        let entregados = empujar_lote(
            &mut eval,
            7,
            vec![
                Entrada::Lector {
                    nombre: "a.txt".into(),
                    origen: Box::new(SeRompe(false)),
                },
                bytes("b.txt", b"BBB"),
            ],
        );
        assert_eq!(entregados, 1, "solo B llega entero");
        let llamadas: Vec<&str> = scripts
            .iter()
            .map(|s| s.split_once(" && ").unwrap().1)
            .collect();
        assert_eq!(
            llamadas,
            [
                // A deja un trozo en la página, falla, y se manda descartar.
                r#"window.__wruspTrozo(7, 0, "QUFB")"#,
                "window.__wruspDescartar(7, 0)",
                // B va con el índice 1: el 0 no se reutiliza.
                r#"window.__wruspTrozo(7, 1, "QkJC")"#,
                r#"window.__wruspFichero(7, 1, "b.txt", "text/plain", 3)"#,
            ]
        );
    }

    #[test]
    fn si_la_vista_no_recibe_un_trozo_el_fichero_no_se_cierra() {
        // El `eval` falla en el segundo script que se manda: el trozo de A
        // llegó, su cierre no. A no se da por entregado y B va por su índice.
        let mut scripts = Vec::new();
        let mut eval = |script: String| {
            scripts.push(script);
            scripts.len() != 2
        };
        let entregados = empujar_lote(
            &mut eval,
            3,
            vec![bytes("a.txt", b"AAA"), bytes("b.txt", b"BBB")],
        );
        assert_eq!(entregados, 1);
        assert!(scripts[2].ends_with("window.__wruspDescartar(3, 0)"));
        assert!(scripts[3].contains("__wruspTrozo(3, 1, "));
        assert!(scripts[4].ends_with(r#"window.__wruspFichero(3, 1, "b.txt", "text/plain", 3)"#));
        // Un fichero que no existe tampoco le presta el índice a nadie.
        let mut scripts = Vec::new();
        let mut eval = |script: String| {
            scripts.push(script);
            true
        };
        let entregados = empujar_lote(
            &mut eval,
            4,
            vec![
                Entrada::Ruta("/no/existe/este/fichero".into()),
                bytes("vacio.txt", b""),
            ],
        );
        assert_eq!(entregados, 1);
        assert!(scripts[0].ends_with("window.__wruspDescartar(4, 0)"));
        assert!(
            scripts[1].ends_with(r#"window.__wruspFichero(4, 1, "vacio.txt", "text/plain", 0)"#)
        );
    }

    #[test]
    fn base64_con_los_vectores_del_rfc() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foob"), "Zm9vYg==");
        assert_eq!(base64(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        // Bytes altos: los que delatarían un desplazamiento con signo.
        assert_eq!(base64(&[0xff, 0xfe, 0xfd]), "//79");
        assert_eq!(base64(&[0x00, 0x00, 0x00]), "AAAA");
    }
}
