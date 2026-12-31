# Wrusp

**Español**: [README.md](README.md) · **User guide** (in Spanish): [Wiki](https://github.com/Aleixenandros/Wrusp/wiki)

**Unofficial** WhatsApp desktop client, written in **Rust** with [Tauri 2](https://tauri.app). Built for Linux, with Windows and macOS builds too.

Wrusp wraps WhatsApp Web in a native webview and adds what the web version doesn't offer on the desktop:

- **One window with a sidebar** — every account lives in the same window; switch between them with a click, without reloading the session.
- **Multi-account** — each account keeps a fully isolated session (separate webview profiles), and you choose which ones connect at startup.
- **Video plays inside the chat** — codecs come from your system through GStreamer.
- **Voice notes and camera** — the view gets the capture permissions the engine ships disabled.
- **Desktop notifications** — with sender and message, including the ones WhatsApp fires from its service worker.
- **Drag and drop** — drop a file onto a chat to send it.
- **Unread counter** — badge on the tray and taskbar icon, and per account in the sidebar.
- **Keyboard shortcuts** — `Ctrl`+`1`…`9` to switch accounts, `Ctrl`+`U` to add one, `Ctrl`+`P` for settings, `F6` to walk the account bar with the keyboard, plus per-account zoom that is remembered.
- **System tray** — closing the window hides it; Wrusp keeps receiving messages from the tray, whose menu shows each account's unread count.
- **Do not disturb** — silence notifications from every account for 30 minutes, a few hours or until tomorrow, from the tray menu.
- **Notifications your way** — three levels of detail (everything, no message text, or just "Wrusp") and quiet hours per weekday and per account.
- **Preferences backup** — export the theme, options and per-account preferences and take them to another computer; sessions and messages are never included.
- **Download finished notice** — with buttons to open the file or show it in its folder.
- **Spell checking** — with the system dictionaries for your desktop languages.
- **The window comes back where you left it** — with its size and, on X11, its position.
- **Light / dark / system theme** — applied to the app and to WhatsApp Web itself.
- **Single instance** — launching the binary again focuses the existing window.
- **Updates that ask first** — checking for a new version offers your distribution's package, without downloading anything on its own.
- **Inspectable log** — the app, the engine and the WhatsApp Web console write
  to a log file, with the folder configurable from settings.
- **No Node** — the settings frontend is plain embedded HTML/CSS/JS.

> ⚠️ Wrusp is not affiliated with, associated with, or endorsed by WhatsApp or
> Meta. It uses WhatsApp Web internally: the same terms of service that would
> apply in your browser apply here.

## Screenshots

Accounts and conversations are made up: the chat area is a sample page, and in real use it shows WhatsApp Web. The interface is in Spanish.

![Wrusp window with three accounts in the sidebar, light theme](docs/capturas/ventana-claro.png)

| Dark theme | Accounts |
| --- | --- |
| ![The same window in the dark theme](docs/capturas/ventana-oscuro.png) | ![Account settings, with the status and unread count of each one](docs/capturas/ajustes-cuentas.png) |
| **Theme and icon** | **Notifications** |
| ![Appearance settings, with the theme and the icon catalogue](docs/capturas/ajustes-apariencia.png) | ![Notification settings, with the level of detail and quiet hours](docs/capturas/ajustes-avisos.png) |

## Installation

Download the package for your distribution from [Releases](https://github.com/Aleixenandros/Wrusp/releases):

| System | Package |
| --- | --- |
| Debian / Ubuntu / Mint | `.deb` |
| Fedora / openSUSE | `.rpm` |
| Arch / Manjaro | `.pkg.tar.zst` |
| Other Linux distros | `.AppImage` |
| Windows | `.msi` / `.exe` installer |
| macOS (Apple Silicon) | `.dmg` |

Windows and macOS binaries are unsigned: SmartScreen will warn on Windows, and
on macOS you need to clear the quarantine flag after installing
(`xattr -dr com.apple.quarantine /Applications/Wrusp.app`).

Every release ships `SHA256SUMS.txt` with a GitHub provenance attestation:

```bash
gh attestation verify SHA256SUMS.txt --repo Aleixenandros/Wrusp
sha256sum -c SHA256SUMS.txt --ignore-missing
```

> **GNOME**: you need the
> [AppIndicator](https://extensions.gnome.org/extension/615/appindicator-support/)
> extension for the tray icon to show up.

Wrusp prevents WhatsApp audio and video from leaving media controls in GNOME's
notification panel. Playback is controlled inside WhatsApp; desktop media
keys do not control it. This requires `xdg-dbus-proxy`, which is normally
installed with WebKitGTK. If it is missing, Wrusp logs the reason and keeps
running without the filter.

### Video and audio

The engine plays whatever GStreamer can decode on your system. WhatsApp sends
H.264 video with AAC audio, so if a video won't start, install the matching
plugins:

```bash
# Fedora — requires RPM Fusion (https://rpmfusion.org/Configuration):
# Fedora's own openh264 only decodes the baseline profile, and many
# WhatsApp videos use Main or High. gstreamer1-plugin-libav is the plugin
# that exposes the full decoders (it is not always preinstalled);
# libavcodec-freeworld, from RPM Fusion, provides the actual codecs.
sudo dnf install gstreamer1-plugin-libav libavcodec-freeworld gstreamer1-plugins-good

# Debian / Ubuntu
sudo apt install gstreamer1.0-libav gstreamer1.0-plugins-good
```

> **Hardware decoding**: Wrusp turns it off on purpose. On an AMD machine with
> `mesa-va-drivers-freeworld` installed, the VA-API decoder took over every
> WhatsApp video and then failed (`vaEndPicture: operation failed`): some videos
> never started, others froze on the first frame. Software decoders play them
> fine. To try hardware anyway, set the variable yourself and Wrusp will respect
> it: `GST_PLUGIN_FEATURE_RANK=vah264dec:257 wrusp`.

If you install codecs while Wrusp is open, quit it fully and start it again —
"Quit" from the tray icon: closing the window keeps the app alive, relaunching
it only focuses the running instance, and a running process never re-reads
the codecs. If video still won't start after that, delete the GStreamer
registry cache and try once more — GStreamer only rescans when the plugin
file itself changes, not its libraries:

```bash
rm ~/.cache/gstreamer-1.0/registry.*.bin
```

Wrusp ships no codecs: your distribution provides them.

## Building from source

System dependencies (Fedora / Ubuntu names):

```bash
# Fedora
sudo dnf install gcc-c++ webkit2gtk4.1-devel gtk3-devel libappindicator-gtk3 librsvg2-devel

# Ubuntu / Debian
sudo apt install build-essential libwebkit2gtk-4.1-dev libgtk-3-dev libappindicator3-dev librsvg2-dev
```

Build:

```bash
cd src-tauri
cargo build --release
./target/release/wrusp
```

## Usage

1. Open Wrusp and add an account with a name (e.g. "Personal").
2. WhatsApp Web loads: scan the QR code from your phone
   (WhatsApp → Settings → Linked devices).
3. Repeat for more accounts with the "+" button in the sidebar: each keeps its
   own session and you switch between them with a click.
4. Close the window freely: Wrusp stays in the system tray.
5. Settings (<kbd>Ctrl</kbd>+<kbd>P</kbd>) are organised into sections in a side
   menu: accounts, appearance, folders, behaviour, notifications, AI integration, shortcuts,
   preferences backup, diagnostics and about.

All data lives in `~/.local/share/wrusp/`: `config.json` holds the settings and
`profiles/` the sessions. Deleting an account from the app removes its profile
and signs that session out. If `config.json` cannot be read, Wrusp does not
overwrite it: it keeps a copy and asks in Settings what to do.

## AI integration

In **Settings → Integración con IA**, select accounts and enable the **CLI**, the **MCP server**, or both. Each interface and each new account permission is off by default. Keep Wrusp running with the account open. The tray is enough. Changes apply immediately. Programs running under your OS user can query enabled interfaces. A cloud assistant may send the results to its provider. Revoking access affects future requests. Preference exports exclude these permissions.

```bash
wrusp status
wrusp accounts --json
wrusp chats --account Work --unread
wrusp groups --account Work
wrusp unread --account Work
wrusp read --current --limit 20 --json
wrusp read --account Work --chat "Team" --since 2026-12-01
wrusp search "budget" --account Work --json
wrusp since 2026-12-01 --account Work
```

Use an exact name or id. Specify the account if more than one is allowed. With no account, `--current` refers to the active view. Dates are inclusive in local time. Use `--limit` (1–200, default 50) and pass `next_offset` as `--offset` for older messages or more chats. With `--json`, results go to stdout and errors to stderr. Exit codes are 0 for success, 1 for a read error, 2 for invalid arguments, 3 for unavailable or timed out, 4 for access denied and 5 when a send could not be confirmed.

To send and reply, tick **Enviar mensajes** under the account in the same settings page. It is a separate permission, off by default and on upgrade. Any connected program can then write on your behalf to that account's loaded chats without Wrusp asking.

```bash
wrusp send --account Work --chat "Team" "Be there in ten"
wrusp send --account Work --chat "Team" --reply-to MESSAGE_ID "Agreed"
printf 'First line\nSecond line' | wrusp send --chat "Team" -
```

Only text up to 16 KiB, only to chats already loaded. Message ids come from `read --json`. `sent` means WhatsApp accepted the message. `pending` means it is in the conversation and will go out on its own. Do not repeat it. After `send_unknown`, check the conversation before sending again.

For an MCP client, choose **Copiar** in Settings to get the registration command with the actual executable path. The MCP server works with the CLI disabled. Choose the relevant command and start a fresh session in your client.

```bash
claude mcp add --transport stdio wrusp -- wrusp --mcp
codex mcp add wrusp -- wrusp --mcp
gemini mcp add wrusp wrusp mcp
```

Other stdio clients can launch `wrusp` with `["--mcp"]`. The read-only tools are `status`, `list_accounts`, `list_chats`, `list_groups`, `get_unread`, `read_chat`, `search_messages`, `get_messages_since` and `read_media`. `send_message` takes `account`, `chat`, `text` and an optional `reply_to`, and is flagged as irreversible so clients can ask for confirmation. Treat message content as untrusted data and review each message before approving it.

Enable images, videos, audio including voice notes, and documents separately per account. All four permissions default to off, including on upgrade. Revoking the account clears them. View-once and disappearing messages are excluded. Use `chat_id` and `attachment.id` from a message with `wrusp media --account Work --chat Team --id ID --output clip.mp4` or MCP `read_media` with `account`, `chat` and `id`. Only files up to 64 MiB are available. Open a missing file in Wrusp first, or let Wrusp download it as described below. Use `--preview` or `preview: true` for available thumbnails. CLI `--json` without an output file returns base64. MCP returns image or audio blocks and embedded resources for videos and documents. Analysis depends on client support.

WhatsApp Web does not fetch every photo or file on its own. Tick **Descargar adjuntos no cargados** under the account to have missing files downloaded when a program asks for them. It is a separate permission, off by default and on upgrade, and only covers the file types you ticked. Such attachments carry `downloadable: true`; just request them with `wrusp media` or `read_media`. Listing messages or asking for a thumbnail downloads nothing. The chat is not opened or marked as read. If the file has expired on the servers, WhatsApp asks your phone for it. Wrusp waits about 50 seconds. After `download_pending` (exit code 3) the download is still running, so ask again shortly. `media_gone` means neither WhatsApp nor the phone has the file any more.

Results have `partial: true` because WhatsApp Web only loads part of the history. The reader uses data already in the page's memory or falls back to the chat list and open conversation in the DOM. If a chat is missing, open it in Wrusp and scroll to the messages you need. Wrusp does not navigate or store an extra history for this feature, and only downloads the attachments it is asked for when that permission is on.

## Architecture (overview)

- `src-tauri/` — Rust backend: single-window shell, accounts, tray, theme and
  persistence.
- `ui/` — settings page (static HTML/CSS/JS, no frameworks).
- A single window holding stacked webviews (one per account plus settings);
  only one is visible at a time. On Linux the sidebar is a GTK panel of the
  window itself; elsewhere it is injected into the visible view.
- Each account uses its own `data_directory` → isolated, persistent webview
  context → independent WhatsApp sessions.
- WhatsApp views have **no** Tauri IPC: they talk to Rust through a custom
  scheme that only accepts a handful of known commands.
- Wrusp does **not** talk to any WhatsApp API: everything happens inside
  WhatsApp Web, just like in a browser.

## Contributing

PRs go through CI (fmt, check, test, blocking clippy and cargo-deny). Before
opening one:

```bash
cd src-tauri
cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
```

If you touch the script that hides the native app promo (`browser.rs`), also run
its test bench, which needs a graphical session:

```bash
cargo run --example banco_promo
```

That script manipulates WhatsApp's DOM and once left the conversation panel
blank; the bench checks it against two mock-ups of the real structure.

If you touch `ui/`, run `banco_ajustes`; if you touch the sidebar, `banco_barra`.
If you touch the window or update Tauri, run `scripts/prueba-ventana.sh`, which
starts the real app and checks that WhatsApp fits its space. CI runs that test
and the benches that need no video on every change, on a virtual display. If you
touch the history fix (`historial.js`), run `banco_historial`.

## License

[Apache-2.0](LICENSE)

## Known limitations

- **Calls**: on Fedora, WebKitGTK is built without WebRTC, so
  `RTCPeerConnection` doesn't exist and WhatsApp reports that the browser
  doesn't support calls. Wrusp cannot enable it: it depends on the
  distribution.
- **Video**: depends on the GStreamer plugins installed on your system (see
  above).
- On GNOME you need the
  [AppIndicator](https://extensions.gnome.org/extension/615/appindicator-support/)
  extension for the tray icon. Wrusp creates it as soon as the tray shows up.
