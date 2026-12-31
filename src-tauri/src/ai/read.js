// Función autocontenida para eval_with_callback. En read_media y
// send_message el resultado intermedio lo consumen media.js y send.js dentro
// de la página. No se abre ningún chat ni se carga historial. Solo se pide
// un archivo a WhatsApp en read_media y con el permiso de descarga.
(function readWrusp(request, origin) {
  "use strict";
  const {action, params: p} = request;
  if (location.origin !== origin || window !== window.top) return {error: "origin"};

  const listing = ["list_chats", "list_groups", "get_unread"].includes(action);
  const unreadOnly = p.unread || action === "get_unread";
  const limit = p.limit || 50;
  const offset = p.offset || 0;
  const needle = p.query?.toLowerCase();
  const main = document.querySelector("#main");
  const side = document.querySelector("#pane-side");
  const titleOf = node => (node?.getAttribute("title") || node?.textContent || "").trim();
  const bar = main?.querySelector("header");
  const header = titleOf(bar?.querySelector('[data-testid="conversation-info-header-chat-title"]') ||
    bar?.querySelector("span[title]") || bar?.querySelector('[dir="auto"]'));
  // Las cuentas y chats llevan _serialized. Las claves de mensaje ya no, y su
  // forma completa solo la da toString().
  const keyOf = value => typeof value === "string" ? value : value?._serialized ||
    (value && value.toString !== Object.prototype.toString ? String(value) : undefined);
  const pad = n => String(n).padStart(2, "0");
  const localDay = date => date.getFullYear() + "-" + pad(date.getMonth()+1) + "-" + pad(date.getDate());
  const count = n => Number.isInteger(n) && n > 0 ? Math.min(n, 1000000) : n === -1 ? 1 : 0;
  const protectedChat = chat => !!(chat.isLocked || chat.locked || chat.isChatLocked || chat.chatLock ||
    chat.isHidden || chat.ephemeralDuration > 0 || chat.isEphemeral);
  const protectedNames = new Set();
  const protectedItem = '[data-icon*="view-once"], [data-icon*="ephemeral"], [data-icon*="disappearing"], [data-icon*="chat-lock"]';

  // Si WhatsApp ya tiene modelos de chat en memoria se pueden consultar sin
  // cambiar lo que ve el usuario. Exclusivamente colecciones locales. Nunca
  // usar find(), fetchMessages() ni ninguna operación de sincronización.
  function loadedChats() {
    try {
      if (typeof window.require !== "function") return [];
      // WhatsApp sirve a la vez versiones con y sin el módulo antiguo, y
      // require lanza una excepción si no existe.
      let collection;
      try { collection = window.require("WAWebChatCollection")?.ChatCollection; } catch { /* la anterior */ }
      collection ||= window.require("WAWebCollections")?.Chat;
      const list = collection?.getModelsArray?.();
      if (!Array.isArray(list)) return [];
      const chats = [];
      for (const chat of list.slice(0, 10000)) {
        const id = keyOf(chat.id);
        if (!id || !/@(g\.us|c\.us|s\.whatsapp\.net|lid)$/.test(id)) continue;
        const name = [chat.formattedTitle, chat.name, chat.contact?.name, chat.contact?.formattedName,
          chat.contact?.pushname, id].find(s => typeof s === "string" && s.trim());
        if (protectedChat(chat)) {
          protectedNames.add(name.trim());
          continue;
        }
        chats.push({id, name: name.trim(), group: id.endsWith("@g.us"), unread: count(chat.unreadCount), model: chat});
      }
      return chats;
    } catch { return []; }
  }

  // Si la página cambia su implementación, queda la interfaz que está
  // mostrando: filas de conversaciones y el texto del panel principal.
  function visibleChats() {
    const rows = side?.querySelectorAll('[role="row"], [role="listitem"]') || [];
    const chats = [];
    for (const row of rows) {
      if (row.closest('[hidden], [aria-hidden="true"]')) continue;
      const name = titleOf(row.querySelector("span[title], [dir=auto][title]"));
      if (row.querySelector(protectedItem)) protectedNames.add(name);
      if (!name || protectedNames.has(name)) continue;
      const badge = [...row.querySelectorAll("[aria-label]")].find(node =>
        /unread|sin leer|no le[ií]d|non lu|ungelesen|não lid/i.test(node.getAttribute("aria-label")));
      const label = badge?.getAttribute("aria-label") || "";
      const unread = badge ? count(Number(label.match(/\d+/)?.[0] || 1)) : 0;
      const group = row.querySelector('[data-icon*="group"], [data-testid*="group"]') ? true : null;
      chats.push({id: name, name, unread, group});
    }
    return chats;
  }

  function textOf(node) {
    // Conserva saltos de línea y emojis, fuera de citas y vistas previas.
    const copy = node.cloneNode(true);
    for (const el of copy.querySelectorAll('br, img[alt]')) {
      el.replaceWith(document.createTextNode(el.tagName === "BR" ? "\n" : el.alt));
    }
    return copy.textContent.trim();
  }

  function domDate(meta, row) {
    const iso = row.querySelector("time[datetime]")?.getAttribute("datetime");
    if (iso) return new Date(iso);
    const date = meta.match(/(\d{1,4})[./-](\d{1,2})[./-](\d{1,4})/);
    const clock = meta.match(/(\d{1,2}):(\d{2})(?::(\d{2}))?\s*([ap])?\.?\s*m?\.?/i);
    if (!date || !clock) return null;
    const us = +date[2] > 12 || (+date[1] <= 12 && /^en-US/i.test(document.documentElement.lang || navigator.language));
    const [y, m, d] = date[1].length === 4 ? [+date[1],+date[2],+date[3]] :
      [Number(date[3]) + (date[3].length === 2 ? 2000 : 0), +date[us ? 1 : 2], +date[us ? 2 : 1]];
    let h = +clock[1];
    if (clock[4]) h = h%12 + (clock[4].toLowerCase() === "p" ? 12 : 0);
    const result = new Date(y, m-1, d, h, +clock[2], +(clock[3] || 0));
    return result.getMonth() === m-1 && result.getDate() === d ? result : null;
  }

  const messages = [];
  function add(chat, id, text, outgoing, author, date, attachment) {
    if (typeof text !== "string" || (!attachment && !text.trim())) return;
    if (needle && !text.toLowerCase().includes(needle) &&
        !attachment?.filename?.toLowerCase().includes(needle)) return;
    if (!date || !Number.isFinite(date.getTime())) date = null;
    if (p.since && (!date || localDay(date) < p.since)) return;
    messages.push({id: typeof id === "string" && id ? id : null, chat_id: chat.id, chat:chat.name, text, outgoing, sender: outgoing ? "Yo" :
      (typeof author === "string" && author) || (chat.group ? "Participante" : chat.name),
      timestamp: date?.toISOString() || null, attachment});
  }

  const kinds = new Map([["image","image"],["sticker","image"],["video","video"],["ptv","video"],
    ["audio","audio"],["ptt","audio"],["document","document"]]);
  const messageId = m => keyOf(m.id) || m.id?.id;
  // En el DOM y en versiones anteriores puede figurar solo la parte corta.
  const findMessage = (chat,id) => {
    const list = chat.model.msgs?.getModelsArray?.() || [];
    const matches = list.slice(-30000).filter(m => messageId(m) === id || m.id?.id === id);
    return matches.length === 1 && !excluded(matches[0],chat) ? matches[0] : null;
  };
  const excluded = (m,chat) => m.isViewOnce || m.isViewOnceV2 || m.mediaData?.isViewOnce ||
    m.isEphemeral || m.ephemeralDuration > 0 || m.isRevoked || m.isStatus ||
    (m.id?.remote && keyOf(m.id.remote) !== chat.id);

  function mediaSource(m, read) {
    const data = m.mediaData;
    const opaque = data?.mediaBlob;
    const blob = opaque instanceof Blob ? opaque : opaque?.getBlob?.();
    if (blob instanceof Blob) return blob;
    // Solo la caché en memoria de la página. No se devuelve su clave.
    const hash = data?.filehash || m.filehash;
    if (hash) {
      try {
        const cache = window.require("WAWebMediaInMemoryBlobCache")?.InMemoryMediaBlobCache;
        if (cache?.has(hash)) {
          if (!read) return true;
          const cached = cache.get(hash);
          if (cached instanceof Blob) return cached;
        }
      } catch { /* queda la URL local del objeto */ }
    }
    const url = data?.renderableUrl;
    return typeof url === "string" && url.startsWith("blob:" + origin + "/") ? url : null;
  }

  // La orden que da el visor al abrir el archivo. No enseña nada en pantalla ni
  // marca el chat como leído. Si WhatsApp ya lo está bajando, se une a esa
  // descarga, y si caducó en sus servidores se lo vuelve a pedir al móvil. No
  // lanza error al fallar: hay que mirar si el archivo ha quedado cargado.
  async function download(m) {
    const reason = window.require("WAWebWamEnumWebcRmrReasonCode").WEBC_RMR_REASON_CODE.MEDIA_VIEWER;
    await m.downloadMedia({downloadEvenIfExpensive:true, isUserInitiated:true, rmrReason:reason});
    return mediaSource(m,true) || {error:gone(m) ? "media_gone" : "download_failed"};
  }
  // Al terminar una descarga, mediaData se pone al día un instante después.
  const gone = m => [m.mediaObject?.downloadStage, m.mediaData?.mediaStage].includes("ERROR_MISSING");
  const canDownload = m => !!request.download && typeof m.downloadMedia === "function";

  function describe(m,kind) {
    const data = m.mediaData;
    const number = n => Number.isSafeInteger(+n) && +n > 0 ? +n : null;
    const filename = m.filename || data?.filename;
    const mime = (m.mimetype || data?.mimetype || "").split(";")[0].trim().toLowerCase();
    // El cuerpo de un adjunto suele ser una miniatura en base64, jamás texto.
    const preview = (kind === "image" || kind === "video") && (data?.preview || m.body);
    const hasPreview = typeof preview === "string" && preview.length <= 1024*1024 &&
      /^(?:\/9j\/|iVBORw0KGgo)/.test(preview);
    const source = mediaSource(m,action === "read_media");
    const attachment = {
      id:messageId(m), kind, mime_type:mime || "application/octet-stream",
      filename:typeof filename === "string" ? filename.slice(0,512) : null,
      size:number(m.size || data?.size || source?.size), duration:number(m.duration || data?.duration),
      voice_note:m.type === "ptt", available:!!source,
      downloadable:!source && canDownload(m) && !gone(m), preview_available:hasPreview
    };
    return {attachment, source, preview:hasPreview ? preview : null};
  }

  function addModel(chat, message) {
    if (excluded(message,chat)) return;
    let text = message.body, attachment;
    if (message.type !== "chat") {
      const kind = kinds.get(message.type);
      if (!request.media.includes(kind) || !messageId(message)) return;
      attachment = describe(message,kind).attachment;
      text = typeof message.caption === "string" ? message.caption : "";
    }
    const date = typeof message.t === "number" ? new Date(message.t * 1000) : null;
    add(chat,messageId(message),text,!!(message.id?.fromMe ?? message.fromMe),
      message.notifyName || keyOf(message.author),date,attachment);
  }

  function readMedia(chat) {
    const message = findMessage(chat,p.id);
    if (!message) return {error:"not_loaded"};
    const kind = kinds.get(message.type);
    if (!kind || !request.media.includes(kind)) return {error:"media_denied"};
    const result = {chat_id:chat.id, ...describe(message,kind)};
    // En un grupo suspendido WhatsApp abriría un diálogo en vez de bajarlo.
    if (!result.source && canDownload(message) && !chat.model.isSuspendedOrTerminated?.()) {
      result.download = () => download(message);
    }
    return result;
  }

  function sendTarget(chat) {
    if (!p.reply_to) return {chat};
    const quoted = findMessage(chat,p.reply_to);
    return quoted ? {chat, quoted} : {error:"reply_missing"};
  }

  function readPanel(chat) {
    if (!main || !header || chat.name !== header || protectedNames.has(header) ||
        bar?.querySelector(protectedItem)) return false;
    const rows = main.querySelectorAll('.message-in, .message-out, [data-id^="true_"], [data-id^="false_"]');
    const seen = new Set();
    // Solo enriquecer filas visibles cuyo id completo coincide. Sin modelo
    // no se puede descartar con fiabilidad la visualización única.
    const models = new Map();
    for (const m of chat.model?.msgs?.getModelsArray?.()?.slice(-30000) || []) {
      for (const key of [messageId(m), m.id?.id]) if (key) models.set(key,m);
    }
    for (const row of rows) {
      const wrapper = row.closest("[data-id]") || row;
      if (wrapper.querySelector(protectedItem) || row.closest('[hidden], [aria-hidden="true"]')) continue;
      const model = models.get(wrapper.getAttribute("data-id"));
      if (model && (model.type !== "chat" || excluded(model,chat))) {
        if (!seen.has(model)) addModel(chat,model);
        seen.add(model);
        continue;
      }
      if (!model && wrapper.querySelector('video, audio, img[src]:not([alt]), [data-icon*="video"], [data-icon*="document"], [data-testid*="image-thumb"]')) continue;
      const content = row.matches("[data-pre-plain-text]") ? row : row.querySelector("[data-pre-plain-text]");
      if (!content || seen.has(content)) continue;
      seen.add(content);
      const text = content?.querySelector("span.selectable-text, span[data-testid=selectable-text]");
      if (!text) continue;
      const meta = content.getAttribute("data-pre-plain-text");
      const author = meta.match(/\]\s*(.+?):\s*$/)?.[1];
      const outgoing = !!content.closest('.message-out, [data-id^="true_"]');
      add(chat, model ? messageId(model) : wrapper.getAttribute("data-id"), textOf(text), outgoing, author, domDate(meta,row));
    }
    return rows.length > 0;
  }

  function readModels(chat, budget) {
    const messages = chat.model.msgs?.getModelsArray?.();
    if (!Array.isArray(messages)) return 0;
    for (const message of messages.slice(-budget)) addModel(chat,message);
    return Math.min(messages.length,budget);
  }

  try {
    let chats = loadedChats();
    let source = chats.length ? "memory" : "dom";
    if (source === "dom") {
      if (!side && !main) return {error:"unavailable"};
      chats = visibleChats();
    }
    if (listing) {
      const filtered = chats.filter(c => (!unreadOnly || c.unread > 0) && (action !== "list_groups" || c.group));
      const rows = filtered.slice(offset,offset+limit).map(({id,name,unread,group}) => ({id,name,unread,group}));
      return {source, chats:rows, more: offset + limit < filtered.length};
    }

    // Para el chat actual solo se lee el panel abierto. Nunca elegir una
    // conversación homónima de la colección por el título del encabezado.
    if (source === "dom" && action === "read_media") return {error:"not_loaded"};
    if (source === "dom" && action === "send_message") return {error:"send_unsupported"};
    if (p.current || source === "dom") {
      if (!header) return {error: "no_chat"};
      if (p.chat && header !== p.chat) return {error:"not_loaded"};
      if (protectedNames.has(header)) return {error:"protected"};
      if (!p.current && chats.filter(c => c.name === header).length > 1) return {error:"ambiguous"};
      const matching = chats.filter(c => c.name === header);
      const panel = matching.length === 1 ? matching[0] : {id:header,name:header,group:null};
      if (!readPanel(panel)) return {error:"not_loaded"};
      source = "dom";
    } else {
      let selected = chats;
      if (p.chat) {
        const exact = chats.find(c => c.id === p.chat);
        selected = exact ? [exact] : chats.filter(c => c.name === p.chat);
        if (selected.length > 1) return {error:"ambiguous"};
        if (selected.length === 0) return {error:"not_loaded"};
      }
      if (action === "read_media") return readMedia(selected[0]);
      if (action === "send_message") return sendTarget(selected[0]);
      let budget = 30000;
      let loaded = 0;
      for (const chat of selected) {
        const used = readModels(chat,budget);
        loaded += used;
        budget -= used;
        if (!budget) break;
      }
      if (!loaded) {
        const chat = selected.find(c => c.name === header);
        if (!chat || chats.filter(c => c.name === header).length !== 1 || !readPanel(chat)) {
          return {error:"not_loaded"};
        }
        source = "dom";
      } else if (selected.length > 1) {
        messages.sort((a,b) => (a.timestamp || "").localeCompare(b.timestamp || ""));
      }
    }
    const end = Math.max(0, messages.length - offset);
    const page = [];
    let left = 300000; // cota en caracteres, además del límite del transporte
    for (let i=end-1; i>=0 && page.length<limit; i--) {
      const m = messages[i];
      if (page.length && left < Math.min(m.text.length,16000)) break;
      m.truncated = m.text.length > 16000;
      if (m.truncated) m.text = m.text.slice(0,16000).replace(/[\uD800-\uDBFF]$/, "");
      left -= m.text.length;
      page.push(m);
    }
    return {source, messages:page.reverse(), more:end > page.length};
  } catch {
    return {error:"unavailable"};
  }
})
