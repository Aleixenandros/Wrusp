// Recibe de read.js la conversación ya cargada y, si se responde, el mensaje
// citado. Envía con la misma función que usa la caja de texto de WhatsApp, sin
// abrir el chat ni tocar el borrador. El resultado se recoge aparte porque
// eval_with_callback no espera promesas en todos los motores.
(function sendText(target, text, key, deadline) {
  "use strict";
  if (target.error) return target;
  // La vista pudo estar parada. Si Rust ya ha dejado de esperar, no enviar a
  // destiempo un mensaje que quizá se haya vuelto a pedir.
  if (Date.now() > deadline) return {error:"send_expired"};
  const {chat, quoted} = target;
  let send, OK, canReply;
  try {
    send = window.require("WAWebSendTextMsgChatAction").sendTextMsgToChat;
    OK = window.require("WAWebSendMsgResultAction").SendMsgResult.OK;
    if (quoted) canReply = window.require("WAWebMsgReply").canReplyMsg;
  } catch { return {error:"send_unsupported"}; }
  if (typeof send !== "function" || OK === undefined || (quoted && typeof canReply !== "function")) {
    return {error:"send_unsupported"};
  }
  if (chat.model.canSend === false) return {error:"send_denied"};
  if (quoted && !canReply(quoted)) return {error:"reply_denied"};
  const state = {chat_id:chat.id, chat:chat.name, id:null, status:"pending"};
  window[key] = () => state;
  setTimeout(() => { delete window[key]; }, 8000);
  const options = {onMsgKeyCreated: id => { state.id = id ? id._serialized || String(id) : null; }};
  if (quoted) options.quotedMsg = quoted;
  (async () => send(chat.model, text.replace(/\r\n?/g, "\n"), options))().then(
    result => { state.status = result?.messageSendResult === OK ? "sent" : "failed"; },
    () => { state.status = "failed"; });
  return state;
})
