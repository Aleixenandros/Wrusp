//! Una petición por conexión, con longitud acotada y plazo tanto al leer
//! como al escribir. Cada interfaz tiene su propio canal, solo al activarla.
//! La petición no decide de qué interfaz procede.
use super::{reader, send, Action, Channel, Error, Reply, Request};
use crate::runtime::AppHandle;
use serde::{de::DeserializeOwned, Serialize};
use std::{io, path::PathBuf, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    task::JoinSet,
    time::timeout,
};

// Cabe un mensaje de tamaño máximo aunque JSON escape todos sus caracteres.
const MAX_REQUEST: usize = 64 * 1024;
const MAX_REPLY: usize = 4 * 1024 * 1024;
const DEADLINE: Duration = Duration::from_secs(8);

// Algunos clientes MCP, entre ellos Codex, solo heredan un subconjunto del
// entorno. Recuperar la ruta de sesión de Linux si falta XDG_RUNTIME_DIR.
// El propietario y el modo del directorio y del socket siguen comprobándose.
#[cfg(target_os = "linux")]
fn runtime_dir(explicit: Option<PathBuf>, standard: PathBuf) -> Option<PathBuf> {
    explicit.or_else(|| {
        use std::os::unix::fs::MetadataExt;
        let meta = standard.symlink_metadata().ok()?;
        // SAFETY: geteuid solo consulta la identidad efectiva.
        let uid = unsafe { libc::geteuid() };
        (meta.is_dir() && meta.uid() == uid && meta.mode() & 0o077 == 0).then_some(standard)
    })
}

fn path(channel: Channel) -> io::Result<PathBuf> {
    let runtime = dirs::runtime_dir();
    #[cfg(target_os = "linux")]
    let runtime = {
        // SAFETY: geteuid solo consulta la identidad efectiva.
        let uid = unsafe { libc::geteuid() };
        runtime_dir(runtime, PathBuf::from(format!("/run/user/{uid}")))
    };
    let base = runtime
        .or_else(dirs::data_local_dir)
        .filter(|p| p.is_absolute())
        .ok_or(io::ErrorKind::NotFound)?;
    #[cfg(debug_assertions)]
    let base = if std::env::var_os("WRUSP_TEST_URL").is_some() {
        dirs::data_local_dir().ok_or(io::ErrorKind::NotFound)?
    } else {
        base
    };
    Ok(base.join("wrusp-ai").join(channel.name()))
}

pub(super) struct Endpoint {
    task: tauri::async_runtime::JoinHandle<()>,
    path: PathBuf,
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        self.task.abort();
        let _ = std::fs::remove_file(&self.path);
    }
}

async fn write(
    stream: &mut (impl AsyncWrite + Unpin),
    value: &impl Serialize,
    max: usize,
) -> io::Result<()> {
    let bytes = serde_json::to_vec(value)?;
    if bytes.len() > max {
        return Err(io::ErrorKind::InvalidData.into());
    }
    stream.write_u32(bytes.len() as u32).await?;
    stream.write_all(&bytes).await?;
    stream.flush().await
}

async fn receive<T: DeserializeOwned>(
    stream: &mut (impl AsyncRead + Unpin),
    max: usize,
) -> io::Result<T> {
    let len = stream.read_u32().await? as usize;
    if len == 0 || len > max {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = vec![0; len];
    stream.read_exact(&mut bytes).await?;
    Ok(serde_json::from_slice(&bytes)?)
}

pub(super) async fn ask(channel: Channel, request: &Request) -> Reply {
    request.validate()?;
    // Entregada una orden de envío, perder la respuesta no significa que no
    // se haya cumplido.
    let mut delivered = false;
    let result: Result<io::Result<Reply>, _> = timeout(DEADLINE, async {
        let mut stream = local::connect(channel).await?;
        write(&mut stream, request, MAX_REQUEST).await?;
        delivered = true;
        receive(&mut stream, MAX_REPLY).await
    })
    .await;
    match result {
        Ok(Ok(reply)) => reply,
        _ if delivered && request.action == Action::SendMessage => Err(send::unknown()),
        Ok(Err(_)) => Err(Error::unavailable()),
        Err(_) => Err(Error::new("timeout", "Wrusp no respondió a tiempo.")),
    }
}

pub(super) fn listen(app: &AppHandle, channel: Channel) -> io::Result<Endpoint> {
    let path = path(channel)?;
    let handle = tauri::async_runtime::handle();
    let _runtime = handle.inner().enter();
    let mut listener = local::Listener::bind(channel)?;
    let app = app.clone();
    let task = tauri::async_runtime::spawn(async move {
        // Al revocar el permiso se destruye también el conjunto de consultas.
        let mut jobs = JoinSet::new();
        loop {
            while jobs.try_join_next().is_some() {}
            if jobs.len() >= 8 {
                jobs.join_next().await;
                continue;
            }
            let Ok(mut stream) = listener.accept().await else {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            };
            let app = app.clone();
            #[cfg(windows)]
            let token = listener.token;
            jobs.spawn(async move {
                let _ = timeout(DEADLINE, async {
                    #[cfg(windows)]
                    if stream.read_u128().await? != token {
                        return Err(io::ErrorKind::PermissionDenied.into());
                    }
                    let request: Request = receive(&mut stream, MAX_REQUEST).await?;
                    let reply = reader::execute(&app, channel, request).await;
                    write(&mut stream, &reply, MAX_REPLY).await
                })
                .await;
            });
        }
    });
    Ok(Endpoint { task, path })
}

#[cfg(unix)]
mod local {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt},
        path::Path,
    };
    use tokio::net::{UnixListener, UnixStream};

    fn check_owner(meta: &fs::Metadata) -> io::Result<()> {
        // SAFETY: geteuid no recibe punteros ni modifica el proceso.
        if meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o077 != 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }

    fn private_path(channel: Channel, create: bool) -> io::Result<PathBuf> {
        let path = path(channel)?;
        let dir = path.parent().unwrap();
        if create {
            fs::DirBuilder::new()
                .mode(0o700)
                .recursive(true)
                .create(dir)?;
        }
        let meta = dir.symlink_metadata()?;
        if !meta.is_dir() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        check_owner(&meta)?;
        Ok(path)
    }

    fn check_socket(path: &Path) -> io::Result<()> {
        let meta = path.symlink_metadata()?;
        if !meta.file_type().is_socket() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        check_owner(&meta)
    }

    pub(super) async fn connect(channel: Channel) -> io::Result<UnixStream> {
        let path = private_path(channel, false)?;
        check_socket(&path)?;
        UnixStream::connect(path).await
    }

    pub(super) struct Listener(UnixListener);

    impl Listener {
        pub(super) fn bind(channel: Channel) -> io::Result<Self> {
            let path = private_path(channel, true)?;
            // La instancia única ya está adquirida. Puede quedar el socket
            // de una ejecución anterior interrumpida. Nunca quitar un fichero
            // ordinario ni seguir enlaces.
            if path.symlink_metadata().is_ok() {
                check_socket(&path)?;
                fs::remove_file(&path)?;
            }
            let listener = UnixListener::bind(&path)?;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
            Ok(Self(listener))
        }

        pub(super) async fn accept(&mut self) -> io::Result<UnixStream> {
            let (stream, _) = self.0.accept().await?;
            // SAFETY: geteuid solo consulta la identidad efectiva.
            if stream.peer_cred()?.uid() != unsafe { libc::geteuid() } {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            Ok(stream)
        }
    }
}

