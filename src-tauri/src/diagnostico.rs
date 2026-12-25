//! Volcado a disco de los medios que fallan al reproducirse.
//!
//! El registro dice *que* un vídeo falla y, desde la 0.4.8, qué códecs
//! declara; pero para saber *por qué* GStreamer lo rechaza hace falta el
//! fichero. Se activa con el interruptor de Ajustes → Diagnóstico (los
//! ficheros van a `medios-fallidos/` dentro de la carpeta de registros) o con
//! `WRUSP_GUARDAR_MEDIOS_FALLIDOS` en el entorno (vacío o `1` para la misma
//! carpeta, o una ruta de carpeta). La página retiene los últimos blobs que
//! fallan y avisa; Rust decide en ese momento si los pide y los escribe en
//! disco, listos para `gst-discoverer-1.0` o `ffprobe`. Apagado por defecto:
//! son mensajes del usuario.
//!
//! **El tope de cinco por sesión se lleva aquí**, no en la página (A04). Cada
//! vista tenía su cuenta, que además se ponía a cero al recargar, y borraba
//! cada entrada al entregarla: siete fallos eran siete ficheros, y dos cuentas
//! en el mismo segundo, el mismo nombre. Ahora la plaza se reserva antes de
//! pedir los bytes, es una sola para todas las vistas y cada fichero se crea
//! en exclusiva.

use crate::config::ConfigState;
use crate::runtime::AppHandle;
use serde::Serialize;
#[cfg(any(target_os = "linux", test))]
use std::io::Write;
use std::path::{Path, PathBuf};
#[cfg(any(target_os = "linux", test))]
use std::sync::atomic::AtomicU64;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;
use tauri::Manager;

const VARIABLE: &str = "WRUSP_GUARDAR_MEDIOS_FALLIDOS";
#[cfg(target_os = "linux")]
const MAX_BASE64: usize = 64 * 1024 * 1024 / 3 * 4 + 8;

/// Volcados por ejecución, entre todas las cuentas.
pub const MAXIMO: usize = 5;

/// Las plazas de la sesión. Una se toma **antes** de pedirle los bytes a la
/// página y se devuelve si al final no se escribe nada.
struct Cupo {
    #[cfg(any(target_os = "linux", test))]
    tomadas: AtomicUsize,
    guardados: AtomicUsize,
}

impl Cupo {
    const fn nuevo() -> Self {
        Self {
            #[cfg(any(target_os = "linux", test))]
            tomadas: AtomicUsize::new(0),
            guardados: AtomicUsize::new(0),
        }
    }

    #[cfg(any(target_os = "linux", test))]
    fn reservar(&self) -> bool {
        let mut tomadas = self.tomadas.load(Ordering::SeqCst);
        while tomadas < MAXIMO {
            match self.tomadas.compare_exchange(
                tomadas,
                tomadas + 1,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => return true,
                Err(ahora) => tomadas = ahora,
            }
        }
        false
    }

    #[cfg(any(target_os = "linux", test))]
    fn liberar(&self) {
        let mut tomadas = self.tomadas.load(Ordering::SeqCst);
        while tomadas > 0 {
            match self.tomadas.compare_exchange(
                tomadas,
                tomadas - 1,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => return,
                Err(ahora) => tomadas = ahora,
            }
        }
    }

    #[cfg(any(target_os = "linux", test))]
    fn confirmar(&self) {
        self.guardados.fetch_add(1, Ordering::SeqCst);
    }

    fn guardados(&self) -> usize {
        self.guardados.load(Ordering::SeqCst)
    }
}

static CUPO: Cupo = Cupo::nuevo();

/// Para que dos volcados del mismo segundo no se llamen igual.
#[cfg(any(target_os = "linux", test))]
static SERIE: AtomicU64 = AtomicU64::new(1);

/// ¿Lo fuerza el entorno, diga lo que diga el interruptor?
fn forzado() -> bool {
    std::env::var_os(VARIABLE).is_some()
}

/// ¿Está activado el volcado? Por el interruptor de ajustes o por el entorno.
#[cfg(target_os = "linux")]
pub fn activo(app: &AppHandle) -> bool {
    forzado()
        || app
            .try_state::<ConfigState>()
            .map(|estado| estado.0.lock().unwrap().save_failed_media)
            .unwrap_or(false)
}

