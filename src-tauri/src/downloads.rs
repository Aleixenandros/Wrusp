//! Las descargas en curso, una a una (A08).
//!
//! Hasta la 0.4.26 el destino de cada descarga se apuntaba en un mapa global
//! **por dirección**: dos cuentas bajando la misma URL compartían la entrada,
//! y si el motor decía que una había fallado bastaba con que el destino
//! tuviera bytes para anunciarla como terminada. Esos bytes podían ser de un
//! fichero anterior —el que el usuario había aceptado sobrescribir— o de una
//! descarga cortada a medias.
//!
//! Ahora cada descarga es una operación con su vista, su destino y un
//! **temporal propio** al lado del destino. El motor escribe en el temporal, y
//! solo cuando confirma que ha terminado bien se renombra sobre el destino:
//!
//! - Si falla o se cancela, se borra el temporal y el destino queda como
//!   estaba. Un fichero que se iba a sobrescribir sigue entero.
//! - El aviso de «descarga terminada» lleva siempre la ruta de **esa**
//!   operación, ya completa.
//! - «Ha terminado bien» no se le cree al motor sin más: si el servidor dijo
//!   cuánto ocupaba el fichero y han llegado menos bytes, la descarga no se
//!   da por buena. Un servidor que cierra la conexión a medias, pero con
//!   educación, le llega al motor como un final normal (medido: 100 000 bytes
//!   de 300 000 anunciados como «descarga terminada»).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

/// Sufijo de los temporales. El nombre entero es ASCII a propósito: el motor
/// devuelve el destino unas veces como ruta y otras como URI con escapes, y
/// así se le reconoce por el final en los dos casos.
const SUFIJO: &str = ".descarga";

struct Operacion {
    vista: String,
    url: String,
    /// Donde el usuario quiere el fichero.
    destino: PathBuf,
    /// Donde escribe el motor mientras tanto. Igual a `destino` si no se pudo
    /// crear un temporal al lado.
    temporal: PathBuf,
    /// El destino es un fichero vacío que Wrusp creó para reservar el nombre
    /// (`config::unique_path`): si la descarga falla, se quita.
    marcador: bool,
    /// El motor ha dicho que esta descarga en concreto ha fallado.
    fallo: bool,
    /// Lo que el servidor dijo que ocupaba, si lo dijo.
    esperado: Option<u64>,
}

/// Cómo ha acabado una descarga.
#[derive(Debug, PartialEq, Eq)]
pub enum Final {
    /// Entera y ya en su sitio.
    Completa(PathBuf),
    /// No se terminó. El destino no se ha tocado.
    Fallida { destino: PathBuf, motivo: String },
    /// El motor avisa de una descarga que Wrusp no llegó a aceptar (cancelada
    /// en el diálogo, por ejemplo): no hay nada que hacer.
    Desconocida,
}

#[derive(Default)]
pub struct Registro {
    operaciones: Vec<Operacion>,
}

static CONTADOR: AtomicU64 = AtomicU64::new(1);

fn nombre_temporal() -> String {
    format!(
        ".wrusp-{}-{}{SUFIJO}",
        std::process::id(),
        CONTADOR.fetch_add(1, Ordering::Relaxed)
    )
}

/// ¿Es `ruta` (ruta o URI, como la dé el motor) el temporal `temporal`?
fn es_el_temporal(ruta: &str, temporal: &Path) -> bool {
    temporal
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|nombre| nombre.ends_with(SUFIJO) && ruta.ends_with(nombre))
}

impl Registro {
    /// Apunta una descarga aceptada y devuelve dónde debe escribir el motor.
    pub fn solicitar(
        &mut self,
        vista: &str,
        url: &str,
        destino: PathBuf,
        marcador: bool,
    ) -> PathBuf {
        let temporal = destino
            .parent()
            .map(|dir| dir.join(nombre_temporal()))
            .filter(|temporal| {
                // En exclusiva: el nombre es nuestro o no se usa.
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(temporal)
                    .is_ok()
            })
            // Sin temporal (carpeta en la que no se puede crear nada), como
            // antes: directo al destino.
            .unwrap_or_else(|| destino.clone());
        self.operaciones.push(Operacion {
            vista: vista.to_string(),
            url: url.to_string(),
            destino,
            temporal: temporal.clone(),
            marcador,
            fallo: false,
            esperado: None,
        });
        temporal
    }

    /// El servidor ha dicho cuánto ocupa lo que el motor escribe en `ruta`.
    #[cfg(any(target_os = "linux", test))]
    pub fn anunciar(&mut self, ruta: &str, bytes: u64) {
        if let Some(op) = self
            .operaciones
            .iter_mut()
            .find(|op| es_el_temporal(ruta, &op.temporal))
        {
            op.esperado = Some(bytes);
        }
    }

