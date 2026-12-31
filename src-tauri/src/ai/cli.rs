//! Con argumentos de consulta el proceso termina aquí, sin arrancar GTK.
use super::{ipc, mcp, media, send, Action, Channel, Error, Params, Reply, Request};
use clap::{Args, Parser, Subcommand};
use serde_json::{json, Value};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(
    name = "wrusp",
    version,
    about = "Sin argumentos abre Wrusp. Consulta y contesta mensajes de WhatsApp Web.\nActiva cada interfaz y elige las cuentas en Ajustes → Integración con IA."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
    /// Devuelve JSON en lugar de texto.
    #[arg(long, global = true)]
    json: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Comprueba la conexión con la aplicación.
    Status,
    /// Cuentas autorizadas, estado y contadores de no leídos.
    Accounts,
    /// Conversaciones disponibles en la cuenta.
    Chats(List),
    /// Grupos disponibles en la cuenta.
    Groups(List),
    /// Conversaciones con mensajes pendientes.
    Unread(Page),
    /// Lee textos y adjuntos permitidos de un chat, del más antiguo al más reciente.
    Read(Messages),
    /// Obtiene un adjunto. Usa --output para guardarlo o --json para recibirlo en base64.
    ///
    /// Si no está cargado y la cuenta tiene el permiso «Descargar adjuntos no cargados», lo descarga antes.
    Media {
        /// Id o nombre exacto de la cuenta.
        #[arg(long)]
        account: Option<String>,
        /// Id o nombre exacto del chat.
        #[arg(long)]
        chat: String,
        /// Id del adjunto que aparece en read, search o since.
        #[arg(long)]
        id: String,
        /// Pide la miniatura de una imagen o vídeo en lugar del archivo completo.
        #[arg(long)]
        preview: bool,
        /// Guarda en un fichero nuevo. Con --json devuelve solo metadatos y ruta.
        #[arg(long, short, required_unless_present = "json")]
        output: Option<PathBuf>,
    },
    /// Busca una frase literal en los textos cargados de la cuenta o del chat indicado.
    Search {
        query: String,
        #[command(flatten)]
        filters: Messages,
    },
    /// Mensajes cargados a partir de una fecha, en uno o todos los chats de la cuenta.
    Since {
        /// Fecha local inclusiva en formato AAAA-MM-DD.
        date: String,
        #[arg(long, conflicts_with = "current")]
        chat: Option<String>,
        #[arg(long)]
        current: bool,
        #[command(flatten)]
        page: Page,
    },
    /// Envía un mensaje de texto a un chat cargado. Necesita el permiso «Enviar mensajes» de la cuenta.
    Send {
        /// Texto del mensaje. Con «-» se lee de la entrada estándar.
        text: String,
        /// Id o nombre exacto de la cuenta.
        #[arg(long)]
        account: Option<String>,
        /// Id o nombre exacto del chat.
        #[arg(long)]
        chat: String,
        /// Responde citando el mensaje con este id, que aparece en read --json.
        #[arg(long, value_name = "ID")]
        reply_to: Option<String>,
    },
    /// Servidor MCP por entrada y salida estándar.
    #[command(long_flag = "mcp")]
    Mcp,
}

#[derive(Args)]
struct Page {
    /// Nombre exacto o id de la cuenta. Con varias cuentas indica cuál.
    #[arg(long)]
    account: Option<String>,
    /// Número máximo de resultados (1 a 200, por defecto 50).
    #[arg(long, value_parser = clap::value_parser!(u16).range(1..=200))]
    limit: Option<u16>,
    /// Omite los primeros chats o los mensajes más recientes.
    #[arg(long, default_value_t = 0, value_parser = clap::value_parser!(u32).range(..=100000))]
    offset: u32,
}

impl From<Page> for Params {
    fn from(page: Page) -> Self {
        Self {
            account: page.account,
            limit: page.limit,
            offset: page.offset,
            ..Self::default()
        }
    }
}

#[derive(Args)]
struct List {
    #[command(flatten)]
    page: Page,
    /// Solo chats sin leer.
    #[arg(long)]
    unread: bool,
}

#[derive(Args)]
struct Messages {
    #[command(flatten)]
    page: Page,
    /// Nombre exacto o id del chat.
    #[arg(long, conflicts_with = "current")]
    chat: Option<String>,
    /// Conversación abierta en la cuenta.
    #[arg(long)]
    current: bool,
    /// Fecha local inclusiva en formato AAAA-MM-DD.
    #[arg(long)]
    since: Option<String>,
}

impl From<Messages> for Params {
    fn from(m: Messages) -> Self {
        Self {
            chat: m.chat,
            current: m.current,
            since: m.since,
            ..m.page.into()
        }
    }
}

