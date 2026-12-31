//! Preferencias que se explican, se silencian y se llevan a otro equipo.
//!
//! - **Resumen** de una configuración en frases, para enseñar qué hay en la
//!   copia de seguridad antes de recuperarla (A01, F03).
//! - **Avisos**: cuánto enseñan y en qué franjas no se manda ninguno (F02).
//! - **Exportar e importar** preferencias (F03): tema, opciones y preferencias
//!   de cada cuenta, con versión de esquema. **Nunca** sesiones: ni perfiles,
//!   ni cookies, ni mensajes, ni registros, ni vídeos. Tampoco las carpetas, la
//!   geometría de la ventana ni el arranque con el equipo, que son de este
//!   equipo y no de la persona.

use crate::config::{self, Account, AppConfig, NotificationDetail, QuietRule, ThemeMode};
use crate::runtime::AppHandle;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::Manager;

const DAY: u32 = 1440;
const WEEK: u32 = 7 * DAY;
/// Tope de franjas: la página no necesita más y un fichero importado no debe
/// poder traer miles.
const MAX_RULES: usize = 32;
/// Versión del formato de exportación que escribe y entiende esta versión.
const SCHEMA: u64 = 1;
/// Un fichero de preferencias son unos pocos kB; más que esto no lo es.
const MAX_IMPORT_BYTES: u64 = 1024 * 1024;
const MAX_NAME_CHARS: usize = 80;

const DIAS: [&str; 7] = [
    "lunes",
    "martes",
    "miércoles",
    "jueves",
    "viernes",
    "sábado",
    "domingo",
];

fn theme_name(mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::System => "el del sistema",
        ThemeMode::Light => "claro",
        ThemeMode::Dark => "oscuro",
    }
}

fn detail_name(detail: NotificationDetail) -> &'static str {
    match detail {
        NotificationDetail::All => "mostrar todo",
        NotificationDetail::HideMessage => "ocultar el mensaje",
        NotificationDetail::AppOnly => "solo «Wrusp»",
    }
}

fn si_no(valor: bool) -> &'static str {
    if valor {
        "sí"
    } else {
        "no"
    }
}

/// Lo que hay en una configuración, en frases cortas.
pub fn summarize(cfg: &AppConfig) -> Vec<String> {
    let nombres: Vec<&str> = cfg.accounts.iter().map(|a| a.name.as_str()).collect();
    let mut frases = vec![match nombres.len() {
        0 => "Ninguna cuenta".to_string(),
        1 => format!("1 cuenta: {}", nombres[0]),
        n => format!("{n} cuentas: {}", nombres.join(", ")),
    }];
    frases.push(format!("Tema: {}", theme_name(cfg.theme)));
    frases.push(if cfg.notifications {
        format!("Avisos activados ({})", detail_name(cfg.detail()))
    } else {
        "Avisos desactivados".to_string()
    });
    match cfg.quiet_hours.len() {
        0 => {}
        1 => frases.push("1 franja de silencio".to_string()),
        n => frases.push(format!("{n} franjas de silencio")),
    }
    for (carpeta, valor) in [
        ("Descargas", &cfg.download_dir),
        ("Temporales", &cfg.temp_dir),
        ("Registros", &cfg.log_dir),
    ] {
        if !valor.is_empty() {
            frases.push(format!("{carpeta} en {valor}"));
        }
    }
    frases
}

// ── Franjas de silencio ─────────────────────────────────────────────────

fn rule_applies(rule: &QuietRule, account_id: &str) -> bool {
    rule.accounts.is_empty() || rule.accounts.iter().any(|a| a == account_id)
}

/// Minutos que le quedan a la franja si está en vigor el día `dia` (0 = lunes)
/// en el minuto `minuto`.
fn rule_left(rule: &QuietRule, dia: u8, minuto: u16) -> Option<u32> {
    let hoy = rule.days.contains(&dia);
    let ayer = rule.days.contains(&((dia + 6) % 7));
    let (m, inicio, fin) = (minuto as u32, rule.start as u32, rule.end as u32);
    if inicio < fin {
        return (hoy && m >= inicio && m < fin).then(|| fin - m);
    }
    // Cruza la medianoche; si empieza y acaba a la misma hora, dura el día
    // entero. `days` dice en qué días empieza.
    if hoy && m >= inicio {
        Some(DAY - m + fin)
    } else if ayer && m < fin {
        Some(fin - m)
    } else {
        None
    }
}

/// Si la cuenta está en silencio ese día y a esa hora, cuántos minutos faltan
/// para que vuelva a avisar. Encadena las franjas que se tocan: «de 22 a 0» y
/// «de 0 a 7» son un solo silencio hasta las 7. Una semana entera o más quiere
/// decir que las franjas lo cubren todo.
pub fn quiet_minutes_left(
    rules: &[QuietRule],
    account_id: &str,
    dia: u8,
    minuto: u16,
) -> Option<u32> {
    let (mut d, mut m) = (dia % 7, minuto % DAY as u16);
    let mut total = 0u32;
    while total < WEEK {
        let Some(queda) = rules
            .iter()
            .filter(|r| rule_applies(r, account_id))
            .filter_map(|r| rule_left(r, d, m))
            .max()
        else {
            break;
        };
        total += queda;
        let absoluto = m as u32 + queda;
        d = ((d as u32 + absoluto / DAY) % 7) as u8;
        m = (absoluto % DAY) as u16;
    }
    (total > 0).then_some(total.min(WEEK))
}

