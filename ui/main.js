// Wrusp — lógica de la ventana de gestión (sin frameworks).
// Habla con el backend Rust vía window.__TAURI__ (withGlobalTauri).
//
// Cada sección tiene dos mitades: `initX()` engancha sus controles, una vez y
// sin esperar a nadie, y `loadX()` pide sus datos y los pinta. Ninguna espera
// a otra: hasta la 0.4.26 el arranque era una cadena de `await` con las
// cuentas al final, detrás de un diagnóstico que lanza procesos y recorre el
// disco, y un eslabón que fallara dejaba mudas las secciones siguientes.

const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);

// ── Avisos flotantes ────────────────────────────────────
// Confirman que algo salió bien. Un error no se queda solo en un aviso que se
// va a los tres segundos: se escribe además junto al control (ver `estado`).
const TOAST_MS = 2600;

function aviso(texto, tipo = "ok") {
  const zona = $("toasts");
  if (!zona) return;
  const nodo = document.createElement("div");
  nodo.className = `toast ${tipo}`;
  nodo.textContent = texto;
  zona.appendChild(nodo);
  // Dos marcos para que la transición de entrada tenga de dónde salir.
  requestAnimationFrame(() => requestAnimationFrame(() => nodo.classList.add("visible")));
  setTimeout(() => {
    nodo.classList.remove("visible");
    // Se quita al acabar la transición, y también si no la hubo.
    nodo.addEventListener("transitionend", () => nodo.remove(), { once: true });
    setTimeout(() => nodo.remove(), 400);
  }, TOAST_MS);
}

// ── Estado junto al control ─────────────────────────────
/**
 * Escribe en `caja` qué ha pasado con el control de al lado y, si se puede
 * volver a intentar, pone el botón. Sin texto, la caja se esconde.
 *
 * `tipo`: "error" (se anuncia en el acto), "warn", "pending" o "ok".
 */
function estado(caja, texto, tipo = "", accion = null) {
  if (!caja) return;
  caja.replaceChildren();
  caja.hidden = !texto;
  caja.className = `status${tipo ? " " + tipo : ""}`;
  caja.setAttribute("role", tipo === "error" ? "alert" : "status");
  if (!texto) return;
  const frase = document.createElement("span");
  frase.textContent = texto;
  caja.appendChild(frase);
  if (accion) {
    const boton = document.createElement("button");
    boton.type = "button";
    boton.textContent = accion.texto || "Reintentar";
    boton.addEventListener("click", () => ocupado(boton, accion.hacer));
    caja.appendChild(boton);
  }
}

/**
 * Ejecuta `tarea` para `control` sin dejar que se repita mientras dura, y
 * devuelve el foco al control al terminar si se había quedado en ninguna
 * parte. El control no se deshabilita: perdería el foco y el lector de
 * pantalla, el sitio.
 */
async function ocupado(control, tarea) {
  if (!control || control.dataset.ocupado) return undefined;
  control.dataset.ocupado = "1";
  control.setAttribute("aria-busy", "true");
  try {
    return await tarea();
  } finally {
    delete control.dataset.ocupado;
    control.removeAttribute("aria-busy");
    const foco = document.activeElement;
    if (control.isConnected && (!foco || foco === document.body)) control.focus();
  }
}

/** Una sección que falla al engancharse no se lleva por delante a las demás. */
function seguro(nombre, tarea) {
  try {
    tarea();
  } catch (err) {
    console.error(`${nombre}:`, err);
  }
}

/** Bytes como los lee una persona. */
function formatBytes(bytes) {
  if (!bytes) return "0 B";
  const unidades = ["B", "KB", "MB", "GB"];
  const i = Math.min(unidades.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  const valor = bytes / Math.pow(1024, i);
  return (i === 0 ? String(valor) : valor.toFixed(1).replace(".", ",")) + " " + unidades[i];
}

// ── Menú de secciones ───────────────────────────────────
// Pestañas de verdad: cada botón dice qué panel gobierna, solo la elegida
// está en el orden de tabulación y las demás se alcanzan con las flechas,
// Inicio y Fin. La elección se recuerda para que volver a ajustes no obligue
// a buscar otra vez.
const pestanas = [...document.querySelectorAll('.nav [role="tab"]')];
const PANEL_POR_DEFECTO = "cuentas";
/** Lo que hay que hacer cada vez que se enseña un panel (cargar lo suyo). */
const alAbrir = {};

function showPanel(name, { foco = false } = {}) {
  if (!pestanas.some((p) => p.dataset.panel === name)) name = PANEL_POR_DEFECTO;
  for (const pestana of pestanas) {
    const activa = pestana.dataset.panel === name;
    pestana.classList.toggle("active", activa);
    pestana.setAttribute("aria-selected", String(activa));
    pestana.tabIndex = activa ? 0 : -1;
    $(`panel-${pestana.dataset.panel}`).hidden = !activa;
    if (activa && foco) pestana.focus();
  }
  try {
    localStorage.setItem("wrusp-panel", name);
  } catch {
    // Sin almacenamiento se pierde el recuerdo, no la navegación.
  }
  if (alAbrir[name]) seguro(`abrir ${name}`, alAbrir[name]);
}

function initNav() {
  for (const pestana of pestanas) {
    pestana.addEventListener("click", () => showPanel(pestana.dataset.panel));
  }
  document.querySelector(".nav").addEventListener("keydown", (ev) => {
    const i = pestanas.indexOf(document.activeElement);
    if (i < 0) return;
    const pasos = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 };
    let destino;
    if (ev.key in pasos) destino = (i + pasos[ev.key] + pestanas.length) % pestanas.length;
    else if (ev.key === "Home") destino = 0;
    else if (ev.key === "End") destino = pestanas.length - 1;
    else return;
    ev.preventDefault();
    showPanel(pestanas[destino].dataset.panel, { foco: true });
  });
}

// ── Configuración ilegible ──────────────────────────────
// Si `config.json` no se pudo leer, Rust arranca con una configuración vacía
// y **no guarda nada** hasta que se decida aquí qué hacer: reintentar,
// recuperar la copia de seguridad o empezar de cero.
async function loadConfigHealth() {
  const caja = $("config-problem");
  let salud;
  try {
    salud = await invoke("get_config_health");
  } catch (err) {
    console.error("get_config_health:", err);
    return;
  }
  if (!salud || salud.ok) {
    caja.hidden = true;
    return;
  }
  $("config-problem-reason").textContent = salud.reason;
  $("config-problem-rescue").textContent = salud.rescue
    ? `El fichero ilegible se ha copiado, tal cual estaba, en ${salud.rescue}.`
    : salud.rescueError
      ? `No se pudo copiar el fichero ilegible (${salud.rescueError}), así que no se deja escribir encima.`
      : "";
  const copia = Array.isArray(salud.backup) ? salud.backup : [];
  $("config-backup").hidden = copia.length === 0;
  $("config-backup-list").replaceChildren(
    ...copia.map((linea) => {
      const li = document.createElement("li");
      li.textContent = linea;
      return li;
    })
  );
  $("config-restore").hidden = copia.length === 0;
  $("config-fresh").hidden = !salud.canOverwrite;
  $("config-fresh-confirm").hidden = true;
  caja.hidden = false;
}

function initConfigHealth() {
  const resultado = $("config-problem-status");
  const intentar = (boton, orden, hecho) =>
    ocupado(boton, async () => {
      try {
        await invoke(orden);
        estado(resultado, "");
        aviso(hecho);
        await recargarTodo();
      } catch (err) {
        estado(resultado, String(err), "error");
        await loadConfigHealth();
      }
    });
  $("config-retry").addEventListener("click", (ev) =>
    intentar(ev.currentTarget, "retry_config_load", "Configuración leída")
  );
  $("config-restore").addEventListener("click", (ev) =>
    intentar(ev.currentTarget, "restore_config_backup", "Copia de seguridad recuperada")
  );
  $("config-fresh").addEventListener("click", () => {
    $("config-fresh-confirm").hidden = false;
    $("config-fresh-no").focus();
  });
  $("config-fresh-no").addEventListener("click", () => {
    $("config-fresh-confirm").hidden = true;
    $("config-fresh").focus();
  });
  $("config-fresh-yes").addEventListener("click", (ev) =>
    intentar(ev.currentTarget, "start_fresh_config", "Configuración nueva")
  );
}

// ── Tema ────────────────────────────────────────────────
const themeButtons = document.querySelectorAll(".theme-switch button");
const media = window.matchMedia("(prefers-color-scheme: dark)");
const NOMBRE_TEMA = { system: "automático", light: "claro", dark: "oscuro" };
let themeMode = "system";

function applyThemeLocally() {
  const effective =
    themeMode === "system" ? (media.matches ? "dark" : "light") : themeMode;
  document.documentElement.dataset.theme = effective;
  themeButtons.forEach((btn) => {
    const activo = btn.dataset.mode === themeMode;
    btn.classList.toggle("active", activo);
    btn.setAttribute("aria-pressed", String(activo));
  });
}

async function cambiarTema(nuevo) {
  const anterior = themeMode;
  if (nuevo === anterior) return;
  themeMode = nuevo;
  applyThemeLocally();
  try {
    await invoke("set_theme", { theme: nuevo });
    estado($("theme-status"), "");
    aviso(`Tema ${NOMBRE_TEMA[nuevo] || nuevo} aplicado`);
  } catch (err) {
    console.error("set_theme:", err);
    // No se guardó: la página vuelve al tema que sigue valiendo, o enseñaría
    // uno que ni está en el disco ni tienen las vistas de WhatsApp.
    themeMode = anterior;
    applyThemeLocally();
    estado(
      $("theme-status"),
      `No se pudo cambiar al tema ${NOMBRE_TEMA[nuevo] || nuevo}: ${err}. Sigue el ${NOMBRE_TEMA[anterior] || anterior}.`,
      "error",
      { hacer: () => cambiarTema(nuevo) }
    );
  }
}

