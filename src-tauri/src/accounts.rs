//! Alta, baja y renombrado de cuentas.
//!
//! Las vistas de WhatsApp las gestiona `shell`: aquí solo se toca la
//! configuración y se pide el cambio de vista correspondiente. Tras cada
//! cambio confirmado se llama a `shell::accounts_changed`, que es quien pone
//! al día todo lo que enseña las cuentas (A10).

use crate::config::{self, Account, ConfigState};
use crate::runtime::AppHandle;
use crate::shell::{self, ViewState};
use serde::Serialize;
use std::path::Path;
use std::sync::Mutex;
use tauri::Manager;

/// Lo más largo que puede ser el nombre de una cuenta.
const MAX_NAME_CHARS: usize = 60;

/// Una cuenta tal como la enseña la página de ajustes.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountInfo {
    pub id: String,
    pub name: String,
    pub color: Option<String>,
    pub muted: bool,
    pub open_at_start: bool,
    pub ai_read: bool,
    pub ai_media: Vec<crate::config::MediaKind>,
    pub ai_download: bool,
    pub ai_send: bool,
    /// La primera se abre siempre al iniciar: es la que se ve.
    pub first: bool,
    /// Las mismas iniciales que pinta la barra (`rail::labels`).
    pub initials: String,
    /// Sin abrir, cargando, abierta o con error (F01).
    pub state: ViewState,
    /// Por qué está en error; vacío si no lo está.
    pub error: String,
    pub unread: u32,
    /// Si una franja de silencio la tiene callada ahora, hasta cuándo.
    pub quiet_until: String,
}

fn infos(app: &AppHandle) -> Vec<AccountInfo> {
    let cfg = app.state::<ConfigState>().0.lock().unwrap().clone();
    let unread = app
        .try_state::<shell::Unread>()
        .map(|u| u.0.lock().unwrap().clone())
        .unwrap_or_default();
    let nombres: Vec<&str> = cfg.accounts.iter().map(|a| a.name.as_str()).collect();
    let etiquetas = crate::rail::labels(&nombres);
    cfg.accounts
        .iter()
        .zip(etiquetas)
        .enumerate()
        .map(|(i, (a, initials))| {
            let (state, error) = shell::view_state(app, &a.id);
            AccountInfo {
                id: a.id.clone(),
                name: a.name.clone(),
                color: a.color.clone(),
                muted: a.muted,
                open_at_start: a.open_at_start,
                ai_read: a.ai_read,
                ai_media: a.ai_media.iter().copied().collect(),
                ai_download: a.ai_download,
                ai_send: a.ai_send,
                first: i == 0,
                initials,
                state,
                error,
                unread: unread.get(&a.id).copied().unwrap_or(0),
                quiet_until: crate::prefs::quiet_now(&cfg, &a.id).unwrap_or_default(),
            }
        })
        .collect()
}

#[tauri::command]
pub fn list_accounts(app: AppHandle) -> Vec<AccountInfo> {
    infos(&app)
}

fn clean_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("El nombre no puede estar vacío".into());
    }
    if name.chars().any(char::is_control) {
        return Err("El nombre no puede llevar saltos de línea ni caracteres de control".into());
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(format!(
            "El nombre es demasiado largo: como mucho {MAX_NAME_CHARS} caracteres"
        ));
    }
    Ok(name.to_string())
}

/// Resultado de un alta. La cuenta **ya existe** cuando esto llega: si su
/// vista no se pudo abrir, eso se dice aparte y se reintenta sobre la misma
/// cuenta. Hasta la 0.4.26 un fallo al abrir devolvía un error a secas, y lo
/// natural era volver a pulsar «Añadir» y acabar con dos cuentas (A11).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Added {
    pub id: String,
    pub name: String,
    pub opened: bool,
    /// Por qué no se abrió; vacío si se abrió.
    pub error: String,
}

#[tauri::command]
pub fn add_account(app: AppHandle, name: String) -> Result<Added, String> {
    let account = Account::new(uuid::Uuid::new_v4().to_string(), clean_name(&name)?);
    let cuenta = account.clone();
    config::mutate(&app, move |cfg| {
        cfg.accounts.push(cuenta);
        Ok(())
    })?;
    shell::accounts_changed(&app);
    let abierta = shell::show_account(&app, &account.id);
    Ok(Added {
        id: account.id,
        name: account.name,
        opened: abierta.is_ok(),
        error: abierta.err().unwrap_or_default(),
    })
}