/// «las 07:00», «mañana a las 07:00», «el lunes a las 07:00» o «nuevo aviso».
fn until_text(dia: u8, minuto: u16, quedan: u32) -> String {
    if quedan >= WEEK {
        return "que cambies las franjas (cubren toda la semana)".to_string();
    }
    let absoluto = minuto as u32 + quedan;
    let hora = format!("{:02}:{:02}", absoluto % DAY / 60, absoluto % DAY % 60);
    match absoluto / DAY {
        0 => format!("las {hora}"),
        1 => format!("mañana a las {hora}"),
        dias => format!(
            "el {} a las {hora}",
            DIAS[((dia as u32 + dias) % 7) as usize]
        ),
    }
}

/// Si la cuenta está ahora en una franja de silencio, hasta cuándo.
pub fn quiet_now(cfg: &AppConfig, account_id: &str) -> Option<String> {
    if cfg.quiet_hours.is_empty() {
        return None;
    }
    let (dia, minuto) = crate::logs::ahora_local();
    quiet_minutes_left(&cfg.quiet_hours, account_id, dia, minuto)
        .map(|quedan| until_text(dia, minuto, quedan))
}

/// La frase de estado de ajustes: quién está en silencio ahora y hasta cuándo.
/// Vacía si nadie.
fn quiet_status(cfg: &AppConfig, dia: u8, minuto: u16) -> String {
    let hasta = |id: &str| {
        quiet_minutes_left(&cfg.quiet_hours, id, dia, minuto)
            .map(|quedan| until_text(dia, minuto, quedan))
    };
    // Sin cuentas, o con todas calladas hasta la misma hora, una sola frase.
    let general = hasta("");
    let por_cuenta: Vec<(&Account, String)> = cfg
        .accounts
        .iter()
        .filter_map(|a| hasta(&a.id).map(|h| (a, h)))
        .collect();
    if let Some(general) = &general {
        if por_cuenta.len() == cfg.accounts.len() && por_cuenta.iter().all(|(_, h)| h == general) {
            return format!("En silencio ahora: todas las cuentas, hasta {general}.");
        }
    }
    if por_cuenta.is_empty() {
        return String::new();
    }
    let partes: Vec<String> = por_cuenta
        .iter()
        .map(|(a, h)| format!("{} hasta {h}", a.name))
        .collect();
    format!("En silencio ahora: {}.", partes.join("; "))
}

/// Deja las franjas en su forma canónica o dice qué tienen de malo.
fn validate_rules(rules: Vec<QuietRule>, accounts: &[Account]) -> Result<Vec<QuietRule>, String> {
    if rules.len() > MAX_RULES {
        return Err(format!("Demasiadas franjas: como mucho {MAX_RULES}"));
    }
    rules
        .into_iter()
        .enumerate()
        .map(|(i, mut rule)| {
            let n = i + 1;
            rule.days.sort_unstable();
            rule.days.dedup();
            if rule.days.is_empty() {
                return Err(format!("La franja {n} no tiene ningún día marcado"));
            }
            if rule.days.iter().any(|d| *d > 6) {
                return Err(format!("La franja {n} tiene un día que no existe"));
            }
            if rule.start as u32 >= DAY || rule.end as u32 >= DAY {
                return Err(format!("La franja {n} tiene una hora que no existe"));
            }
            rule.accounts.sort();
            rule.accounts.dedup();
            if rule
                .accounts
                .iter()
                .any(|id| !accounts.iter().any(|a| &a.id == id))
            {
                return Err(format!("La franja {n} nombra una cuenta que ya no existe"));
            }
            Ok(rule)
        })
        .collect()
}

/// Como `validate_rules`, pero sin fallar: lo que no vale, se cae. Para lo que
/// viene de un fichero importado, que puede nombrar cuentas de otro equipo.
///
/// Una franja que era de unas cuentas concretas y se queda sin ninguna **se
/// quita**: con la lista vacía pasaría a callar todas las cuentas, que es lo
/// contrario de lo que decía.
fn clean_rules(rules: &[QuietRule], accounts: &[Account]) -> Vec<QuietRule> {
    rules
        .iter()
        .take(MAX_RULES)
        .filter_map(|rule| {
            let mut rule = rule.clone();
            let nombraba = !rule.accounts.is_empty();
            rule.accounts
                .retain(|id| accounts.iter().any(|a| &a.id == id));
            if nombraba && rule.accounts.is_empty() {
                return None;
            }
            validate_rules(vec![rule], accounts).ok()?.pop()
        })
        .collect()
}

