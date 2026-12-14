#!/usr/bin/env python3
"""Contrôles du portail par HTTP : trois faux sites (un au standard, un façon NidPie, un éteint)."""
import http.server, json, os, subprocess, sys, threading, time, urllib.request, urllib.error

ICI = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BIN = os.path.join(ICI, "portail", "target", "release", "albatapp-portail")
OK = [0, 0]

def check(nom, vrai):
    OK[0 if vrai else 1] += 1
    print(("  ok   " if vrai else "  ÉCHEC ") + nom)

class Faux(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        genre = self.server.genre
        if self.path == "/" and genre == "standard":
            corps = b'<html><body data-version="34" data-appli="0.45" data-maj="2026-12-10T11:50:25Z"><p>site</p>'
        elif self.path == "/" and genre == "nidpie":
            corps = b"<html><body><p>site</p>"
        elif self.path == "/" and genre == "piege":
            corps = b'<html><body data-version="<img src=x onerror=alert(1)>" data-appli="0.1&quot;"><p>site</p>'
        elif self.path == "/api/ping" and genre == "nidpie":
            corps = json.dumps({"ok": True, "version": "212", "build_date": "2026-12-10T01:00:56Z"}).encode()
        else:
            self.send_response(404); self.end_headers(); return
        self.send_response(200); self.send_header("Content-Length", str(len(corps))); self.end_headers(); self.wfile.write(corps)

def faux(port, genre):
    s = http.server.ThreadingHTTPServer(("127.0.0.1", port), Faux); s.genre = genre
    threading.Thread(target=s.serve_forever, daemon=True).start()

def get(chemin, methode="GET"):
    rq = urllib.request.Request("http://127.0.0.1:8479" + chemin, method=methode)
    try:
        r = urllib.request.urlopen(rq, timeout=5)
        return r.status, dict(r.headers), r.read()
    except urllib.error.HTTPError as e:
        return e.code, dict(e.headers), e.read()

faux(8481, "standard"); faux(8482, "nidpie"); faux(8484, "piege")
env = dict(os.environ, PORTAIL_PORT="8479", PORTAIL_WEB=os.path.join(ICI, "web"), PORTAIL_HOTE="127.0.0.1", AL_BUILD="7", AL_DATE="2026-12-14T10:00:00Z",
           PORTAIL_SITES="mes-etageres=8481,nidpie=8482,howmycar=8483,aux-fourneaux=8484,mauvais=ftp://x,Autre=80")
p = subprocess.Popen([BIN], env=env)
try:
    time.sleep(2.5)
    st, h, b = get("/")
    page = b.decode()
    check("page servie, marquée portail et version 7", st == 200 and 'data-mode="portail"' in page and 'data-version="7"' in page and "__" not in page)
    check("en-têtes de sécurité", "default-src 'self'" in h.get("Content-Security-Policy", "") and h.get("X-Frame-Options") == "DENY" and h.get("X-Content-Type-Options") == "nosniff")
    st, h, b = get("/api/etat"); e = json.loads(b); s = {x["id"]: x for x in e["sites"]}
    check("quatre sites gardés, deux refusés", sorted(s) == ["aux-fourneaux", "howmycar", "mes-etageres", "nidpie"])
    check("site au standard : en ligne, version, appli, date", s["mes-etageres"]["repond"] and s["mes-etageres"]["version"] == "34" and s["mes-etageres"]["appli"] == "0.45" and s["mes-etageres"]["maj"] == "2026-12-10T11:50:25Z")
    check("site façon NidPie : version lue par /api/ping", s["nidpie"]["repond"] and s["nidpie"]["version"] == "212" and s["nidpie"]["maj"] == "2026-12-10T01:00:56Z")
    check("site éteint : ne répond pas", s["howmycar"]["repond"] is False and s["howmycar"]["controle"] > 0)
    check("texte piégé d'un site : rien de dangereux ne passe", not any(c in json.dumps(s["aux-fourneaux"]) for c in "<>&=") and "onerror" not in s["aux-fourneaux"]["version"])
    check("version du portail dans l'état", e["version"] == 7 and e["maj"] == "2026-12-14T10:00:00Z")
    check("état jamais gardé en cache", h.get("Cache-Control") == "no-store")
    for chemin in ["/app.css", "/app.js", "/applis.json", "/images/nidpie.png", "/polices/bricolage.ttf"]:
        check("fichier " + chemin, get(chemin)[0] == 200)
    for chemin in ["/../portail/Cargo.toml", "/images/../../portail/Cargo.toml", "/%2e%2e/portail/Cargo.toml", "/.git/config", "/a/b/c", "/api/autre", "/images/"]:
        check("refusé : " + chemin, get(chemin)[0] == 404)
    check("écriture refusée", get("/api/etat", "POST")[0] == 405 and get("/", "DELETE")[0] == 405)
    st, h, b = get("/", "HEAD"); check("HEAD sans corps", st == 200 and b == b"")
    for _ in range(90):
        pr = json.loads(get("/api/etat")[2])["ports"]
        if pr["releve"]: break
        time.sleep(1)
    lus = {x["port"]: x["titre"] for x in pr["liste"]}
    check("relevé des ports fait", pr["releve"] > 0)
    check("les ports des faux sites et du portail sont vus", all(q in lus for q in (8479, 8481, 8482, 8484)))
    check("le port éteint n'est pas dans la liste", 8483 not in lus)
    check("titre de la page du portail lu", lus.get(8479) == "Albatapp")
    check("titres sans rien de dangereux", not any(c in v for v in lus.values() for c in "<>\"&="))
finally:
    p.terminate()
print("%d contrôles, %d échec(s)" % (sum(OK), OK[1]))
sys.exit(1 if OK[1] else 0)
