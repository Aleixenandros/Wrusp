#!/usr/bin/env bash
# Arranca Wrusp de verdad —binario de depuración, perfil desechable y una
# página local en vez de WhatsApp— y comprueba que cada vista cabe en su
# hueco: que la página no se cree más grande que lo que se ve de ella.
#
# En la 0.4.27 la página se creía de 1920 × 1080 en un hueco de 1860 × 1052 y
# la caja de escribir quedaba fuera de la ventana. Ningún banco lo vio, porque
# los bancos montan su propia vista y no la ventana de Wrusp (ADR-066).
#
#   scripts/prueba-ventana.sh [ruta/al/wrusp]
#
# Necesita sesión gráfica (o `xvfb-run`), `python3` y `dbus-run-session`.
# Sale con 1 si alguna vista no cabe o si la página no mide lo que su hueco.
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

# Página con el armazón de WhatsApp Web: cabecera, mensajes y la caja de
# escribir pegada abajo. Cuenta por `wrusp://log` lo que mide.
cat > "$tmp/servidor.py" <<'PY'
import http.server, socketserver, sys
PAGINA = """<!doctype html><html><head><meta charset=utf-8><style>
html,body{margin:0;height:100%;overflow:hidden}
#app{height:100%;display:flex;flex-direction:column}
header{height:60px} main{flex:1;overflow:auto} footer{height:62px}
</style></head><body><div id=app><header></header><main></main><footer id=f></footer></div>
<script>
function medir(cuando){
  const f=document.getElementById('f').getBoundingClientRect();
  fetch('wrusp://log/?m='+encodeURIComponent('medida '+cuando+' '+innerWidth+'x'+innerHeight+
    ' caja '+Math.round(f.bottom))).catch(()=>{});
}
addEventListener('load',()=>medir('carga'));
addEventListener('resize',()=>medir('resize'));
</script></body></html>""".encode()
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header('Content-Type','text/html; charset=utf-8')
        self.send_header('Content-Length',str(len(PAGINA)))
        self.end_headers(); self.wfile.write(PAGINA)
    def log_message(self,*a): pass
socketserver.ThreadingTCPServer.allow_reuse_address=True
with socketserver.ThreadingTCPServer(('127.0.0.1',0),H) as s:
    print(s.server_address[1], flush=True); s.serve_forever()
PY
python3 "$tmp/servidor.py" > "$tmp/puerto" &
servidor=$!
for _ in $(seq 50); do [ -s "$tmp/puerto" ] && break; sleep 0.1; done
puerto=$(head -n1 "$tmp/puerto")
[ -n "$puerto" ] || { echo "El servidor de la página no arrancó" >&2; exit 2; }

# Tres cuentas, la segunda abierta en segundo plano, ventana maximizada.
python3 - "$tmp" <<'PY'
import json, os, sys, uuid
d = sys.argv[1]
os.makedirs(f'{d}/data/wrusp'); os.makedirs(f'{d}/state'); os.makedirs(f'{d}/cache')
cuentas = [{'id': str(uuid.uuid4()), 'name': f'Cuenta {i+1}', 'color': '#25D366'} for i in range(3)]
cuentas[1]['open_at_start'] = True
json.dump({'accounts': cuentas, 'theme': 'light',
           'window': {'x': 0, 'y': 0, 'width': 1200, 'height': 800, 'maximized': True}},
          open(f'{d}/data/wrusp/config.json', 'w'))
PY

dbus-run-session -- env \
  XDG_DATA_HOME="$tmp/data" XDG_STATE_HOME="$tmp/state" XDG_CACHE_HOME="$tmp/cache" \
  WRUSP_TEST_URL="http://127.0.0.1:$puerto/" WRUSP_PRUEBA_BARRA=ventana \
  timeout 16 "$binario" > /dev/null 2>&1
registro="$tmp/state/wrusp/logs/wrusp.log"
[ -f "$registro" ] || { echo "Wrusp no dejó registro" >&2; exit 2; }

grep -E 'prueba de la barra: (vistas|barra x=|vista [0-9]|se )|página: medida' "$registro" |
  sed 's/^.*wrusp: //; s/prueba de la barra: //'
echo

# Cada vez que el arnés mide el hueco, la última medida de la página tiene que
# ser ese mismo hueco; y ninguna vista puede medir más que el suyo. Se compara
# en orden porque la ventana puede cambiar de tamaño sola al arrancar.
python3 - "$registro" <<'PY'
import re, sys
pagina = None
huecos = medidas = 0
fallos = []
for linea in open(sys.argv[1], encoding='utf-8', errors='replace'):
    m = re.search(r'página: medida \w+ (\d+x\d+)', linea)
    if m:
        pagina = m.group(1)
        continue
    m = re.search(r'prueba de la barra: barra .* vistas x=\S+ y=\S+ (\d+)×(\d+)', linea)
    if m:
        huecos += 1
        hueco = f'{m.group(1)}x{m.group(2)}'
        if pagina != hueco:
            fallos.append(f'la página se cree de {pagina} en un hueco de {hueco}')
        continue
    if re.search(r'prueba de la barra: vista \d+:', linea):
        medidas += 1
        if 'NO CABE' in linea:
            fallos.append(linea.split('prueba de la barra: ')[1].strip())
if huecos < 3 or medidas < 3:
    fallos.append(f'el arnés midió {huecos} huecos y {medidas} vistas (se esperaban al menos 3 de cada)')
for f in fallos:
    print('MAL:', f)
if not fallos:
    print(f'Todo bien: las vistas caben en su hueco ({medidas} medidas de vistas, {huecos} del hueco; la página acabó en {pagina}).')
sys.exit(1 if fallos else 0)
PY
fallos=$?
exit "$fallos"