/// Quita una cuenta borrada de las franjas (y las franjas que eran solo suyas).
pub fn forget_account_in_rules(cfg: &mut AppConfig, account_id: &str) {
    cfg.quiet_hours.retain_mut(|rule| {
        let nombraba = !rule.accounts.is_empty();
        rule.accounts.retain(|id| id != account_id);
        !(nombraba && rule.accounts.is_empty())
    });
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationSettings {
    pub detail: NotificationDetail,
    pub quiet_hours: Vec<QuietRule>,
    /// Quién está en silencio ahora y hasta cuándo; vacío si nadie.
    pub status: String,
}

#[tauri::command]
pub fn get_notification_settings(
    state: tauri::State<'_, config::ConfigState>,
) -> NotificationSettings {
    let cfg = state.0.lock().unwrap();
    let (dia, minuto) = crate::logs::ahora_local();
    NotificationSettings {
        detail: cfg.detail(),
        quiet_hours: cfg.quiet_hours.clone(),
        status: quiet_status(&cfg, dia, minuto),
    }
}

#[tauri::command]
pub fn set_notification_detail(app: AppHandle, detail: NotificationDetail) -> Result<(), String> {
    config::mutate(&app, |cfg| {
        cfg.set_detail(detail);
        Ok(())
    })
}

#[tauri::command]
pub fn set_quiet_hours(app: AppHandle, rules: Vec<QuietRule>) -> Result<(), String> {
    config::mutate(&app, |cfg| {
        cfg.quiet_hours = validate_rules(rules, &cfg.accounts)?;
        Ok(())
    })
}

// ── Exportar e importar ─────────────────────────────────────────────────

#[derive(Clone, Serialize, Deserialize)]
struct PrefAccount {
    id: String,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    zoom: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    muted: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    open_at_start: Option<bool>,
}

/// El fichero de preferencias. Todo opcional menos la versión: lo que no
/// viene, no se toca.
#[derive(Serialize, Deserialize)]
struct Preferences {
    wrusp_preferences: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    exported_with: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    theme: Option<ThemeMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    close_to_tray: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    notifications: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    notification_detail: Option<NotificationDetail>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    spell_check: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    quiet_hours: Option<Vec<QuietRule>>,
    #[serde(default)]
    accounts: Vec<PrefAccount>,
}

fn preferences_of(cfg: &AppConfig) -> Preferences {
    Preferences {
        wrusp_preferences: SCHEMA,
        exported_with: env!("CARGO_PKG_VERSION").to_string(),
        theme: Some(cfg.theme),
        icon: Some(cfg.icon.clone()),
        close_to_tray: Some(cfg.close_to_tray),
        notifications: Some(cfg.notifications),
        notification_detail: Some(cfg.detail()),
        spell_check: Some(cfg.spell_check),
        quiet_hours: Some(cfg.quiet_hours.clone()),
        accounts: cfg
            .accounts
            .iter()
            .map(|a| PrefAccount {
                id: a.id.clone(),
                name: a.name.clone(),
                zoom: Some(a.zoom),
                color: a.color.clone(),
                muted: Some(a.muted),
                open_at_start: Some(a.open_at_start),
            })
            .collect(),
    }
}

/// El JSON que se exporta.
fn export_json(cfg: &AppConfig) -> Result<String, String> {
    serde_json::to_string_pretty(&preferences_of(cfg))
        .map_err(|e| format!("No se pudieron preparar las preferencias: {e}"))
}

/// Entiende un fichero de preferencias, o dice por qué no. La versión se mira
/// **antes** que nada: un fichero de una versión que no se conoce no se
/// interpreta a medias.
fn parse_preferences(bytes: &[u8]) -> Result<Preferences, String> {
    let valor: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|e| format!("El fichero no es un JSON válido ({e})"))?;
    let version = valor
        .get("wrusp_preferences")
        .ok_or("El fichero no es una exportación de preferencias de Wrusp")?;
    match version.as_u64() {
        Some(SCHEMA) => {}
        _ => {
            return Err(format!(
                "El fichero usa la versión {version} del formato de preferencias y este Wrusp solo entiende la {SCHEMA}. No se ha cambiado nada"
            ))
        }
    }
    serde_json::from_value(valor)
        .map_err(|e| format!("El fichero de preferencias no se entiende ({e})"))
}

