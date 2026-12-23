"""Trial only: what ends a dialog that a page of Safari shows while it loads, and when a slow page is there."""
import http.server, json, subprocess, threading, time

PAGES = {
    "/second": "<title>Second</title><p>Second",
    "/alert": "<title>Alert page</title><p>Alert page</p><script>alert('on load')</script><p>after",
    "/ask": "<title>Ask page</title><p id=a>-</p><script>a.textContent='said '+confirm('sure?')</script>",
    "/slow": "<title>Slow</title><script defer src=/slow.js></script><h1>Slow page</h1><p>Still coming.</p>",
}
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        path = self.path.split("?")[0]
        if path == "/slow.js":
            time.sleep(14)
        body = ("<!doctype html><meta charset=utf-8>" + PAGES[path] if path in PAGES else "1;").encode()
        self.send_response(200)
        self.send_header("content-type", "text/html" if path in PAGES else "text/javascript")
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
        print("   server", round(time.time() - T, 2), self.path, flush=True)
    def log_message(self, *a): pass
T = time.time()
srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
threading.Thread(target=srv.serve_forever, daemon=True).start()
AT = f"http://127.0.0.1:{srv.server_port}"
READ = "JSON.stringify([location.pathname+location.hash,document.readyState,document.title,Math.round(performance.timeOrigin)%1000000,(document.body||{}).innerText])"
def osa(code, wait=8):
    t = time.time()
    try:
        r = subprocess.run(["osascript", "-l", "JavaScript", "-e", "const app=Application('Safari');const t=()=>app.windows[0].currentTab;" + code],
                           capture_output=True, text=True, timeout=wait)
        out = (r.stdout + r.stderr).strip()
    except subprocess.TimeoutExpired:
        out = "STUCK"
    print(f"{round(t - T, 2)} +{round(time.time() - t, 2)} {code[:90]} => {out[:900]}", flush=True)
    return out
def load(p): osa(f"t().url={json.dumps(AT + p)};1")
def read(wait=4): return osa(f"app.doJavaScript({json.dumps(READ)},{{in:t()}})", wait)
def poll(n):
    osa("const o=[];let last='';for(let i=0;i<%d;i++){const b=Date.now();const s=app.doJavaScript(%s,{in:t()});if(s!==last){o.push([i,Date.now()-b,s]);last=s}delay(0.1)}JSON.stringify(o)" % (n, json.dumps(READ)), 30)
subprocess.run(["open", "-a", "Safari"]); time.sleep(5)
osa(f"app.Document({{url:{json.dumps(AT + '/second')}}}).make();1", 20); time.sleep(2); read()
print("== clean page to a slow one"); load("/slow"); poll(40)
print("== url + #"); load("/second"); time.sleep(1); load("/alert"); time.sleep(1); read(); osa("const u=t().url();t().url=u+'#';u"); poll(12)
print("== confirm, url + #"); load("/ask"); time.sleep(1); read(); osa("const u=t().url();t().url=u+'#';u"); poll(12)
print("== javascript: address"); load("/second"); time.sleep(1); load("/alert"); time.sleep(1); read(); osa("t().url='javascript:void 0';1"); poll(12)
print("== another page over the dialog"); load("/second"); time.sleep(1); load("/alert"); time.sleep(1); read(); load("/slow"); poll(40)
