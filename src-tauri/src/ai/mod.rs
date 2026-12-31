//! Lectura y envío locales. La CLI y el servidor MCP son clientes sin ventana.
//! La instancia de escritorio decide en cada petición qué se puede hacer.
mod cli;
mod ipc;
mod mcp;
mod media;
mod reader;
mod send;

use crate::config::{self, ConfigState};
use crate::runtime::AppHandle;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::Manager;

pub use cli::run_if_requested;

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Channel {
    Cli,
    Mcp,
}

impl Channel {
    fn name(self) -> &'static str {
        match self {
            Self::Cli => "cli",
            Self::Mcp => "mcp",
        }
    }

    fn enabled(self, cfg: &config::AppConfig) -> bool {
        match self {
            Self::Cli => cfg.ai_cli,
            Self::Mcp => cfg.ai_mcp,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Error {
    code: String,
    message: String,
}

impl Error {
    fn new(code: &str, message: &str) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    fn invalid(message: &str) -> Self {
        Self::new("invalid_arguments", message)
    }

    fn unavailable() -> Self {
        Self::new(
            "unavailable",
            "Abre Wrusp y habilita esta interfaz en Ajustes → Integración con IA.",
        )
    }
}

type Reply = Result<Value, Error>;

// La misma lista cerrada de operaciones llega desde clap, MCP y el canal
// local. Ninguno puede suministrar código, una URL ni una ruta de fichero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Status,
    ListAccounts,
    ListChats,
    ListGroups,
    GetUnread,
    ReadChat,
    GetMessagesSince,
    SearchMessages,
    ReadMedia,
    SendMessage,
}

#[derive(Default, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Params {
    account: Option<String>,
    chat: Option<String>,
    current: bool,
    query: Option<String>,
    since: Option<String>,
    limit: Option<u16>,
    offset: u32,
    unread: bool,
    id: Option<String>,
    preview: bool,
    text: Option<String>,
    reply_to: Option<String>,
    // Posición interna del transporte local. No se publica en la CLI ni en MCP.
    byte_offset: u32,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    action: Action,
    params: Params,
}

impl Request {
    fn new(action: Action, params: Params) -> Self {
        Self { action, params }
    }

    fn status() -> Self {
        Self::new(Action::Status, Params::default())
    }

    fn validate(&self) -> Result<(), Error> {
        use Action::*;
        let p = &self.params;
        let action = self.action;
        for value in [&p.account, &p.chat, &p.query, &p.id, &p.reply_to]
            .into_iter()
            .flatten()
        {
            if value.trim().is_empty() || value.len() > 1024 || value.contains('\0') {
                return Err(Error::invalid(
                    "El nombre o texto está vacío, es demasiado largo o contiene un carácter nulo.",
                ));
            }
        }
        if p.limit.is_some_and(|n| !(1..=200).contains(&n)) || p.offset > 100_000 {
            return Err(Error::invalid(
                "El límite es de 1 a 200 y el desplazamiento de 0 a 100000.",
            ));
        }
        if let Some(date) = &p.since {
            if time::Date::parse(
                date,
                time::macros::format_description!("[year]-[month]-[day]"),
            )
            .is_err()
                || date.len() != 10
            {
                return Err(Error::invalid("Fecha incorrecta. Usa AAAA-MM-DD."));
            }
        }
        if p.chat.is_some() && p.current {
            return Err(Error::invalid("Elige un chat o la conversación actual."));
        }
        if action == SendMessage {
            // Siempre un chat explícito. El que esté abierto puede cambiar
            // entre que se lee y se contesta.
            if p.chat.is_none()
                || p.current
                || p.limit.is_some()
                || p.offset != 0
                || p.unread
                || p.query.is_some()
                || p.since.is_some()
                || p.id.is_some()
                || p.preview
                || p.byte_offset != 0
            {
                return Err(Error::invalid(
                    "Indica el chat y el texto del mensaje, sin filtros.",
                ));
            }
            if !p.text.as_deref().is_some_and(send::valid_text) {
                return Err(Error::invalid(
                    "El mensaje está vacío, supera 16 KiB o contiene caracteres de control.",
                ));
            }
            return Ok(());
        }
        if p.text.is_some() || p.reply_to.is_some() {
            return Err(Error::invalid(
                "Estos parámetros son exclusivos del envío de mensajes.",
            ));
        }
        if action == ReadMedia {
            if p.chat.is_none()
                || p.id.is_none()
                || p.current
                || p.limit.is_some()
                || p.offset != 0
                || p.unread
                || p.query.is_some()
                || p.since.is_some()
                || p.byte_offset >= media::MAX_BYTES
                || !p.byte_offset.is_multiple_of(media::CHUNK)
            {
                return Err(Error::invalid(
                    "Indica el chat y el id del adjunto, sin filtros de mensajes.",
                ));
            }
            return Ok(());
        }
        if p.id.is_some() || p.preview || p.byte_offset != 0 {
            return Err(Error::invalid(
                "Estos parámetros son exclusivos de los adjuntos.",
            ));
        }
        if action == ReadChat && p.chat.is_none() && !p.current {
            return Err(Error::invalid(
                "Indica el chat o selecciona la conversación actual (--current).",
            ));
        }
        if action == GetMessagesSince && p.since.is_none() {
            return Err(Error::invalid("Falta la fecha de inicio."));
        }
        if (action == SearchMessages) != p.query.is_some()
            || (p.unread && !matches!(action, ListChats | ListGroups))
            || ((p.chat.is_some() || p.current || p.since.is_some())
                && !matches!(action, ReadChat | SearchMessages | GetMessagesSince))
            || (matches!(action, Status | ListAccounts)
                && (p.account.is_some() || p.limit.is_some() || p.offset != 0))
        {
            return Err(Error::invalid(
                "Los parámetros no corresponden a esta consulta.",
            ));
        }
        Ok(())
    }
}

