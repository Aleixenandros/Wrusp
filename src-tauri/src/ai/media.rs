//! Solo se piden bytes al seleccionar un adjunto concreto. Cada bloque
//! vuelve a comprobar cuenta, permisos y mensaje en la instancia de escritorio.
//! El cliente no recibe rutas internas, URL de WhatsApp ni claves de medios.
//! Con el permiso de descarga, pedir un adjunto que no está cargado hace que
//! WhatsApp Web lo baje. El cliente repite la petición mientras tanto.
use super::{
    ipc,
    reader::{evaluate, unavailable_view},
    Channel, Error, Params, Reply, Request,
};
use crate::{
    config::{Account, MediaKind},
    runtime::Runtime,
};
use base64::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::time::{sleep, timeout, Duration, Instant};

// 1 MiB en base64, múltiplo de tres para no rellenar bloques intermedios.
pub(super) const CHUNK: u32 = 768 * 1024;
pub(super) const MAX_BYTES: u32 = 64 * 1024 * 1024;

/// Cuánto espera el cliente a que termine una descarga. Menos del minuto que
/// aguardan algunos clientes MCP. Al volver a pedirlo se une a la que siga viva.
fn download_limit() -> Duration {
    #[cfg(debug_assertions)]
    if std::env::var_os("WRUSP_TEST_URL").is_some() {
        return Duration::from_secs(8);
    }
    Duration::from_secs(50)
}

#[derive(Serialize, Deserialize)]
pub(super) struct Attachment {
    id: String,
    kind: MediaKind,
    mime_type: String,
    filename: Option<String>,
    size: Option<u64>,
    duration: Option<u64>,
    voice_note: bool,
    available: bool,
    downloadable: bool,
    preview_available: bool,
}

fn valid_mime(mime: &str) -> bool {
    mime.len() <= 150
        && mime
            .split_once('/')
            .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty() && !b.contains('/'))
        && mime
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/+.-_".contains(&b))
}

pub(super) fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 1024 && !id.chars().any(char::is_control)
}

impl Attachment {
    pub(super) fn validate(&self, account: &Account) -> Result<(), Error> {
        if !account.ai_media.contains(&self.kind) {
            return Err(denied());
        }
        if !valid_id(&self.id)
            || !valid_mime(&self.mime_type)
            || self.filename.as_ref().is_some_and(|s| s.len() > 2048)
        {
            return Err(unavailable_view());
        }
        Ok(())
    }
}

pub(super) fn denied() -> Error {
    Error::new(
        "access_denied",
        "Revisa los permisos de adjuntos de esta cuenta en Ajustes → Integración con IA.",
    )
}