impl Command {
    fn request(self) -> Option<Request> {
        use Action::*;
        let (action, params) = match self {
            Self::Mcp => return None,
            Self::Status => return Some(Request::status()),
            Self::Accounts => (ListAccounts, Params::default()),
            Self::Chats(list) => (
                ListChats,
                Params {
                    unread: list.unread,
                    ..list.page.into()
                },
            ),
            Self::Groups(list) => (
                ListGroups,
                Params {
                    unread: list.unread,
                    ..list.page.into()
                },
            ),
            Self::Unread(page) => (GetUnread, page.into()),
            Self::Read(filters) => (ReadChat, filters.into()),
            Self::Media {
                account,
                chat,
                id,
                preview,
                ..
            } => (
                ReadMedia,
                Params {
                    account,
                    chat: Some(chat),
                    id: Some(id),
                    preview,
                    ..Params::default()
                },
            ),
            Self::Send {
                text,
                account,
                chat,
                reply_to,
            } => (
                SendMessage,
                Params {
                    account,
                    chat: Some(chat),
                    text: Some(text),
                    reply_to,
                    ..Params::default()
                },
            ),
            Self::Search { query, filters } => (
                SearchMessages,
                Params {
                    query: Some(query),
                    ..filters.into()
                },
            ),
            Self::Since {
                date,
                chat,
                current,
                page,
            } => (
                GetMessagesSince,
                Params {
                    chat,
                    current,
                    since: Some(date),
                    ..page.into()
                },
            ),
        };
        Some(Request::new(action, params))
    }
}

/// No dejar que un nombre o mensaje recibido ejecute secuencias de terminal.
fn plain(value: &Value) -> String {
    value
        .as_str()
        .unwrap_or("")
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
                ' '
            } else {
                c
            }
        })
        .collect()
}

fn render(data: &Value) -> String {
    use std::fmt::Write;
    let mut output = String::new();
    if let Some(accounts) = data["accounts"].as_array() {
        for a in accounts {
            let _ = writeln!(
                output,
                "{}\t{}\t{}\t{} sin leer",
                plain(&a["id"]),
                plain(&a["name"]),
                plain(&a["state"]),
                a["unread"]
            );
        }
    } else if let Some(chats) = data["chats"].as_array() {
        for c in chats {
            let _ = writeln!(
                output,
                "{}\t{}\t{} sin leer",
                plain(&c["id"]),
                plain(&c["name"]),
                c["unread"]
            );
        }
    } else if let Some(messages) = data["messages"].as_array() {
        for m in messages {
            let _ = write!(
                output,
                "[{}] {} · {}: ",
                plain(&m["timestamp"]),
                plain(&m["chat"]),
                plain(&m["sender"])
            );
            if let Some(a) = m.get("attachment") {
                let kind = match a["kind"].as_str() {
                    Some("image") => "Imagen",
                    Some("video") => "Vídeo",
                    Some("audio") if a["voice_note"] == true => "Nota de voz",
                    Some("audio") => "Audio",
                    _ => "Documento",
                };
                let state = if a["available"] == true {
                    "cargado"
                } else if a["downloadable"] == true {
                    "se descarga al pedirlo"
                } else if a["preview_available"] == true {
                    "solo miniatura"
                } else {
                    "sin cargar"
                };
                let _ = write!(output, "[{kind} · {state} · id {}] ", plain(&a["id"]));
                if a["filename"].is_string() {
                    let _ = write!(output, "{} ", plain(&a["filename"]));
                }
            }
            let _ = writeln!(output, "{}", plain(&m["text"]));
        }
    } else if data["path"].is_string() {
        return format!(
            "Guardado en {} ({} bytes)",
            plain(&data["path"]),
            data["size"]
        );
    } else if data["status"].is_string() {
        return format!(
            "{} {}",
            if data["status"] == "sent" {
                "Enviado a"
            } else {
                "Pendiente de salir, no lo repitas. Está en la conversación con"
            },
            plain(&data["chat"])
        );
    } else {
        return format!(
            "Wrusp {} · {} cuentas autorizadas · {}",
            plain(&data["version"]),
            data["authorized_accounts"],
            if data["read_only"] == true {
                "solo lectura"
            } else {
                "lectura y envío"
            }
        );
    }
    if output.is_empty() {
        output.push_str("Sin resultados.\n");
    }
    if data["partial"] == true {
        output.push_str("Consulta parcial. Solo datos cargados en WhatsApp Web.\n");
    }
    if let Some(offset) = data["next_offset"].as_u64() {
        let _ = writeln!(output, "Hay más resultados. Usa --offset {offset}.");
    }
    output.trim_end().into()
}