#[derive(Default)]
struct Services {
    cli: Option<ipc::Endpoint>,
    mcp: Option<ipc::Endpoint>,
}

impl Services {
    fn slot(&mut self, channel: Channel) -> &mut Option<ipc::Endpoint> {
        match channel {
            Channel::Cli => &mut self.cli,
            Channel::Mcp => &mut self.mcp,
        }
    }
}

pub fn setup(app: &AppHandle) {
    app.manage(Mutex::new(Services::default()));
}

pub fn shutdown(app: &AppHandle) {
    let services = app.state::<Mutex<Services>>();
    *services.lock().unwrap() = Services::default();
}

/// También tras releer un fichero de configuración previamente ilegible.
pub fn sync(app: &AppHandle) {
    let services = app.state::<Mutex<Services>>();
    let mut services = services.lock().unwrap();
    let cfg = app.state::<ConfigState>().0.lock().unwrap().clone();
    for channel in [Channel::Cli, Channel::Mcp] {
        let slot = services.slot(channel);
        if !channel.enabled(&cfg) {
            *slot = None;
        } else if slot.is_none() {
            match ipc::listen(app, channel) {
                Ok(endpoint) => *slot = Some(endpoint),
                Err(e) => eprintln!(
                    "wrusp: no se pudo abrir la interfaz {} ({e})",
                    channel.name()
                ),
            }
        }
    }
}

#[tauri::command]
pub fn get_ai_settings(app: AppHandle) -> Value {
    let services = app.state::<Mutex<Services>>();
    let services = services.lock().unwrap();
    let cfg = app.state::<ConfigState>();
    let cfg = cfg.0.lock().unwrap();
    json!({
        "cli": cfg.ai_cli, "mcp": cfg.ai_mcp,
        "cliRunning": services.cli.is_some(), "mcpRunning": services.mcp.is_some(),
        "windows": cfg!(windows),
        "binary": std::env::var_os("APPIMAGE").map(std::path::PathBuf::from)
            .or_else(|| std::env::current_exe().ok()).unwrap_or_else(|| "wrusp".into()).to_string_lossy(),
    })
}

#[tauri::command]
pub fn set_ai_enabled(app: AppHandle, channel: &str, enabled: bool) -> Result<(), String> {
    let channel = match channel {
        "cli" => Channel::Cli,
        "mcp" => Channel::Mcp,
        _ => return Err("Interfaz desconocida".into()),
    };
    let services = app.state::<Mutex<Services>>();
    let mut services = services.lock().unwrap();
    let slot = services.slot(channel);
    // Antes de guardar, comprobar que el canal se puede reservar. La
    // autorización efectiva se comprueba al atender cada consulta.
    let pending = if enabled && slot.is_none() {
        Some(
            ipc::listen(&app, channel)
                .map_err(|e| format!("No se pudo abrir el canal local ({e})"))?,
        )
    } else {
        None
    };
    config::mutate(&app, |cfg| {
        match channel {
            Channel::Cli => cfg.ai_cli = enabled,
            Channel::Mcp => cfg.ai_mcp = enabled,
        }
        Ok(())
    })?;
    if !enabled || pending.is_some() {
        *slot = pending;
    }
    Ok(())
}

/// Lo que se concede a una cuenta además de leer sus textos.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Grant {
    Send,
    Download,
    #[serde(untagged)]
    Media(config::MediaKind),
}

#[tauri::command]
pub fn set_ai_account(
    app: AppHandle,
    id: &str,
    enabled: bool,
    kind: Option<Grant>,
) -> Result<(), String> {
    let services = app.state::<Mutex<Services>>();
    let _guard = services.lock().unwrap();
    config::mutate(&app, |cfg| {
        let account = cfg
            .accounts
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or("La cuenta ya no existe")?;
        change_permission(account, enabled, kind)
    })
}