    /// El motor dice que la descarga que escribía en `ruta` ha fallado.
    #[cfg(any(target_os = "linux", test))]
    pub fn marcar_fallo(&mut self, ruta: &str) {
        if let Some(op) = self
            .operaciones
            .iter_mut()
            .find(|op| es_el_temporal(ruta, &op.temporal))
        {
            op.fallo = true;
        }
    }

    /// Qué operación es la que acaba de terminar. Por la ruta si el motor la
    /// da; si no, la de esa vista y esa dirección —primero la que ya se sabe
    /// fallida, y si no la más antigua—. **Nunca** la de otra vista.
    fn buscar(&self, vista: &str, url: &str, ruta: Option<&Path>, bien: bool) -> Option<usize> {
        if let Some(ruta) = ruta.and_then(Path::to_str) {
            if let Some(i) = self
                .operaciones
                .iter()
                .position(|op| op.vista == vista && es_el_temporal(ruta, &op.temporal))
            {
                return Some(i);
            }
        }
        let suyas = |op: &&Operacion| op.vista == vista && op.url == url;
        if !bien {
            if let Some(i) = self
                .operaciones
                .iter()
                .position(|op| suyas(&op) && op.fallo)
            {
                return Some(i);
            }
        }
        self.operaciones
            .iter()
            .position(|op| suyas(&op) && (!bien || !op.fallo))
    }

    /// Cierra la operación: deja el fichero completo en su destino, o limpia.
    pub fn terminar(&mut self, vista: &str, url: &str, ruta: Option<&Path>, bien: bool) -> Final {
        let Some(i) = self.buscar(vista, url, ruta, bien) else {
            return Final::Desconocida;
        };
        let op = self.operaciones.remove(i);
        let con_temporal = op.temporal != op.destino;

        let fallo = |motivo: String| {
            if con_temporal {
                let _ = std::fs::remove_file(&op.temporal);
            }
            // El marcador vacío era nuestro; cualquier otra cosa que haya en
            // el destino es del usuario y no se toca.
            if op.marcador
                && std::fs::metadata(&op.destino).is_ok_and(|m| m.is_file() && m.len() == 0)
            {
                let _ = std::fs::remove_file(&op.destino);
            }
            Final::Fallida {
                destino: op.destino.clone(),
                motivo,
            }
        };

        if !bien || op.fallo {
            return fallo("cancelada o fallida".to_string());
        }
        let Some(recibido) = std::fs::metadata(&op.temporal)
            .ok()
            .filter(|m| m.is_file())
            .map(|m| m.len())
        else {
            return fallo("el motor la dio por buena, pero el fichero no está".to_string());
        };
        if let Some(esperado) = op.esperado.filter(|esperado| recibido < *esperado) {
            return fallo(format!("llegó incompleta: {recibido} bytes de {esperado}"));
        }
        if con_temporal {
            // Mismo directorio: el renombrado es atómico y sustituye al
            // marcador o al fichero que el usuario aceptó sobrescribir, que
            // hasta este instante seguía intacto.
            if let Err(err) = std::fs::rename(&op.temporal, &op.destino) {
                return fallo(format!("no se pudo dejar en su sitio ({err})"));
            }
        }
        Final::Completa(op.destino.clone())
    }

    #[cfg(test)]
    fn pendientes(&self) -> usize {
        self.operaciones.len()
    }
}

static REGISTRO: Mutex<Registro> = Mutex::new(Registro {
    operaciones: Vec::new(),
});

fn registro() -> std::sync::MutexGuard<'static, Registro> {
    REGISTRO.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn solicitar(vista: &str, url: &str, destino: PathBuf, marcador: bool) -> PathBuf {
    registro().solicitar(vista, url, destino, marcador)
}

pub fn terminar(vista: &str, url: &str, ruta: Option<&Path>, bien: bool) -> Final {
    registro().terminar(vista, url, ruta, bien)
}