/// Carpeta donde se guardan: la indicada en la variable si es una carpeta, y
/// si no, `medios-fallidos/` dentro de la carpeta de registros **de esta
/// ejecución**, que es la que el usuario abre desde ajustes (A15).
fn carpeta() -> PathBuf {
    let valor = std::env::var(VARIABLE).unwrap_or_default();
    let ruta = PathBuf::from(&valor);
    if !valor.is_empty() && valor != "1" && ruta.is_dir() {
        return ruta;
    }
    crate::logs::active_dir().join("medios-fallidos")
}

/// El id lo genera nuestro script (`f1`, `f2`…); nada más se acepta.
fn id_valido(id: &str) -> bool {
    let Some(numero) = id.strip_prefix('f') else {
        return false;
    };
    (1..=7).contains(&numero.len()) && numero.bytes().all(|b| b.is_ascii_digit())
}

/// ¿Es un nombre de los que pone Wrusp a sus volcados? `<segundos>-<serie>-f<n>.mp4`,
/// o `<segundos>-f<n>.mp4` los de antes de la 0.4.27. Solo estos se listan y
/// solo estos se pueden borrar desde ajustes: en la carpeta puede haber más
/// cosas, sobre todo si la eligió el usuario con la variable de entorno.
fn es_volcado(nombre: &str) -> bool {
    let Some(base) = nombre.strip_suffix(".mp4") else {
        return false;
    };
    let digitos = |parte: &str, rango: std::ops::RangeInclusive<usize>| {
        rango.contains(&parte.len()) && parte.bytes().all(|b| b.is_ascii_digit())
    };
    match base.split('-').collect::<Vec<_>>().as_slice() {
        [segundos, id] => digitos(segundos, 9..=12) && id_valido(id),
        [segundos, serie, id] => {
            digitos(segundos, 9..=12) && digitos(serie, 1..=9) && id_valido(id)
        }
        _ => false,
    }
}

/// Pide a la vista `etiqueta` el medio fallido `id` y lo escribe en disco.
#[cfg(target_os = "linux")]
pub fn guardar_medio_fallido(app: &AppHandle, etiqueta: &str, id: &str) {
    use javascriptcore::ValueExt;
    use webkit2gtk::WebViewExt;

    if !id_valido(id) {
        return;
    }
    let Some(vista) = app.get_webview(etiqueta) else {
        return;
    };
    if !activo(app) {
        // Apagado: la página suelta el blob que retenía por si acaso.
        let _ = vista.eval(format!(
            "window.__wruspDescartarFallido && window.__wruspDescartarFallido('{id}')"
        ));
        return;
    }
    if !CUPO.reservar() {
        eprintln!(
            "wrusp: medio fallido {id} de {etiqueta}: no se guarda, ya hay {MAXIMO} en esta sesión"
        );
        // Que la página deje de retener y de ofrecer: no se le va a pedir más.
        let _ = vista.eval("window.__wruspCupoAgotado && window.__wruspCupoAgotado()");
        return;
    }
    let id = id.to_string();
    let dir = carpeta();
    let app_volcado = app.clone();
    let resultado = vista.with_webview(move |plataforma| {
        let nativa = plataforma.inner();
        let cuerpo = format!("return await window.__wruspLeerFallido('{id}');");
        nativa.call_async_javascript_function(
            &cuerpo,
            None,
            None,
            None,
            None::<&webkit2gtk::gio::Cancellable>,
            move |resultado| match resultado {
                Ok(valor) if valor.is_string() => {
                    let base64: String = valor.to_str().into();
                    if base64.is_empty() || base64.len() > MAX_BASE64 {
                        CUPO.liberar();
                        eprintln!("wrusp: medio fallido {id}: la página no lo entregó (vacío o demasiado grande)");
                        return;
                    }
                    // Descodificar y escribir hasta 64 MB no se hace en el
                    // hilo de GTK, que es donde llega esta respuesta (ADR-048).
                    let hilo = std::thread::Builder::new()
                        .name("wrusp-volcado".into())
                        .spawn(move || volcar(&app_volcado, &dir, &id, &base64));
                    if hilo.is_err() {
                        CUPO.liberar();
                    }
                }
                Ok(_) => {
                    CUPO.liberar();
                    eprintln!("wrusp: medio fallido {id}: la página no devolvió bytes");
                }
                Err(err) => {
                    CUPO.liberar();
                    eprintln!("wrusp: medio fallido {id}: no se pudo leer ({err})");
                }
            },
        );
    });
    if let Err(err) = resultado {
        CUPO.liberar();
        eprintln!("wrusp: no se pudo pedir el medio fallido ({err})");
    }
}

