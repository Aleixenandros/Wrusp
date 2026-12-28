(function () {
  if (window.__wruspHistorial) return;
  window.__wruspHistorial = true;

  const anotar = (texto) => {
    try { window.__wruspOrden('log?m=' + encodeURIComponent('historial: ' + texto)); } catch { /* sin canal */ }
  };

  // Llama a `ver(campo, desde, hasta)` con cada campo numérico, de texto o de
  // mensaje de un protobuf. Ante algo que no cuadra, lanza: el bloque no se toca.
  const recorrer = (b, desde, hasta, ver) => {
    let i = desde;
    const varint = () => {
      let valor = 0;
      let peso = 1;
      for (;;) {
        if (i >= hasta) throw new RangeError('protobuf cortado');
        const octeto = b[i++];
        valor += (octeto & 127) * peso;
        if (octeto < 128) return valor;
        peso *= 128;
      }
    };
    while (i < hasta) {
      const clave = varint();
      const tipo = clave % 8;
      const largo = tipo === 2 ? varint() : 0;
      const inicio = i;
      if (tipo === 0) varint();
      else if (tipo === 1) i += 8;
      else if (tipo === 5) i += 4;
      else if (tipo === 2) i += largo;
      else throw new RangeError('protobuf con un campo desconocido');
      if (i > hasta) throw new RangeError('protobuf cortado');
      ver(Math.floor(clave / 8), inicio, i);
    }
  };

  const GUION_BAJO = 95;
  const GUION = 45;
  const texto = new TextDecoder();

  // El id de un `WebMessageInfo`, si WhatsApp fuera a leer mal su clave; si no,
  // nada. La escribe como `mío_chat_id`, más `_autor` si lo hay, y luego la
  // parte por «_»: con uno o dos de más en el id y sin autor, toma el final del
  // id por el autor. En grupos y estados el autor puede salir de otros campos.
  const idIlegible = (b, desde, hasta) => {
    let clave = null;
    let conAutor = false;
    let autorSuelto = false;
    recorrer(b, desde, hasta, (campo, d, h) => {
      if (campo === 1) clave = [d, h];
      else if (campo === 5) autorSuelto = h > d;
    });
    if (!clave) return null;
    let id = null;
    let chat = '';
    recorrer(b, clave[0], clave[1], (campo, d, h) => {
      if (campo === 1) chat = texto.decode(b.subarray(d, h));
      else if (campo === 2) autorSuelto ||= b[d] === 1;
      else if (campo === 3) id = { inicio: d, copia: b.slice(d, h) };
      else if (campo === 4) conAutor = h > d;
    });
    if (!id || conAutor) return null;
    if (autorSuelto && /@g\.us$|^status@broadcast$/.test(chat)) return null;
    const deMas = id.copia.reduce((n, octeto) => n + (octeto === GUION_BAJO), 0);
    return deMas === 1 || deMas === 2 ? id : null;
  };

  // Corrige en su sitio los identificadores ilegibles de un `HistorySync` ya
  // descomprimido y devuelve cuántos mensajes eran.
  const corregir = (b) => {
    const malos = [];
    // conversations (2) → messages (2) → message (1)
    recorrer(b, 0, b.length, (campo, d, h) => campo === 2
      && recorrer(b, d, h, (campo, d, h) => campo === 2
        && recorrer(b, d, h, (campo, d, h) => {
          const id = campo === 1 && idIlegible(b, d, h);
          if (id) malos.push(id);
        })));
    if (!malos.length) return 0;

    // Las citas, reacciones y ediciones del bloque nombran al mensaje por su
    // id: se cambian también, para que lo sigan encontrando. Los cortos, solo
    // en su sitio: podrían coincidir con otra cosa.
    const cambios = malos.map(({ inicio, copia }) => [inicio, copia]);
    const buscados = malos.filter(({ copia }) => copia.length >= 16);
    for (let p = b.indexOf(GUION_BAJO); p >= 0; p = b.indexOf(GUION_BAJO, p + 1)) {
      for (const { copia } of buscados) {
        const inicio = p - copia.indexOf(GUION_BAJO);
        if (inicio >= 0 && copia.every((octeto, k) => b[inicio + k] === octeto)) {
          cambios.push([inicio, copia]);
        }
      }
    }
    for (const [inicio, copia] of cambios) {
      copia.forEach((octeto, k) => { if (octeto === GUION_BAJO) b[inicio + k] = GUION; });
    }
    return malos.length;
  };

  const pasar = async (datos, por) =>
    new Uint8Array(await new Response(new Blob([datos]).stream().pipeThrough(por)).arrayBuffer());

  const descomprimir = async (datos) => {
    const [a, b] = new Uint8Array(datos, 0, 2);
    const formato = a === 31 && b === 139 ? 'gzip'
      : (a & 15) === 8 && ((a << 8) | b) % 31 === 0 ? 'deflate' : 'deflate-raw';
    try {
      return await pasar(datos, new DecompressionStream(formato));
    } catch {
      // Más lento y en este hilo, pero es el mismo que usa WhatsApp.
      return window.require('WAGzip').inflate(new Uint8Array(datos));
    }
  };

  // El bloque que va al worker, o el mismo si no hay nada que corregir.
  const revisar = async (datos, orden) => {
    const bloque = orden == null ? 'un bloque' : 'bloque ' + orden;
    try {
      const abierto = await descomprimir(datos);
      const mensajes = corregir(abierto);
      const listo = mensajes ? (await pasar(abierto, new CompressionStream('gzip'))).buffer : datos;
      anotar(bloque + ' revisado; identificadores corregidos: ' + mensajes);
      return listo;
    } catch (e) {
      anotar(bloque + ' sin revisar: ' + e);
      return datos;
    }
  };

  // Los bloques recientes los guarda un worker, donde no entran los guiones de
  // Wrusp: se corrigen antes de enviárselos.
  const envolverPuente = (puente) => {
    const enviar = puente.sendAndReceive;
    puente.sendAndReceive = function (espacio, orden, carga, ...resto) {
      if (espacio !== 'historySync' || !(carga?.data instanceof ArrayBuffer)) {
        return enviar.call(this, espacio, orden, carga, ...resto);
      }
      return revisar(carga.data, carga.chunkInfo?.chunkOrder).then((data) => enviar.call(
        this, espacio, orden, { ...carga, data },
        ...resto.map((r) => (Array.isArray(r) ? r.map((x) => (x === carga.data ? data : x)) : r)),
      ));
    };
  };

  // Los demás —el arranque y lo que se pide al móvil al subir por un chat— se
  // descodifican en la página.
  const envolverDescodificador = (modulo) => {
    const descodificar = modulo.decodeProtobuf;
    modulo.decodeProtobuf = function (formato, datos, ...resto) {
      if (formato?.name === 'HistorySync' && datos instanceof Uint8Array) {
        try {
          const mensajes = corregir(datos);
          if (mensajes) anotar('identificadores corregidos en la página: ' + mensajes);
        } catch (e) { anotar('un bloque sin revisar en la página: ' + e); }
      }
      return descodificar.call(this, formato, datos, ...resto);
    };
  };

  // WhatsApp carga sus piezas a su ritmo: se espera a que estén.
  const pendientes = new Map([
    ['WAWebBackendWorkerClient', (m) => m.getBackendWorkerBridge().then(envolverPuente)],
    ['decodeProtobuf', envolverDescodificador],
  ]);
  const enganchar = () => {
    for (const [nombre, envolver] of pendientes) {
      let modulo;
      try { modulo = window.require(nombre); } catch { continue; }
      if (!modulo) continue;
      pendientes.delete(nombre);
      try {
        Promise.resolve(envolver(modulo)).catch((e) => anotar(nombre + ' ha cambiado: ' + e));
      } catch (e) { anotar(nombre + ' ha cambiado: ' + e); }
    }
    if (pendientes.size) setTimeout(enganchar, 250);
  };
  enganchar();
})();
