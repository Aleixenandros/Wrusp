#!/usr/bin/env python3
"""CLI y MCP contra la aplicación completa, WebKit y una página local.

Ejecutar con dbus-run-session -- scripts/prueba-ia.py. Necesita pantalla.
No usa cuentas reales, red exterior, perfiles ni ajustes del usuario.
"""
import base64
import contextlib
import http.server
import json
import os
from pathlib import Path
import select
import subprocess
import tempfile
import threading
import time
import uuid

BIN = Path(__file__).resolve().parents[1] / "src-tauri/target/debug/wrusp"
HTML = """<!doctype html><html lang="es"><meta charset="utf-8"><title>(3) WhatsApp</title>
<div id="app">
<div id="pane-side">
 <div role="row"><span title="Familia">Familia</span><i data-icon="default-group"></i>
 <span aria-label="3 mensajes sin leer">3</span></div>
 <div role="row"><span title="Juan">Juan</span></div>
</div>
<div id="main"><header><span title="Familia">Familia</span></header>
 <div class="message-in"><div data-pre-plain-text="[09:11, 19/12/2026] Ana: ">
   <span class="selectable-text">Texto de prueba<br>segunda línea<img alt="🍊"></span>
 </div></div>
 <div class="message-out"><div data-pre-plain-text="[10:12, 20/12/2026] Yo: ">
   <span class="selectable-text">Confirmado</span></div></div>
 <div class="message-in"><i data-icon="view-once"></i><div data-pre-plain-text="">
   <span class="selectable-text">EXCLUIDO</span></div></div>
 <footer contenteditable="true">EXCLUIDO</footer>
</div></div>
<script>
const msgs = [
  {id:{fromMe:false}, type:"chat", t:1797685200, body:"Presupuesto del lunes",notifyName:"Ana"},
  {id:{fromMe:true}, type:"chat", t:1797771600, body:"Presupuesto final"},
  {type:"chat", t:1797771600, body:"EXCLUIDO",isEphemeral:true},
  {type:"chat", t:1797771600, body:"EXCLUIDO",isViewOnce:true},
  {type:"image", body:"EXCLUIDO"}
];
const file = (id,type,mimetype,mediaData,extra={}) => ({
 id:{_serialized:id,remote:"1@g.us"},type,mimetype,mediaData,t:1797771630, ...extra
});
const video = new Blob([new Uint8Array(900001).fill(42)],{type:"video/mp4"});
msgs.push(
 file("foto","image","image/png",{mediaBlob:{getBlob:()=>new Blob(["foto"])}},{caption:"Vista del monte"}),
 file("clip","video","video/mp4",{renderableUrl:URL.createObjectURL(video)},{duration:7,body:"/9j/AA=="}),
 file("nota","ptt","audio/ogg; codecs=opus",{mediaBlob:new Blob(["voz"])}),
 file("pdf","document","application/pdf",{mediaBlob:new Blob(["pdf"])},{filename:"informe.pdf"}),
 file("once","image","image/png",{isViewOnce:true,mediaBlob:new Blob(["EXCLUIDO"])},{caption:"EXCLUIDO"}),
 file("remoto","video","video/mp4",{renderableUrl:"https://example.invalid/test"})
);
const model = (id,name,other) => ({id:{_serialized:id},formattedTitle:name,
  msgs:{getModelsArray:()=>msgs},...other});
const models = [
  model("1@g.us","Familia",{unreadCount:3}),
  model("2@c.us","Juan"),model("3@lid","Juan"),
  model("4@c.us","EXCLUIDO",{isLocked:true}),
  model("5@g.us","EXCLUIDO",{ephemeralDuration:99}),
  model("6@broadcast","EXCLUIDO"),
  model("7@c.us","Vacío",{msgs:{getModelsArray:()=>[]}})
];
if (location.pathname === "/models") window.require = name => {
 if (name !== "WAWebCollections") throw Error();
 return {Chat:{getModelsArray:()=>models}};
};
</script></html>""".encode()


class Page(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(HTML)))
        self.end_headers()
        self.wfile.write(HTML)
        self.server.loaded.set()

    def log_message(self, *args):
        pass


def run(env, *args, code=0):
    result = subprocess.run([BIN, *args], env=env, input="", text=True,
                            capture_output=True, timeout=15)
    assert result.returncode == code, (args, result)
    assert "EXCLUIDO" not in result.stdout, args
    if "--json" in args:
        assert not (result.stdout if code else result.stderr), result
        return json.loads(result.stderr if code else result.stdout)
    return result.stdout