/// Aplica un cambio a una cuenta, lo guarda y pone al día lo que la enseña.
fn update(app: &AppHandle, id: &str, f: impl FnOnce(&mut Account)) -> Result<(), String> {
    config::mutate(app, |cfg| {
        let Some(account) = cfg.accounts.iter_mut().find(|a| a.id == id) else {
            return Err("Cuenta no encontrada".into());
        };
        f(account);
        Ok(())
    })?;
    shell::accounts_changed(app);
    Ok(())
}

#[tauri::command]
pub fn rename_account(app: AppHandle, id: String, name: String) -> Result<(), String> {
    let name = clean_name(&name)?;
    update(&app, &id, |account| account.name = name)
}

#[tauri::command]
pub fn set_account_color(app: AppHandle, id: String, color: Option<String>) -> Result<(), String> {
    let color = color
        .map(|c| c.trim().to_ascii_lowercase())
        .filter(|c| !c.is_empty());
    if let Some(c) = &color {
        if crate::rail::accent(Some(c)) != c {
            return Err("El color debe tener la forma #rrggbb".into());
        }
    }
    update(&app, &id, |account| account.color = color)
}

#[tauri::command]
pub fn set_account_muted(app: AppHandle, id: String, muted: bool) -> Result<(), String> {
    update(&app, &id, |account| account.muted = muted)
}

/// Marca (o desmarca) una cuenta para conectarse sola al iniciar Wrusp (F01).
#[tauri::command]
pub fn set_account_open_at_start(app: AppHandle, id: String, enabled: bool) -> Result<(), String> {
    update(&app, &id, |account| account.open_at_start = enabled)
}

