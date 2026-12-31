//! Solo se usa la vista ya abierta. Sin navegación, clics, acceso a
//! perfiles ni IPC de Tauri concedida a páginas remotas.
use super::{media, send, Action, Channel, Error, Reply, Request, Services};
use crate::{
    config::{Account, ConfigState},
    runtime::{AppHandle, Runtime},
    shell,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::Manager;
use tokio::{
    sync::oneshot,
    time::{timeout, Duration},
};

fn denied() -> Error {
    Error::new(
        "access_denied",
        "Cuenta no disponible. Revisa las cuentas permitidas en Ajustes → Integración con IA.",
    )
}

fn allowed(app: &AppHandle, channel: Channel) -> Result<Vec<Account>, Error> {
    // Solo se ven cambios ya guardados. Si guardar falla, config::mutate
    // revierte el cambio antes de soltar este candado.
    let services = app.state::<Mutex<Services>>();
    let mut services = services.lock().unwrap();
    let state = app.state::<ConfigState>();
    let config = state.0.lock().unwrap();
    if services.slot(channel).is_none() || !channel.enabled(&config) {
        return Err(Error::unavailable());
    }
    Ok(config
        .accounts
        .iter()
        .filter(|a| a.ai_read)
        .cloned()
        .collect())
}

fn choose<'a>(
    accounts: &'a [Account],
    request: &Request,
    active: &str,
) -> Result<&'a Account, Error> {
    let p = &request.params;
    if let Some(key) = &p.account {
        if let Some(a) = accounts.iter().find(|a| a.id == *key) {
            return Ok(a);
        }
        let mut matches = accounts.iter().filter(|a| a.name == *key);
        let account = matches.next().ok_or_else(denied)?;
        if matches.next().is_some() {
            return Err(Error::invalid(
                "Nombre de cuenta repetido. Indica el id de la cuenta.",
            ));
        }
        Ok(account)
    } else if p.current {
        accounts.iter().find(|a| a.id == active).ok_or_else(denied)
    } else {
        match accounts {
            [account] => Ok(account),
            [] => Err(denied()),
            _ => Err(Error::invalid(
                "Hay varias cuentas autorizadas. Indica una con --account o account.",
            )),
        }
    }
}

fn active(app: &AppHandle) -> String {
    app.state::<shell::ActiveView>().0.lock().unwrap().clone()
}

pub(super) async fn execute(app: &AppHandle, channel: Channel, request: Request) -> Reply {
    request.validate()?;
    let accounts = allowed(app, channel)?;
    match request.action {
        Action::Status => {
            return Ok(
                json!({"version":env!("CARGO_PKG_VERSION"),"authorized_accounts":accounts.len(),"read_only":!accounts.iter().any(|a| a.ai_send)}),
            )
        }
        Action::ListAccounts => {
            let counts = app.state::<shell::Unread>().0.lock().unwrap().clone();
            let list: Vec<_> = accounts
                .iter()
                .map(|a| {
                    json!({
                        "id": a.id, "name": a.name,
                        "media": a.ai_media,
                        "download": a.ai_download,
                        "send": a.ai_send,
                        "state": shell::view_state(app,&a.id).0,
                        "unread": counts.get(&a.id).copied().unwrap_or_default(),
                    })
                })
                .collect();
            return Ok(json!({"accounts":list}));
        }
        _ => {}
    }
    let account = choose(&accounts, &request, &active(app))?;
    if request.action == Action::ReadMedia && account.ai_media.is_empty() {
        return Err(media::denied());
    }
    if request.action == Action::SendMessage && !account.ai_send {
        return Err(send::denied());
    }
    let view = app
        .get_webview(&shell::view_label(&account.id))
        .ok_or_else(|| Error::new("account_closed", "Abre primero la cuenta en Wrusp."))?;
    let origin = shell::account_url().origin().ascii_serialization();
    // El alias que el usuario ha dado a la cuenta solo lo necesita Rust.
    let mut query = json!(request);
    query["params"]["account"] = Value::Null;
    query["media"] = json!(account.ai_media);
    query["download"] = json!(account.ai_download);
    let script = format!("{}({}, {})", include_str!("read.js"), query, json!(origin));
    if request.action == Action::SendMessage {
        // Sin la comprobación posterior de las lecturas: aunque se revoque el
        // permiso a mitad, hay que decir qué pasó con un mensaje ya enviado.
        return send::send_text(&view, &script, &origin, &request.params, account).await;
    }
    let raw = if request.action == Action::ReadMedia {
        media::read_part(&view, &script, &origin, &request.params).await?
    } else {
        evaluate(&view, script).await?
    };
    let response = decode(&raw, &request, account)?;
    // Si se desautorizó, se cerró o cambió la cuenta mientras WebKit
    // contestaba, ni siquiera esa lectura en vuelo puede salir.
    let current = allowed(app, channel)?;
    let granted = choose(&current, &request, &active(app))?;
    if granted.id != account.id
        || !account.ai_media.is_subset(&granted.ai_media)
        || app.get_webview(&shell::view_label(&account.id)).is_none()
    {
        return Err(denied());
    }
    Ok(response)
}

pub(super) async fn evaluate(
    view: &tauri::Webview<Runtime>,
    script: String,
) -> Result<String, Error> {
    // El callback se entrega en el hilo de la interfaz. Allí no se espera,
    // no se decodifica JSON ni se envía nada por el socket.
    let (tx, rx) = oneshot::channel();
    let tx = Mutex::new(Some(tx));
    view.eval_with_callback(script, move |raw| {
        if let Some(tx) = tx.lock().unwrap().take() {
            let _ = tx.send(raw);
        }
    })
    .map_err(|_| unavailable_view())?;
    timeout(Duration::from_secs(5), rx)
        .await
        .map_err(|_| Error::new("timeout", "WhatsApp Web tardó demasiado en responder."))?
        .map_err(|_| unavailable_view())
}