/// Escribe el volcado con la plaza ya reservada: la confirma o la devuelve.
#[cfg(target_os = "linux")]
fn volcar(app: &AppHandle, dir: &Path, id: &str, base64: &str) {
    // El interruptor pudo apagarse mientras la página preparaba los bytes:
    // apagado quiere decir que no empieza ninguna copia más.
    if !activo(app) {
        CUPO.liberar();
        eprintln!("wrusp: medio fallido {id}: el guardado se desactivó antes de escribirlo");
        return;
    }
    match escribir_volcado(dir, id, base64) {
        Ok((ruta, bytes)) => {
            CUPO.confirmar();
            eprintln!(
                "wrusp: medio fallido guardado en {} ({} KiB, {} de {MAXIMO} en esta sesión); analízalo con gst-discoverer-1.0 o ffprobe",
                ruta.display(),
                bytes / 1024,
                CUPO.guardados()
            );
        }
        Err(motivo) => {
            CUPO.liberar();
            eprintln!("wrusp: medio fallido {id}: {motivo}");
        }
    }
}

/// Descodifica el medio que entregó la página y lo deja en `dir`, en un
/// fichero nuevo: nunca encima de otro.
#[cfg(any(target_os = "linux", test))]
fn escribir_volcado(dir: &Path, id: &str, base64: &str) -> Result<(PathBuf, usize), String> {
    let bytes =
        crate::clipboard::desde_base64(base64).ok_or_else(|| "base64 ilegible".to_string())?;
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("no se pudo crear {} ({e})", dir.display()))?;
    let segundos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Dos cuentas pueden ofrecer `f1` en el mismo segundo, y otra ejecución
    // pudo dejar el mismo nombre: se crea en exclusiva y, si existe, se prueba
    // el siguiente número de serie.
    for _ in 0..1000 {
        let serie = SERIE.fetch_add(1, Ordering::Relaxed);
        let ruta = dir.join(format!("{segundos:09}-{serie}-{id}.mp4"));
        let mut fichero = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&ruta)
        {
            Ok(fichero) => fichero,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("no se pudo crear {} ({e})", ruta.display())),
        };
        if let Err(e) = fichero.write_all(&bytes).and_then(|()| fichero.flush()) {
            drop(fichero);
            // A medias no sirve para nada y ocupa: fuera.
            let _ = std::fs::remove_file(&ruta);
            return Err(format!("no se pudo escribir {} ({e})", ruta.display()));
        }
        return Ok((ruta, bytes.len()));
    }
    Err(format!("no queda un nombre libre en {}", dir.display()))
}

#[cfg(not(target_os = "linux"))]
pub fn guardar_medio_fallido(_app: &AppHandle, _etiqueta: &str, _id: &str) {}

// ── Lo que enseña Ajustes → Diagnóstico (F04) ───────────────────────────────

struct Volcado {
    nombre: String,
    bytes: u64,
    modificado: Option<SystemTime>,
}

/// Los volcados de Wrusp que hay en `dir`, del más reciente al más antiguo.
/// Lo que no tenga nombre de volcado, o no sea un fichero corriente, no sale.
fn listar(dir: &Path) -> Vec<Volcado> {
    let Ok(entradas) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut volcados: Vec<Volcado> = entradas
        .flatten()
        .filter_map(|entrada| {
            let nombre = entrada.file_name().to_str()?.to_string();
            if !es_volcado(&nombre) {
                return None;
            }
            // Sin seguir enlaces: un enlace con nombre de volcado no es nuestro.
            let meta = std::fs::symlink_metadata(entrada.path()).ok()?;
            meta.is_file().then(|| Volcado {
                nombre,
                bytes: meta.len(),
                modificado: meta.modified().ok(),
            })
        })
        .collect();
    volcados.sort_by(|a, b| {
        b.modificado
            .cmp(&a.modificado)
            .then_with(|| b.nombre.cmp(&a.nombre))
    });
    volcados
}

/// Borra de `dir` los volcados pedidos. Devuelve cuántos se borraron y, de los
/// que no, el nombre con su motivo. Un nombre que no sea de volcado —una ruta,
/// un fichero ajeno— no se toca.
fn borrar(dir: &Path, nombres: &[String]) -> (usize, Vec<String>) {
    let (mut borrados, mut errores) = (0, Vec::new());
    for nombre in nombres {
        if !es_volcado(nombre) {
            errores.push(format!("{nombre}: no es un medio de diagnóstico de Wrusp"));
            continue;
        }
        let ruta = dir.join(nombre);
        match std::fs::symlink_metadata(&ruta) {
            Ok(meta) if meta.is_file() => match std::fs::remove_file(&ruta) {
                Ok(()) => borrados += 1,
                Err(e) => errores.push(format!("{nombre}: {e}")),
            },
            Ok(_) => errores.push(format!("{nombre}: no es un fichero")),
            // Ya no está: es lo que se quería.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => errores.push(format!("{nombre}: {e}")),
        }
    }
    (borrados, errores)
}