function initTheme() {
  media.addEventListener("change", () => {
    if (themeMode === "system") applyThemeLocally();
  });
  themeButtons.forEach((btn) =>
    btn.addEventListener("click", () => ocupado(btn, () => cambiarTema(btn.dataset.mode)))
  );
  applyThemeLocally();
}

async function loadTheme() {
  try {
    themeMode = await invoke("get_theme");
  } catch (err) {
    console.error("get_theme:", err);
    themeMode = "system";
  }
  applyThemeLocally();
}

// ── Icono de la aplicación ──────────────────────────────
const iconGrid = $("icon-grid");
const iconSearch = $("icon-search");
const iconCurrent = $("icon-current");
let iconNames = [];
let selectedIcon = "";

function renderIconGrid() {
  const query = iconSearch.value.trim().toLowerCase();
  const visible = query ? iconNames.filter((n) => n.includes(query)) : iconNames;
  iconGrid.replaceChildren(
    ...visible.map((name) => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.title = name;
      btn.classList.toggle("active", name === selectedIcon);
      btn.setAttribute("aria-pressed", String(name === selectedIcon));
      const img = document.createElement("img");
      img.loading = "lazy";
      img.src = `appicons/${name}.svg`;
      img.alt = name;
      btn.appendChild(img);
      btn.addEventListener("click", () =>
        ocupado(btn, async () => {
          try {
            await invoke("set_app_icon", { name });
            selectedIcon = name;
            iconCurrent.src = `appicons/${name}.svg`;
            estado($("icon-status"), "");
            renderIconGrid();
            aviso("Icono aplicado");
          } catch (err) {
            console.error("set_app_icon:", err);
            estado($("icon-status"), `No se pudo aplicar el icono: ${err}`, "error");
          }
        })
      );
      return btn;
    })
  );
}

function initIconPicker() {
  iconSearch.addEventListener("input", renderIconGrid);
}

async function loadIconPicker() {
  try {
    const catalogo = await (await fetch("appicons/manifest.json")).json();
    // El catálogo tiene que ser una lista: cualquier otra cosa reventaría al
    // pintar la rejilla.
    if (!Array.isArray(catalogo)) throw new Error("el catálogo no es una lista");
    iconNames = catalogo;
    selectedIcon = await invoke("get_app_icon");
    if (selectedIcon) iconCurrent.src = `appicons/${selectedIcon}.svg`;
    estado($("icon-status"), "");
  } catch (err) {
    iconNames = [];
    console.error("icon picker:", err);
    estado($("icon-status"), `No se pudo cargar el catálogo de iconos: ${err}`, "error", {
      hacer: loadIconPicker,
    });
  }
  renderIconGrid();
}

// ── Carpetas (descargas, temporales y registros) ────────
const FOLDER_FIELDS = [
  { id: "download-dir", command: "set_download_dir", nombre: "descargas", clave: "download" },
  { id: "temp-dir", command: "set_temp_dir", nombre: "temporales", clave: "temp", alReiniciar: true },
  { id: "log-dir", command: "set_log_dir", nombre: "registros", clave: "log", alReiniciar: true },
];
/** Lo último que se sabe guardado de cada campo, para no guardar por salir. */
const carpetaGuardada = {};
let carpetas = null;

function pintarCarpeta(field) {
  if (!carpetas) return;
  const input = $(field.id);
  const configurada = carpetas[`${field.clave}Dir`] || "";
  const porDefecto = carpetas[`${field.clave}Default`] || "";
  input.value = configurada;
  input.placeholder = porDefecto;
  carpetaGuardada[field.id] = configurada;
  const caja = $(`${field.id}-status`);
  // Temporales y registros se fijan al arrancar: si lo configurado no es lo
  // que se está usando, el cambio está pendiente y se dice cuál sigue en uso.
  const activa = carpetas[`${field.clave}Active`] || "";
  if (field.alReiniciar && activa && activa !== (configurada || porDefecto)) {
    estado(caja, `Pendiente de reiniciar Wrusp. Ahora se usa: ${activa}`, "pending");
  } else {
    estado(caja, "");
  }
}

async function saveFolder(field, value) {
  const input = $(field.id);
  const caja = $(`${field.id}-status`);
  const ruta = value.trim();
  try {
    await invoke(field.command, { path: ruta });
    aviso(`Carpeta de ${field.nombre} guardada`);
    await loadFolders();
    return true;
  } catch (err) {
    // El campo conserva lo escrito para poder corregirlo; lo guardado sigue
    // siendo lo de antes, y se dice.
    estado(
      caja,
      `No se guardó: ${err}. Sigue valiendo ${carpetaGuardada[field.id] || "la carpeta del sistema"}.`,
      "error",
      { hacer: () => saveFolder(field, input.value) }
    );
    return false;
  }
}

function initFolders() {
  $("open-logs").addEventListener("click", (ev) =>
    ocupado(ev.currentTarget, async () => {
      try {
        await invoke("open_log_dir");
        estado($("folders-status"), "");
      } catch (err) {
        estado($("folders-status"), String(err), "error");
      }
    })
  );

  for (const field of FOLDER_FIELDS) {
    const input = $(field.id);
    // Se guarda al salir del campo, no en cada tecla: validar rutas a medio
    // escribir solo produce errores molestos. Y solo si ha cambiado: salir de
    // un campo que no se ha tocado no tiene por qué escribir nada (A02).
    input.addEventListener("blur", () => {
      if (input.value.trim() === (carpetaGuardada[field.id] ?? "")) return;
      ocupado(input, () => saveFolder(field, input.value));
    });
    input.addEventListener("keydown", (ev) => {
      if (ev.key === "Enter") input.blur();
      if (ev.key === "Escape") {
        input.value = carpetaGuardada[field.id] ?? "";
        pintarCarpeta(field);
      }
    });

    const button = document.querySelector(`[data-pick="${field.id}"]`);
    button.addEventListener("click", () =>
      ocupado(button, async () => {
        let picked;
        try {
          picked = await invoke("pick_folder");
        } catch (err) {
          // Un selector que no se abre no es lo mismo que uno que se cancela.
          console.error("pick_folder:", err);
          estado($(`${field.id}-status`), `No se pudo abrir el selector de carpetas: ${err}`, "error");
          return;
        }
        if (!picked) return; // cancelado: no se toca nada
        input.value = picked;
        await saveFolder(field, picked);
      })
    );
  }
}

async function loadFolders() {
  try {
    carpetas = await invoke("get_folders");
    estado($("folders-status"), "");
  } catch (err) {
    console.error("get_folders:", err);
    estado($("folders-status"), `No se pudieron leer las carpetas: ${err}`, "error", {
      hacer: loadFolders,
    });
    return;
  }
  for (const field of FOLDER_FIELDS) pintarCarpeta(field);
  const ruta = $("log-path");
  if (ruta) ruta.textContent = carpetas.logActive ? `Registro en uso: ${carpetas.logActive}` : "";
}

// ── Interruptores ───────────────────────────────────────
async function cambiarInterruptor(input, enabled) {
  const name = input.dataset.toggle;
  const caja = document.querySelector(`[data-toggle-status="${name}"]`);
  try {
    await invoke("set_toggle", { name, enabled });
    input.checked = enabled;
    estado(caja, "");
    if (name === "saveFailedMedia") loadMedia();
  } catch (err) {
    console.error("set_toggle:", err);
    // El ajuste no se guardó: el interruptor vuelve a donde estaba, o
    // enseñaría un estado que no es el de verdad.
    input.checked = !enabled;
    estado(caja, `No se pudo guardar: ${err}`, "error", {
      hacer: () => cambiarInterruptor(input, enabled),
    });
  }
}

function initToggles() {
  for (const input of document.querySelectorAll("[data-toggle]")) {
    input.addEventListener("change", () => {
      const quiere = input.checked;
      ocupado(input, () => cambiarInterruptor(input, quiere));
    });
  }
}

async function loadToggles() {
  let toggles;
  try {
    toggles = await invoke("get_toggles");
    estado($("toggles-status"), "");
  } catch (err) {
    console.error("get_toggles:", err);
    estado($("toggles-status"), `No se pudieron leer los ajustes: ${err}`, "error", {
      hacer: loadToggles,
    });
    return;
  }
  for (const input of document.querySelectorAll("[data-toggle]")) {
    input.checked = Boolean(toggles[input.dataset.toggle]);
  }
  // Donde Wrusp no sabe arrancar con el equipo, el interruptor no se enseña:
  // uno que no hace nada es peor que ninguno.
  $("toggle-autostart").hidden = toggles.autostartSupported === false;
}

// ── Integración con IA ─────────────────────────────────
let aiSettings = null;

function aiScope() {
  const count = cuentas?.filter((a) => a.aiRead).length || 0;
  const send = cuentas?.filter((a) => a.aiRead && a.aiSend).length || 0;
  const active = ["mcp", "cli"].filter((key) => aiSettings?.[key + "Running"]).map((key) => key.toUpperCase());
  $("ai-scope").textContent = !cuentas ? "No se pudo consultar la lista de cuentas." :
    !cuentas.length ? "Añade una cuenta en la sección Cuentas." :
    !active.length ? "Las dos interfaces están apagadas." :
    !count ? "Ninguna cuenta permitida. Marca las que quieras compartir." :
    active.join(" y ") + (count === 1 ? " · 1 cuenta permitida" : " · " + count + " cuentas permitidas") +
    (send ? " · envío activado en " + send : " · solo lectura");
}