#[tauri::command]
pub fn reorder_accounts(app: AppHandle, ids: Vec<String>) -> Result<(), String> {
    config::mutate(&app, |cfg| {
        let mut reordered = Vec::with_capacity(cfg.accounts.len());
        for id in &ids {
            if reordered.iter().any(|a: &Account| &a.id == id) {
                continue;
            }
            if let Some(acc) = cfg.accounts.iter().find(|a| &a.id == id).cloned() {
                reordered.push(acc);
            }
        }
        for acc in &cfg.accounts {
            if !reordered.iter().any(|a| a.id == acc.id) {
                reordered.push(acc.clone());
            }
        }
        cfg.accounts = reordered;
        Ok(())
    })?;
    shell::accounts_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn remove_account(app: AppHandle, id: String) -> Result<(), String> {
    // La ruta del perfil se resuelve ANTES de tocar nada: valida que el id sea
    // un UUID y que el destino del borrado quede confinado bajo `profiles/`.
    // Un config.json manipulado con `../` no debe poder sacar el
    // `remove_dir_all` de ahí.
    config::profile_path(&app, &id)?;

    config::mutate(&app, |cfg| {
        let antes = cfg.accounts.len();
        cfg.accounts.retain(|a| a.id != id);
        if cfg.accounts.len() == antes {
            return Err("Cuenta no encontrada".into());
        }
        crate::prefs::forget_account_in_rules(cfg, &id);
        // El borrado del perfil queda apuntado **en el mismo guardado** que la
        // baja. Antes solo vivía en un hilo con 800 ms de espera: salir de
        // Wrusp en ese rato, o un perfil que no se dejaba borrar, dejaban la
        // sesión de WhatsApp en el disco para siempre y sin avisar (A11).
        if !cfg.pending_profile_cleanups.contains(&id) {
            cfg.pending_profile_cleanups.push(id.clone());
        }
        Ok(())
    })?;

    // Solo con la baja ya persistida se destruye la vista y el perfil; si el
    // guardado falló, la cuenta sigue entera y no se ha perdido nada.
    shell::close_account_view(&app, &id);
    // Si la cuenta borrada era la vista activa, no queda nada que mostrar.
    if *app.state::<shell::ActiveView>().0.lock().unwrap() == id {
        shell::show_settings(&app);
    }
    shell::accounts_changed(&app);

    // Borrar el perfil elimina la sesión de WhatsApp (equivale a cerrar sesión
    // en ese dispositivo). Se hace con un pequeño retraso para dar tiempo al
    // webview destruido a soltar sus ficheros.
    clean_later(&app, std::time::Duration::from_millis(800));
    Ok(())
}

#[tauri::command]
pub fn open_account(app: AppHandle, id: String) -> Result<(), String> {
    shell::show_account(&app, &id)
}

/// «Reintentar» de una cuenta que no cargó o cuya vista no se pudo crear.
/// Siempre sobre la misma cuenta: no crea ninguna.
#[tauri::command]
pub fn retry_account(app: AppHandle, id: String) -> Result<(), String> {
    shell::reload_account(&app, &id)
}

// ── Perfiles pendientes de borrar ───────────────────────────────────────

/// Por qué no se pudo borrar cada perfil en el último intento.
static FALLOS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// Borra del disco los perfiles de `pendientes` y dice cuáles quedan y por
/// qué. Solo toca `raiz/<id>` de los ids pendientes: nunca el perfil de una
/// cuenta que existe (`vivas`) ni nada que no sea un id válido.
fn clean_profiles(raiz: &Path, pendientes: &[String], vivas: &[String]) -> Vec<(String, String)> {
    let mut quedan = Vec::new();
    for id in pendientes {
        // Una cuenta que existe no se limpia, diga lo que diga la lista: el
        // apunte sobra y se quita sin tocar el disco.
        if vivas.contains(id) {
            eprintln!(
                "wrusp: un perfil pendiente de borrar es de una cuenta que existe: se conserva"
            );
            continue;
        }
        let ruta = match config::profile_path_in(raiz, id) {
            Ok(ruta) => ruta,
            Err(err) => {
                eprintln!("wrusp: limpieza de perfil descartada: {err}");
                continue;
            }
        };
        match std::fs::remove_dir_all(&ruta) {
            Ok(()) => eprintln!("wrusp: perfil de una cuenta borrada eliminado"),
            Err(_) if !ruta.exists() => {}
            Err(err) => {
                eprintln!(
                    "wrusp: no se pudo borrar el perfil {}: {err}",
                    ruta.display()
                );
                quedan.push((id.clone(), err.to_string()));
            }
        }
    }
    quedan
}

/// Intenta borrar los perfiles pendientes y apunta los que sigan sin borrarse.
/// Fuera del hilo de la interfaz: recorre y borra directorios enteros.
fn run_cleanups(app: &AppHandle) {
    // De uno en uno: el hilo de la baja, el del arranque y «Reintentar».
    static EN_CURSO: Mutex<()> = Mutex::new(());
    let _turno = EN_CURSO.lock().unwrap_or_else(|e| e.into_inner());

    let (pendientes, vivas) = {
        let cfg = app.state::<ConfigState>();
        let cfg = cfg.0.lock().unwrap();
        (
            cfg.pending_profile_cleanups.clone(),
            cfg.accounts
                .iter()
                .map(|a| a.id.clone())
                .collect::<Vec<_>>(),
        )
    };
    if pendientes.is_empty() {
        FALLOS.lock().unwrap().clear();
        return;
    }
    let quedan = clean_profiles(&config::profiles_root_dir(), &pendientes, &vivas);
    let ids: Vec<String> = quedan.iter().map(|(id, _)| id.clone()).collect();
    *FALLOS.lock().unwrap() = quedan;
    if ids != pendientes {
        // Solo se quitan los que esta pasada ha resuelto: uno apuntado
        // mientras tanto por otra baja se queda.
        let guardado = config::mutate(app, |cfg| {
            cfg.pending_profile_cleanups
                .retain(|id| ids.contains(id) || !pendientes.contains(id));
            Ok(())
        });
        if let Err(err) = guardado {
            eprintln!("wrusp: no se pudo anotar la limpieza de perfiles: {err}");
        }
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || shell::notify_settings(&handle));
}

fn clean_later(app: &AppHandle, espera: std::time::Duration) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(espera);
        run_cleanups(&app);
    });
}

/// Al arrancar: retoma los borrados de perfil que quedaron a medias.
pub fn resume_profile_cleanups(app: &AppHandle) {
    let hay = !app
        .state::<ConfigState>()
        .0
        .lock()
        .unwrap()
        .pending_profile_cleanups
        .is_empty();
    if hay {
        eprintln!("wrusp: hay perfiles de cuentas borradas pendientes de eliminar: se reintenta");
        clean_later(app, std::time::Duration::from_secs(3));
    }
}