#[cfg(windows)]
mod local {
    use super::*;
    use tokio::net::windows::named_pipe::{
        ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
    };
    use uuid::Uuid;

    // Las tuberías de Windows se pueden enumerar. Además del nombre aleatorio
    // se exige un secreto de sesión guardado en el perfil local del usuario.
    pub(super) struct Listener {
        server: NamedPipeServer,
        name: String,
        pub(super) token: u128,
    }

    fn pipe(id: Uuid) -> String {
        format!(r"\\.\pipe\wrusp-{id}")
    }

    impl Listener {
        pub(super) fn bind(channel: Channel) -> io::Result<Self> {
            let path = path(channel)?;
            std::fs::create_dir_all(path.parent().unwrap())?;
            let id = Uuid::new_v4();
            let token = Uuid::new_v4();
            let name = pipe(id);
            let server = ServerOptions::new()
                .first_pipe_instance(true)
                .reject_remote_clients(true)
                .create(&name)?;
            std::fs::write(path, format!("{id} {token}"))?;
            Ok(Self {
                server,
                name,
                token: token.as_u128(),
            })
        }

        pub(super) async fn accept(&mut self) -> io::Result<NamedPipeServer> {
            self.server.connect().await?;
            let next = ServerOptions::new()
                .reject_remote_clients(true)
                .create(&self.name)?;
            Ok(std::mem::replace(&mut self.server, next))
        }
    }

    pub(super) async fn connect(channel: Channel) -> io::Result<NamedPipeClient> {
        let data = std::fs::read_to_string(path(channel)?)?;
        let (id, token) = data.split_once(' ').ok_or(io::ErrorKind::InvalidData)?;
        let id = Uuid::parse_str(id).map_err(|_| io::ErrorKind::InvalidData)?;
        let token = Uuid::parse_str(token).map_err(|_| io::ErrorKind::InvalidData)?;
        let mut stream = loop {
            match ClientOptions::new().open(pipe(id)) {
                Err(e) if e.raw_os_error() == Some(231) => {
                    tokio::time::sleep(Duration::from_millis(25)).await
                }
                r => break r?,
            }
        };
        stream.write_u128(token.as_u128()).await?;
        Ok(stream)
    }
}

/// En release el ejecutable es gráfico. Para la CLI interactiva, adjuntarse
/// a la consola del padre. MCP conserva siempre los pipes heredados.
#[cfg(windows)]
pub(super) fn attach_console() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(pid: u32) -> i32;
        fn GetStdHandle(which: u32) -> *mut std::ffi::c_void;
    }
    // SAFETY: ambos reciben únicamente los identificadores de Win32.
    unsafe {
        if GetStdHandle(-11i32 as u32).is_null() {
            AttachConsole(u32::MAX);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")]
    #[test]
    fn minimal_environment_only_uses_a_private_owned_directory() {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let root = std::env::temp_dir().join(format!("wrusp-runtime-{}", uuid::Uuid::new_v4()));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        let custom = root.join("custom");
        assert_eq!(
            runtime_dir(Some(custom.clone()), root.clone()),
            Some(custom)
        );
        assert_eq!(runtime_dir(None, root.clone()), Some(root.clone()));
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(runtime_dir(None, root.clone()).is_none());
        std::fs::remove_dir(&root).unwrap();
        assert!(runtime_dir(None, root).is_none());
    }

    #[tokio::test]
    async fn rejects_oversized_or_truncated_frames() {
        for data in [vec![0, 0, 0, 0], vec![255; 4], vec![0, 0, 0, 20, 1]] {
            assert!(receive::<Request>(&mut data.as_slice(), MAX_REQUEST)
                .await
                .is_err());
        }
    }
}