/// «hace 3 días», para que se vea de un vistazo lo que lleva ahí olvidado.
fn antiguedad(modificado: Option<SystemTime>, ahora: SystemTime) -> String {
    let Some(segundos) = modificado
        .and_then(|m| ahora.duration_since(m).ok())
        .map(|d| d.as_secs())
    else {
        return "fecha desconocida".into();
    };
    match segundos {
        0..=3599 => "hace menos de una hora".into(),
        3600..=7199 => "hace 1 hora".into(),
        7200..=86_399 => format!("hace {} horas", segundos / 3600),
        86_400..=172_799 => "hace 1 día".into(),
        _ => format!("hace {} días", segundos / 86_400),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedMediaFile {
    name: String,
    bytes: u64,
    modified: String,
    age: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedMedia {
    /// El interruptor de ajustes.
    enabled: bool,
    /// La variable de entorno lo fuerza: apagar el interruptor no basta.
    forced: bool,
    variable: &'static str,
    dir: String,
    /// Guardados en esta sesión, de `max`.
    saved: usize,
    max: usize,
    files: Vec<FailedMediaFile>,
    total_bytes: u64,
}

fn estado(app: &AppHandle) -> FailedMedia {
    let dir = carpeta();
    let ahora = SystemTime::now();
    let files: Vec<FailedMediaFile> = listar(&dir)
        .into_iter()
        .map(|v| FailedMediaFile {
            age: antiguedad(v.modificado, ahora),
            modified: v
                .modificado
                .map(crate::logs::fecha_local)
                .unwrap_or_default(),
            name: v.nombre,
            bytes: v.bytes,
        })
        .collect();
    FailedMedia {
        enabled: app
            .try_state::<ConfigState>()
            .map(|estado| estado.0.lock().unwrap().save_failed_media)
            .unwrap_or(false),
        forced: forzado(),
        variable: VARIABLE,
        dir: dir.display().to_string(),
        saved: CUPO.guardados(),
        max: MAXIMO,
        total_bytes: files.iter().map(|f| f.bytes).sum(),
        files,
    }
}

/// Los medios de diagnóstico guardados y el estado del guardado.
#[tauri::command]
pub async fn get_failed_media(app: AppHandle) -> FailedMedia {
    estado(&app)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedMediaDeleted {
    deleted: usize,
    errors: Vec<String>,
    state: FailedMedia,
}

/// Borra los medios de diagnóstico indicados, y nada más que eso.
#[tauri::command]
pub async fn delete_failed_media(app: AppHandle, names: Vec<String>) -> FailedMediaDeleted {
    let (deleted, errors) = borrar(&carpeta(), &names);
    eprintln!(
        "wrusp: medios de diagnóstico: {deleted} borrado(s), {} sin borrar",
        errors.len()
    );
    FailedMediaDeleted {
        deleted,
        errors,
        state: estado(&app),
    }
}

/// Abre la carpeta de los medios de diagnóstico en el gestor de ficheros.
#[tauri::command]
pub async fn open_failed_media_dir() -> Result<(), String> {
    crate::config::open_folder(&carpeta())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn carpeta_de_prueba(nombre: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "wrusp-prueba-volcados-{nombre}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn siete_fallos_a_la_vez_dejan_cinco_ficheros_distintos() {
        // Dos cuentas, cada una con su numeración (`f1`, `f2`…, que además
        // vuelve a empezar al recargar), ofrecen siete medios a la vez.
        let dir = carpeta_de_prueba("cupo");
        let cupo = std::sync::Arc::new(Cupo::nuevo());
        let hilos: Vec<_> = (0..7)
            .map(|n| {
                let (dir, cupo) = (dir.clone(), cupo.clone());
                std::thread::spawn(move || {
                    if !cupo.reservar() {
                        return None;
                    }
                    // Todos con el mismo id y en el mismo segundo: el peor caso.
                    let contenido = crate::filedrop::base64(format!("medio {n}").as_bytes());
                    let (ruta, _) = escribir_volcado(&dir, "f1", &contenido).unwrap();
                    cupo.confirmar();
                    Some((ruta, format!("medio {n}")))
                })
            })
            .collect();
        let escritos: Vec<_> = hilos
            .into_iter()
            .filter_map(|h| h.join().unwrap())
            .collect();
        assert_eq!(escritos.len(), MAXIMO, "ni uno más de cinco");
        assert_eq!(cupo.guardados(), MAXIMO);
        assert!(!cupo.reservar(), "la sexta plaza no existe");
        let rutas: std::collections::HashSet<_> = escritos.iter().map(|(r, _)| r).collect();
        assert_eq!(rutas.len(), MAXIMO, "cinco nombres distintos");
        for (ruta, contenido) in &escritos {
            // Nadie escribió encima de nadie.
            assert_eq!(&std::fs::read_to_string(ruta).unwrap(), contenido);
        }
        assert_eq!(listar(&dir).len(), MAXIMO);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn una_plaza_que_no_se_usa_se_devuelve() {
        let cupo = Cupo::nuevo();
        for _ in 0..MAXIMO {
            assert!(cupo.reservar());
        }
        assert!(!cupo.reservar());
        // La página no entregó los bytes, o el disco falló: la plaza vuelve.
        cupo.liberar();
        assert!(cupo.reservar());
        assert_eq!(cupo.guardados(), 0, "reservar no es guardar");
        // Y un base64 roto no deja fichero.
        let dir = carpeta_de_prueba("roto");
        assert!(escribir_volcado(&dir, "f1", "esto no es base64 %%%").is_err());
        assert!(listar(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn solo_se_listan_y_se_borran_los_volcados_propios() {
        let dir = carpeta_de_prueba("borrado");
        let (uno, _) = escribir_volcado(&dir, "f1", "QUFB").unwrap();
        let (otro, _) = escribir_volcado(&dir, "f2", "QkJCQg==").unwrap();
        let ajeno = dir.join("vacaciones.mp4");
        std::fs::write(&ajeno, b"no es de Wrusp").unwrap();
        // Uno con el nombre de antes de la 0.4.27 también cuenta.
        let antiguo = dir.join("1765000000-f3.mp4");
        std::fs::write(&antiguo, b"viejo").unwrap();

        let nombres: Vec<String> = listar(&dir).into_iter().map(|v| v.nombre).collect();
        assert_eq!(nombres.len(), 3, "el ajeno no sale: {nombres:?}");
        let total = |dir: &Path| listar(dir).iter().map(|v| v.bytes).sum::<u64>();
        assert_eq!(total(&dir), 3 + 4 + 5);

        let nombre = |ruta: &Path| ruta.file_name().unwrap().to_str().unwrap().to_string();
        let (borrados, errores) = borrar(
            &dir,
            &[
                nombre(&uno),
                // Nada de esto es un volcado: ni se mira.
                "vacaciones.mp4".into(),
                "../config.json".into(),
                "/etc/passwd".into(),
            ],
        );
        assert_eq!(borrados, 1);
        assert_eq!(errores.len(), 3);
        assert!(!uno.exists());
        assert!(otro.exists() && antiguo.exists() && ajeno.exists());
        assert_eq!(total(&dir), 4 + 5, "el total baja con lo borrado");
        // Borrar lo que ya no está no es un error.
        assert_eq!(borrar(&dir, &[nombre(&uno)]), (0, Vec::new()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn el_nombre_de_un_volcado_no_se_confunde_con_otro_fichero() {
        for bueno in [
            "1765000000-f1.mp4",
            "1765000000-12-f7.mp4",
            "1765000000-1-f1234567.mp4",
        ] {
            assert!(es_volcado(bueno), "{bueno}");
        }
        for malo in [
            "2024-video.mp4",
            "1765000000-f1.mkv",
            "1765000000-f.mp4",
            "1765000000-x1.mp4",
            "1765000000-1-2-f1.mp4",
            "../1765000000-f1.mp4",
            "sub/1765000000-f1.mp4",
            "1765000000-f1.mp4/",
            "",
        ] {
            assert!(!es_volcado(malo), "{malo}");
        }
        assert!(id_valido("f1") && !id_valido("f") && !id_valido("1") && !id_valido("f1'"));
    }

    #[test]
    fn la_antiguedad_se_dice_en_horas_y_dias() {
        let ahora = SystemTime::now();
        let hace = |s: u64| Some(ahora - std::time::Duration::from_secs(s));
        assert_eq!(antiguedad(hace(60), ahora), "hace menos de una hora");
        assert_eq!(antiguedad(hace(3 * 3600), ahora), "hace 3 horas");
        assert_eq!(antiguedad(hace(86_400), ahora), "hace 1 día");
        assert_eq!(antiguedad(hace(40 * 86_400), ahora), "hace 40 días");
        assert_eq!(antiguedad(None, ahora), "fecha desconocida");
    }
}