@contextlib.contextmanager
def app(server, models=False, cli=False, mcp=False, grant=True, defaults=False, media=()):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        env = os.environ.copy()
        for folder in ("data", "state", "cache", "config"):
            env["XDG_" + folder.upper() + "_HOME"] = str(root / folder)
            (root / folder).mkdir()
        path = "models" if models else "dom"
        env["WRUSP_TEST_URL"] = f"http://127.0.0.1:{server.server_port}/{path}"
        cfg = {"accounts": [
            {"id": str(uuid.uuid4()), "name": "Trabajo"},
            {"id": str(uuid.uuid4()), "name": "Personal"},
        ]}
        if not defaults:
            cfg.update(ai_cli=cli, ai_mcp=mcp)
            cfg["accounts"][0]["ai_read"] = grant
            if media:
                cfg["accounts"][0]["ai_media"] = list(media)
        (root / "data/wrusp").mkdir()
        (root / "data/wrusp/config.json").write_text(json.dumps(cfg))
        server.loaded.clear()
        with subprocess.Popen([BIN, "--hidden"], env=env, stdout=subprocess.DEVNULL,
                              stderr=subprocess.DEVNULL) as proc:
            try:
                assert server.loaded.wait(15), "No cargó la página de prueba"
                time.sleep(0.7)
                assert proc.poll() is None
                for name, enabled in (("cli",cli),("mcp",mcp)):
                    sock = root / "data/wrusp-ai" / name
                    assert sock.is_socket() == enabled, sock
                    if enabled:
                        assert sock.stat().st_mode & 0o777 == 0o600
                        assert sock.parent.stat().st_mode & 0o777 == 0o700
                yield env
            finally:
                proc.terminate()
                try:
                    proc.wait(5)
                except subprocess.TimeoutExpired:
                    proc.kill()
        logs = (root / "state/wrusp/logs/wrusp.log").read_text(errors="replace")
        for text in ("Texto de prueba", "Presupuesto final", "segunda línea"):
            assert text not in logs, "Contenido del chat en el registro"


def test_mcp(env, media=False):
    with subprocess.Popen([BIN, "--mcp"], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          text=True) as proc:
        def rpc(num, method, **params):
            obj = dict(jsonrpc="2.0",method=method,params=params)
            if num is not None:
                obj["id"] = num
            print(json.dumps(obj), file=proc.stdin, flush=True)
            if num is None:
                return
            assert select.select([proc.stdout], [], [], 10)[0], method
            line = proc.stdout.readline()
            assert "EXCLUIDO" not in line, method
            response = json.loads(line)
            assert response.get("id") == num, response
            return response

        try:
            hello = rpc(1,"initialize", protocolVersion="2025-11-25",
                        capabilities={}, clientInfo={"name":"wrusp-test","version":"1"})
            assert hello["result"]["serverInfo"]["name"] == "wrusp", hello
            rpc(None,"notifications/initialized")
            tools = rpc(2,"tools/list")["result"]["tools"]
            assert len(tools) == 9 and all(t["annotations"]["readOnlyHint"] for t in tools)
            if media:
                for num,(key,block) in enumerate([("foto","image"),("nota","audio"),("pdf","resource"),("clip","resource")],10):
                    reply = rpc(num,"tools/call",name="read_media",arguments={"chat":"Familia","id":key})["result"]
                    assert reply["content"][1]["type"] == block, key
                    assert "data" not in reply["structuredContent"]
                return
            result = rpc(3,"tools/call", name="read_chat",
                         arguments={"account":"Trabajo","chat":"Familia","limit":1})["result"]
            assert result["structuredContent"]["messages"][0]["text"] == "Presupuesto final", result
            assert "Presupuesto final" in result["content"][0]["text"]
            denied = rpc(4,"tools/call",name="list_chats",arguments={"account":"Personal"})
            assert denied["result"]["isError"]
            assert "error" in rpc(5,"tools/call",name="send_message",arguments={})
            assert "error" in rpc(6,"tools/call",name="read_chat",arguments={"script":"2+2"})
            assert rpc(7,"tools/call",name="get_unread",arguments={})["result"]["structuredContent"]["chats"][0]["unread"] == 3
        finally:
            proc.stdin.close()
            try:
                proc.wait(6)
            except subprocess.TimeoutExpired:
                proc.kill()
                raise
            assert proc.returncode == 0