fn change_permission(
    account: &mut config::Account,
    enabled: bool,
    kind: Option<Grant>,
) -> Result<(), String> {
    if let Some(kind) = kind {
        if !account.ai_read {
            return Err("Primero permite la lectura de la cuenta".into());
        }
        match kind {
            Grant::Send => account.ai_send = enabled,
            Grant::Download => account.ai_download = enabled,
            Grant::Media(kind) if enabled => {
                account.ai_media.insert(kind);
            }
            Grant::Media(kind) => {
                account.ai_media.remove(&kind);
            }
        }
    } else {
        if !enabled || !account.ai_read {
            account.ai_media.clear();
            account.ai_download = false;
            account.ai_send = false;
        }
        account.ai_read = enabled;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_configs_new_accounts_and_fresh_installs_grant_nothing() {
        let old: config::AppConfig =
            serde_json::from_str(r#"{"accounts":[{"id":"a","name":"Trabajo"}]}"#).unwrap();
        assert!(!old.accounts[0].ai_read);
        assert!(old.accounts[0].ai_media.is_empty());
        let upgraded: config::Account =
            serde_json::from_str(r#"{"id":"a","name":"Personal","ai_read":true}"#).unwrap();
        assert!(upgraded.ai_read && upgraded.ai_media.is_empty());
        assert!(!upgraded.ai_send && !upgraded.ai_download);
        assert!(!config::Account::new("b", "Personal").ai_read);
        for cfg in [old, config::AppConfig::default()] {
            assert!(!Channel::Cli.enabled(&cfg));
            assert!(!Channel::Mcp.enabled(&cfg));
        }
    }

    #[test]
    fn media_permissions_are_separate_and_reset_when_revoking_account() {
        use config::MediaKind::{Image, Video};
        use Grant::{Download, Media, Send};
        let grant = |raw: &str| serde_json::from_str::<Grant>(raw);
        assert_eq!(grant(r#""send""#).unwrap(), Send);
        assert_eq!(grant(r#""download""#).unwrap(), Download);
        assert_eq!(grant(r#""video""#).unwrap(), Media(Video));
        assert!(grant(r#""todo""#).is_err());
        let mut a = config::Account::new("a", "Personal");
        assert!(change_permission(&mut a, true, Some(Media(Video))).is_err());
        assert!(change_permission(&mut a, true, Some(Send)).is_err());
        assert!(change_permission(&mut a, true, Some(Download)).is_err());
        change_permission(&mut a, true, None).unwrap();
        change_permission(&mut a, true, Some(Media(Video))).unwrap();
        change_permission(&mut a, true, Some(Media(Image))).unwrap();
        change_permission(&mut a, false, Some(Media(Image))).unwrap();
        assert!(!a.ai_send && !a.ai_download);
        change_permission(&mut a, true, Some(Download)).unwrap();
        assert!(!a.ai_send && a.ai_download);
        change_permission(&mut a, true, Some(Send)).unwrap();
        assert!(a.ai_send);
        assert_eq!(a.ai_media.iter().copied().collect::<Vec<_>>(), [Video]);
        change_permission(&mut a, false, None).unwrap();
        change_permission(&mut a, true, None).unwrap();
        assert!(a.ai_media.is_empty() && !a.ai_send && !a.ai_download);
    }

    #[test]
    fn rejects_inconsistent_requests() {
        for raw in [
            r#"{"action":"read_chat","params":{}}"#,
            r#"{"action":"read_chat","params":{"current":true,"chat":"A"}}"#,
            r#"{"action":"list_chats","params":{"limit":0}}"#,
            r#"{"action":"list_chats","params":{"limit":201}}"#,
            r#"{"action":"get_messages_since","params":{"since":"2026-02-29"}}"#,
            r#"{"action":"search_messages","params":{"query":" "}}"#,
            r#"{"action":"status","params":{"account":"A"}}"#,
            r#"{"action":"read_media","params":{"id":"m"}}"#,
            r#"{"action":"read_media","params":{"chat":"A","id":"m","byte_offset":1}}"#,
            r#"{"action":"read_chat","params":{"chat":"A","preview":true}}"#,
            r#"{"action":"read_chat","params":{"chat":"A","text":"hola"}}"#,
            r#"{"action":"send_message","params":{"chat":"A"}}"#,
            r#"{"action":"send_message","params":{"chat":"A","text":" "}}"#,
            r#"{"action":"send_message","params":{"text":"hola"}}"#,
            r#"{"action":"send_message","params":{"current":true,"text":"hola"}}"#,
            r#"{"action":"send_message","params":{"chat":"A","text":"hola","reply_to":""}}"#,
        ] {
            assert!(serde_json::from_str::<Request>(raw)
                .unwrap()
                .validate()
                .is_err());
        }
        assert!(serde_json::from_str::<Params>(r#"{"script":"anything"}"#).is_err());
    }
}