/// Lo que Ajustes enseña de las limpiezas pendientes.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingCleanups {
    pub count: usize,
    /// El motivo del último intento fallido, sin repetir.
    pub errors: Vec<String>,
}

fn pending(app: &AppHandle) -> PendingCleanups {
    let pendientes = app
        .state::<ConfigState>()
        .0
        .lock()
        .unwrap()
        .pending_profile_cleanups
        .clone();
    let mut errors: Vec<String> = FALLOS
        .lock()
        .unwrap()
        .iter()
        .filter(|(id, _)| pendientes.contains(id))
        .map(|(_, err)| err.clone())
        .collect();
    errors.dedup();
    PendingCleanups {
        count: pendientes.len(),
        errors,
    }
}

#[tauri::command]
pub fn get_pending_cleanups(app: AppHandle) -> PendingCleanups {
    pending(&app)
}

#[tauri::command]
pub async fn retry_profile_cleanups(app: AppHandle) -> Result<PendingCleanups, String> {
    run_cleanups(&app);
    Ok(pending(&app))
}

#[cfg(test)]
mod tests {
    use super::clean_name;

    const A: &str = "11111111-1111-4111-8111-111111111111";
    const B: &str = "22222222-2222-4222-8222-222222222222";
    const C: &str = "33333333-3333-4333-8333-333333333333";

    #[test]
    fn el_nombre_de_una_cuenta_se_limpia_y_se_acota() {
        assert_eq!(clean_name("  Trabajo  ").unwrap(), "Trabajo");
        assert!(clean_name("   ").is_err());
        assert!(clean_name("dos\nlíneas").is_err());
        assert!(clean_name(&"x".repeat(60)).is_ok());
        assert!(clean_name(&"x".repeat(61)).is_err());
        // Cuenta caracteres, no bytes.
        assert!(clean_name(&"ñ".repeat(60)).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn la_limpieza_borra_lo_pendiente_y_nada_mas() {
        use super::clean_profiles;
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        let raiz = std::env::temp_dir().join(format!("wrusp-perfiles-{}", std::process::id()));
        let _ = fs::remove_dir_all(&raiz);
        for id in [A, B, C] {
            fs::create_dir_all(raiz.join(id).join("datos")).unwrap();
            fs::write(raiz.join(id).join("datos/cookies"), id).unwrap();
        }
        let ocupado = raiz.join(B).join("datos");
        // Un perfil «ocupado»: no se deja vaciar.
        fs::set_permissions(&ocupado, fs::Permissions::from_mode(0o555)).unwrap();
        let es_root = fs::write(ocupado.join("sonda"), "").is_ok();

        let pendientes = vec![
            A.to_string(),
            B.to_string(),
            "../../fuera".to_string(),
            "no-es-un-uuid".to_string(),
        ];
        // C es una cuenta viva aunque alguien la hubiera apuntado.
        let quedan = clean_profiles(
            &raiz,
            &[pendientes.clone(), vec![C.to_string()]].concat(),
            &[C.to_string()],
        );
        assert!(!raiz.join(A).exists(), "el perfil de A se borra");
        assert!(
            raiz.join(C).join("datos/cookies").exists(),
            "el de C, vivo, no"
        );
        assert!(raiz.exists());
        if !es_root {
            assert_eq!(quedan.len(), 1, "{quedan:?}");
            assert_eq!(quedan[0].0, B, "el que no se deja borrar sigue pendiente");
            assert!(!quedan[0].1.is_empty(), "y con su motivo");
            assert!(raiz.join(B).exists());
        }

        // Reintento con el perfil ya libre: se borra y no queda nada. Y el de
        // C sigue sin tocarse.
        fs::set_permissions(&ocupado, fs::Permissions::from_mode(0o755)).unwrap();
        let quedan = clean_profiles(&raiz, &[B.to_string()], &[C.to_string()]);
        assert!(quedan.is_empty(), "{quedan:?}");
        assert!(!raiz.join(B).exists());
        assert!(raiz.join(C).join("datos/cookies").exists());
        // Uno que ya no está es un borrado hecho, no un fallo.
        assert!(clean_profiles(&raiz, &[A.to_string()], &[]).is_empty());
        let _ = fs::remove_dir_all(&raiz);
    }
}
