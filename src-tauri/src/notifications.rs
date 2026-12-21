//! Entrega de notificaciones nativas al escritorio.
//!
//! En Linux no basta con conservar el identificador devuelto por `Notify`.
//! GNOME asocia la fuente de notificaciones al nombre único del emisor D-Bus y
//! la elimina cuando ese emisor desaparece. Por eso todas las llamadas pasan
//! por un único worker: su conexión vive hasta que termina Wrusp.

#[cfg(target_os = "linux")]
mod platform {
    use futures_lite::StreamExt;
    use std::{collections::HashMap, path::PathBuf, sync::OnceLock};
    use tokio::sync::mpsc;
    use zbus::{Connection, Variant};

    const APP_NAME: &str = "Wrusp";
    const APP_ICON: &str = "wrusp";
    // La especificación pide el nombre del fichero sin el sufijo `.desktop`.
    const DESKTOP_ENTRY: &str = "Wrusp";
    const NOTIFICATIONS_BUS: &str = "org.freedesktop.Notifications";
    const NOTIFICATIONS_PATH: &str = "/org/freedesktop/Notifications";

    type ClickCallback = Box<dyn Fn(String) + Send + Sync + 'static>;
    static CLICK_CALLBACK: OnceLock<ClickCallback> = OnceLock::new();
    // Cómo se abre un fichero o una carpeta: lo da `main` (el abridor de
    // `config`, sin las variables del motor). Este módulo no depende de él
    // porque `banco_notificaciones` lo compila suelto.
    type OpenCallback = Box<dyn Fn(&std::path::Path) + Send + Sync + 'static>;
    static OPEN_CALLBACK: OnceLock<OpenCallback> = OnceLock::new();

    #[allow(dead_code)] // lo usa la app; `banco_notificaciones`, no
    pub(super) fn on_open(callback: impl Fn(&std::path::Path) + Send + Sync + 'static) {
        let _ = OPEN_CALLBACK.set(Box::new(callback));
    }

    fn abrir(ruta: &std::path::Path) {
        if let Some(abrir) = OPEN_CALLBACK.get() {
            abrir(ruta);
        }
    }

    /// A qué lleva pulsar un aviso: a la cuenta del mensaje o al fichero que
    /// se acaba de descargar (PROD-12).
    #[derive(Debug)]
    #[allow(dead_code)] // `banco_notificaciones` solo manda mensajes
    enum Destino {
        Cuenta(String),
        Fichero(PathBuf),
    }

    #[allow(dead_code)]
    pub(super) fn on_click(callback: impl Fn(String) + Send + Sync + 'static) {
        let _ = CLICK_CALLBACK.set(Box::new(callback));
    }

    #[derive(Debug)]
    struct DesktopNotification {
        destino: Destino,
        title: String,
        body: String,
    }

    type Worker = mpsc::UnboundedSender<DesktopNotification>;
    static WORKER: OnceLock<Worker> = OnceLock::new();

    pub(super) fn show(account_id: String, title: String, body: String) {
        enviar(DesktopNotification {
            destino: Destino::Cuenta(account_id),
            title,
            body,
        });
    }

    /// Aviso de descarga terminada, con «Abrir» y «Mostrar en la carpeta».
    #[allow(dead_code)]
    pub(super) fn show_download(ruta: PathBuf) {
        let nombre = ruta
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        enviar(DesktopNotification {
            destino: Destino::Fichero(ruta),
            title: "Descarga terminada".into(),
            body: nombre,
        });
    }

    fn enviar(notification: DesktopNotification) {
        let worker = WORKER.get_or_init(|| {
            let (sender, receiver) = mpsc::unbounded_channel();
            tauri::async_runtime::spawn(run_worker(receiver));
            sender
        });
        if worker.send(notification).is_err() {
            eprintln!("wrusp: no se pudo entregar la notificación al worker");
        }
    }

    async fn run_worker(mut receiver: mpsc::UnboundedReceiver<DesktopNotification>) {
        while let Some(first) = receiver.recv().await {
            if let Err(err) = session(first, &mut receiver).await {
                eprintln!("wrusp: error del servicio de notificaciones ({err})");
            }
        }
    }

    // Suscribirse antes del primer Notify. La misma tarea registra cada id
    // antes de atender sus señales y descarta los destinos al perder el bus.
    async fn session(
        first: DesktopNotification,
        receiver: &mut mpsc::UnboundedReceiver<DesktopNotification>,
    ) -> zbus::Result<()> {
        let conn = crate::mpris::conexion_sesion().await?;
        let proxy = zbus::Proxy::new(
            &conn,
            NOTIFICATIONS_BUS,
            NOTIFICATIONS_PATH,
            NOTIFICATIONS_BUS,
        )
        .await?;
        let mut signals = proxy.receive_all_signals().await?;
        let mut targets = HashMap::new();
        let mut pending = Some(first);
        loop {
            if let Some(notification) = pending.take() {
                let id = send_notification(&conn, &notification).await?;
                eprintln!("wrusp: notificación enviada al escritorio (id {id})");
                targets.insert(id, notification.destino);
            }
            tokio::select! {
                item = receiver.recv() => {
                    let Some(item) = item else { return Ok(()) };
                    pending = Some(item);
                }
                signal = signals.next() => {
                    let Some(msg) = signal else { return Ok(()) };
                    handle_signal(&conn, &mut targets, msg);
                }
            }
        }
    }