/// Escucha en el motor lo que wry no cuenta de cada descarga de esta vista:
/// cuál ha fallado y cuánto tenía que ocupar.
///
/// El evento de fin que da wry trae la dirección, pero no la ruta cuando la
/// descarga ha fallado: con dos descargas de la misma URL en la misma vista no
/// se sabría cuál de las dos fue. La señal nativa sí lleva el destino.
#[cfg(target_os = "linux")]
pub fn vigilar(vista: &tauri::Webview<crate::runtime::Runtime>) {
    let _ = vista.with_webview(|plataforma| {
        use webkit2gtk::{DownloadExt, WebContextExt, WebViewExt};
        let Some(contexto) = WebViewExt::context(&plataforma.inner()) else {
            return;
        };
        contexto.connect_download_started(|_, descarga| {
            // El fichero donde va a escribir el motor ya existe: lo reserva
            // Wrusp para que nadie más se quede con el nombre. Una descarga
            // por HTTP se niega a escribir sobre un fichero que existe
            // («File exists») si no se le da permiso; las que crea la página
            // a partir de un blob —casi todas las de WhatsApp— no lo miran, y
            // por eso el fallo pasó inadvertido hasta la 0.4.26.
            descarga.set_allow_overwrite(true);
            descarga.connect_created_destination(|descarga, destino| {
                use webkit2gtk::URIResponseExt;
                let Some(respuesta) = descarga.response() else {
                    return;
                };
                // Con el contenido comprimido por el camino, lo anunciado y
                // lo escrito no tienen por qué medir lo mismo: no se compara.
                let comprimido = respuesta
                    .http_headers()
                    .is_some_and(|cabeceras| cabeceras.one("Content-Encoding").is_some());
                let anunciado = respuesta.content_length();
                if anunciado > 0 && !comprimido {
                    registro().anunciar(destino, anunciado);
                }
            });
            descarga.connect_failed(|descarga, error| {
                eprintln!("wrusp: el motor da una descarga por fallida ({error})");
                if let Some(destino) = descarga.destination() {
                    registro().marcar_fallo(destino.as_str());
                }
            });
        });
    });
}

