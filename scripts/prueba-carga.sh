#!/usr/bin/env bash
# Arranca Wrusp de verdad —binario de depuración, perfil desechable y un
# servidor local en vez de WhatsApp— y comprueba qué hace cuando la página no
# llega entera: cortada, cancelada o que no termina nunca.
#
# El 28-12-2026 WhatsApp se recargó, la página se quedó sin `<body>` y Wrusp
# enseñaba la ventana en blanco dando la cuenta por abierta (ADR-072).
#
#   scripts/prueba-carga.sh [ruta/al/wrusp]
#
# Necesita sesión gráfica (o `xvfb-run`), `python3` y `dbus-run-session`. Los
# casos van a la vez, cada uno con su perfil y su bus: tarda unos 25 segundos.
# Sale con 1 si algún caso no acaba como debe.
set -uo pipefail

raiz=$(cd "$(dirname "$0")/.." && pwd)
binario=${1:-$raiz/src-tauri/target/debug/wrusp}
[ -x "$binario" ] || { echo "No encuentro el binario: $binario (cargo build en src-tauri)" >&2; exit 2; }

tmp=$(mktemp -d)
servidor=""
limpiar() {
  [ -n "$servidor" ] && kill "$servidor" 2>/dev/null
  rm -rf "$tmp"
}
trap limpiar EXIT

# Cada caso es una ruta. La primera página de los que fallan es buena y se
# recarga sola al segundo, como WhatsApp; la que falla es la siguiente.
cat > "$tmp/servidor.py" <<'PY'
import collections, http.server, socket, sys, threading, time

DECIR = "const decir=(m)=>fetch('wrusp://log/?m='+encodeURIComponent(m)).catch(()=>{});"
BUENA = f"<!doctype html><html><head><meta charset=utf-8><script>{DECIR}</script></head><body><div id=app>WhatsApp de mentira</div><script>decir('buena');%s</script></body></html>"
RECARGA = "setTimeout(()=>location.reload(),1000);"
# Los primeros kilobytes hacen que el motor dé la página por empezada, igual
# que con la cabecera de WhatsApp.
CABEZA = f"<!doctype html><html><head><meta charset=utf-8><script>/*{'x' * 200000}*/{DECIR}%s</script>"
PULSAR = """const reloj=setInterval(()=>{const b=document.querySelector('#wrusp-carga button');
if(!b)return;clearInterval(reloj);decir('aviso: '+document.querySelector('#wrusp-carga h1').textContent);
setTimeout(()=>b.click(),500)},200);"""
# WhatsApp puede vaciar el árbol un momento al arrancar: no es una página rota.
VACIADA = f"<!doctype html><html><head><meta charset=utf-8><script>{DECIR}</script></head><body><script>setTimeout(()=>{{document.body.append(document.createElement('main'));decir('buena')}},2300)</script></body></html>"

pedidas = collections.Counter()
cierre = threading.Lock()