    fn handle_signal(conn: &Connection, targets: &mut HashMap<u32, Destino>, msg: zbus::Message) {
        match msg.header().member().map(|m| m.as_str()) {
            Some("ActionInvoked") => {
                let Ok((id, action)) = msg.body().deserialize::<(u32, String)>() else {
                    return;
                };
                match targets.remove(&id) {
                    Some(Destino::Cuenta(cuenta)) => {
                        if let Some(cb) = CLICK_CALLBACK.get() {
                            cb(cuenta);
                        }
                    }
                    Some(Destino::Fichero(ruta)) if action == "carpeta" => {
                        let conn = conn.clone();
                        tauri::async_runtime::spawn(async move {
                            mostrar_en_carpeta(&conn, &ruta).await;
                        });
                    }
                    Some(Destino::Fichero(ruta)) => abrir(&ruta),
                    None => {}
                }
            }
            Some("NotificationClosed") => {
                if let Ok((id, _)) = msg.body().deserialize::<(u32, u32)>() {
                    targets.remove(&id);
                }
            }
            _ => {}
        }
    }

    /// Enseña el fichero seleccionado en el gestor de ficheros
    /// (`org.freedesktop.FileManager1`, que implementan Nautilus, Nemo,
    /// Dolphin…). Se ejecuta fuera del hilo de GTK. Si no hay
    /// quien lo atienda, se abre la carpeta.
    async fn mostrar_en_carpeta(conn: &Connection, ruta: &std::path::Path) {
        let uri = format!("file://{}", ruta.display());
        let mostrado = conn
            .call_method(
                Some("org.freedesktop.FileManager1"),
                "/org/freedesktop/FileManager1",
                Some("org.freedesktop.FileManager1"),
                "ShowItems",
                &(vec![uri.as_str()], ""),
            )
            .await;
        if mostrado.is_err() {
            if let Some(carpeta) = ruta.parent() {
                abrir(carpeta);
            }
        }
    }

    async fn send_notification(
        connection: &Connection,
        notification: &DesktopNotification,
    ) -> zbus::Result<u32> {
        let (hints, actions) = match notification.destino {
            Destino::Cuenta(_) => (
                HashMap::from([
                    ("desktop-entry", Variant::Str(DESKTOP_ENTRY.into())),
                    ("category", Variant::Str("im.received".into())),
                    ("sound-name", Variant::Str("message-new-instant".into())),
                ]),
                vec!["default", "Abrir"],
            ),
            Destino::Fichero(_) => (
                HashMap::from([
                    ("desktop-entry", Variant::Str(DESKTOP_ENTRY.into())),
                    ("category", Variant::Str("transfer.complete".into())),
                ]),
                vec!["default", "Abrir", "carpeta", "Mostrar en la carpeta"],
            ),
        };
        let reply = connection
            .call_method(
                Some(NOTIFICATIONS_BUS),
                NOTIFICATIONS_PATH,
                Some(NOTIFICATIONS_BUS),
                "Notify",
                &(
                    APP_NAME,
                    0_u32,
                    APP_ICON,
                    notification.title.as_str(),
                    notification.body.as_str(),
                    actions,
                    hints,
                    -1_i32,
                ),
            )
            .await?;
        reply.body().deserialize()
    }
}

#[cfg(not(target_os = "linux"))]
mod platform {
    pub(super) fn on_click(_callback: impl Fn(String) + Send + Sync + 'static) {}
    pub(super) fn show(_account_id: String, _title: String, _body: String) {}
    pub(super) fn show_download(_ruta: std::path::PathBuf) {}
    pub(super) fn on_open(_callback: impl Fn(&std::path::Path) + Send + Sync + 'static) {}
}

#[allow(dead_code)]
pub fn on_notification_click(callback: impl Fn(String) + Send + Sync + 'static) {
    platform::on_click(callback);
}

/// Encola un aviso sin bloquear el hilo principal de la aplicación.
pub fn show(account_id: String, title: String, body: String) {
    platform::show(account_id, title, body);
}

/// Avisa de que una descarga ha terminado, con acciones para abrirla.
#[allow(dead_code)]
pub fn show_download(ruta: std::path::PathBuf) {
    platform::show_download(ruta);
}

/// Cómo abrir el fichero de un aviso de descarga (o su carpeta).
#[allow(dead_code)]
pub fn on_open_path(callback: impl Fn(&std::path::Path) + Send + Sync + 'static) {
    platform::on_open(callback);
}