def main():
    with http.server.ThreadingHTTPServer(("127.0.0.1",0),Page) as server:
        server.loaded = threading.Event()
        threading.Thread(target=server.serve_forever,daemon=True).start()
        with app(server,defaults=True) as env:
            run(env,"accounts","--json",code=3)
            run(env,"--mcp",code=3)
            assert "read" in run(env,"--help")
            print("Bien · sin permisos ni canales por defecto")
        with app(server,cli=True,grant=False) as env:
            assert run(env,"accounts","--json")["accounts"] == []
            run(env,"read","--current","--json",code=4)
            print("Bien · interfaz activa sin cuentas autorizadas")
        with app(server,cli=True) as env:
            run(env,"--mcp",code=3)
            assert run(env,"status","--json")["authorized_accounts"] == 1
            accounts = run(env,"accounts","--json")["accounts"]
            assert len(accounts) == 1 and accounts[0]["name"] == "Trabajo", accounts
            run(env,"chats","--account","Personal","--json",code=4)
            out = run(env,"read","--current","--json")
            assert out["partial"] and out["source"] == "dom", out
            assert [m["text"] for m in out["messages"]] == ["Texto de prueba\nsegunda línea🍊","Confirmado"], out
            assert out["messages"][0]["sender"] == "Ana" and out["messages"][1]["outgoing"]
            current = run(env,"read","--chat","Familia","--since","2026-12-20","--json")
            assert len(current["messages"]) == 1, current
            assert "Confirmado" in run(env,"read","--current")
            assert len(run(env,"chats","--unread","--json")["chats"]) == 1
            assert run(env,"search","'); window.close(); //","--json")["messages"] == []
            run(env,"read","--current","--limit","0","--json",code=2)
            print("Bien · CLI, DOM, fechas, permisos e independencia de MCP")
        with app(server,models=True,mcp=True) as env:
            run(env,"status","--json",code=3)
            test_mcp(env)
            print("Bien · MCP, negociación, catálogo, consultas, errores e independencia de la CLI")
        with app(server,models=True,cli=True,mcp=True) as env:
            assert len(run(env,"groups","--json")["chats"]) == 1
            assert len(run(env,"chats","--json")["chats"]) == 4
            assert run(env,"read","--chat","Juan","--json",code=1)["error"]["code"] == "ambiguous"
            assert run(env,"read","--chat","Vacío","--json",code=1)["error"]["code"] == "not_loaded"
            out = run(env,"read","--chat","2@c.us","--limit","1","--json")
            assert out["next_offset"] == 1 and out["source"] == "memory"
            page = run(env,"read","--chat","2@c.us","--limit","1","--offset","1","--json")
            assert page["messages"][0]["text"] == "Presupuesto del lunes"
            assert len(run(env,"search","PRESUPUESTO","--json")["messages"]) == 6
            assert len(run(env,"since","2026-12-20","--chat","Familia","--json")["messages"]) == 1
            test_mcp(env)
            print("Bien · dos interfaces, modelos cargados, duplicados, búsqueda y paginación")
            run(env,"media","--chat","Familia","--id","foto","--json",code=4)
        with app(server,models=True,cli=True,media=["video"]) as env:
            args = ["media","--chat","Familia","--json","--id"]
            run(env,*args,"foto",code=4)
            assert run(env,*args,"remoto",code=1)["error"]["code"] == "media_missing"
            assert run(env,*args,"clip","--preview")["preview"]
            path = Path(env["XDG_DATA_HOME"]) / "copia"
            run(env,*args,"clip","--output",path)
            assert path.read_bytes() == bytes([42])*900001
            run(env,*args,"clip","--output",path,code=1)
            assert "monte" not in run(env,"read","--chat","Familia")
            print("Bien · permisos por tipo, miniatura y vídeo por bloques sin sobrescribir")
        with app(server,models=True,cli=True,mcp=True,media=["image","video","audio","document"]) as env:
            run(env,"media","--chat","Familia","--id","once","--json",code=1)
            assert base64.b64decode(run(env,"media","--chat","Familia","--id","foto","--json")["data"]) == b"foto"
            for word in ("monte","informe"):
                assert len(run(env,"search",word,"--json")["messages"]) == 1
            test_mcp(env,media=True)
            print("Bien · cuatro tipos por MCP, descripciones y exclusión de visualización única")
        server.shutdown()


if __name__ == "__main__":
    main()