pub(super) fn unavailable_view() -> Error {
    Error::new(
        "view_unavailable",
        "No se pudo leer la vista. Comprueba que WhatsApp Web esté vinculado y haya cargado.",
    )
}

#[derive(Deserialize, serde::Serialize)]
struct Chat {
    id: String,
    name: String,
    unread: u32,
    group: Option<bool>,
}

#[derive(Deserialize, serde::Serialize)]
struct Message {
    id: Option<String>,
    chat_id: String,
    chat: String,
    sender: String,
    timestamp: Option<String>,
    outgoing: bool,
    text: String,
    truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    attachment: Option<media::Attachment>,
}

#[derive(Deserialize)]
struct Snapshot {
    source: String,
    more: bool,
    chats: Option<Vec<Chat>>,
    messages: Option<Vec<Message>>,
}

// La página es remota. Solo devolver los campos conocidos y errores propios.
fn decode(raw: &str, request: &Request, account: &Account) -> Reply {
    if raw.len() > 3 * 1024 * 1024 {
        return Err(Error::new("too_large", "Reduce el límite de resultados."));
    }
    let parsed: Value = serde_json::from_str(raw).map_err(|_| unavailable_view())?;
    if let Some(code) = parsed["error"].as_str() {
        return Err(match code {
            "no_chat" => Error::new(code, "Abre primero una conversación en la cuenta."),
            "not_loaded" => Error::new(
                code,
                "El chat o sus mensajes no están cargados. Ábrelo en Wrusp y vuelve a consultar.",
            ),
            "ambiguous" => Error::new(code, "Hay varios chats con ese nombre. Indica su id."),
            "media_denied" => media::denied(),
            "media_missing" if !account.ai_download => Error::new(
                code,
                "El archivo completo no está cargado. Ábrelo en Wrusp o activa «Descargar adjuntos no cargados» en Ajustes → Integración con IA.",
            ),
            "media_missing" => Error::new(
                code,
                "El archivo completo no está cargado. Ábrelo en Wrusp y vuelve a intentarlo.",
            ),
            "media_gone" => Error::new(
                code,
                "El archivo ya no está en WhatsApp ni en el móvil. Pide que lo reenvíen.",
            ),
            "download_failed" => Error::new(
                code,
                "WhatsApp no pudo descargar el archivo. Comprueba la conexión o ábrelo en Wrusp.",
            ),
            "preview_missing" => Error::new(code, "El mensaje no tiene una miniatura disponible."),
            "media_too_large" => Error::new(code, "El archivo supera el límite de 64 MiB."),
            "protected" => Error::new(
                code,
                "Esta conversación no está disponible para lectura externa.",
            ),
            _ => unavailable_view(),
        });
    }
    if request.action == Action::ReadMedia {
        return media::decode_part(parsed, &request.params, account);
    }
    let data: Snapshot = serde_json::from_value(parsed).map_err(|_| unavailable_view())?;
    if !matches!(data.source.as_str(), "dom" | "memory") {
        return Err(unavailable_view());
    }
    let mut response =
        json!({"account":account.name,"account_id":account.id,"source":data.source,"partial":true});
    let count = if matches!(
        request.action,
        Action::ListChats | Action::GetUnread | Action::ListGroups
    ) {
        let chats = data.chats.ok_or_else(unavailable_view)?;
        let len = chats.len();
        response["chats"] = json!(chats);
        len
    } else {
        let messages = data.messages.ok_or_else(unavailable_view)?;
        if messages
            .iter()
            .filter_map(|m| m.id.as_deref())
            .any(|id| !media::valid_id(id))
        {
            return Err(unavailable_view());
        }
        for attachment in messages.iter().filter_map(|m| m.attachment.as_ref()) {
            attachment.validate(account)?;
        }
        let len = messages.len();
        response["messages"] = json!(messages);
        len
    };
    if count > request.params.limit.unwrap_or(50) as usize {
        return Err(unavailable_view());
    }
    let next = request.params.offset + count as u32;
    if data.more && count > 0 && next <= 100_000 {
        response["next_offset"] = json!(next);
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::Params;

    #[test]
    fn ambiguous_names_and_current_never_fall_back_to_another_account() {
        let accounts = [Account::new("a", "Work"), Account::new("b", "Work")];
        let mut r = Request::new(
            Action::ReadChat,
            Params {
                current: true,
                ..Params::default()
            },
        );
        assert!(choose(&accounts[..1], &r, "hidden").is_err());
        assert_eq!(choose(&accounts, &r, "b").unwrap().id, "b");
        r.params.account = Some("Work".into());
        assert!(choose(&accounts, &r, "a").is_err());
        r.params.account = Some("b".into());
        assert_eq!(choose(&accounts, &r, "a").unwrap().id, "b");
    }

    #[test]
    fn only_structured_data_crosses_the_boundary() {
        let a = Account::new("a", "Work");
        let req = Request::new(Action::ListChats, Params::default());
        let reply = decode(r#"{"source":"dom","chats":[{"id":"a","name":"A","unread":2,"secret":1}],"more":true,"secret":2}"#,&req,&a).unwrap();
        assert_eq!(reply["next_offset"], 1);
        assert!(!reply.to_string().contains("secret"));
        assert!(decode(r#"{"source":"dom","messages":[],"more":false}"#, &req, &a).is_err());
    }
}
