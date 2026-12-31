#!/usr/bin/env python3
"""CLI y MCP contra la aplicación completa, WebKit y una página local.

Ejecutar con dbus-run-session -- scripts/prueba-ia.py. Necesita pantalla.
No usa cuentas reales, red exterior, perfiles ni ajustes del usuario.
"""
import base64
from concurrent.futures import ThreadPoolExecutor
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
  model("7@c.us","Vacío",{msgs:{getModelsArray:()=>[]}}),
  model("8@g.us","Anuncios",{canSend:false})
];
// Con la forma de los módulos de WhatsApp Web: sendTextMsgToChat avisa del id
// al crear el mensaje y resuelve cuando el servidor contesta.
class MsgKey {
 constructor(id,fromMe) { Object.assign(this,{id,fromMe,remote:{_serialized:"9@c.us"}}); this.$1 = [fromMe,"9@c.us",id].join("_"); }
 toString() { return this.$1; }
}
const ana = [{id:new MsgKey("P1",false),type:"chat",t:1797771600,body:"¿Vienes?"},
  {id:new MsgKey("P2",false),type:"chat",t:1797771601,body:"PREGUNTA",subtype:"no"}];
models.push(model("9@c.us","Ana",{canSend:true,msgs:{getModelsArray:()=>ana}}));
const modules = {
 WAWebCollections:{Chat:{getModelsArray:()=>models}},
 WAWebMsgReply:{canReplyMsg:m=>m.subtype !== "no"},
 WAWebSendMsgResultAction:{SendMsgResult:{OK:"OK",ERROR_UNKNOWN:"ERROR_UNKNOWN"}},
 WAWebSendTextMsgChatAction:{async sendTextMsgToChat(chat,body,{quotedMsg,onMsgKeyCreated}) {
  await null;
  if (body === "sin id") return new Promise(()=>{});
  if (body === "rechazo") throw Error();
  const n = "N" + chat.msgs.getModelsArray().length;
  const id = new MsgKey(n,true);
  chat.msgs.getModelsArray().push({id,type:"chat",t:1797771700,
    body:body + (quotedMsg ? " > " + quotedMsg.body : "")});
  onMsgKeyCreated(id);
  if (body === "sin red") return new Promise(()=>{});
  await new Promise(r => setTimeout(r,150));
  return {messageSendResult:body === "error" ? "ERROR_UNKNOWN" : "OK"};
 }}
};
// WhatsApp sirve versiones con WAWebCollections y otras solo con el módulo nuevo.
if (location.pathname === "/nuevo") {
 modules.WAWebChatCollection = {ChatCollection:modules.WAWebCollections.Chat};
 delete modules.WAWebCollections;
}
// Adjuntos sin cargar. Como en WhatsApp Web, downloadMedia se une a la descarga
// en curso, y si falla no lanza un error: solo cambia la fase del adjunto.
if (location.pathname.startsWith("/descarga")) {
 let started = 0;
 const cache = new Map();
 const remote = (id,ms,extra={}) => {
  const m = {id:{_serialized:id,remote:"10@c.us"},type:"image",mimetype:"image/png",t:1797771630,
   mediaData:{mediaStage:"NEED_POKE",filehash:"hash-" + id},body:"iVBORw0KGgo=", ...extra};
  let current;
  m.downloadMedia = ({downloadEvenIfExpensive,isUserInitiated,rmrReason}) => {
   if (!downloadEvenIfExpensive || !isUserInitiated || rmrReason !== 3) throw Error("orden incorrecta");
   return current ||= (async () => {
    started++;
    m.mediaData.mediaStage = "FETCHING";
    await new Promise(r => { if (ms !== null) setTimeout(r,ms); });
    current = null;
    if (id === "corte") throw Error();
    const stage = {borrada:"ERROR_MISSING",fallo:"NEED_POKE"}[id] || "RESOLVED";
    m.mediaObject = {downloadStage:stage};
    setTimeout(() => { m.mediaData.mediaStage = stage; },100);
    if (stage === "RESOLVED") cache.set("hash-" + id,new Blob(["imagen " + id]));
   })();
  };
  return m;
 };
 const list = [{id:{_serialized:"total"},type:"chat",t:1797771600,get body() { return "Descargas " + started; }},
  remote("cerca",300), remote("lenta",7000), remote("nunca",null), remote("borrada",50), remote("fallo",50),
  remote("corte",50), remote("grande",50,{size:65*1024*1024}), remote("clip",50,{type:"video",mimetype:"video/mp4"}),
  remote("unica",50,{isViewOnce:true,caption:"EXCLUIDO"})];
 const antigua = remote("antigua",50);
 delete antigua.downloadMedia;
 list.push(antigua);
 models.push(model("10@c.us","Fotos",{msgs:{getModelsArray:()=>list}}));
 const suspended = remote("cerca",50);
 suspended.id.remote = "11@g.us";
 models.push(model("11@g.us","Suspendido",{isSuspendedOrTerminated:()=>true,msgs:{getModelsArray:()=>[suspended]}}));
 modules.WAWebMediaInMemoryBlobCache = {InMemoryMediaBlobCache:cache};
 modules.WAWebWamEnumWebcRmrReasonCode = {WEBC_RMR_REASON_CODE:{MEDIA_VIEWER:3}};
}
if (location.pathname === "/viejo") delete modules.WAWebSendTextMsgChatAction;
if (location.pathname !== "/dom") window.require = name => {
 if (!modules[name]) throw Error();
 return modules[name];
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


def run(env, *args, code=0, stdin="", wait=15):
    result = subprocess.run([BIN, *args], env=env, input=stdin, text=True,
                            capture_output=True, timeout=wait)
    assert result.returncode == code, (args, result)
    assert "EXCLUIDO" not in result.stdout, args
    if "--json" in args:
        assert not (result.stdout if code else result.stderr), result
        return json.loads(result.stderr if code else result.stdout)
    return result.stdout


@contextlib.contextmanager
def app(server, models=False, cli=False, mcp=False, grant=True, defaults=False, media=(), send=False, download=False, page=None):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        env = os.environ.copy()
        for folder in ("data", "state", "cache", "config"):
            env["XDG_" + folder.upper() + "_HOME"] = str(root / folder)
            (root / folder).mkdir()
        path = page or ("models" if models else "dom")
        env["WRUSP_TEST_URL"] = f"http://127.0.0.1:{server.server_port}/{path}"
        cfg = {"accounts": [
            {"id": str(uuid.uuid4()), "name": "Trabajo"},
            {"id": str(uuid.uuid4()), "name": "Personal"},
        ]}
        if not defaults:
            cfg.update(ai_cli=cli, ai_mcp=mcp)
            cfg["accounts"][0]["ai_read"] = grant
            if send:
                cfg["accounts"][0]["ai_send"] = True
            if download:
                cfg["accounts"][0]["ai_download"] = True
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
        for text in ("Texto de prueba", "Presupuesto final", "segunda línea", "Llego en diez"):
            assert text not in logs, "Contenido del chat en el registro"


def test_mcp(env, media=False, send=False, download=False):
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
            assert len(tools) == 10
            for t in tools:
                hints = t["annotations"]
                writes = t["name"] == "send_message"
                assert hints["readOnlyHint"] != writes and hints["destructiveHint"] == writes, t
            if download:
                reply = rpc(20,"tools/call",name="read_media",arguments={"chat":"Fotos","id":"cerca"})["result"]
                assert base64.b64decode(reply["content"][1]["data"]) == b"imagen cerca", reply
                reply = rpc(21,"tools/call",name="read_media",arguments={"chat":"Fotos","id":"borrada"})["result"]
                assert reply["structuredContent"]["error"]["code"] == "media_gone", reply
                return
            message = {"account":"Trabajo","chat":"9@c.us","text":"Voy","reply_to":"false_9@c.us_P1"}
            reply = rpc(8,"tools/call",name="send_message",arguments=message)["result"]
            if send:
                sent = reply["structuredContent"]
                assert sent["status"] == "sent" and sent["reply_to"] == "false_9@c.us_P1", reply
                last = rpc(9,"tools/call",name="read_chat",arguments={"chat":"Ana","limit":1})
                last = last["result"]["structuredContent"]["messages"][0]
                assert last["text"] == "Voy > ¿Vienes?" and last["id"] == sent["id"] and last["outgoing"], last
                return
            assert reply["structuredContent"]["error"]["code"] == "access_denied", reply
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
            assert len(run(env,"groups","--json")["chats"]) == 2
            assert len(run(env,"chats","--json")["chats"]) == 6
            assert run(env,"read","--chat","Juan","--json",code=1)["error"]["code"] == "ambiguous"
            assert run(env,"read","--chat","Vacío","--json",code=1)["error"]["code"] == "not_loaded"
            out = run(env,"read","--chat","2@c.us","--limit","1","--json")
            assert out["next_offset"] == 1 and out["source"] == "memory"
            page = run(env,"read","--chat","2@c.us","--limit","1","--offset","1","--json")
            assert page["messages"][0]["text"] == "Presupuesto del lunes"
            assert len(run(env,"search","PRESUPUESTO","--json")["messages"]) == 8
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
        get = ["media","--chat","Fotos","--json","--id"]
        started = lambda env: run(env,"search","Descargas","--chat","Fotos","--json")["messages"][0]["text"]
        photos = lambda env: {m["id"]: m["attachment"] for m in
                              run(env,"read","--chat","Fotos","--json")["messages"] if "attachment" in m}
        with app(server,cli=True,media=["image"],page="descarga") as env:
            assert not run(env,"accounts","--json")["accounts"][0]["download"]
            assert not any(a["available"] or a["downloadable"] for a in photos(env).values())
            assert run(env,*get,"cerca",code=1)["error"]["code"] == "media_missing"
            assert started(env) == "Descargas 0", "Descargó sin permiso"
        with app(server,cli=True,download=True,page="descarga") as env:
            assert photos(env) == {}
            run(env,*get,"cerca",code=4)
            assert started(env) == "Descargas 0", "Descargó un tipo sin permiso"
            print("Bien · sin permiso no se descarga nada")
        with app(server,cli=True,mcp=True,media=["image"],download=True,page="descarga") as env:
            assert run(env,"accounts","--json")["accounts"][0]["download"]
            assert [k for k,a in photos(env).items() if not a["downloadable"]] == ["antigua"], photos(env)
            assert "se descarga al pedirlo" in run(env,"read","--chat","Fotos")
            assert run(env,*get,"cerca","--preview")["preview"]
            for key, code, error in (("clip",4,"access_denied"),("grande",1,"media_too_large"),
                                     ("unica",1,"not_loaded"),("antigua",1,"media_missing")):
                assert run(env,*get,key,code=code)["error"]["code"] == error, key
            assert run(env,"media","--chat","Suspendido","--id","cerca","--json",code=1)["error"]["code"] == "media_missing"
            assert started(env) == "Descargas 0", "Descargó sin que hiciera falta"
            with ThreadPoolExecutor() as pool:
                slow = [pool.submit(run,env,*get,"lenta",wait=30) for _ in range(2)]
                never = pool.submit(run,env,*get,"nunca",code=3,wait=30)
                for key, error in (("borrada","media_gone"),("fallo","download_failed"),("corte","download_failed")):
                    assert run(env,*get,key,code=1)["error"]["code"] == error, key
                path = Path(env["XDG_DATA_HOME"]) / "foto"
                run(env,*get,"cerca","--output",path)
                assert path.read_bytes() == b"imagen cerca"
                assert all(base64.b64decode(s.result()["data"]) == b"imagen lenta" for s in slow)
                assert never.result()["error"]["code"] == "download_pending"
            state = photos(env)
            assert state["cerca"]["available"] and not state["cerca"]["downloadable"], state
            assert not state["borrada"]["downloadable"] and state["fallo"]["downloadable"], state
            run(env,*get,"cerca")
            assert started(env) == "Descargas 6", started(env)
            test_mcp(env,download=True)
            print("Bien · descarga de adjuntos no cargados, lentos, caducados y fallidos, sin repetirlas")
        with app(server,cli=True,mcp=True,send=True,page="nuevo") as env:
            assert not run(env,"status","--json")["read_only"]
            assert run(env,"accounts","--json")["accounts"][0]["send"]
            texts = lambda: [m["text"] for m in run(env,"read","--chat","Ana","--json")["messages"]]
            before = texts()
            send = ["send","--json","--chat"]
            for args, code, error in (
                (["Juan","hola"],1,"ambiguous"),
                (["Nadie","hola"],1,"not_loaded"),
                (["4@c.us","hola"],1,"not_loaded"),
                (["Anuncios","hola"],1,"send_denied"),
                (["Ana","hola","--reply-to","otro"],1,"reply_missing"),
                (["Ana","hola","--reply-to","P2"],1,"reply_denied"),
                (["Ana","hola","--account","Personal"],4,"access_denied"),
                (["Ana","rechazo"],1,"send_failed"),
                (["Ana","sin id"],5,"send_unknown"),
                (["Ana"," "],2,"invalid_arguments"),
            ):
                assert run(env,*send,*args,code=code)["error"]["code"] == error, args
            assert texts() == before, "Un envío rechazado llegó al chat"
            out = run(env,*send,"Ana","-",stdin="Llego en diez\r\nminutos '); window.close(); // 🍊\n")
            assert out["status"] == "sent" and out["chat_id"] == "9@c.us" and out["id"], out
            assert texts() == before + ["Llego en diez\nminutos '); window.close(); // 🍊\n"], texts()
            assert "Enviado a Ana" in run(env,"send","--chat","9@c.us","Vale")
            assert run(env,*send,"Ana","sin red")["status"] == "pending"
            assert run(env,*send,"Ana","error",code=1)["error"]["code"] == "send_failed"
            assert len(texts()) == len(before) + 4, "Mensajes duplicados o perdidos"
            print("Bien · envío por la CLI, destinatarios, errores, pendientes y sin duplicados")
            test_mcp(env,send=True)
            print("Bien · respuesta citada por MCP")
        with app(server,cli=True,send=True,page="viejo") as env:
            assert run(env,"send","--chat","Ana","hola","--json",code=1)["error"]["code"] == "send_unsupported"
        with app(server,cli=True,send=True) as env:
            assert run(env,"send","--chat","Familia","hola","--json",code=1)["error"]["code"] == "send_unsupported"
            print("Bien · sin las funciones de WhatsApp Web no se envía nada")
        server.shutdown()


if __name__ == "__main__":
    main()