function aiAccounts() {
  const list = $("ai-accounts");
  const focus = list.contains(document.activeElement) ? document.activeElement.value : null;
  function choice(a, title, kind = null) {
    const row = document.createElement("label");
    row.className = "choice";
    const input = document.createElement("input");
    input.type = "checkbox";
    input.value = kind ? a.id + ":" + kind : a.id;
    input.checked = kind === "send" ? !!a.aiSend : kind === "download" ? !!a.aiDownload : kind ? !!a.aiMedia?.includes(kind) : !!a.aiRead;
    const label = document.createElement("span");
    label.textContent = title;
    if (!kind && cuentas.some((other) => other.id !== a.id && other.name === a.name)) {
      const id = document.createElement("small");
      id.textContent = a.id;
      label.appendChild(id);
    }
    input.addEventListener("change", () => ocupado(input, async () => {
      const enabled = input.checked;
      try {
        await invoke("set_ai_account", { id: a.id, enabled, kind });
        estado($("ai-account-status"), "");
        await refresh();
      } catch (e) {
        input.checked = !enabled;
        estado($("ai-account-status"), "No se pudo cambiar el permiso. " + e, "error");
      }
    }));
    row.append(input, label);
    return row;
  }
  list.replaceChildren(...(cuentas || []).map((a) => {
    const group = document.createElement("div");
    const account = choice(a, a.name);
    group.append(account);
    if (a.aiRead) {
      const send = document.createElement("div");
      send.className = "ai-send";
      send.append(choice(a, "Enviar mensajes", "send"));
      send.querySelector("input").setAttribute("aria-label", "Enviar mensajes desde " + account.textContent);
      const options = document.createElement("div");
      options.className = "ai-media";
      options.setAttribute("role", "group");
      options.setAttribute("aria-label", "Adjuntos de " + account.textContent);
      options.append(choice(a, "Imágenes", "image"), choice(a, "Vídeos", "video"),
        choice(a, "Audios y notas de voz", "audio"), choice(a, "Documentos", "document"));
      const download = document.createElement("div");
      download.className = "ai-download";
      download.append(choice(a, "Descargar adjuntos no cargados", "download"));
      download.querySelector("input").setAttribute("aria-label", "Descargar adjuntos no cargados de " + account.textContent);
      group.append(send, options, download);
    }
    return group;
  }));
  if (focus) [...list.querySelectorAll("input")].find((c) => c.value === focus)?.focus();
  aiScope();
}

function aiCommand() {
  if (!aiSettings) return;
  const {binary, windows} = aiSettings;
  const quoted = "'" + binary.replaceAll("'", windows ? "''" : "'\\''") + "'";
  const commands = {
    claude: "claude mcp add --transport stdio wrusp -- " + quoted + " --mcp",
    codex: "codex mcp add wrusp -- " + quoted + " --mcp",
    gemini: "gemini mcp add wrusp " + quoted + " mcp",
    json: JSON.stringify({mcpServers: {wrusp: {command:binary, args:["--mcp"]}}}, null, 2),
    cli: (windows ? "& " : "") + quoted + " accounts --json",
  };
  $("ai-command").textContent = commands[$("ai-client").value];
  $("ai-copy").disabled = false;
  estado($("ai-copy-status"), "");
}

async function loadAi() {
  try {
    aiSettings = await invoke("get_ai_settings");
    const failed = [];
    for (const key of ["mcp","cli"]) {
      const input = $("ai-" + key);
      input.disabled = false;
      input.checked = aiSettings[key];
      if (aiSettings[key] && !aiSettings[key + "Running"]) failed.push(key.toUpperCase());
    }
    estado($("ai-status"), failed.length ? "No se pudo iniciar " + failed.join(" y ") + ". Desactiva y vuelve a activar la interfaz." : "", "error");
    aiScope();
    aiCommand();
  } catch (e) {
    estado($("ai-status"), "No se pudo leer la configuración. " + e, "error", {hacer: loadAi});
  }
}

function initAi() {
  for (const channel of ["mcp","cli"]) {
    const input = $("ai-" + channel);
    input.addEventListener("change", () => ocupado(input, async () => {
      const enabled = input.checked;
      try {
        await invoke("set_ai_enabled", {channel, enabled});
        await loadAi();
      } catch (e) {
        input.checked = !enabled;
        estado($("ai-status"), "No se pudo cambiar el acceso. " + e, "error");
      }
    }));
  }
  $("ai-client").addEventListener("change", aiCommand);
  $("ai-copy").addEventListener("click", () => ocupado($("ai-copy"), async () => {
    try {
      await invoke("copy_text", { text: $("ai-command").textContent });
      estado($("ai-copy-status"), "Copiado al portapapeles.", "ok");
    } catch (e) {
      estado($("ai-copy-status"), "No se pudo copiar. " + e, "error");
    }
  }));
}

// ── Avisos: detalle y horarios de silencio ──────────────
const DIAS = ["Lunes", "Martes", "Miércoles", "Jueves", "Viernes", "Sábado", "Domingo"];
let detalleAvisos = "all";
/** Las franjas como están en pantalla; se guardan todas juntas. */
let franjas = [];
let franjasSucias = false;

const aHora = (minutos) =>
  `${String(Math.floor(minutos / 60)).padStart(2, "0")}:${String(minutos % 60).padStart(2, "0")}`;
const aMinutos = (hora) => {
  const [h, m] = String(hora || "").split(":").map((n) => parseInt(n, 10));
  return Number.isFinite(h) && Number.isFinite(m) ? h * 60 + m : 0;
};

function marcarFranjas(sucias) {
  franjasSucias = sucias;
  $("quiet-save").disabled = !sucias;
  $("quiet-dirty").hidden = !sucias;
}

function pintarFranjas() {
  const caja = $("quiet-rules");
  const lista = cuentas || [];
  caja.replaceChildren(
    ...franjas.map((franja, n) => {
      const fila = document.createElement("fieldset");
      fila.className = "quiet-rule";
      const titulo = document.createElement("legend");
      titulo.textContent = `Franja ${n + 1}`;
      fila.appendChild(titulo);

      const dias = document.createElement("div");
      dias.className = "quiet-days";
      dias.setAttribute("role", "group");
      dias.setAttribute("aria-label", "Días en que empieza");
      DIAS.forEach((nombre, dia) => {
        const etiqueta = document.createElement("label");
        etiqueta.className = "day";
        etiqueta.title = nombre;
        const casilla = document.createElement("input");
        casilla.type = "checkbox";
        casilla.checked = franja.days.includes(dia);
        casilla.setAttribute("aria-label", nombre);
        casilla.addEventListener("change", () => {
          franja.days = casilla.checked
            ? [...new Set([...franja.days, dia])].sort((a, b) => a - b)
            : franja.days.filter((d) => d !== dia);
          marcarFranjas(true);
        });
        const letra = document.createElement("span");
        letra.textContent = nombre === "Miércoles" ? "X" : nombre[0];
        letra.setAttribute("aria-hidden", "true");
        etiqueta.append(casilla, letra);
        dias.appendChild(etiqueta);
      });

      const horas = document.createElement("div");
      horas.className = "quiet-hours";
      for (const [campo, texto] of [["start", "Desde"], ["end", "Hasta"]]) {
        const etiqueta = document.createElement("label");
        const nombre = document.createElement("span");
        nombre.textContent = texto;
        const hora = document.createElement("input");
        hora.type = "time";
        hora.required = true;
        hora.value = aHora(franja[campo]);
        hora.addEventListener("change", () => {
          franja[campo] = aMinutos(hora.value);
          marcarFranjas(true);
        });
        etiqueta.append(nombre, hora);
        horas.appendChild(etiqueta);
      }

      const quien = document.createElement("div");
      quien.className = "quiet-accounts";
      const todas = document.createElement("label");
      const casillaTodas = document.createElement("input");
      casillaTodas.type = "checkbox";
      casillaTodas.checked = franja.todas;
      const textoTodas = document.createElement("span");
      textoTodas.textContent = "Todas las cuentas";
      todas.append(casillaTodas, textoTodas);
      quien.appendChild(todas);
      const porCuenta = lista.map((cuenta) => {
        const etiqueta = document.createElement("label");
        const casilla = document.createElement("input");
        casilla.type = "checkbox";
        casilla.checked = franja.accounts.includes(cuenta.id);
        casilla.disabled = casillaTodas.checked;
        casilla.addEventListener("change", () => {
          franja.accounts = casilla.checked
            ? [...new Set([...franja.accounts, cuenta.id])]
            : franja.accounts.filter((id) => id !== cuenta.id);
          marcarFranjas(true);
        });
        const nombre = document.createElement("span");
        nombre.textContent = cuenta.name;
        etiqueta.append(casilla, nombre);
        quien.appendChild(etiqueta);
        return casilla;
      });
      casillaTodas.addEventListener("change", () => {
        // Al desmarcarla no queda ninguna elegida, y hay que elegir alguna
        // antes de guardar; con una sola cuenta, es esa.
        franja.todas = casillaTodas.checked;
        franja.accounts = !franja.todas && lista.length === 1 ? [lista[0].id] : [];
        porCuenta.forEach((casilla, i) => {
          casilla.checked = franja.accounts.includes(lista[i].id);
          casilla.disabled = franja.todas;
        });
        marcarFranjas(true);
      });

      const quitar = document.createElement("button");
      quitar.type = "button";
      quitar.textContent = "Quitar";
      quitar.setAttribute("aria-label", `Quitar la franja ${n + 1}`);
      quitar.addEventListener("click", () => {
        franjas.splice(n, 1);
        marcarFranjas(true);
        pintarFranjas();
        $("quiet-add").focus();
      });

      fila.append(dias, horas, quien, quitar);
      return fila;
    })
  );
  if (!franjas.length) {
    const vacio = document.createElement("p");
    vacio.className = "hint";
    vacio.textContent = "No hay ningún horario de silencio.";
    caja.appendChild(vacio);
  }
}

async function guardarFranjas() {
  // Para Rust, «todas las cuentas» es la lista vacía. Una franja con «Todas»
  // desmarcada y ninguna elegida se guardaría como «todas», que es justo lo
  // contrario de lo que se ve: no se deja pasar.
  const sinCuenta = franjas.findIndex((f) => !f.todas && f.accounts.length === 0);
  if (sinCuenta >= 0) {
    estado($("quiet-status"), `La franja ${sinCuenta + 1} no tiene ninguna cuenta elegida.`, "error");
    return;
  }
  const rules = franjas.map((f) => ({
    days: f.days,
    start: f.start,
    end: f.end,
    accounts: f.todas ? [] : f.accounts,
  }));
  try {
    await invoke("set_quiet_hours", { rules });
    marcarFranjas(false);
    estado($("quiet-status"), "Horarios guardados.", "ok");
    await loadNotifications();
  } catch (err) {
    // Lo escrito se queda en pantalla para corregirlo; en el disco sigue lo
    // de antes.
    estado($("quiet-status"), `No se guardaron los horarios: ${err}`, "error", {
      hacer: guardarFranjas,
    });
  }
}

