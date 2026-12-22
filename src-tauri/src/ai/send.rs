//! Envío de texto a una conversación ya cargada. Un envío no se puede deshacer
//! ni repetir a ciegas: en cuanto la orden llega a la página, cualquier duda
//! se comunica como duda y nunca como un fallo que invite a reintentar.
use super::{
    ipc, media,
    reader::{evaluate, unavailable_view},
    Channel, Error, Params, Reply, Request,
};
use crate::{config::Account, runtime::Runtime};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::time::{sleep, Duration, Instant};

pub(super) const MAX_TEXT: usize = 16 * 1024;
// Menos que la espera de `evaluate`: si aquella vence, la página ya no envía.
const START: Duration = Duration::from_millis(4500);
// Menos que el plazo del canal local, para poder contar en qué quedó.
const WAIT: Duration = Duration::from_secs(6);

pub(super) fn denied() -> Error {
    Error::new(
        "access_denied",
        "Esta cuenta no permite enviar. Activa «Enviar mensajes» en Ajustes → Integración con IA.",
    )
}

pub(super) fn unknown() -> Error {
    Error::new(
        "send_unknown",
        "No se pudo confirmar el envío. Comprueba la conversación en Wrusp antes de repetirlo.",
    )
}

pub(super) fn valid_text(text: &str) -> bool {
    !text.trim().is_empty()
        && text.len() <= MAX_TEXT
        && !text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
}

#[derive(Deserialize)]
struct State {
    chat_id: String,
    chat: String,
    id: Option<String>,
    status: Status,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Status {
    Pending,
    Sent,
    Failed,
}

/// `target` es la llamada a read.js que localiza el chat y el mensaje citado.
pub(super) async fn send_text(
    view: &tauri::Webview<Runtime>,
    target: &str,
    origin: &str,
    p: &Params,
    account: &Account,
) -> Reply {
    let started = Instant::now();
    let key = json!(format!("__wrusp_{}", uuid::Uuid::new_v4().simple()));
    let deadline = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| unavailable_view())?
        + START;
    let script = format!(
        "{}({target},{},{key},{})",
        include_str!("send.js"),
        json!(p.text),
        deadline.as_millis()
    );
    let poll = format!(
        "location.origin === {} && window === top && window[{key}]?.()",
        json!(origin)
    );
    let raw = evaluate(view, script).await.map_err(|_| unknown())?;
    let mut last = parse(&raw)?;
    while last.status == Status::Pending && started.elapsed() < WAIT {
        sleep(Duration::from_millis(50)).await;
        let left = WAIT.saturating_sub(started.elapsed());
        let Ok(Ok(raw)) = tokio::time::timeout(left, evaluate(view, poll.clone())).await else {
            break;
        };
        // Si la página se recargó, vale lo último que se supo.
        match serde_json::from_str(&raw) {
            Ok(state) => last = state,
            Err(_) => break,
        }
    }
    reply(last, p, account)
}

fn parse(raw: &str) -> Result<State, Error> {
    // Un error devuelto por la página es anterior al envío.
    let value: Value = serde_json::from_str(raw).map_err(|_| unknown())?;
    if let Some(code) = value["error"].as_str() {
        return Err(match code {
            "not_loaded" => Error::new(
                code,
                "El chat no está cargado en WhatsApp Web. Ábrelo en Wrusp y vuelve a intentarlo.",
            ),
            "ambiguous" => Error::new(code, "Hay varios chats con ese nombre. Indica su id."),
            "reply_missing" => Error::new(
                code,
                "El mensaje que quieres responder no está cargado en ese chat. No se ha enviado nada.",
            ),
            "reply_denied" => Error::new(
                code,
                "WhatsApp no permite responder a ese mensaje. No se ha enviado nada.",
            ),
            "send_denied" => Error::new(code, "No puedes escribir en esta conversación."),
            "send_expired" => Error::new(
                code,
                "WhatsApp Web tardó demasiado en responder. No se ha enviado nada.",
            ),
            "send_unsupported" => Error::new(
                code,
                "Esta versión de WhatsApp Web no permite enviar desde Wrusp, o aún no ha terminado de cargar. No se ha enviado nada.",
            ),
            _ => unavailable_view(),
        });
    }
    serde_json::from_value(value).map_err(|_| unknown())
}

fn reply(state: State, p: &Params, account: &Account) -> Reply {
    let id = state.id.filter(|id| media::valid_id(id));
    let status = match (state.status, &id) {
        (Status::Sent, _) => "sent",
        // Ya está en la conversación, con el reloj. WhatsApp lo entrega solo.
        (Status::Pending, Some(_)) => "pending",
        (Status::Pending, None) => return Err(unknown()),
        (Status::Failed, _) => {
            return Err(Error::new(
                "send_failed",
                "WhatsApp no pudo enviar el mensaje. Si aparece en la conversación, reinténtalo desde Wrusp para no duplicarlo.",
            ))
        }
    };
    let mut reply = json!({
        "account": account.name, "account_id": account.id,
        "chat": state.chat, "chat_id": state.chat_id,
        "id": id, "status": status,
    });
    if let Some(quoted) = &p.reply_to {
        reply["reply_to"] = json!(quoted);
    }
    Ok(reply)
}

/// Tras actualizar el paquete puede seguir abierta la versión anterior, que
/// cortaría la conexión sin explicación. Averiguarlo antes de enviar nada.
pub(super) async fn submit(channel: Channel, request: &Request) -> Reply {
    request.validate()?;
    let status = ipc::ask(channel, &Request::status()).await?;
    if status["version"] != env!("CARGO_PKG_VERSION") {
        return Err(Error::new(
            "restart_required",
            "Wrusp se ha actualizado. Sal del todo y vuelve a abrirlo para enviar mensajes.",
        ));
    }
    ipc::ask(channel, request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unconfirmed_message_is_never_reported_as_safe_to_retry() {
        let account = Account::new("a", "Work");
        let p = Params::default();
        let run = |raw: &str| parse(raw).and_then(|s| reply(s, &p, &account));
        let state = |id: &str, status: &str| {
            format!(r#"{{"chat_id":"1@c.us","chat":"Ana","id":{id},"status":"{status}","x":1}}"#)
        };
        assert_eq!(run(&state(r#""m""#, "sent")).unwrap()["status"], "sent");
        let pending = run(&state(r#""m""#, "pending")).unwrap();
        assert_eq!(pending["status"], "pending");
        assert!(pending.get("x").is_none());
        for (raw, code) in [
            (state("null", "pending"), "send_unknown"),
            (state(r#""m""#, "failed"), "send_failed"),
            ("null".into(), "send_unknown"),
            ("".into(), "send_unknown"),
            (r#"{"error":"send_denied"}"#.into(), "send_denied"),
            (r#"{"error":"otro"}"#.into(), "view_unavailable"),
        ] {
            assert_eq!(run(&raw).unwrap_err().code, code, "{raw}");
        }
    }

    #[test]
    fn text_keeps_lines_and_rejects_control_characters() {
        assert!(valid_text("Hola\r\n\t¿qué tal? 🍊"));
        assert!(valid_text(&"a".repeat(MAX_TEXT)));
        for bad in ["", " \n", "a\0", "\u{1b}[1m", &"a".repeat(MAX_TEXT + 1)] {
            assert!(!valid_text(bad));
        }
    }
}