pub(super) async fn read_part(
    view: &tauri::Webview<Runtime>,
    script: &str,
    origin: &str,
    p: &Params,
) -> Result<String, Error> {
    let key = json!(format!("__wrusp_{}", uuid::Uuid::new_v4().simple()));
    let origin = json!(origin);
    let start = format!(
        "{}({script},{key},{origin},{},{CHUNK},{MAX_BYTES},{})",
        include_str!("media.js"),
        p.byte_offset,
        p.preview
    );
    let poll = format!("location.origin === {origin} && window === top && window[{key}]?.()");
    let mut downloading = false;
    let result = timeout(Duration::from_secs(6), async {
        let mut raw = evaluate(view, start).await?;
        while let Some(state) = Some(&raw)
            .filter(|raw| raw.len() < 64)
            .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
            .filter(|v| v["pending"] == true)
        {
            downloading = state["downloading"] == true;
            // Una descarga va por la red. No preguntar al hilo de la interfaz
            // con la misma prisa que por un blob que ya está en memoria.
            sleep(Duration::from_millis(if downloading { 100 } else { 8 })).await;
            raw = evaluate(view, poll.clone()).await?;
        }
        Ok(raw)
    })
    .await;
    match result {
        Ok(raw) => raw,
        Err(_) if downloading => Ok(r#"{"downloading":true}"#.into()),
        Err(_) => Err(Error::new(
            "timeout",
            "El adjunto tardó demasiado en responder.",
        )),
    }
}

#[derive(Serialize, Deserialize)]
struct Part {
    id: String,
    chat_id: String,
    kind: MediaKind,
    mime_type: String,
    size: u32,
    preview: bool,
    offset: u32,
    data: String,
}

pub(super) fn decode_part(parsed: Value, p: &Params, account: &Account) -> Reply {
    if parsed["downloading"] == true && account.ai_download && !p.preview {
        return Ok(json!({"downloading":true}));
    }
    let part: Part = serde_json::from_value(parsed).map_err(|_| unavailable_view())?;
    if !account.ai_media.contains(&part.kind) {
        return Err(denied());
    }
    if Some(&part.id) != p.id.as_ref()
        || !valid_id(&part.id)
        || !valid_id(&part.chat_id)
        || part.preview != p.preview
        || !valid_mime(&part.mime_type)
        || part.offset != p.byte_offset
        || part.size <= part.offset
        || part.size > MAX_BYTES
        || (part.preview
            && (!matches!(part.kind, MediaKind::Image | MediaKind::Video)
                || !matches!(part.mime_type.as_str(), "image/jpeg" | "image/png")
                || part.size > CHUNK))
    {
        return Err(unavailable_view());
    }
    let count = (part.size - part.offset).min(CHUNK) as usize;
    if part.data.len() != count.div_ceil(3) * 4
        || BASE64_STANDARD
            .decode(&part.data)
            .map_err(|_| unavailable_view())?
            .len()
            != count
    {
        return Err(unavailable_view());
    }
    let mut reply = serde_json::to_value(part).map_err(|_| unavailable_view())?;
    reply["account_id"] = json!(account.id);
    Ok(reply)
}

pub(super) struct Media {
    pub metadata: Value,
    pub data: String,
}

// Un único resultado para el cliente. No entregar ficheros a medias si cambia
// la selección, desaparece el mensaje o se interrumpe la conexión local.
pub(super) async fn retrieve(channel: Channel, mut request: Request) -> Result<Media, Error> {
    let mut data = String::new();
    let mut metadata = Value::Null;
    let started = Instant::now();
    loop {
        let mut part = ipc::ask(channel, &request).await?;
        if part["downloading"] == true {
            if started.elapsed() > download_limit() {
                return Err(Error::new(
                    "download_pending",
                    "El archivo sigue descargándose. Vuelve a pedirlo dentro de un momento.",
                ));
            }
            sleep(Duration::from_millis(200)).await;
            continue;
        }
        let piece = part["data"].take();
        let size = part["size"]
            .as_u64()
            .filter(|n| (1..=MAX_BYTES as u64).contains(n))
            .ok_or_else(unavailable_view)? as u32;
        let offset = request.params.byte_offset;
        if part["offset"].take() != offset || offset >= size {
            return Err(unavailable_view());
        }
        let piece = piece.as_str().ok_or_else(unavailable_view)?;
        if piece.len() != (size - offset).min(CHUNK).div_ceil(3) as usize * 4 {
            return Err(unavailable_view());
        }
        part.as_object_mut()
            .ok_or_else(unavailable_view)?
            .retain(|k, _| k != "data" && k != "offset");
        if offset == 0 {
            request.params.account = part["account_id"].as_str().map(str::to_owned);
            request.params.chat = part["chat_id"].as_str().map(str::to_owned);
            metadata = part;
        } else if metadata != part {
            return Err(unavailable_view());
        }
        data.push_str(piece);
        request.params.byte_offset += CHUNK;
        if request.params.byte_offset >= size {
            return Ok(Media { metadata, data });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_in_progress_needs_its_own_permission() {
        let mut account = Account::new("a", "Work");
        account.ai_media.insert(MediaKind::Image);
        let mut p = Params::default();
        let page = || json!({"downloading":true,"data":"x"});
        assert!(decode_part(page(), &p, &account).is_err());
        account.ai_download = true;
        let reply = decode_part(page(), &p, &account).unwrap();
        assert_eq!(reply, json!({"downloading":true}));
        p.preview = true;
        assert!(decode_part(page(), &p, &account).is_err());
    }
}