async function cambiarDetalle(nuevo) {
  try {
    await invoke("set_notification_detail", { detail: nuevo });
    detalleAvisos = nuevo;
    estado($("detail-status"), "");
  } catch (err) {
    console.error("set_notification_detail:", err);
    estado($("detail-status"), `No se pudo guardar: ${err}`, "error", {
      hacer: () => cambiarDetalle(nuevo),
    });
  }
  // Lo marcado es lo que vale: si no se guardó, vuelve a lo de antes.
  for (const radio of document.querySelectorAll('input[name="detail"]')) {
    radio.checked = radio.value === detalleAvisos;
  }
}

function initNotifications() {
  for (const radio of document.querySelectorAll('input[name="detail"]')) {
    radio.addEventListener("change", () => {
      if (radio.checked) ocupado(radio, () => cambiarDetalle(radio.value));
    });
  }
  $("quiet-add").addEventListener("click", () => {
    // Por defecto, las noches de lunes a viernes para todas las cuentas.
    franjas.push({ days: [0, 1, 2, 3, 4], start: 22 * 60, end: 7 * 60, accounts: [], todas: true });
    marcarFranjas(true);
    pintarFranjas();
    const nueva = document.querySelector(".quiet-rule:last-of-type input");
    if (nueva) nueva.focus();
  });
  $("quiet-save").addEventListener("click", (ev) => ocupado(ev.currentTarget, guardarFranjas));
}

async function loadNotifications() {
  let ajustes;
  try {
    ajustes = await invoke("get_notification_settings");
  } catch (err) {
    console.error("get_notification_settings:", err);
    estado($("detail-status"), `No se pudieron leer los ajustes de avisos: ${err}`, "error", {
      hacer: loadNotifications,
    });
    return;
  }
  if (!ajustes) return;
  detalleAvisos = ajustes.detail || "all";
  for (const radio of document.querySelectorAll('input[name="detail"]')) {
    radio.checked = radio.value === detalleAvisos;
  }
  $("quiet-now").textContent =
    ajustes.status || "Ahora mismo no hay ninguna cuenta en horario de silencio.";
  // Lo que se esté editando no se pisa con lo del disco.
  if (!franjasSucias) {
    franjas = (ajustes.quietHours || []).map((f) => ({
      days: [...f.days],
      start: f.start,
      end: f.end,
      accounts: [...(f.accounts || [])],
      todas: !(f.accounts || []).length,
    }));
    pintarFranjas();
  }
}

// ── Acerca de ───────────────────────────────────────────
/**
 * Compara dos versiones y dice si `a` es más nueva que `b`.
 *
 * SemVer, no tres números sueltos: una publicación de prueba como
 * `0.5.0-rc.1` es **anterior** a `0.5.0`, y comparando solo los tres primeros
 * números las dos empataban y una beta se ofrecía como si fuera la final.
 * Lo que va detrás de `+` es metadato de compilación y no cuenta para nada.
 * La etiqueta de prueba es todo lo que sigue al **primer** guion: puede
 * llevar guiones dentro (`rc-hotfix.2`), y cortarla por cada guion hacía que
 * `0.5.0-rc-hotfix.2` no fuera posterior a `0.5.0-rc-hotfix.1`.
 */
function esMayor(a, b) {
  const partes = (v) => {
    const sinMetadatos = String(v).split("+")[0];
    const guion = sinMetadatos.indexOf("-");
    const nucleo = guion < 0 ? sinMetadatos : sinMetadatos.slice(0, guion);
    const previa = guion < 0 ? "" : sinMetadatos.slice(guion + 1);
    const numeros = nucleo.split(".").map((n) => parseInt(n, 10) || 0);
    return { numeros, previa };
  };
  const va = partes(a);
  const vb = partes(b);
  for (let i = 0; i < 3; i++) {
    const na = va.numeros[i] || 0;
    const nb = vb.numeros[i] || 0;
    if (na !== nb) return na > nb;
  }
  // Mismo número: manda la etiqueta de prueba. Sin etiqueta es la definitiva,
  // y una definitiva gana a cualquier `-rc`, `-beta`…
  if (va.previa === vb.previa) return false;
  if (!va.previa) return true;
  if (!vb.previa) return false;
  // Dos etiquetas: se comparan campo a campo, los numéricos como números.
  const ca = va.previa.split(".");
  const cb = vb.previa.split(".");
  for (let i = 0; i < Math.max(ca.length, cb.length); i++) {
    const xa = ca[i];
    const xb = cb[i];
    if (xa === undefined) return false; // la más corta es la anterior
    if (xb === undefined) return true;
    if (xa === xb) continue;
    const na = /^\d+$/.test(xa);
    const nb = /^\d+$/.test(xb);
    if (na && nb) return Number(xa) > Number(xb);
    if (na !== nb) return !na; // un campo numérico va antes que uno de texto
    return xa > xb;
  }
  return false;
}
// El banco de ajustes la prueba directamente.
window.__wruspEsMayor = esMayor;

/** Arquitecturas y los nombres con que aparecen en los ficheros publicados. */
const ARQUITECTURAS = {
  x86_64: ["x86_64", "x64", "amd64"],
  aarch64: ["aarch64", "arm64"],
};

/**
 * El fichero de la versión que le sirve a este sistema, o null si no hay.
 *
 * `sufijo` lo decide Rust leyendo la distribución (ver `package_suffix`).
 * Cada versión publica nueve ficheros y varios pueden compartir extensión
 * entre arquitecturas, así que uno que anuncie una arquitectura distinta de
 * la nuestra se descarta: es peor bajar el paquete equivocado que no bajar
 * ninguno.
 */
function elegirPaquete(assets, sufijo, arquitectura) {
  if (!sufijo) return null;
  const mias = ARQUITECTURAS[arquitectura] || [];
  const ajenas = Object.entries(ARQUITECTURAS)
    .filter(([arch]) => arch !== arquitectura)
    .flatMap(([, nombres]) => nombres);
  const candidatos = assets.filter((a) => a.name && a.name.endsWith(sufijo));
  const nombra = (nombre, lista) =>
    lista.some((token) => nombre.toLowerCase().includes(token));
  return (
    candidatos.find((a) => nombra(a.name, mias)) ||
    candidatos.find((a) => !nombra(a.name, ajenas)) ||
    null
  );
}

/** Tamaño de un paquete como lo lee una persona. */
function tamano(bytes) {
  if (!bytes) return "tamaño desconocido";
  const mib = bytes / (1024 * 1024);
  return `${mib.toFixed(1).replace(".", ",")} MiB`;
}

let about = null;

function initAbout() {
  const estadoVersion = $("about-update");
  const prompt = $("update-prompt");
  const titulo = $("update-title");
  const detalle = $("update-detail");
  const error = $("update-error");
  const botones = $("update-download").parentElement;

  for (const btn of document.querySelectorAll("[data-link]")) {
    btn.addEventListener("click", () =>
      ocupado(btn, async () => {
        if (!about) return;
        try {
          await invoke("open_external", { url: about[btn.dataset.link] });
          estado($("about-status"), "");
        } catch (err) {
          console.error("open_external:", err);
          estado($("about-status"), `No se pudo abrir el enlace en el navegador: ${err}`, "error");
        }
      })
    );
  }

  $("update-later").addEventListener("click", () => {
    prompt.hidden = true;
  });

  $("check-updates").addEventListener("click", (ev) =>
    ocupado(ev.currentTarget, async () => {
      if (!about) {
        await loadAbout();
        if (!about) return;
      }
      estadoVersion.textContent = "· comprobando…";
      estadoVersion.className = "about-update";
      prompt.hidden = true;
      botones.hidden = false;
      error.hidden = true;
      try {
        // Se consulta desde aquí y no desde Rust para no arrastrar un cliente
        // HTTP al binario solo para esto.
        const r = await fetch(
          "https://api.github.com/repos/Aleixenandros/Wrusp/releases/latest",
          { headers: { Accept: "application/vnd.github+json" } }
        );
        if (!r.ok) throw new Error(`HTTP ${r.status}`);
        const release = await r.json();
        const ultima = release.tag_name.replace(/^v/, "");
        if (!esMayor(ultima, about.version)) {
          estadoVersion.textContent = "· estás al día";
          return;
        }
        // Hay versión nueva: se avisa y se pregunta. La descarga no empieza
        // sola, ni aquí ni en el navegador, hasta que se pulse «Descargar».
        estadoVersion.textContent = `· hay una versión ${ultima}`;
        estadoVersion.className = "about-update nueva";
        const paquete = elegirPaquete(release.assets || [], about.packageSuffix, about.arch);
        titulo.textContent = `Wrusp ${ultima} ya está disponible. ¿Quieres descargarla?`;
        const oferta = paquete
          ? `Se descargará ${paquete.name} (${tamano(paquete.size)}), que es el paquete de este sistema. La descarga la hace tu navegador.`
          : "No hay un paquete reconocible para este sistema, así que se abrirá la lista de descargas de la versión.";
        detalle.textContent = oferta;
        const notas = release.html_url || about.releases;
        // Si el navegador no se abre, se dice una vez, aquí mismo, y los
        // botones se quedan donde estaban para volver a intentarlo. Hasta la
        // 0.4.26 salían a la vez «no se pudo abrir» y «Descarga abierta», y
        // «Descargar» desaparecía.
        const abrir = async (url) => {
          try {
            await invoke("open_external", { url });
            error.hidden = true;
            return true;
          } catch (err) {
            console.error("open_external:", err);
            error.textContent = `No se pudo abrir el navegador: ${err}. Puedes volver a intentarlo.`;
            error.hidden = false;
            return false;
          }
        };
        $("update-notes").onclick = (e) => ocupado(e.currentTarget, () => abrir(notas));
        $("update-download").onclick = (e) =>
          ocupado(e.currentTarget, async () => {
            if (!(await abrir(paquete ? paquete.browser_download_url : about.releases))) return;
            // La descarga vive ya en el navegador: aquí solo queda decir qué
            // se ha pedido y cómo termina de instalarse.
            botones.hidden = true;
            detalle.textContent = paquete
              ? `Descarga abierta en el navegador: ${paquete.name}. Cuando termine, ábrela para instalar la versión nueva.`
              : "Se ha abierto en el navegador la lista de descargas de la versión.";
          });
        prompt.hidden = false;
      } catch (err) {
        estadoVersion.textContent = "· no se pudo comprobar";
        estadoVersion.className = "about-update error";
        console.error("comprobar actualizaciones:", err);
      }
    })
  );
}