fn valid_color(color: &str) -> bool {
    color.len() == 7 && color.starts_with('#') && color[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn valid_icon(icon: &str) -> bool {
    !icon.is_empty()
        && icon.len() <= 64
        && icon
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn clean_name(name: &str) -> Option<String> {
    let limpio: String = name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME_CHARS)
        .collect();
    (!limpio.is_empty()).then_some(limpio)
}

/// La configuración que resultaría de importar `prefs` sobre `actual`, y lo
/// que se ha dejado fuera.
///
/// Las cuentas casan **por identificador**: importar dos veces el mismo
/// fichero no duplica ninguna. Una cuenta que aquí no existe se añade sin
/// sesión (habrá que vincularla), salvo que su perfil anterior esté todavía
/// pendiente de borrarse: añadirla entonces le dejaría a la limpieza un
/// perfil vivo que borrar.
fn merge(actual: &AppConfig, prefs: &Preferences) -> (AppConfig, Vec<String>) {
    let mut cfg = actual.clone();
    let mut notas = Vec::new();

    if let Some(theme) = prefs.theme {
        cfg.theme = theme;
    }
    match prefs.icon.as_deref() {
        Some(icon) if valid_icon(icon) => cfg.icon = icon.to_string(),
        Some(_) => notas.push("El icono del fichero no es válido y se conserva el actual".into()),
        None => {}
    }
    if let Some(valor) = prefs.close_to_tray {
        cfg.close_to_tray = valor;
    }
    if let Some(valor) = prefs.notifications {
        cfg.notifications = valor;
    }
    if let Some(detail) = prefs.notification_detail {
        cfg.set_detail(detail);
    }
    if let Some(valor) = prefs.spell_check {
        cfg.spell_check = valor;
    }

    let mut vistas = std::collections::HashSet::new();
    for importada in &prefs.accounts {
        if !config::valid_account_id(&importada.id) || !vistas.insert(importada.id.as_str()) {
            notas.push(format!(
                "Se omite una cuenta con identificador no válido o repetido ({:?})",
                importada
                    .name
                    .chars()
                    .take(MAX_NAME_CHARS)
                    .collect::<String>()
            ));
            continue;
        }
        let Some(nombre) = clean_name(&importada.name) else {
            notas.push("Se omite una cuenta sin nombre".to_string());
            continue;
        };
        let cuenta = match cfg.accounts.iter().position(|a| a.id == importada.id) {
            Some(i) => &mut cfg.accounts[i],
            None => {
                if cfg.pending_profile_cleanups.contains(&importada.id) {
                    notas.push(format!(
                        "Se omite «{nombre}»: es una cuenta borrada cuyo perfil aún se está eliminando"
                    ));
                    continue;
                }
                cfg.accounts
                    .push(Account::new(importada.id.clone(), nombre.clone()));
                cfg.accounts.last_mut().expect("recién añadida")
            }
        };
        cuenta.name = nombre;
        if let Some(zoom) = importada.zoom.filter(|z| z.is_finite()) {
            cuenta.zoom = zoom.clamp(crate::shell::ZOOM_MIN, crate::shell::ZOOM_MAX);
        }
        match importada.color.as_deref() {
            Some(color) if valid_color(color) => cuenta.color = Some(color.to_ascii_lowercase()),
            Some(_) => {}
            None => cuenta.color = None,
        }
        if let Some(muted) = importada.muted {
            cuenta.muted = muted;
        }
        if let Some(abrir) = importada.open_at_start {
            cuenta.open_at_start = abrir;
        }
    }

    if let Some(rules) = &prefs.quiet_hours {
        let limpias = clean_rules(rules, &cfg.accounts);
        if limpias.len() < rules.len() {
            notas.push(format!(
                "{} de las {} franjas de silencio no valen aquí y se dejan fuera",
                rules.len() - limpias.len(),
                rules.len()
            ));
        }
        cfg.quiet_hours = limpias;
    }
    (cfg, notas)
}

fn rule_text(rule: &QuietRule, accounts: &[Account]) -> String {
    let dias: Vec<&str> = rule
        .days
        .iter()
        .filter_map(|d| DIAS.get(*d as usize).copied())
        .collect();
    let hora = |m: u16| format!("{:02}:{:02}", m / 60, m % 60);
    let quien = if rule.accounts.is_empty() {
        "todas las cuentas".to_string()
    } else {
        rule.accounts
            .iter()
            .map(|id| {
                accounts
                    .iter()
                    .find(|a| &a.id == id)
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| "una cuenta que no existe".to_string())
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "{} de {} a {} ({quien})",
        dias.join(", "),
        hora(rule.start),
        hora(rule.end)
    )
}

/// En qué se diferencian dos configuraciones, en frases. Solo lo que la
/// importación puede tocar.
pub fn describe_changes(antes: &AppConfig, despues: &AppConfig) -> Vec<String> {
    let mut cambios = Vec::new();
    if antes.theme != despues.theme {
        cambios.push(format!(
            "Tema: {} → {}",
            theme_name(antes.theme),
            theme_name(despues.theme)
        ));
    }
    if antes.icon != despues.icon {
        cambios.push(format!("Icono: {} → {}", antes.icon, despues.icon));
    }
    for (nombre, a, d) in [
        (
            "Seguir en la bandeja al cerrar",
            antes.close_to_tray,
            despues.close_to_tray,
        ),
        (
            "Avisos de escritorio",
            antes.notifications,
            despues.notifications,
        ),
        (
            "Corrector ortográfico",
            antes.spell_check,
            despues.spell_check,
        ),
    ] {
        if a != d {
            cambios.push(format!("{nombre}: {} → {}", si_no(a), si_no(d)));
        }
    }
    if antes.detail() != despues.detail() {
        cambios.push(format!(
            "Contenido de los avisos: {} → {}",
            detail_name(antes.detail()),
            detail_name(despues.detail())
        ));
    }
    for cuenta in &despues.accounts {
        let Some(previa) = antes.accounts.iter().find(|a| a.id == cuenta.id) else {
            cambios.push(format!(
                "Cuenta nueva «{}», sin sesión: habrá que vincularla con el teléfono",
                cuenta.name
            ));
            continue;
        };
        let mut partes = Vec::new();
        if previa.name != cuenta.name {
            partes.push(format!("pasa a llamarse «{}»", cuenta.name));
        }
        if previa.color != cuenta.color {
            partes.push(match &cuenta.color {
                Some(color) => format!("color {color}"),
                None => "sin color propio".to_string(),
            });
        }
        if previa.muted != cuenta.muted {
            partes.push(if cuenta.muted {
                "silenciada".to_string()
            } else {
                "deja de estar silenciada".to_string()
            });
        }
        if previa.open_at_start != cuenta.open_at_start {
            partes.push(if cuenta.open_at_start {
                "se conecta al iniciar".to_string()
            } else {
                "ya no se conecta al iniciar".to_string()
            });
        }
        if (previa.zoom - cuenta.zoom).abs() > 0.001 {
            partes.push(format!("zoom al {:.0} %", cuenta.zoom * 100.0));
        }
        if !partes.is_empty() {
            cambios.push(format!("Cuenta «{}»: {}", previa.name, partes.join(", ")));
        }
    }
    if antes.quiet_hours != despues.quiet_hours {
        if despues.quiet_hours.is_empty() {
            cambios.push("Se quitan las franjas de silencio".to_string());
        } else {
            let franjas: Vec<String> = despues
                .quiet_hours
                .iter()
                .map(|r| rule_text(r, &despues.accounts))
                .collect();
            cambios.push(format!("Franjas de silencio: {}", franjas.join("; ")));
        }
    }
    cambios
}

/// Huella del fichero que se enseñó en la vista previa (FNV-1a de 64 bits):
/// al aplicar se comprueba que sigue siendo el mismo. No es criptográfica ni
/// hace falta: no protege de nadie, evita aplicar un fichero distinto del que
/// se leyó en pantalla.
fn fingerprint(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn read_import(path: &str) -> Result<Vec<u8>, String> {
    let ruta = Path::new(path);
    if !ruta.is_absolute() {
        return Err("La ruta del fichero debe ser absoluta".into());
    }
    let meta = std::fs::metadata(ruta).map_err(|e| format!("No se pudo abrir el fichero: {e}"))?;
    if !meta.is_file() {
        return Err("Eso no es un fichero".into());
    }
    if meta.len() > MAX_IMPORT_BYTES {
        return Err("El fichero es demasiado grande para ser de preferencias".into());
    }
    std::fs::read(ruta).map_err(|e| format!("No se pudo leer el fichero: {e}"))
}

/// Escribe las preferencias en `dir` con un nombre que no pise nada.
fn export_to(dir: &Path, cfg: &AppConfig, fecha: &str) -> Result<PathBuf, String> {
    use std::io::Write;

    if !dir.is_absolute() {
        return Err("La carpeta debe ser una ruta absoluta".into());
    }
    if !dir.is_dir() {
        return Err("Esa carpeta no existe".into());
    }
    let json = export_json(cfg)?;
    // `unique_path` reserva el nombre creando el fichero en exclusiva; aquí se
    // abre sin crear, así que nunca se escribe sobre algo que ya estaba.
    let destino = config::unique_path(dir.join(format!("wrusp-preferencias-{fecha}.json")));
    let escribir = || -> std::io::Result<()> {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&destino)?;
        f.write_all(json.as_bytes())?;
        f.sync_all()
    };
    escribir().map_err(|e| {
        let _ = std::fs::remove_file(&destino);
        format!("No se pudieron guardar las preferencias: {e}")
    })?;
    Ok(destino)
}

/// Exporta las preferencias a un fichero nuevo dentro de `dir` y devuelve su
/// ruta.
#[tauri::command]
pub async fn export_preferences(app: AppHandle, dir: String) -> Result<String, String> {
    let cfg = app.state::<config::ConfigState>().0.lock().unwrap().clone();
    let fecha = crate::logs::fecha_local(std::time::SystemTime::now());
    let fecha = fecha.split(' ').next().unwrap_or("copia").to_string();
    export_to(Path::new(&dir), &cfg, &fecha).map(|ruta| ruta.display().to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    /// Huella del fichero leído: hay que devolverla para aplicarlo.
    pub token: String,
    /// Versión de Wrusp que lo exportó, si lo dice.
    pub exported_with: String,
    /// Lo que cambiaría; vacío si ya está todo igual.
    pub changes: Vec<String>,
    /// Lo que el fichero trae y no se va a aplicar.
    pub notes: Vec<String>,
}

/// Lee un fichero de preferencias y dice qué cambiaría, **sin aplicar nada**.
#[tauri::command]
pub async fn preview_preferences_import(
    app: AppHandle,
    path: String,
) -> Result<ImportPreview, String> {
    let bytes = read_import(&path)?;
    let prefs = parse_preferences(&bytes)?;
    let actual = app.state::<config::ConfigState>().0.lock().unwrap().clone();
    let (nueva, notes) = merge(&actual, &prefs);
    Ok(ImportPreview {
        token: fingerprint(&bytes),
        exported_with: prefs.exported_with,
        changes: describe_changes(&actual, &nueva),
        notes,
    })
}

/// Aplica el fichero de la vista previa. Si el fichero ya no es el que se
/// enseñó, o si no se puede guardar, la configuración queda como estaba.
#[tauri::command]
pub async fn apply_preferences_import(
    app: AppHandle,
    path: String,
    token: String,
) -> Result<(), String> {
    let bytes = read_import(&path)?;
    if fingerprint(&bytes) != token {
        return Err(
            "El fichero ha cambiado desde la vista previa: vuelve a abrirlo para ver qué trae"
                .into(),
        );
    }
    let prefs = parse_preferences(&bytes)?;
    config::mutate(&app, |cfg| {
        *cfg = merge(cfg, &prefs).0;
        Ok(())
    })?;
    eprintln!("wrusp: preferencias importadas");
    let handle = app.clone();
    app.run_on_main_thread(move || crate::shell::config_replaced(&handle))
        .map_err(|e| format!("Las preferencias se guardaron, pero no se pudieron aplicar: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "11111111-1111-4111-8111-111111111111";
    const B: &str = "22222222-2222-4222-8222-222222222222";
    const C: &str = "33333333-3333-4333-8333-333333333333";

    fn franja(days: &[u8], start: u16, end: u16, accounts: &[&str]) -> QuietRule {
        QuietRule {
            days: days.to_vec(),
            start,
            end,
            accounts: accounts.iter().map(|a| a.to_string()).collect(),
        }
    }

    fn con_cuentas() -> AppConfig {
        AppConfig {
            accounts: vec![Account::new(A, "Personal"), Account::new(B, "Trabajo")],
            ..AppConfig::default()
        }
    }

    #[test]
    fn una_franja_del_mismo_dia_calla_solo_dentro_de_sus_horas() {
        // Lunes a viernes, de 9:00 a 17:00.
        let reglas = [franja(&[0, 1, 2, 3, 4], 540, 1020, &[])];
        assert_eq!(quiet_minutes_left(&reglas, A, 0, 539), None);
        assert_eq!(quiet_minutes_left(&reglas, A, 0, 540), Some(480));
        assert_eq!(quiet_minutes_left(&reglas, A, 0, 1019), Some(1));
        assert_eq!(quiet_minutes_left(&reglas, A, 0, 1020), None);
        // El sábado no.
        assert_eq!(quiet_minutes_left(&reglas, A, 5, 600), None);
    }

    #[test]
    fn una_franja_que_cruza_la_medianoche_sigue_al_dia_siguiente() {
        // Los viernes, de 22:00 a 7:00 (del sábado).
        let reglas = [franja(&[4], 1320, 420, &[])];
        assert_eq!(quiet_minutes_left(&reglas, A, 4, 1319), None);
        assert_eq!(quiet_minutes_left(&reglas, A, 4, 1320), Some(120 + 420));
        // Sábado de madrugada: sigue, por haber empezado el viernes.
        assert_eq!(quiet_minutes_left(&reglas, A, 5, 0), Some(420));
        assert_eq!(quiet_minutes_left(&reglas, A, 5, 419), Some(1));
        assert_eq!(quiet_minutes_left(&reglas, A, 5, 420), None);
        // El viernes de madrugada no: el jueves no empezó ninguna.
        assert_eq!(quiet_minutes_left(&reglas, A, 4, 100), None);
        // El sábado por la noche tampoco.
        assert_eq!(quiet_minutes_left(&reglas, A, 5, 1330), None);
        // Y del domingo al lunes, el cambio de semana: domingo 23:00 a 6:00.
        let finde = [franja(&[6], 1380, 360, &[])];
        assert_eq!(quiet_minutes_left(&finde, A, 0, 300), Some(60));
    }

    #[test]
    fn las_franjas_que_se_tocan_son_un_solo_silencio() {
        let reglas = [
            franja(&[0], 1320, 0, &[]), // lunes 22:00 → medianoche
            franja(&[1], 0, 420, &[]),  // martes 0:00 → 7:00
        ];
        assert_eq!(quiet_minutes_left(&reglas, A, 0, 1320), Some(120 + 420));
        // Todos los días, el día entero: no hay «hasta».
        let siempre = [franja(&[0, 1, 2, 3, 4, 5, 6], 0, 0, &[])];
        assert_eq!(quiet_minutes_left(&siempre, A, 3, 700), Some(WEEK));
        assert!(until_text(3, 700, WEEK).contains("toda la semana"));
    }

    #[test]
    fn una_franja_de_una_cuenta_no_calla_a_las_demas() {
        let reglas = [franja(&[2], 0, 600, &[B])];
        assert_eq!(quiet_minutes_left(&reglas, B, 2, 30), Some(570));
        assert_eq!(quiet_minutes_left(&reglas, A, 2, 30), None);

        let mut cfg = con_cuentas();
        cfg.quiet_hours = reglas.to_vec();
        assert_eq!(
            quiet_status(&cfg, 2, 30),
            "En silencio ahora: Trabajo hasta las 10:00."
        );
        assert_eq!(quiet_status(&cfg, 2, 600), "");
        cfg.quiet_hours = vec![franja(&[2], 1320, 420, &[])];
        assert_eq!(
            quiet_status(&cfg, 2, 1380),
            "En silencio ahora: todas las cuentas, hasta mañana a las 07:00."
        );
    }

    #[test]
    fn la_hora_de_vuelta_dice_el_dia_cuando_no_es_hoy() {
        assert_eq!(until_text(0, 600, 30), "las 10:30");
        assert_eq!(until_text(0, 1380, 480), "mañana a las 07:00");
        assert_eq!(until_text(4, 1380, 60 + 2 * 1440), "el lunes a las 00:00");
    }

    #[test]
    fn las_franjas_que_no_tienen_sentido_se_rechazan() {
        let cuentas = con_cuentas().accounts;
        assert!(validate_rules(vec![franja(&[], 0, 60, &[])], &cuentas).is_err());
        assert!(validate_rules(vec![franja(&[7], 0, 60, &[])], &cuentas).is_err());
        assert!(validate_rules(vec![franja(&[1], 1440, 60, &[])], &cuentas).is_err());
        assert!(validate_rules(vec![franja(&[1], 0, 60, &[C])], &cuentas).is_err());
        let buenas = validate_rules(vec![franja(&[3, 1, 3], 0, 60, &[B, A, B])], &cuentas).unwrap();
        assert_eq!(buenas[0].days, [1, 3]);
        assert_eq!(buenas[0].accounts, [A.to_string(), B.to_string()]);
    }

    #[test]
    fn al_borrar_una_cuenta_su_franja_no_pasa_a_callar_a_todas() {
        let mut cfg = con_cuentas();
        cfg.quiet_hours = vec![
            franja(&[0], 0, 60, &[B]),
            franja(&[1], 0, 60, &[A, B]),
            franja(&[2], 0, 60, &[]),
        ];
        forget_account_in_rules(&mut cfg, B);
        assert_eq!(cfg.quiet_hours.len(), 2, "la que era solo de B desaparece");
        assert_eq!(cfg.quiet_hours[0].accounts, [A.to_string()]);
        assert!(cfg.quiet_hours[1].accounts.is_empty());
    }

    #[test]
    fn la_exportacion_no_lleva_nada_del_equipo_ni_de_las_sesiones() {
        let mut cfg = con_cuentas();
        cfg.ai_cli = true;
        cfg.ai_mcp = true;
        cfg.accounts[0].ai_read = true;
        cfg.accounts[0].ai_send = true;
        cfg.accounts[0].ai_download = true;
        cfg.accounts[0]
            .ai_media
            .insert(crate::config::MediaKind::Video);
        cfg.download_dir = "/home/alguien/Descargas".into();
        cfg.log_dir = "/home/alguien/registros".into();
        cfg.temp_dir = "/var/tmp/alguien".into();
        cfg.autostart = true;
        cfg.save_failed_media = true;
        cfg.window.width = Some(1234);
        cfg.pending_profile_cleanups = vec![C.to_string()];
        let json = export_json(&cfg).unwrap();
        for prohibido in [
            "ai_cli",
            "ai_mcp",
            "ai_read",
            "ai_media",
            "ai_download",
            "ai_send",
            "alguien",
            "download_dir",
            "log_dir",
            "temp_dir",
            "autostart",
            "save_failed_media",
            "window",
            "1234",
            "pending",
            C,
        ] {
            assert!(
                !json.contains(prohibido),
                "la exportación lleva {prohibido}"
            );
        }
        assert!(json.contains("\"wrusp_preferences\": 1"));
        assert!(json.contains("Trabajo"));
    }

    #[test]
    fn importar_dos_veces_no_duplica_cuentas() {
        let mut origen = con_cuentas();
        origen.theme = ThemeMode::Dark;
        origen.accounts[1].muted = true;
        origen.accounts[1].color = Some("#AABBCC".into());
        origen.accounts.push(Account::new(C, "Familia"));
        origen.quiet_hours = vec![franja(&[5, 6], 0, 480, &[C])];
        origen.set_detail(NotificationDetail::AppOnly);
        let prefs = parse_preferences(export_json(&origen).unwrap().as_bytes()).unwrap();

        let destino = con_cuentas();
        let (una, notas) = merge(&destino, &prefs);
        assert!(notas.is_empty(), "{notas:?}");
        assert_eq!(una.accounts.len(), 3);
        assert_eq!(una.accounts[1].color.as_deref(), Some("#aabbcc"));
        assert!(una.accounts[1].muted);
        assert_eq!(una.detail(), NotificationDetail::AppOnly);
        assert!(
            una.notification_privacy,
            "el interruptor antiguo va en paso"
        );
        assert_eq!(una.quiet_hours, origen.quiet_hours);

        let cambios = describe_changes(&destino, &una);
        assert!(cambios.iter().any(|c| c.starts_with("Tema: ")));
        assert!(cambios
            .iter()
            .any(|c| c.contains("Cuenta nueva «Familia»") && c.contains("sin sesión")));
        assert!(cambios
            .iter()
            .any(|c| c.contains("«Trabajo»") && c.contains("silenciada")));

        // La segunda vez no cambia nada: ni cuentas de más ni diferencias.
        let (dos, _) = merge(&una, &prefs);
        assert_eq!(dos.accounts.len(), 3);
        assert!(describe_changes(&una, &dos).is_empty());
    }

    #[test]
    fn una_version_desconocida_no_se_interpreta() {
        let err = parse_preferences(br#"{"wrusp_preferences": 2, "theme": "dark"}"#)
            .err()
            .unwrap();
        assert!(err.contains("versión 2") && err.contains("No se ha cambiado nada"));
        assert!(parse_preferences(br#"{"theme": "dark"}"#).is_err());
        assert!(parse_preferences(b"no es json").is_err());
        assert!(parse_preferences(br#"{"wrusp_preferences": "1"}"#).is_err());
        // Lo que no trae, no se toca.
        let minimo = parse_preferences(br#"{"wrusp_preferences": 1}"#).unwrap();
        let antes = con_cuentas();
        let (despues, notas) = merge(&antes, &minimo);
        assert!(notas.is_empty());
        assert!(describe_changes(&antes, &despues).is_empty());
    }

    #[test]
    fn lo_que_no_vale_del_fichero_se_omite_y_se_dice() {
        let fichero = format!(
            r##"{{
              "wrusp_preferences": 1,
              "icon": "../../etc/passwd",
              "quiet_hours": [
                {{"days": [0], "start": 0, "end": 60, "accounts": ["{C}"]}},
                {{"days": [9], "start": 0, "end": 60}},
                {{"days": [1], "start": 60, "end": 120}}
              ],
              "accounts": [
                {{"id": "../fuera", "name": "Mala"}},
                {{"id": "{A}", "name": "   ", "muted": true}},
                {{"id": "{B}", "name": "Curro", "zoom": 99, "color": "rojo"}},
                {{"id": "{C}", "name": "Borrada"}}
              ]
            }}"##
        );
        let prefs = parse_preferences(fichero.as_bytes()).unwrap();
        let mut actual = con_cuentas();
        actual.pending_profile_cleanups = vec![C.to_string()];
        let (nueva, notas) = merge(&actual, &prefs);

        assert_eq!(nueva.icon, actual.icon);
        assert_eq!(nueva.accounts.len(), 2, "ni la de id malo ni la pendiente");
        assert!(!nueva.accounts[0].muted, "sin nombre no se toca");
        assert_eq!(nueva.accounts[1].name, "Curro");
        assert_eq!(nueva.accounts[1].zoom, crate::shell::ZOOM_MAX);
        assert_eq!(nueva.accounts[1].color, None, "un color que no lo es");
        // De las tres franjas solo vale la última: una nombra una cuenta que
        // aquí no existe y otra un día imposible.
        assert_eq!(nueva.quiet_hours, [franja(&[1], 60, 120, &[])]);
        assert_eq!(notas.len(), 5, "{notas:?}");
        assert!(notas.iter().any(|n| n.contains("aún se está eliminando")));
    }

    #[test]
    fn exportar_no_pisa_un_fichero_que_ya_estaba() {
        let dir = std::env::temp_dir().join(format!("wrusp-prefs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let previo = dir.join("wrusp-preferencias-2026-12-12.json");
        std::fs::write(&previo, "no me toques").unwrap();

        let ruta = export_to(&dir, &con_cuentas(), "2026-12-12").unwrap();
        assert_ne!(ruta, previo);
        assert_eq!(std::fs::read_to_string(&previo).unwrap(), "no me toques");
        let bytes = read_import(&ruta.display().to_string()).unwrap();
        assert_eq!(parse_preferences(&bytes).unwrap().accounts.len(), 2);
        // La huella cambia con un solo byte.
        let mut otro = bytes.clone();
        otro[10] ^= 1;
        assert_ne!(fingerprint(&bytes), fingerprint(&otro));

        assert!(export_to(&dir.join("no-existe"), &con_cuentas(), "x").is_err());
        assert!(export_to(Path::new("relativa"), &con_cuentas(), "x").is_err());
        assert!(read_import("relativa.json").is_err());
        assert!(read_import(&dir.display().to_string()).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn el_resumen_dice_lo_que_hay_sin_inventar() {
        let mut cfg = con_cuentas();
        cfg.quiet_hours = vec![franja(&[0], 0, 60, &[])];
        cfg.log_dir = "/datos/registros".into();
        let frases = summarize(&cfg);
        assert_eq!(frases[0], "2 cuentas: Personal, Trabajo");
        assert!(frases.contains(&"1 franja de silencio".to_string()));
        assert!(frases.contains(&"Registros en /datos/registros".to_string()));
        assert_eq!(summarize(&AppConfig::default())[0], "Ninguna cuenta");
    }
}
