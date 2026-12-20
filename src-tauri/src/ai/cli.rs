//! Con argumentos de consulta el proceso termina aquí, sin arrancar GTK.
use super::{ipc, mcp, Action, Channel, Error, Params, Request};
use clap::{Args, Parser, Subcommand};
use serde_json::{json, Value};
use std::io::{self, Write};

#[derive(Parser)]
#[command(
    name = "wrusp",
    version,
    about = "Sin argumentos abre Wrusp. Consultas de solo lectura sobre WhatsApp Web.\nActiva cada interfaz y elige las cuentas en Ajustes → Integración con IA."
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
    /// Lee los textos cargados de un chat, del más antiguo al más reciente.
    Read(Messages),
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
            let _ = writeln!(
                output,
                "[{}] {} · {}: {}",
                plain(&m["timestamp"]),
                plain(&m["chat"]),
                plain(&m["sender"]),
                plain(&m["text"])
            );
        }
    } else {
        return format!(
            "Wrusp {} · {} cuentas autorizadas · solo lectura",
            plain(&data["version"]),
            data["authorized_accounts"]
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

fn fail(err: Error, json_output: bool) -> ! {
    let code = match err.code.as_str() {
        "invalid_arguments" => 2,
        "unavailable" | "timeout" => 3,
        "access_denied" => 4,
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
    let cli = Cli::try_parse().unwrap_or_else(|e| {
        if e.use_stderr() && std::env::args_os().any(|a| a == "--json") {
            fail(Error::invalid(&e.to_string()), true)
        }
        e.exit()
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|_| fail(Error::unavailable(), cli.json));
    if let Some(request) = cli.command.request() {
        let reply = runtime
            .block_on(ipc::ask(Channel::Cli, &request))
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
        assert!(!plain(&json!("\u{1b}[1m\n")).contains('\u{1b}'));
    }
}