#[cfg(not(target_os = "linux"))]
pub fn vigilar(_vista: &tauri::Webview<crate::runtime::Runtime>) {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn carpeta(nombre: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("wrusp-descargas-{nombre}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Lo que queda en la carpeta, sin contar lo que se espera.
    fn ficheros(dir: &Path) -> Vec<String> {
        let mut nombres: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        nombres.sort();
        nombres
    }

    const URL: &str = "blob:https://web.whatsapp.com/3f0a2b9c";

    #[test]
    fn dos_cuentas_con_la_misma_url_no_se_cruzan() {
        let dir = carpeta("cruce");
        let mut registro = Registro::default();
        let (de_a, de_b) = (dir.join("a.pdf"), dir.join("b.pdf"));
        let tmp_a = registro.solicitar("account-a", URL, de_a.clone(), false);
        let tmp_b = registro.solicitar("account-b", URL, de_b.clone(), false);
        assert_ne!(tmp_a, tmp_b);
        fs::write(&tmp_a, "contenido de A").unwrap();
        fs::write(&tmp_b, "contenido de B").unwrap();

        // Termina primero la de B, y el motor no da la ruta: la de A no puede
        // darse por terminada con ella.
        assert_eq!(
            registro.terminar("account-b", URL, None, true),
            Final::Completa(de_b.clone())
        );
        assert!(!de_a.exists(), "la de A sigue en curso");
        assert_eq!(
            registro.terminar("account-a", URL, Some(&tmp_a), true),
            Final::Completa(de_a.clone())
        );
        assert_eq!(fs::read_to_string(&de_a).unwrap(), "contenido de A");
        assert_eq!(fs::read_to_string(&de_b).unwrap(), "contenido de B");
        assert_eq!(ficheros(&dir), ["a.pdf", "b.pdf"], "sin temporales");
        assert_eq!(registro.pendientes(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn una_descarga_cortada_no_se_anuncia_ni_toca_el_original() {
        let dir = carpeta("corte");
        let mut registro = Registro::default();
        // El usuario aceptó sobrescribir un fichero que ya tenía.
        let destino = dir.join("informe.pdf");
        fs::write(&destino, "el informe de ayer").unwrap();
        let temporal = registro.solicitar("account-a", URL, destino.clone(), false);
        fs::write(&temporal, "medio fiche").unwrap(); // llegaron bytes, y se cortó

        let fin = registro.terminar("account-a", URL, None, false);
        assert!(matches!(fin, Final::Fallida { .. }), "{fin:?}");
        assert_eq!(
            fs::read_to_string(&destino).unwrap(),
            "el informe de ayer",
            "con bytes en disco y todo, el original no se pisa"
        );
        assert_eq!(ficheros(&dir), ["informe.pdf"]);

        // La siguiente, correcta, sí lo sustituye.
        let temporal = registro.solicitar("account-a", URL, destino.clone(), false);
        fs::write(&temporal, "el informe de hoy").unwrap();
        assert_eq!(
            registro.terminar("account-a", URL, None, true),
            Final::Completa(destino.clone())
        );
        assert_eq!(fs::read_to_string(&destino).unwrap(), "el informe de hoy");
        assert_eq!(ficheros(&dir), ["informe.pdf"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn al_cancelar_se_quita_el_marcador_vacio_y_nada_mas() {
        let dir = carpeta("cancelada");
        let mut registro = Registro::default();
        // Sin diálogo, el nombre se reserva con un fichero vacío.
        let destino = crate::config::unique_path(dir.join("foto.jpg"));
        assert_eq!(fs::metadata(&destino).unwrap().len(), 0);
        registro.solicitar("account-a", URL, destino.clone(), true);
        fs::write(dir.join("otra.jpg"), "").unwrap(); // vacío, pero no es nuestro

        let fin = registro.terminar("account-a", URL, None, false);
        assert!(matches!(fin, Final::Fallida { .. }));
        assert_eq!(ficheros(&dir), ["otra.jpg"]);
        // Un fin del que no se sabe nada no hace nada.
        assert_eq!(
            registro.terminar("account-a", URL, None, false),
            Final::Desconocida
        );
        assert_eq!(
            registro.terminar("account-a", "https://otra/", None, true),
            Final::Desconocida
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn con_dos_iguales_en_la_misma_vista_falla_la_que_dice_el_motor() {
        let dir = carpeta("gemelas");
        let mut registro = Registro::default();
        let (uno, dos) = (dir.join("uno.bin"), dir.join("dos.bin"));
        let tmp_uno = registro.solicitar("account-a", URL, uno.clone(), false);
        let tmp_dos = registro.solicitar("account-a", URL, dos.clone(), false);
        fs::write(&tmp_uno, "entera").unwrap();
        fs::write(&tmp_dos, "cort").unwrap();

        // El motor da el destino como URI: se reconoce igual.
        let uri = format!("file://{}", tmp_dos.display()).replace(' ', "%20");
        registro.marcar_fallo(&uri);
        // Llega el fin de la fallida, sin ruta: es la segunda, no la primera.
        let fin = registro.terminar("account-a", URL, None, false);
        assert_eq!(
            fin,
            Final::Fallida {
                destino: dos.clone(),
                motivo: "cancelada o fallida".into()
            }
        );
        assert_eq!(
            registro.terminar("account-a", URL, None, true),
            Final::Completa(uno.clone())
        );
        assert_eq!(fs::read_to_string(&uno).unwrap(), "entera");
        assert_eq!(ficheros(&dir), ["uno.bin"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn una_descarga_que_llega_corta_no_se_da_por_buena() {
        let dir = carpeta("corta");
        let destino = dir.join("informe.pdf");
        fs::write(&destino, b"el de antes, entero").unwrap();
        let mut registro = Registro::default();

        // El servidor anunció 30 bytes, llegaron 10 y el motor dice que bien.
        let temporal = registro.solicitar("account-a", "https://x/f", destino.clone(), false);
        fs::write(&temporal, b"0123456789").unwrap();
        registro.anunciar(temporal.to_str().unwrap(), 30);
        let fin = registro.terminar("account-a", "https://x/f", Some(&temporal), true);
        assert_eq!(
            fin,
            Final::Fallida {
                destino: destino.clone(),
                motivo: "llegó incompleta: 10 bytes de 30".into()
            }
        );
        assert_eq!(fs::read(&destino).unwrap(), b"el de antes, entero");
        assert_eq!(ficheros(&dir), ["informe.pdf"]);

        // Con todos sus bytes, sí. El motor da el destino como URI.
        let temporal = registro.solicitar("account-a", "https://x/f", destino.clone(), false);
        fs::write(&temporal, b"0123456789").unwrap();
        registro.anunciar(&format!("file://{}", temporal.display()), 10);
        let fin = registro.terminar("account-a", "https://x/f", Some(&temporal), true);
        assert_eq!(fin, Final::Completa(destino.clone()));
        assert_eq!(fs::read(&destino).unwrap(), b"0123456789");
        assert_eq!(registro.pendientes(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn un_exito_sin_fichero_no_es_un_exito() {
        let dir = carpeta("fantasma");
        let mut registro = Registro::default();
        let destino = dir.join("nada.bin");
        let temporal = registro.solicitar("account-a", URL, destino.clone(), false);
        fs::remove_file(&temporal).unwrap();
        let fin = registro.terminar("account-a", URL, None, true);
        assert!(matches!(fin, Final::Fallida { .. }), "{fin:?}");
        assert!(!destino.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
