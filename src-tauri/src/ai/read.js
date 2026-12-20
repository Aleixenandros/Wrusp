// Función autocontenida para eval_with_callback. Solo devuelve texto y
// metadatos seleccionados. No instala observadores, no abre conversaciones,
// no carga historial ni hace peticiones de red.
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
  const keyOf = value => typeof value === "string" ? value : value?._serialized;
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
      const list = window.require("WAWebCollections")?.Chat?.getModelsArray?.();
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
  function add(chat, text, outgoing, author, date) {
    if (typeof text !== "string" || !text.trim() || (needle && !text.toLowerCase().includes(needle))) return;
    if (!date || !Number.isFinite(date.getTime())) date = null;
    if (p.since && (!date || localDay(date) < p.since)) return;
    messages.push({chat_id: chat.id, chat:chat.name, text, outgoing, sender: outgoing ? "Yo" :
      (typeof author === "string" && author) || (chat.group ? "Participante" : chat.name),
      timestamp: date?.toISOString() || null});
  }

  function readPanel(chat) {
    if (!main || !header || chat.name !== header || protectedNames.has(header) ||
        bar?.querySelector(protectedItem)) return false;
    const rows = main.querySelectorAll('.message-in, .message-out, [data-id^="true_"], [data-id^="false_"]');
    const seen = new Set();
    for (const row of rows) {
      if (row.querySelector(protectedItem) || row.closest('[hidden], [aria-hidden="true"]')) continue;
      const content = row.matches("[data-pre-plain-text]") ? row : row.querySelector("[data-pre-plain-text]");
      if (!content || seen.has(content)) continue;
      seen.add(content);
      const text = content?.querySelector("span.selectable-text, span[data-testid=selectable-text]");
      if (!text) continue;
      const meta = content.getAttribute("data-pre-plain-text");
      const author = meta.match(/\]\s*(.+?):\s*$/)?.[1];
      const outgoing = !!content.closest('.message-out, [data-id^="true_"]');
      add(chat, textOf(text), outgoing, author, domDate(meta,row));
    }
    return rows.length > 0;
  }

  function readModels(chat, budget) {
    const messages = chat.model.msgs?.getModelsArray?.();
    if (!Array.isArray(messages)) return 0;
    for (const message of messages.slice(-budget)) {
      if (message.type !== "chat" || message.isViewOnce || message.isViewOnceV2 || message.isEphemeral ||
          message.ephemeralDuration > 0 || message.isRevoked || message.isStatus) continue;
      if (message.id?.remote && keyOf(message.id.remote) !== chat.id) continue;
      const date = typeof message.t === "number" ? new Date(message.t * 1000) : null;
      add(chat,message.body,!!(message.id?.fromMe ?? message.fromMe),
        message.notifyName || keyOf(message.author),date);
    }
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
    if (p.current || source === "dom") {
      if (!header) return {error: "no_chat"};
      if (p.chat && header !== p.chat) return {error:"not_loaded"};
      if (protectedNames.has(header)) return {error:"protected"};
      if (!p.current && chats.filter(c => c.name === header).length > 1) return {error:"ambiguous"};
      const panel = {id:header,name:header,group:null};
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
