//! Apaga el anclaje de desplazamiento (`overflow-anchor`) del motor.
//!
//! Al subir por una conversación, WhatsApp carga mensajes antiguos y recoloca
//! él mismo la vista escribiendo `scrollTop`. WebKitGTK 2.54 trae además su
//! propio anclaje activado. Con la rueda suave en marcha los dos ajustes se
//! suman y la vista salta un bloque entero hacia atrás, lo que a su vez pide
//! más mensajes y encadena otro salto (ADR-071). Sin el anclaje del motor
//! manda solo WhatsApp y la rueda sigue siendo suave.
//!
//! Medido en `examples/banco_rueda.rs`.

use std::ffi::{c_char, c_int, c_void, CStr};
use webkit2gtk::glib::translate::ToGlibPtr;

const FUNCION: &CStr = c"CSSScrollAnchoring";

/// Busca un símbolo ya cargado en el proceso.
///
/// La API de funciones del motor es de WebKitGTK 2.42. Enlazarla obligaría a
/// tener esa versión para arrancar; buscarla así solo deja el ajuste sin hacer.
unsafe fn simbolo(nombre: &CStr) -> Option<*mut c_void> {
    let direccion = libc::dlsym(libc::RTLD_DEFAULT, nombre.as_ptr());
    (!direccion.is_null()).then_some(direccion)
}

/// Devuelve `true` si el motor tenía la función y ha quedado apagada.
pub fn apagar(ajustes: &webkit2gtk::Settings) -> bool {
    type Lista = unsafe extern "C" fn() -> *mut c_void;
    type Largo = unsafe extern "C" fn(*mut c_void) -> usize;
    type Elemento = unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void;
    type Nombre = unsafe extern "C" fn(*mut c_void) -> *const c_char;
    type Soltar = unsafe extern "C" fn(*mut c_void);
    type Fijar = unsafe extern "C" fn(*mut webkit2gtk::ffi::WebKitSettings, *mut c_void, c_int);

    // SAFETY: las firmas son las de `WebKitSettings.h` y `WebKitFeature.h`. Los
    // elementos pertenecen a la lista, que se suelta al terminar de usarlos.
    unsafe {
        let (Some(lista), Some(largo), Some(elemento), Some(nombre), Some(soltar), Some(fijar)) = (
            simbolo(c"webkit_settings_get_all_features"),
            simbolo(c"webkit_feature_list_get_length"),
            simbolo(c"webkit_feature_list_get"),
            simbolo(c"webkit_feature_get_identifier"),
            simbolo(c"webkit_feature_list_unref"),
            simbolo(c"webkit_settings_set_feature_enabled"),
        ) else {
            return false;
        };
        let lista = std::mem::transmute::<*mut c_void, Lista>(lista);
        let largo = std::mem::transmute::<*mut c_void, Largo>(largo);
        let elemento = std::mem::transmute::<*mut c_void, Elemento>(elemento);
        let nombre = std::mem::transmute::<*mut c_void, Nombre>(nombre);
        let soltar = std::mem::transmute::<*mut c_void, Soltar>(soltar);
        let fijar = std::mem::transmute::<*mut c_void, Fijar>(fijar);

        let todas = lista();
        if todas.is_null() {
            return false;
        }
        let mut apagada = false;
        for i in 0..largo(todas) {
            let funcion = elemento(todas, i);
            if funcion.is_null() {
                continue;
            }
            let id = nombre(funcion);
            if !id.is_null() && CStr::from_ptr(id) == FUNCION {
                fijar(ajustes.to_glib_none().0, funcion, 0);
                apagada = true;
                break;
            }
        }
        soltar(todas);
        apagada
    }
}