// La ruta solo la conoce el cliente de terminal. Ni la página ni el servidor
// eligen el destino, aunque un adjunto lleve un nombre con rutas relativas.
fn save(media: media::Media, path: Option<&Path>) -> Reply {
    let mut result = media.metadata;
    if let Some(path) = path {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let error = || {
            Error::new(
                "write_failed",
                "No se pudo guardar el archivo. Usa una ruta nueva con permisos de escritura.",
            )
        };
        let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|_| error())?;
        use base64::prelude::*;
        let mut decoded = base64::read::DecoderReader::new(media.data.as_bytes(), &BASE64_STANDARD);
        let size = io::copy(&mut decoded, &mut file).map_err(|_| error())?;
        if result["size"] != size {
            return Err(error());
        }
        file.persist_noclobber(path).map_err(|_| error())?;
        result["path"] = json!(path.to_string_lossy());
    } else {
        result["data"] = Value::String(media.data);
    }
    Ok(result)
}

fn fail(err: Error, json_output: bool) -> ! {
    let code = match err.code.as_str() {
        "invalid_arguments" => 2,
        "unavailable" | "timeout" | "download_pending" => 3,
        "access_denied" => 4,
        "send_unknown" => 5,
        _ => 1,
    };
    if json_output {
        eprintln!("{}", json!({"error":err}));
    } else {
        eprintln!("wrusp: {}", err.message);
    }
    std::process::exit(code)
}

pub fn run_if_requested() {
    let Some(first) = std::env::args_os().nth(1) else {
        return;
    };
    if first == "--hidden" || first.to_string_lossy().starts_with("-psn_") {
        return;
    }
    #[cfg(windows)]
    super::ipc::attach_console();
    let mut cli = Cli::try_parse().unwrap_or_else(|e| {
        if e.use_stderr() && std::env::args_os().any(|a| a == "--json") {
            fail(Error::invalid(&e.to_string()), true)
        }
        e.exit()
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|_| fail(Error::unavailable(), cli.json));
    let path = match &cli.command {
        Command::Media { output, .. } => output.clone(),
        _ => None,
    };
    if let Command::Send { text, .. } = &mut cli.command {
        if text == "-" {
            text.clear();
            // Un byte de más basta para que la validación lo rechace.
            if io::stdin()
                .take(send::MAX_TEXT as u64 + 1)
                .read_to_string(text)
                .is_err()
            {
                fail(
                    Error::invalid("La entrada no es texto UTF-8 o supera 16 KiB."),
                    cli.json,
                );
            }
        }
    }
    if let Some(request) = cli.command.request() {
        let reply = if request.action == Action::ReadMedia {
            runtime
                .block_on(media::retrieve(Channel::Cli, request))
                .and_then(|item| save(item, path.as_deref()))
        } else if request.action == Action::SendMessage {
            runtime.block_on(send::submit(Channel::Cli, &request))
        } else {
            runtime.block_on(ipc::ask(Channel::Cli, &request))
        }
        .unwrap_or_else(|e| fail(e, cli.json));
        let out = if cli.json {
            reply.to_string()
        } else {
            render(&reply)
        };
        if writeln!(io::stdout().lock(), "{out}").is_err() {
            std::process::exit(1);
        }
    } else {
        runtime
            .block_on(mcp::serve())
            .unwrap_or_else(|e| fail(e, false));
    }
    std::process::exit(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cli_contract() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
        for flag in ["--mcp", "mcp"] {
            assert!(Cli::try_parse_from(["wrusp", flag])
                .unwrap()
                .command
                .request()
                .is_none());
        }
        let cli = Cli::try_parse_from([
            "wrusp",
            "read",
            "--account",
            "A",
            "--chat",
            "Juan García",
            "--limit",
            "17",
            "--json",
        ])
        .unwrap();
        let r = cli.command.request().unwrap();
        assert_eq!(r.params.chat.as_deref(), Some("Juan García"));
        assert_eq!(r.params.limit, Some(17));
        assert!(cli.json);
        assert!(Cli::try_parse_from(["wrusp", "read", "--current", "--chat", "A"]).is_err());
        let send = ["wrusp", "send", "--chat", "1@c.us", "--reply-to", "m"];
        let r = Cli::try_parse_from(send.into_iter().chain(["Vale, voy"]))
            .unwrap()
            .command
            .request()
            .unwrap();
        assert_eq!(r.action, Action::SendMessage);
        assert_eq!(r.params.text.as_deref(), Some("Vale, voy"));
        assert_eq!(r.params.reply_to.as_deref(), Some("m"));
        assert!(r.validate().is_ok());
        // Una opción mal escrita no puede acabar enviándose como texto.
        assert!(Cli::try_parse_from(send.into_iter().chain(["--jsno"])).is_err());
        assert!(Cli::try_parse_from(["wrusp", "send", "hola"]).is_err());
        assert!(!plain(&json!("\u{1b}[1m\n")).contains('\u{1b}'));
    }
}