class H(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def html(self, texto, falta=0, protocolo='HTTP/1.1'):
        # Con 1.1 el motor nota el corte y da error. Con 1.0, o anunciando
        # `Connection: close`, lo da por bueno.
        self.protocol_version = protocolo
        self.close_connection = True
        datos = texto.encode()
        self.send_response(200)
        self.send_header('Content-Type', 'text/html; charset=utf-8')
        self.send_header('Content-Length', str(len(datos) + falta))
        self.end_headers(); self.wfile.write(datos); self.wfile.flush()
    def do_GET(self):
        caso = self.path.strip('/')
        with cierre:
            pedidas[caso] += 1
            n = pedidas[caso]
            print(caso, flush=True)
        if caso == 'buena': return self.html(BUENA % '')
        if caso == 'vaciada': return self.html(VACIADA)
        if caso not in ('cortada', 'incompleta', 'cancelada', 'atascada', 'persistente'): return self.send_error(404)
        if n == 1: return self.html(BUENA % RECARGA)
        if caso == 'cortada' and n == 2:
            self.html(CABEZA % '', 900000); time.sleep(.3)
        elif caso == 'incompleta' and n == 2:
            self.html(CABEZA % '', 900000, 'HTTP/1.0')
        elif caso == 'cancelada' and n == 2:
            self.html(CABEZA % 'window.stop();', 900000); time.sleep(5)
        elif caso == 'atascada' and n == 2:
            self.html(CABEZA % '', 900000); time.sleep(60)
        elif caso == 'persistente' and n <= 3:
            self.html(CABEZA % (PULSAR + 'window.stop();'), 900000); time.sleep(5)
        else: self.html(BUENA % '')

s = http.server.ThreadingHTTPServer(('127.0.0.1', 0), H)
s.daemon_threads = True
# El segundo puerto queda cerrado: es donde no contesta nadie.
with socket.socket() as libre:
    libre.bind(('127.0.0.1', 0)); cerrado = libre.getsockname()[1]
print(s.server_port, cerrado, file=open(sys.argv[1], 'w'), flush=True)
s.serve_forever()
PY
python3 "$tmp/servidor.py" "$tmp/puerto" > "$tmp/pedidas" &
servidor=$!
for _ in $(seq 50); do [ -s "$tmp/puerto" ] && break; sleep 0.1; done
read -r puerto cerrado < "$tmp/puerto"
[ -n "$puerto" ] || { echo "El servidor de la página no arrancó" >&2; exit 2; }

casos="buena vaciada cortada incompleta cancelada atascada persistente sin-red"
esperas=()
for caso in $casos; do
  d="$tmp/$caso"
  mkdir -p "$d/data/wrusp" "$d/state" "$d/cache"
  printf '{"accounts":[{"id":"%s","name":"Prueba","color":"#25D366"}],"theme":"light"}' \
    "$(python3 -c 'import uuid; print(uuid.uuid4())')" > "$d/data/wrusp/config.json"
  url="http://127.0.0.1:$puerto/$caso"
  [ "$caso" = sin-red ] && url="http://127.0.0.1:$cerrado/"
  dbus-run-session -- env \
    XDG_DATA_HOME="$d/data" XDG_STATE_HOME="$d/state" XDG_CACHE_HOME="$d/cache" \
    WRUSP_TEST_URL="$url" WRUSP_TEST_CARGA_ATASCADA=5 \
    timeout "${WRUSP_PRUEBA_SEGUNDOS:-22}" "$binario" > /dev/null 2>&1 &
  esperas+=($!)
done
wait "${esperas[@]}"

python3 - "$tmp" $casos <<'PY'
import collections, re, sys
tmp, casos = sys.argv[1], sys.argv[2:]
pedidas = collections.Counter(open(f'{tmp}/pedidas').read().split())
# páginas pedidas, recargas de Wrusp, avisos puestos en la vista
espera = {
    'buena': (1, 0, 0), 'vaciada': (1, 0, 0),
    'cortada': (3, 1, 0), 'incompleta': (3, 1, 0), 'cancelada': (3, 1, 0), 'atascada': (3, 1, 0),
    'persistente': (4, 1, 1), 'sin-red': (0, 1, 1),
}
mal = 0
for caso in casos:
    try:
        registro = open(f'{tmp}/{caso}/state/wrusp/logs/wrusp.log', encoding='utf-8', errors='replace').read()
    except OSError:
        print(f'MAL: {caso}: Wrusp no dejó registro'); mal += 1; continue
    visto = (pedidas[caso], len(re.findall(r'quedó vacía \(.*\): se recarga', registro)),
             len(re.findall(r'sigue vacía \(.*\): se avisa', registro)))
    # Lo que cuenta la propia página, en orden. Tiene que acabar entera, y en
    # «persistente» el aviso tiene que verse y su botón, funcionar.
    dichos = re.findall(r'página: (buena|aviso: WhatsApp no ha terminado de cargar)', registro)
    dichos = [d.split(':')[0] for d in dichos]
    contado = {'buena': ['buena'], 'vaciada': ['buena'], 'sin-red': [],
               'persistente': ['buena', 'aviso', 'buena']}.get(caso, ['buena', 'buena'])
    bien = visto == espera[caso] and dichos == contado
    motivo = re.search(r'(?:quedó vacía|sigue vacía) \((.*?)\): se', registro)
    print(f"{'bien' if bien else 'MAL'}: {caso}: {visto[0]} páginas pedidas, {visto[1]} recargas, {visto[2]} avisos"
          + (f' · motivo: {motivo.group(1)}' if motivo else '')
          + ('' if bien else f' (se esperaba {espera[caso]}; la página dijo {dichos})'))
    mal += not bien
print('Todo bien: ninguna carga rota se queda en blanco.' if not mal else f'MAL: {mal} de {len(casos)} casos')
sys.exit(1 if mal else 0)
PY