async function loadAbout() {
  try {
    about = await invoke("get_about");
    $("about-version").textContent = about.version;
    estado($("about-status"), "");
  } catch (err) {
    about = null;
    console.error("get_about:", err);
    estado($("about-status"), `No se pudo leer la versión: ${err}`, "error", { hacer: loadAbout });
  }
}

// ── Cuentas ─────────────────────────────────────────────
const listEl = $("account-list");
const emptyEl = $("empty");
const formEl = $("add-form");
const nameEl = $("add-name");

const COLORES = [
  { valor: "", nombre: "Predeterminado" },
  { valor: "#1fa855", nombre: "Verde" },
  { valor: "#0ea5e9", nombre: "Azul" },
  { valor: "#6366f1", nombre: "Índigo" },
  { valor: "#a855f7", nombre: "Violeta" },
  { valor: "#ec4899", nombre: "Rosa" },
  { valor: "#f59e0b", nombre: "Ámbar" },
  { valor: "#ef4444", nombre: "Rojo" },
];
const ESTADOS = {
  closed: "Sin abrir",
  loading: "Cargando…",
  open: "Abierta",
  error: "Error",
};

/** Negro o blanco, el que mejor se lea sobre `color` (`#rrggbb`). */
function textoSobre(color) {
  const canal = (i) => {
    const c = parseInt(color.slice(i, i + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  };
  const luz = 0.2126 * canal(1) + 0.7152 * canal(3) + 0.0722 * canal(5);
  return 1.05 / (luz + 0.05) >= (luz + 0.05) / 0.05 ? "#ffffff" : "#000000";
}

/** La última lista que se pudo leer; `null` si todavía ninguna. */
let cuentas = null;
/** Cuentas con «Más opciones» desplegado, la que se renombra y la que se va a
 *  eliminar: sobreviven a que la lista se vuelva a pintar. */
const opcionesAbiertas = new Set();
let renombrando = null;
let eliminando = null;
/** Lo que falló en cada cuenta, con su reintento: id → { texto, hacer }. */
const fallosDeCuenta = new Map();
let turnoRefresco = 0;

function boton(texto, clave, alPulsar, clase = "") {
  const b = document.createElement("button");
  b.type = "button";
  b.textContent = texto;
  if (clase) b.className = clase;
  b.dataset.key = clave;
  b.addEventListener("click", () => ocupado(b, alPulsar));
  return b;
}

/** Una orden sobre una cuenta: si falla, se dice en su tarjeta y se puede
 *  reintentar; salga como salga, la lista se vuelve a leer. */
async function ordenDeCuenta(cuenta, clave, orden, args, queFallo) {
  const hacer = async () => {
    try {
      await invoke(orden, { id: cuenta.id, ...args });
      fallosDeCuenta.delete(cuenta.id);
    } catch (err) {
      console.error(`${orden}:`, err);
      fallosDeCuenta.set(cuenta.id, { texto: `${queFallo}: ${err}`, hacer });
    }
    await refresh({ foco: clave });
  };
  await hacer();
}

function filaOpcion(etiqueta, ...controles) {
  const fila = document.createElement("div");
  fila.className = "opt";
  const nombre = document.createElement("span");
  nombre.className = "opt-label";
  nombre.textContent = etiqueta;
  const grupo = document.createElement("div");
  grupo.className = "opt-controls";
  grupo.append(...controles);
  fila.append(nombre, grupo);
  return fila;
}

function interruptorDeCuenta(texto, clave, marcado, alCambiar, deshabilitado = false) {
  const etiqueta = document.createElement("label");
  etiqueta.className = "toggle compact";
  const casilla = document.createElement("input");
  casilla.type = "checkbox";
  casilla.checked = marcado;
  casilla.disabled = deshabilitado;
  casilla.dataset.key = clave;
  casilla.addEventListener("change", () => ocupado(casilla, () => alCambiar(casilla.checked)));
  const frase = document.createElement("span");
  frase.textContent = texto;
  etiqueta.append(casilla, frase);
  return etiqueta;
}

function opcionesDeCuenta(account, index, todas) {
  const caja = document.createElement("div");
  caja.className = "account-options";
  caja.id = `opts-${account.id}`;

  // Renombrar: un botón, y el campo con Guardar y Cancelar a la vista. Intro
  // guarda y Escape cancela. Antes había que saber que era con doble clic.
  if (renombrando === account.id) {
    const form = document.createElement("form");
    form.className = "rename-form";
    const campo = document.createElement("input");
    campo.type = "text";
    campo.className = "rename";
    campo.maxLength = 60;
    campo.value = account.name;
    campo.dataset.key = `${account.id}:nombre`;
    campo.setAttribute("aria-label", `Nombre nuevo de ${account.name}`);
    const cancelar = () => {
      renombrando = null;
      pintarCuentas();
      listEl.querySelector(`[data-key="${account.id}:renombrar"]`)?.focus();
      atenderRefrescoAplazado();
    };
    // Guardar es el botón de envío del formulario: vale el clic y vale Intro.
    const guardar = document.createElement("button");
    guardar.type = "submit";
    guardar.className = "primary";
    guardar.textContent = "Guardar";
    guardar.dataset.key = `${account.id}:guardar`;
    form.addEventListener("submit", (ev) => {
      ev.preventDefault();
      ocupado(guardar, async () => {
        const valor = campo.value.trim();
        renombrando = null;
        if (!valor || valor === account.name) return cancelar();
        await ordenDeCuenta(account, `${account.id}:renombrar`, "rename_account", { name: valor }, "No se pudo renombrar");
      });
    });
    campo.addEventListener("keydown", (ev) => {
      if (ev.key === "Escape") {
        ev.preventDefault();
        cancelar();
      }
    });
    form.append(campo, guardar, boton("Cancelar", `${account.id}:cancelar`, cancelar));
    caja.appendChild(filaOpcion("Nombre", form));
  } else {
    caja.appendChild(
      filaOpcion(
        "Nombre",
        boton("Renombrar", `${account.id}:renombrar`, () => {
          renombrando = account.id;
          pintarCuentas();
          const campo = listEl.querySelector(`[data-key="${account.id}:nombre"]`);
          if (campo) {
            campo.focus();
            campo.select();
          }
        })
      )
    );
  }

  // Color: se elige el que se quiere, con su nombre. Antes era un botón que
  // pasaba al siguiente y había que dar la vuelta entera.
  const muestras = document.createElement("div");
  muestras.className = "swatches";
  muestras.setAttribute("role", "group");
  muestras.setAttribute("aria-label", `Color de ${account.name}`);
  for (const color of COLORES) {
    const elegido = (account.color || "") === color.valor;
    const muestra = boton("", `${account.id}:color:${color.valor}`, () =>
      ordenDeCuenta(account, `${account.id}:color:${color.valor}`, "set_account_color", { color: color.valor || null }, "No se pudo cambiar el color")
    , "swatch");
    muestra.title = color.nombre;
    muestra.setAttribute("aria-label", color.nombre);
    muestra.setAttribute("aria-pressed", String(elegido));
    if (color.valor) muestra.style.backgroundColor = color.valor;
    muestras.appendChild(muestra);
  }
  caja.appendChild(filaOpcion("Color", muestras));

  caja.appendChild(
    interruptorDeCuenta("Silenciar los avisos de esta cuenta", `${account.id}:silencio`, account.muted, (marcado) =>
      ordenDeCuenta(account, `${account.id}:silencio`, "set_account_muted", { muted: marcado }, "No se pudo cambiar el silencio")
    )
  );
  // La primera se conecta siempre: es la que se ve al abrir Wrusp.
  caja.appendChild(
    interruptorDeCuenta(
      account.first ? "Se conecta al iniciar Wrusp (la primera siempre)" : "Conectar al iniciar Wrusp, en segundo plano",
      `${account.id}:inicio`,
      account.first || account.openAtStart,
      (marcado) =>
        ordenDeCuenta(account, `${account.id}:inicio`, "set_account_open_at_start", { enabled: marcado }, "No se pudo cambiar"),
      account.first
    )
  );

  const mover = (clave, destino) => async () => {
    const orden = todas.map((a) => a.id);
    [orden[destino], orden[index]] = [orden[index], orden[destino]];
    try {
      await invoke("reorder_accounts", { ids: orden });
      fallosDeCuenta.delete(account.id);
    } catch (err) {
      console.error("reorder_accounts:", err);
      fallosDeCuenta.set(account.id, { texto: `No se pudo cambiar el orden: ${err}`, hacer: mover(clave, destino) });
    }
    await refresh({ foco: clave });
  };
  const subir = boton("Subir", `${account.id}:subir`, mover(`${account.id}:subir`, index - 1));
  subir.disabled = index === 0;
  const bajar = boton("Bajar", `${account.id}:bajar`, mover(`${account.id}:bajar`, index + 1));
  bajar.disabled = index === todas.length - 1;
  caja.appendChild(filaOpcion("Orden", subir, bajar));

  // Eliminar va aparte, al final, y pregunta nombrando la cuenta y diciendo
  // qué se borra. Antes era un «Borrar» junto a «Abrir» que se armaba con un
  // clic y se desarmaba solo a los tres segundos.
  const zona = document.createElement("div");
  zona.className = "danger-zone";
  if (eliminando === account.id) {
    const pregunta = document.createElement("p");
    pregunta.textContent =
      `¿Eliminar la cuenta «${account.name}»? Se cierra su sesión de WhatsApp en este equipo y se borra su perfil del disco: cookies, caché y lo que WhatsApp Web guardó aquí. Los mensajes siguen en tu teléfono.`;
    const acciones = document.createElement("div");
    acciones.className = "confirm-actions";
    acciones.append(
      boton(`Eliminar «${account.name}»`, `${account.id}:eliminar-si`, async () => {
        eliminando = null;
        opcionesAbiertas.delete(account.id);
        try {
          await invoke("remove_account", { id: account.id });
          fallosDeCuenta.delete(account.id);
          aviso(`Cuenta «${account.name}» eliminada`);
        } catch (err) {
          console.error("remove_account:", err);
          fallosDeCuenta.set(account.id, { texto: `No se pudo eliminar: ${err}`, hacer: null });
        }
        await refresh();
        nameEl.focus();
      }, "danger"),
      boton("Cancelar", `${account.id}:eliminar-no`, () => {
        eliminando = null;
        pintarCuentas();
        listEl.querySelector(`[data-key="${account.id}:eliminar"]`)?.focus();
      })
    );
    zona.classList.add("confirm");
    zona.append(pregunta, acciones);
  } else {
    zona.appendChild(
      boton("Eliminar cuenta…", `${account.id}:eliminar`, () => {
        eliminando = account.id;
        pintarCuentas();
        listEl.querySelector(`[data-key="${account.id}:eliminar-no"]`)?.focus();
      }, "danger")
    );
  }
  caja.appendChild(zona);
  return caja;
}

function accountRow(account, index, todas) {
  const li = document.createElement("li");
  li.className = "account";
  li.dataset.id = account.id;
  li.dataset.state = account.state;

  const principal = document.createElement("div");
  principal.className = "account-main";

  // Las mismas iniciales que la barra lateral: las calcula Rust, que sabe no
  // partir un emoji por la mitad y distinguir dos cuentas que empiezan igual.
  const avatar = document.createElement("div");
  avatar.className = "avatar";
  avatar.setAttribute("aria-hidden", "true");
  avatar.textContent = account.initials || "?";
  if (account.color) {
    avatar.style.backgroundColor = account.color;
    avatar.style.color = textoSobre(account.color);
  }

  const texto = document.createElement("div");
  texto.className = "account-text";
  const nombre = document.createElement("div");
  nombre.className = "name";
  nombre.textContent = account.name;
  nombre.title = account.name;
  const situacion = document.createElement("div");
  situacion.className = "account-state";
  const chip = document.createElement("span");
  chip.className = `chip chip-${account.state}`;
  chip.textContent = ESTADOS[account.state] || account.state;
  situacion.appendChild(chip);
  const notas = [];
  if (account.unread > 0) notas.push(account.unread === 1 ? "1 sin leer" : `${account.unread} sin leer`);
  if (account.muted) notas.push("Silenciada");
  if (account.quietUntil) notas.push(`En silencio hasta ${account.quietUntil}`);
  if (account.first) notas.push("Se conecta al iniciar");
  else if (account.openAtStart) notas.push("Se conecta al iniciar, en segundo plano");
  if (notas.length) {
    const meta = document.createElement("span");
    meta.className = "meta";
    meta.textContent = notas.join(" · ");
    situacion.appendChild(meta);
  }
  texto.append(nombre, situacion);

  // «Abrir» es lo que casi siempre se viene a hacer: va en la primera fila.
  const enError = account.state === "error";
  const abrir = boton(enError ? "Reintentar" : "Abrir", `${account.id}:abrir`, () =>
    ordenDeCuenta(account, `${account.id}:abrir`, enError ? "retry_account" : "open_account", {}, enError ? "No se pudo recargar" : "No se pudo abrir")
  , "primary open");
  abrir.setAttribute("aria-label", `${enError ? "Reintentar" : "Abrir"} ${account.name}`);

  const desplegado = opcionesAbiertas.has(account.id);
  const mas = document.createElement("button");
  mas.type = "button";
  mas.className = "more";
  mas.dataset.key = `${account.id}:mas`;
  mas.setAttribute("aria-expanded", String(desplegado));
  mas.setAttribute("aria-controls", `opts-${account.id}`);
  mas.setAttribute("aria-label", `Más opciones de ${account.name}`);
  mas.title = "Más opciones";
  mas.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="5" cy="12" r="1.6"/><circle cx="12" cy="12" r="1.6"/><circle cx="19" cy="12" r="1.6"/></svg>';
  mas.addEventListener("click", () => {
    if (opcionesAbiertas.has(account.id)) {
      opcionesAbiertas.delete(account.id);
      if (renombrando === account.id) renombrando = null;
      if (eliminando === account.id) eliminando = null;
    } else {
      opcionesAbiertas.add(account.id);
    }
    pintarCuentas();
    listEl.querySelector(`[data-key="${account.id}:mas"]`)?.focus();
    atenderRefrescoAplazado();
  });

  principal.append(avatar, texto, abrir, mas);
  li.appendChild(principal);

  if (enError && account.error) {
    const motivo = document.createElement("p");
    motivo.className = "status error";
    motivo.textContent = `No se pudo abrir: ${account.error}`;
    li.appendChild(motivo);
  }
  const fallo = fallosDeCuenta.get(account.id);
  if (fallo) {
    const caja = document.createElement("div");
    estado(caja, fallo.texto, "error", fallo.hacer ? { hacer: fallo.hacer } : null);
    li.appendChild(caja);
  }
  if (desplegado) li.appendChild(opcionesDeCuenta(account, index, todas));
  return li;
}

function pintarCuentas() {
  if (!cuentas) return;
  // Lo que se guardaba de cuentas que ya no están, fuera.
  const vivas = new Set(cuentas.map((c) => c.id));
  for (const id of [...opcionesAbiertas]) if (!vivas.has(id)) opcionesAbiertas.delete(id);
  for (const id of [...fallosDeCuenta.keys()]) if (!vivas.has(id)) fallosDeCuenta.delete(id);
  if (renombrando && !vivas.has(renombrando)) renombrando = null;
  if (eliminando && !vivas.has(eliminando)) eliminando = null;
  listEl.replaceChildren(...cuentas.map((acc, idx) => accountRow(acc, idx, cuentas)));
  emptyEl.hidden = cuentas.length > 0;
}

/** ¿Hay alguien escribiendo un nombre? Entonces la lista no se repinta. */
const escribiendoNombre = () => {
  const foco = document.activeElement;
  return !!foco && listEl.contains(foco) && foco.matches("input.rename");
};
let refrescoAplazado = false;
function atenderRefrescoAplazado() {
  if (!refrescoAplazado || escribiendoNombre()) return;
  refrescoAplazado = false;
  refresh();
}

/**
 * Lee las cuentas y las pinta. `foco`: clave (`data-key`) del control que
 * debe quedar enfocado; si no se da, se conserva el que lo tuviera.
 */
async function refresh({ foco = null } = {}) {
  const turno = ++turnoRefresco;
  const activo = document.activeElement;
  const clave = foco || (activo && listEl.contains(activo) ? activo.dataset.key : null);
  let lista;
  try {
    lista = await invoke("list_accounts");
    if (!Array.isArray(lista)) throw new Error("la lista de cuentas no es una lista");
  } catch (err) {
    console.error("list_accounts:", err);
    if (turno !== turnoRefresco) return;
    // No es «todavía no hay cuentas»: es que no se han podido leer.
    $("accounts-loading").hidden = true;
    emptyEl.hidden = true;
    $("accounts-error-text").textContent = `No se pudo cargar la lista de cuentas: ${err}`;
    $("accounts-error").hidden = false;
    return;
  }
  // Una respuesta que llega después de otra más nueva ya no vale.
  if (turno !== turnoRefresco) return;
  cuentas = lista;
  seguro('acceso a cuentas', aiAccounts);
  $("accounts-loading").hidden = true;
  $("accounts-error").hidden = true;
  pintarCuentas();
  if (clave) {
    const destino = listEl.querySelector(`[data-key="${CSS.escape(clave)}"]`);
    if (destino && !destino.disabled) destino.focus();
  }
  // Los horarios nombran cuentas: si no se están editando, se repintan.
  if (!franjasSucias) pintarFranjas();
  loadCleanups();
}

async function loadCleanups() {
  try {
    pintarLimpiezas(await invoke("get_pending_cleanups"));
  } catch (err) {
    console.error("get_pending_cleanups:", err);
  }
}

function pintarLimpiezas(pendientes) {
  const caja = $("cleanup-status");
  const cuantos = pendientes && pendientes.count ? pendientes.count : 0;
  caja.hidden = cuantos === 0;
  if (!cuantos) return;
  const motivos = (pendientes.errors || []).join("; ");
  $("cleanup-text").textContent =
    (cuantos === 1
      ? "Queda por borrar del disco el perfil de una cuenta eliminada."
      : `Quedan por borrar del disco los perfiles de ${cuantos} cuentas eliminadas.`) +
    (motivos ? ` Último intento: ${motivos}.` : " Se vuelve a intentar al arrancar Wrusp.");
}

function initAccounts() {
  $("accounts-retry").addEventListener("click", (ev) => ocupado(ev.currentTarget, () => refresh()));
  $("cleanup-retry").addEventListener("click", (ev) =>
    ocupado(ev.currentTarget, async () => {
      try {
        pintarLimpiezas(await invoke("retry_profile_cleanups"));
      } catch (err) {
        console.error("retry_profile_cleanups:", err);
        $("cleanup-text").textContent = `No se pudo limpiar: ${err}`;
      }
    })
  );

  formEl.addEventListener("submit", (ev) => {
    ev.preventDefault();
    const name = nameEl.value.trim();
    if (!name) return;
    ocupado($("add-submit"), async () => {
      const caja = $("add-status");
      let creada;
      try {
        creada = await invoke("add_account", { name });
      } catch (err) {
        console.error("add_account:", err);
        estado(caja, `No se pudo añadir la cuenta: ${err}`, "error");
        return;
      }
      nameEl.value = "";
      await refresh();
      // La cuenta existe aunque su vista no haya abierto. Hay que decirlo: lo
      // natural, si no, es volver a pulsar «Añadir» y acabar con dos.
      if (creada && creada.opened === false) {
        const abrir = async () => {
          try {
            await invoke("open_account", { id: creada.id });
            estado(caja, "");
          } catch (err) {
            estado(caja, `Cuenta «${creada.name}» creada, pendiente de abrir: ${err}`, "warn", {
              texto: "Reintentar abrir",
              hacer: abrir,
            });
          }
          await refresh();
        };
        estado(
          caja,
          `Cuenta «${creada.name}» creada, pendiente de abrir: ${creada.error || "no se pudo abrir su vista"}. No hace falta añadirla otra vez.`,
          "warn",
          { texto: "Reintentar abrir", hacer: abrir }
        );
      } else {
        estado(caja, "");
      }
    });
  });

  // Al dejar de escribir un nombre se atiende lo que hubiera quedado esperando.
  listEl.addEventListener("focusout", () => setTimeout(atenderRefrescoAplazado, 0));
}

// Lo llama Rust cuando cambian las cuentas, su estado o sus no leídos, para
// que la lista no enseñe una foto vieja. Varias llamadas seguidas son una
// sola lectura, y nunca mientras se está escribiendo un nombre.
let avisoDeCambio = 0;
window.__wruspCuentasCambian = () => {
  clearTimeout(avisoDeCambio);
  avisoDeCambio = setTimeout(() => {
    if (escribiendoNombre()) {
      refrescoAplazado = true;
      return;
    }
    refresh();
    loadNotifications();
  }, 80);
};

// Lo llama Rust cuando se pulsa «+» en la barra lateral. El campo puede estar
// en un panel que no se ve, así que primero se enseña el suyo. Si la vista se
// acaba de crear, la orden llega antes que este script y solo deja la marca
// `__wruspQuiereAlta`, que se atiende al arrancar (ver `init`).
window.__wruspFocusAdd = () => {
  window.__wruspQuiereAlta = false;
  showPanel("cuentas");
  nameEl.focus();
  nameEl.select();
};

// ── Copia de preferencias ───────────────────────────────
/** El fichero cuya vista previa está en pantalla: { path, token }. */
let importacion = null;

function cerrarVistaPrevia() {
  importacion = null;
  $("prefs-preview").hidden = true;
}

function initPrefs() {
  $("prefs-export").addEventListener("click", (ev) =>
    ocupado(ev.currentTarget, async () => {
      const caja = $("prefs-export-status");
      let dir;
      try {
        dir = await invoke("pick_folder");
      } catch (err) {
        estado(caja, `No se pudo abrir el selector de carpetas: ${err}`, "error");
        return;
      }
      if (!dir) return;
      try {
        const ruta = await invoke("export_preferences", { dir });
        estado(caja, `Preferencias exportadas en ${ruta}`, "ok");
      } catch (err) {
        estado(caja, `No se pudo exportar: ${err}`, "error");
      }
    })
  );

  $("prefs-import").addEventListener("click", (ev) =>
    ocupado(ev.currentTarget, async () => {
      const caja = $("prefs-import-status");
      cerrarVistaPrevia();
      let path;
      try {
        path = await invoke("pick_preferences_file");
      } catch (err) {
        estado(caja, `No se pudo abrir el selector de ficheros: ${err}`, "error");
        return;
      }
      if (!path) return;
      let previa;
      try {
        previa = await invoke("preview_preferences_import", { path });
      } catch (err) {
        // Versión desconocida, fichero que no es de Wrusp…: no se toca nada.
        estado(caja, `No se puede importar ${path}: ${err}. No se ha cambiado nada.`, "error");
        return;
      }
      estado(caja, "");
      importacion = { path, token: previa.token };
      const cambios = previa.changes || [];
      $("prefs-preview-title").textContent =
        (previa.exportedWith ? `Exportado con Wrusp ${previa.exportedWith}. ` : "") +
        (cambios.length ? "Al aplicarlo cambiaría esto:" : "No cambiaría nada: ya está todo igual.");
      const lista = (id, lineas) =>
        $(id).replaceChildren(
          ...lineas.map((linea) => {
            const li = document.createElement("li");
            li.textContent = linea;
            return li;
          })
        );
      lista("prefs-preview-changes", cambios);
      lista("prefs-preview-notes", previa.notes || []);
      $("prefs-apply").hidden = cambios.length === 0;
      $("prefs-preview").hidden = false;
      (cambios.length ? $("prefs-apply") : $("prefs-cancel")).focus();
    })
  );

  $("prefs-cancel").addEventListener("click", () => {
    cerrarVistaPrevia();
    $("prefs-import").focus();
  });

  $("prefs-apply").addEventListener("click", (ev) =>
    ocupado(ev.currentTarget, async () => {
      if (!importacion) return;
      const caja = $("prefs-import-status");
      try {
        await invoke("apply_preferences_import", importacion);
        cerrarVistaPrevia();
        estado(caja, "Preferencias importadas.", "ok");
        await recargarTodo();
      } catch (err) {
        estado(caja, `No se importó nada: ${err}. La configuración sigue como estaba.`, "error");
      }
      $("prefs-import").focus();
    })
  );
}

// ── Diagnóstico ─────────────────────────────────────────
// No se pide al arrancar: lanza `gst-inspect-1.0` y mide carpetas enteras.
// Se consulta la primera vez que se abre su panel y cuando se pide.
let diagnosticoPedido = false;

function pintarCodec(id, presencia, nombre, textos) {
  const caja = $(id);
  const detalle = $(`${id}-detail`);
  const [texto, clase, explicacion] = textos[presencia] || ["Sin datos", "", ""];
  caja.textContent = texto;
  caja.className = `diag-status${clase ? " " + clase : ""}`;
  if (detalle) detalle.textContent = explicacion.replace("{nombre}", nombre || "");
}

function sinDiagnostico() {
  for (const id of ["diag-h264", "diag-aac"]) {
    $(id).textContent = "Sin datos";
    $(id).className = "diag-status";
    $(`${id}-detail`).textContent = "";
  }
  for (const id of ["diag-webkit", "diag-os", "diag-profiles", "diag-logs"]) $(id).textContent = "—";
}

/** Devuelve si se pudo consultar. */
async function loadDiagnostics() {
  diagnosticoPedido = true;
  let diag;
  try {
    diag = await invoke("get_diagnostics");
  } catch (err) {
    console.error("get_diagnostics:", err);
    // Lo que hubiera en pantalla era de otra consulta: fuera, o se leería
    // como si fuera de ahora.
    sinDiagnostico();
    estado($("diag-status"), `No se pudo consultar el diagnóstico: ${err}`, "error", {
      hacer: loadDiagnostics,
    });
    return false;
  }
  estado($("diag-status"), "");
  const INSTALA = "Instala gstreamer1-plugin-libav / gstreamer1.0-libav";
  const SIN_INSPECTOR =
    "No se pudo comprobar: falta gst-inspect-1.0 (gstreamer1-plugins-base-tools / gstreamer1.0-tools).";
  // openh264 solo sabe el perfil Baseline, y los vídeos de móvil suelen ser
  // Main o High: con él, «disponible» en verde prometía lo que no hay.
  const limitado = diag.h264 === "ok" && String(diag.h264DecoderName || "").startsWith("openh264");
  pintarCodec("diag-h264", limitado ? "limitado" : diag.h264, diag.h264DecoderName, {
    ok: ["Disponible", "ok", "{nombre}"],
    limitado: [
      "Limitado",
      "warn",
      "openh264dec solo decodifica el perfil Baseline: muchos vídeos de móvil no se verán. " + INSTALA,
    ],
    missing: ["No detectado", "error", INSTALA],
    unchecked: ["No comprobado", "", SIN_INSPECTOR],
  });
  // «No comprobado» no es «no está», y ninguno de los dos es un «disponible»
  // en verde: el informe técnico dice lo mismo con las mismas palabras.
  pintarCodec("diag-aac", diag.aac, diag.aacDecoderName, {
    ok: ["Disponible", "ok", "{nombre}"],
    missing: [
      "No detectado",
      "warn",
      "Las notas de voz y el sonido de los vídeos pueden no oírse. " + INSTALA,
    ],
    unchecked: ["No comprobado", "", SIN_INSPECTOR],
  });
  $("diag-webkit").textContent = diag.webkitVersion;
  $("diag-os").textContent = diag.osInfo;
  $("diag-profiles").textContent = formatBytes(diag.profilesSize);
  $("diag-logs").textContent = formatBytes(diag.logSize);
  return true;
}

// ── Visor del registro ──────────────────────────────────
// Antes había que salir de Wrusp, abrir la carpeta y buscar `wrusp.log` en un
// editor. Se leen solo las últimas líneas: el fichero llega a varios megas.
const LOG_LINEAS = 300;

/** Qué deja pasar cada filtro. Se comparan en minúsculas. */
const LOG_FILTROS = {
  todo: () => true,
  wrusp: (l) => l.includes("wrusp:"),
  medios: (l) =>
    /v[íi]deo|medio|gstreamer|qtdemux|h264|avdec|codec|c[óo]dec|blob|data:|mediaload/.test(l),
  red: (l) => /websocket|csp|content security|network|http|connect|tls/.test(l),
  errores: (l) => /error|fallo|critical|warning|panic|refused/.test(l),
};

/** `null`: no hay una lectura buena que enseñar. */
let logCrudo = null;

function pintarRegistro() {
  const salida = $("log-lines");
  const resumen = $("log-summary");
  if (logCrudo === null) return;
  const filtro = LOG_FILTROS[$("log-filter").value] || LOG_FILTROS.todo;
  const busqueda = $("log-search").value.trim().toLowerCase();

  const todas = logCrudo ? logCrudo.split("\n") : [];
  const mostradas = todas.filter((linea) => {
    const minuscula = linea.toLowerCase();
    return filtro(minuscula) && (!busqueda || minuscula.includes(busqueda));
  });
  // `textContent`, nunca `innerHTML`: el registro trae texto de WhatsApp y de
  // la consola de la página, y no tiene por qué interpretarse como marcado.
  salida.textContent = mostradas.join("\n") || "(nada que coincida)";
  salida.scrollTop = salida.scrollHeight;
  resumen.textContent = todas.length
    ? `Mostrando ${mostradas.length} de las últimas ${todas.length} líneas.`
    : "El registro está vacío.";
}

async function cargarRegistro() {
  const resumen = $("log-summary");
  resumen.textContent = "Leyendo…";
  try {
    logCrudo = await invoke("get_log_tail", { lines: LOG_LINEAS });
    if (typeof logCrudo !== "string") logCrudo = "";
    $("log-copy").disabled = false;
    pintarRegistro();
  } catch (err) {
    // Lo que había era de una lectura anterior: dejarlo a la vista, y
    // copiable, haría pasar por actual un registro viejo.
    logCrudo = null;
    $("log-lines").textContent = "";
    $("log-copy").disabled = true;
    resumen.textContent = `No se pudo leer el registro: ${err}. Pulsa «Actualizar» para volver a intentarlo.`;
    console.error("get_log_tail:", err);
  }
}

// ── Medios de diagnóstico ───────────────────────────────
let medios = null;

function seleccionados() {
  return [...document.querySelectorAll("#media-list input:checked")].map((c) => c.value);
}

function actualizarBorrado() {
  $("media-delete").disabled = seleccionados().length === 0;
  $("media-confirm").hidden = true;
}

function pintarMedios() {
  if (!medios) return;
  const ficheros = medios.files || [];
  $("media-forced").hidden = !medios.forced;
  $("media-forced").textContent = medios.forced
    ? `La variable de entorno ${medios.variable} está definida: se siguen guardando vídeos aunque el interruptor esté apagado, hasta que Wrusp se reinicie sin ella.`
    : "";
  const activo = medios.enabled || medios.forced;
  $("media-summary").textContent =
    `${activo ? "Guardado activo" : "Guardado apagado"} · ${medios.saved} de ${medios.max} en esta sesión · ` +
    (ficheros.length
      ? `${ficheros.length === 1 ? "1 fichero" : ficheros.length + " ficheros"}, ${formatBytes(medios.totalBytes)}, en ${medios.dir}`
      : `ningún fichero en ${medios.dir}`);
  $("media-list").replaceChildren(
    ...ficheros.map((fichero) => {
      const li = document.createElement("li");
      const etiqueta = document.createElement("label");
      const casilla = document.createElement("input");
      casilla.type = "checkbox";
      casilla.value = fichero.name;
      casilla.addEventListener("change", actualizarBorrado);
      const nombre = document.createElement("span");
      nombre.className = "media-name";
      nombre.textContent = fichero.name;
      const datos = document.createElement("span");
      datos.className = "meta";
      datos.textContent = `${formatBytes(fichero.bytes)} · ${fichero.age}${fichero.modified ? " (" + fichero.modified + ")" : ""}`;
      etiqueta.append(casilla, nombre, datos);
      li.appendChild(etiqueta);
      return li;
    })
  );
  actualizarBorrado();
}

async function loadMedia() {
  try {
    medios = await invoke("get_failed_media");
    estado($("media-status"), "");
  } catch (err) {
    console.error("get_failed_media:", err);
    estado($("media-status"), `No se pudieron leer los medios de diagnóstico: ${err}`, "error", {
      hacer: loadMedia,
    });
    return;
  }
  pintarMedios();
}

function initDiagnostics() {
  alAbrir.diagnostico = () => {
    if (diagnosticoPedido) return;
    loadDiagnostics();
    loadMedia();
  };

  $("refresh-diagnostics").addEventListener("click", (ev) =>
    ocupado(ev.currentTarget, async () => {
      // Solo se dice «actualizado» si se ha actualizado.
      if (await loadDiagnostics()) aviso("Diagnóstico actualizado");
    })
  );

  $("clear-gst-cache").addEventListener("click", (ev) =>
    ocupado(ev.currentTarget, async () => {
      const caja = $("gst-status");
      estado(caja, "Limpiando…");
      try {
        const borrados = await invoke("clear_gstreamer_cache");
        estado(
          caja,
          borrados
            ? `Caché de GStreamer borrada (${borrados === 1 ? "1 fichero" : borrados + " ficheros"}). Reinicia Wrusp para que se vuelva a generar.`
            : "No había caché de GStreamer que borrar.",
          "ok"
        );
        if (borrados) aviso("Caché de GStreamer borrada");
        await loadDiagnostics();
      } catch (err) {
        estado(caja, `No se pudo borrar la caché: ${err}`, "error");
      }
    })
  );

  $("copy-report").addEventListener("click", (ev) =>
    ocupado(ev.currentTarget, async () => {
      try {
        const informe = await invoke("diagnostic_report");
        await invoke("copy_text", { text: informe });
        estado($("report-status"), "");
        aviso("Informe copiado: pégalo en la incidencia");
      } catch (err) {
        console.error("diagnostic_report:", err);
        estado($("report-status"), `No se pudo copiar el informe: ${err}`, "error");
      }
    })
  );

  // El registro se lee al desplegarlo, no al abrir ajustes: leer megas de
  // fichero para algo que casi nadie mira es trabajo por nada.
  const visor = $("log-viewer");
  visor.addEventListener("toggle", () => {
    if (visor.open && logCrudo === null) cargarRegistro();
  });
  $("log-refresh").addEventListener("click", (ev) => ocupado(ev.currentTarget, cargarRegistro));
  $("log-filter").addEventListener("change", pintarRegistro);
  $("log-search").addEventListener("input", pintarRegistro);
  $("log-copy").addEventListener("click", (ev) =>
    ocupado(ev.currentTarget, async () => {
      if (logCrudo === null) return;
      try {
        await invoke("copy_text", { text: $("log-lines").textContent });
        aviso("Registro copiado al portapapeles");
      } catch (err) {
        console.error("copy_text:", err);
        $("log-summary").textContent = `No se pudo copiar el registro: ${err}`;
      }
    })
  );

  $("media-open").addEventListener("click", (ev) =>
    ocupado(ev.currentTarget, async () => {
      try {
        await invoke("open_failed_media_dir");
        estado($("media-status"), "");
      } catch (err) {
        estado($("media-status"), String(err), "error");
      }
    })
  );
  $("media-refresh").addEventListener("click", (ev) => ocupado(ev.currentTarget, loadMedia));
  $("media-delete").addEventListener("click", () => {
    const nombres = seleccionados();
    if (!nombres.length || !medios) return;
    const bytes = (medios.files || [])
      .filter((f) => nombres.includes(f.name))
      .reduce((suma, f) => suma + f.bytes, 0);
    $("media-confirm-text").textContent =
      `¿Borrar ${nombres.length === 1 ? "1 fichero" : nombres.length + " ficheros"} (${formatBytes(bytes)})? No se puede deshacer. Lo demás de la carpeta no se toca.`;
    $("media-confirm").hidden = false;
    $("media-confirm-no").focus();
  });
  $("media-confirm-no").addEventListener("click", () => {
    $("media-confirm").hidden = true;
    $("media-delete").focus();
  });
  $("media-confirm-yes").addEventListener("click", (ev) =>
    ocupado(ev.currentTarget, async () => {
      const names = seleccionados();
      if (!names.length) return;
      try {
        const resultado = await invoke("delete_failed_media", { names });
        medios = resultado.state;
        pintarMedios();
        const fallos = resultado.errors || [];
        estado(
          $("media-status"),
          fallos.length
            ? `Borrados: ${resultado.deleted}. Sin borrar: ${fallos.join("; ")}`
            : `${resultado.deleted === 1 ? "1 fichero borrado" : resultado.deleted + " ficheros borrados"}.`,
          fallos.length ? "error" : "ok"
        );
      } catch (err) {
        console.error("delete_failed_media:", err);
        estado($("media-status"), `No se pudo borrar: ${err}`, "error");
      }
      $("media-refresh").focus();
    })
  );
}

// ── Todo otra vez ───────────────────────────────────────
// Tras recuperar la configuración o importar preferencias, lo que hay en
// pantalla es de la configuración anterior.
async function recargarTodo() {
  await Promise.all([
    loadConfigHealth(),
    refresh(),
    loadTheme(),
    loadIconPicker(),
    loadFolders(),
    loadToggles(),
    loadAi(),
    loadNotifications(),
  ]);
  if (diagnosticoPedido) {
    loadDiagnostics();
    loadMedia();
  }
}

// ── Arranque ────────────────────────────────────────────
(function init() {
  seguro("menú", initNav);
  seguro("configuración", initConfigHealth);
  seguro("cuentas", initAccounts);
  seguro("tema", initTheme);
  seguro("iconos", initIconPicker);
  seguro("carpetas", initFolders);
  seguro("interruptores", initToggles);
  seguro("avisos", initNotifications);
  seguro("integración con IA", initAi);
  seguro("copia", initPrefs);
  seguro("diagnóstico", initDiagnostics);
  seguro("acerca de", initAbout);

  let recordado = null;
  try {
    recordado = localStorage.getItem("wrusp-panel");
  } catch {
    recordado = null;
  }
  showPanel(recordado || PANEL_POR_DEFECTO);
  if (window.__wruspQuiereAlta) window.__wruspFocusAdd();

  // Las cuentas, lo primero: es a lo que se viene. Lo demás, cada cosa por su
  // lado; ninguna espera a otra ni la arrastra si falla.
  refresh();
  loadConfigHealth();
  loadTheme();
  loadFolders();
  loadToggles();
  loadAi();
  loadNotifications();
  loadAbout();
  loadIconPicker();
})();
