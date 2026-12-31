// eval_with_callback no espera promesas en todos los motores. Se entrega
// solo una porción y se destruye el resultado al recogerlo o al expirar.
// Si hay que descargar el archivo, la espera puede vencer antes. La descarga
// sigue en WhatsApp y la petición siguiente se une a ella o la encuentra hecha.
(function readPart(result, key, origin, offset, length, max, preview) {
  "use strict";
  if (result.error) return result;
  const {chat_id, attachment} = result;
  const missing = {error:"media_missing"};
  const pack = (size,mime_type,data) => ({
    chat_id, id:attachment.id, kind:attachment.kind, size, mime_type, preview, offset, data
  });
  if (preview) {
    if (!result.preview || offset) return {error:"preview_missing"};
    try {
      const data = result.preview;
      const mime = data.startsWith("/9j/") ? "image/jpeg" : "image/png";
      return pack(atob(data).length,mime,data);
    } catch { return {error:"preview_missing"}; }
  }
  if (!result.source && !result.download) return missing;
  if (!result.source && attachment.size > max) return {error:"media_too_large"};
  const pending = {pending:true, downloading:!result.source};
  let value = pending;
  const timer = setTimeout(() => { delete window[key]; }, 6500);
  window[key] = () => {
    if (value !== pending) {
      clearTimeout(timer);
      delete window[key];
    }
    return value;
  };
  (async () => {
    let blob = result.source || await result.download();
    if (blob.error) return blob;
    if (typeof blob === "string") {
      // Solo un blob de esta página. Nada de URL remotas ni de disco.
      if (!blob.startsWith("blob:" + origin + "/") || new URL(blob).origin !== origin) return missing;
      const response = await fetch(blob, {redirect:"error", credentials:"omit"});
      if (!response.ok) return missing;
      blob = await response.blob();
    }
    if (!(blob instanceof Blob) || !blob.size || offset >= blob.size) return missing;
    if (blob.size > max) return {error:"media_too_large"};
    // Un fragmento progresivo no representa el fichero entero.
    if (attachment.size && attachment.size !== blob.size) return missing;
    const data = await new Promise((resolve,reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(reader.result.split(",")[1]);
      reader.onerror = reader.onabort = reject;
      reader.readAsDataURL(blob.slice(offset,offset+length));
    });
    const mime = attachment.mime_type === "application/octet-stream" && blob.type ?
      blob.type.split(";")[0].trim().toLowerCase() : attachment.mime_type;
    return pack(blob.size,mime,data);
  })().then(part => { value = part; }, () => { value = result.source ? missing : {error:"download_failed"}; });
  return pending;
})
