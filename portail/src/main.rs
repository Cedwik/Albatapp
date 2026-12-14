//! Albatapp : le portail privé du Zima.
//! Sert la page (la même que la vitrine publique) et dit, pour chaque site de la maison,
//! s'il répond et dans quelle version. Aucune donnée personnelle, aucune écriture.

use serde_json::{json, Value};
use std::io::Read;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Où joindre un site : un port du Zima, ou une adresse complète.
#[derive(Clone, Debug, PartialEq)]
enum Cible {
    Port(u16),
    Adresse(String),
}

#[derive(Clone, Debug, PartialEq)]
struct Site {
    id: String,
    cible: Cible,
}

#[derive(Clone, Default)]
struct Etat {
    repond: bool,
    controle: u64,
    version: String,
    appli: String,
    maj: String,
}

struct App {
    web: PathBuf,
    hote: String,
    sites: Vec<Site>,
    etats: Mutex<Vec<Etat>>,
    /// Ports du Zima qui répondent : (heure du relevé, liste triée de (port, titre de la page s'il y en a une)).
    ports: Mutex<(u64, Vec<(u16, String)>)>,
    build: i64,
    date: String,
    suivante: AtomicI64,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn id_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 30 && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn hote_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 100 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

fn adresse_ok(s: &str) -> bool {
    let reste = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://"));
    match reste {
        Some(r) => {
            let (hote, _) = r.split_once('/').unwrap_or((r, ""));
            let hote = hote.rsplit_once(':').map(|(h, p)| if p.parse::<u16>().is_ok() { h } else { "" }).unwrap_or(hote);
            s.len() <= 200 && hote_ok(hote) && s.chars().all(|c| c.is_ascii_graphic() && !"\"'<>\\@".contains(c))
        }
        None => false,
    }
}

/// « nidpie=8420,auxfourneaux=18455,autre=https://exemple.ts.net » ; ce qui est mal écrit est ignoré.
fn lire_sites(texte: &str) -> Vec<Site> {
    let mut out: Vec<Site> = Vec::new();
    for morceau in texte.split(',') {
        let Some((id, cible)) = morceau.trim().split_once('=') else { continue };
        let (id, cible) = (id.trim(), cible.trim());
        if !id_ok(id) || out.iter().any(|s| s.id == id) || out.len() >= 40 {
            continue;
        }
        let cible = match cible.parse::<u16>() {
            Ok(p) if p > 0 => Cible::Port(p),
            _ if adresse_ok(cible) => Cible::Adresse(cible.trim_end_matches('/').to_string()),
            _ => continue,
        };
        out.push(Site { id: id.to_string(), cible });
    }
    out
}

/// Ce qu'un autre site nous dit de lui n'est gardé que s'il ressemble à une version ou une date.
fn propre(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric() || ".:-+ ".contains(*c)).take(40).collect()
}

/// Valeur de `nom="…"` dans la balise <body> d'une page.
fn attribut(page: &str, nom: &str) -> String {
    let Some(debut) = page.find("<body") else { return String::new() };
    let balise = &page[debut..];
    let balise = &balise[..balise.find('>').unwrap_or(balise.len())];
    let cle = format!("{nom}=\"");
    match balise.find(&cle) {
        Some(i) => {
            let v = &balise[i + cle.len()..];
            propre(&v[..v.find('"').unwrap_or(0)])
        }
        None => String::new(),
    }
}

fn lire(agent: &ureq::Agent, url: &str) -> Option<String> {
    let r = agent.get(url).call().ok()?;
    if r.status() != 200 {
        return None;
    }
    // 512 Ko au plus : la balise <body> est au début de la page
    let mut buf = Vec::new();
    r.into_reader().take(512 * 1024).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn controler(agent: &ureq::Agent, base: &str) -> Etat {
    let mut e = Etat { controle: maintenant(), ..Default::default() };
    let Some(page) = lire(agent, &format!("{base}/")) else { return e };
    e.repond = true;
    e.version = attribut(&page, "data-version");
    e.appli = attribut(&page, "data-appli");
    e.maj = attribut(&page, "data-maj");
    if e.version.is_empty() {
        // NidPie donne sa version par /api/ping
        if let Some(v) = lire(agent, &format!("{base}/api/ping")).and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
            e.version = propre(v["version"].as_str().unwrap_or(""));
            e.maj = propre(v["build_date"].as_str().unwrap_or(""));
        }
    }
    e
}

fn maintenant() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn base(app: &App, s: &Site) -> String {
    match &s.cible {
        Cible::Port(p) => format!("http://{}:{}", app.hote, p),
        Cible::Adresse(a) => a.clone(),
    }
}

/// Toutes les minutes : chaque site répond-il, et dans quelle version ?
fn surveiller(app: Arc<App>) {
    std::thread::spawn(move || {
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(6)).redirects(2).user_agent("albatapp-portail").build();
        loop {
            for (i, s) in app.sites.iter().enumerate() {
                let e = controler(&agent, &base(&app, s));
                lock(&app.etats)[i] = e;
            }
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}

/// Titre d'une page (`<title>`), réduit à des lettres, chiffres et ponctuation simple.
fn titre(page: &str) -> String {
    let bas = page.to_ascii_lowercase();
    let Some(d) = bas.find("<title") else { return String::new() };
    let Some(o) = bas[d..].find('>') else { return String::new() };
    let debut = d + o + 1;
    let fin = bas[debut..].find("</title").map(|f| debut + f).unwrap_or(debut);
    let propre: String = page[debut..fin].chars().filter(|c| c.is_alphanumeric() || " -.'·:".contains(*c)).collect();
    propre.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect()
}

/// Quels ports de la machine répondent ? Simple essai de connexion sur chacun, sans rien envoyer.
fn ports_ouverts(hote: &str) -> Vec<u16> {
    let Some(ip) = (hote, 0u16).to_socket_addrs().ok().and_then(|mut a| a.next()).map(|a| a.ip()) else { return Vec::new() };
    let suivant = Arc::new(AtomicU32::new(1));
    let fils: Vec<_> = (0..64)
        .map(|_| {
            let suivant = suivant.clone();
            std::thread::spawn(move || {
                let mut ouverts = Vec::new();
                loop {
                    let p = suivant.fetch_add(1, Ordering::Relaxed);
                    if p > 65535 {
                        return ouverts;
                    }
                    if TcpStream::connect_timeout(&SocketAddr::new(ip, p as u16), Duration::from_millis(300)).is_ok() {
                        ouverts.push(p as u16);
                    }
                }
            })
        })
        .collect();
    let mut tous: Vec<u16> = fils.into_iter().flat_map(|f| f.join().unwrap_or_default()).collect();
    tous.sort_unstable();
    tous
}

/// Toutes les dix minutes : la liste des ports occupés, avec le titre de la page quand c'en est une.
fn relever_ports(app: Arc<App>) {
    std::thread::spawn(move || {
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(2)).redirects(2).user_agent("albatapp-portail").build();
        loop {
            let liste: Vec<(u16, String)> = ports_ouverts(&app.hote)
                .into_iter()
                .map(|p| (p, lire(&agent, &format!("http://{}:{}/", app.hote, p)).map(|t| titre(&t)).unwrap_or_default()))
                .collect();
            *lock(&app.ports) = (maintenant(), liste);
            std::thread::sleep(Duration::from_secs(600));
        }
    });
}

/// Version suivante du portail : dernier numéro de construction sur GitHub Actions (dépôt public), toutes les 5 minutes.
fn suivre_github(app: Arc<App>) {
    if app.build <= 0 {
        return;
    }
    std::thread::spawn(move || {
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(10)).user_agent("albatapp-portail").build();
        loop {
            let url = "https://api.github.com/repos/Cedwik/Albatapp/actions/workflows/publier.yml/runs?branch=main&per_page=5";
            let n = agent
                .get(url)
                .set("Accept", "application/vnd.github+json")
                .call()
                .ok()
                .and_then(|r| r.into_string().ok())
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .and_then(|v| {
                    v["workflow_runs"]
                        .as_array()?
                        .iter()
                        .filter(|r| r["conclusion"].is_null() || r["conclusion"] == "success")
                        .filter_map(|r| r["run_number"].as_i64())
                        .max()
                })
                .unwrap_or(0);
            app.suivante.store(n, Ordering::Relaxed);
            std::thread::sleep(Duration::from_secs(300));
        }
    });
}

struct Rep {
    status: u16,
    ctype: &'static str,
    body: Vec<u8>,
    cache: &'static str,
}

fn erreur(status: u16, msg: &str) -> Rep {
    Rep { status, ctype: "application/json; charset=utf-8", body: json!({ "erreur": msg }).to_string().into_bytes(), cache: "no-store" }
}

fn etat(app: &App) -> Value {
    let etats = lock(&app.etats);
    let sites: Vec<Value> = app
        .sites
        .iter()
        .zip(etats.iter())
        .map(|(s, e)| {
            let (port, adresse) = match &s.cible {
                Cible::Port(p) => (json!(p), Value::Null),
                Cible::Adresse(a) => (Value::Null, json!(a)),
            };
            json!({ "id": s.id, "port": port, "adresse": adresse, "repond": e.repond, "controle": e.controle,
                    "version": e.version, "appli": e.appli, "maj": e.maj })
        })
        .collect();
    let (releve, liste) = lock(&app.ports).clone();
    let ports: Vec<Value> = liste.iter().map(|(p, t)| json!({ "port": p, "titre": t })).collect();
    json!({ "version": app.build, "maj": app.date, "suivante": app.suivante.load(Ordering::Relaxed), "sites": sites,
            "ports": { "releve": releve, "liste": ports } })
}

fn type_de(nom: &str) -> &'static str {
    match nom.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "jpg" => "image/jpeg",
        "webp" => "image/webp",
        "ttf" => "font/ttf",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn nom_sur(n: &str) -> bool {
    !n.is_empty() && n.len() <= 80 && !n.starts_with('.') && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
}

/// Un fichier du site : « nom » ou « dossier/nom », jamais plus profond, jamais de « .. ».
fn chemin_sur(chemin: &str) -> Option<Vec<&str>> {
    let parts: Vec<&str> = chemin.split('/').collect();
    (parts.len() <= 2 && parts.iter().all(|p| nom_sur(p))).then_some(parts)
}

fn fichier(app: &App, chemin: &str) -> Rep {
    let Some(parts) = chemin_sur(chemin) else { return erreur(404, "Introuvable.") };
    let mut path = app.web.clone();
    for p in &parts {
        path.push(p);
    }
    let Ok(mut body) = std::fs::read(&path) else { return erreur(404, "Introuvable.") };
    let index = chemin == "index.html";
    if index {
        let ver = if app.build > 0 { app.build.to_string() } else { "dev".into() };
        body = String::from_utf8_lossy(&body).replace("__V__", &ver).replace("__MAJ__", &propre(&app.date)).replace("__MODE__", "portail").into_bytes();
    }
    let leger = index || chemin == "applis.json";
    Rep { status: 200, ctype: type_de(chemin), body, cache: if leger { "no-cache" } else { "public, max-age=3600" } }
}

fn repondre(app: &App, methode: &str, url: &str) -> Rep {
    if methode != "GET" && methode != "HEAD" {
        return erreur(405, "Ce portail ne fait que montrer.");
    }
    let chemin = url.split(['?', '#']).next().unwrap_or("");
    match chemin {
        "/api/etat" => Rep { status: 200, ctype: "application/json; charset=utf-8", body: etat(app).to_string().into_bytes(), cache: "no-store" },
        "/" => fichier(app, "index.html"),
        c if c.starts_with("/api/") => erreur(404, "Introuvable."),
        c => fichier(app, c.trim_start_matches('/')),
    }
}

const ENTETES: [(&str, &str); 7] = [
    ("Content-Security-Policy", "default-src 'self'; img-src 'self'; font-src 'self'; style-src 'self'; script-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'"),
    ("X-Content-Type-Options", "nosniff"),
    ("Referrer-Policy", "no-referrer"),
    ("X-Frame-Options", "DENY"),
    ("Permissions-Policy", "camera=(), geolocation=(), microphone=()"),
    ("Cross-Origin-Opener-Policy", "same-origin"),
    ("Cross-Origin-Resource-Policy", "same-origin"),
];

fn servir(app: &App, rq: tiny_http::Request) {
    let methode = rq.method().as_str().to_string();
    let r = repondre(app, &methode, rq.url());
    let body = if methode == "HEAD" { Vec::new() } else { r.body };
    let mut resp = tiny_http::Response::from_data(body).with_status_code(r.status);
    let entetes = ENTETES.iter().copied().chain([("Content-Type", r.ctype), ("Cache-Control", r.cache)]);
    for (k, v) in entetes {
        if let Ok(h) = tiny_http::Header::from_bytes(k, v) {
            resp.add_header(h);
        }
    }
    let _ = rq.respond(resp);
}

fn main() {
    let env = |k: &str, d: &str| std::env::var(k).unwrap_or_else(|_| d.into());
    let hote = env("PORTAIL_HOTE", "host.docker.internal");
    if !hote_ok(&hote) {
        eprintln!("PORTAIL_HOTE n'est pas un nom de machine valable. Arrêt.");
        std::process::exit(2);
    }
    let sites = lire_sites(&env("PORTAIL_SITES", ""));
    let port: u16 = env("PORTAIL_PORT", "8470").parse().unwrap_or(8470);
    let app = Arc::new(App {
        web: PathBuf::from(env("PORTAIL_WEB", "/app/web")),
        hote,
        etats: Mutex::new(vec![Etat::default(); sites.len()]),
        sites,
        ports: Mutex::new((0, Vec::new())),
        build: env("AL_BUILD", "0").parse().unwrap_or(0),
        date: env("AL_DATE", ""),
        suivante: AtomicI64::new(0),
    });
    surveiller(app.clone());
    relever_ports(app.clone());
    suivre_github(app.clone());
    let server = Arc::new(tiny_http::Server::http(("0.0.0.0", port)).expect("port indisponible"));
    println!("Albatapp : portail sur le port {port}, {} site(s) surveillé(s)", app.sites.len());
    let mut fils = Vec::new();
    for _ in 0..4 {
        let (s, a) = (server.clone(), app.clone());
        fils.push(std::thread::spawn(move || {
            while let Ok(rq) = s.recv() {
                // une erreur imprévue sur une requête ne doit pas arrêter le serveur
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| servir(&a, rq))).is_err() {
                    eprintln!("Requête interrompue par une erreur interne.");
                }
            }
        }));
    }
    for f in fils {
        let _ = f.join();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sites_lus() {
        let s = lire_sites("nidpie=8420, auxfourneaux=18455 ,loin=https://zima.exemple.ts.net/");
        assert_eq!(s.len(), 3);
        assert_eq!(s[0], Site { id: "nidpie".into(), cible: Cible::Port(8420) });
        assert_eq!(s[2].cible, Cible::Adresse("https://zima.exemple.ts.net".into()));
    }

    #[test]
    fn sites_refuses() {
        for mauvais in ["", "nidpie", "NidPie=8420", "a=0", "a=99999", "a=ftp://x", "a=javascript:alert(1)", "a=https://x/\"><script>",
            "a=https://moi@pirate.exemple", "a=https://", "a b=80", "a=http://exemple.com:port"] {
            assert!(lire_sites(mauvais).is_empty(), "{mauvais}");
        }
        assert_eq!(lire_sites("a=80,a=81").len(), 1, "pas de doublon");
    }

    #[test]
    fn attributs_de_la_page() {
        let page = "<html><body data-version=\"34\" data-appli=\"0.45\" data-maj=\"2026-12-10T11:50:25Z\"><p data-version=\"99\">";
        assert_eq!(attribut(page, "data-version"), "34");
        assert_eq!(attribut(page, "data-appli"), "0.45");
        assert_eq!(attribut(page, "data-maj"), "2026-12-10T11:50:25Z");
        assert_eq!(attribut("<body>", "data-version"), "");
        assert_eq!(attribut("pas de page", "data-version"), "");
        assert_eq!(attribut("<body data-version=\"<script>alert(1)</script>\">", "data-version"), "");
        assert_eq!(attribut("<body data-version=\"1<b>2\">", "data-version"), "");
        assert_eq!(propre("<img src=x onerror=1>"), "img srcx onerror1");
    }

    #[test]
    fn chemins() {
        assert!(chemin_sur("app.css").is_some());
        assert!(chemin_sur("images/nidpie.png").is_some());
        for mauvais in ["", "../Cargo.toml", "images/../../etc/passwd", "a/b/c.png", ".git/config", "images/.cache", "/etc/passwd", "a\\b", "%2e%2e/x"] {
            assert!(chemin_sur(mauvais).is_none(), "{mauvais}");
        }
    }

    #[test]
    fn reponses() {
        let app = App { web: PathBuf::from("../web"), hote: "localhost".into(), sites: lire_sites("nidpie=8420"), etats: Mutex::new(vec![Etat::default()]),
            ports: Mutex::new((1765710000, vec![(8420, "NidPie".into())])), build: 7, date: "2026-12-14T10:00:00Z".into(), suivante: AtomicI64::new(0) };
        let page = String::from_utf8(repondre(&app, "GET", "/").body).unwrap();
        assert!(page.contains("data-mode=\"portail\"") && page.contains("data-version=\"7\"") && !page.contains("__"));
        assert_eq!(repondre(&app, "POST", "/").status, 405);
        assert_eq!(repondre(&app, "GET", "/api/autre").status, 404);
        assert_eq!(repondre(&app, "GET", "/../portail/Cargo.toml").status, 404);
        assert_eq!(repondre(&app, "GET", "/images/nidpie.png?x=1").status, 200);
        let e: Value = serde_json::from_slice(&repondre(&app, "GET", "/api/etat").body).unwrap();
        assert_eq!(e["version"], 7);
        assert_eq!(e["sites"][0]["port"], 8420);
        assert_eq!(e["sites"][0]["repond"], false);
        assert_eq!(e["ports"]["liste"][0]["port"], 8420);
        assert_eq!(e["ports"]["liste"][0]["titre"], "NidPie");
    }

    #[test]
    fn titres() {
        assert_eq!(titre("<html><head><TITLE>Mes  Étagères\n</TITLE>"), "Mes Étagères");
        assert_eq!(titre("<title>a<script>alert(1)</script></title>"), "ascriptalert1script");
        assert_eq!(titre("<title>\"><img src=x onerror=1>"), "");
        assert_eq!(titre("pas de titre"), "");
        assert_eq!(titre(&format!("<title>{}</title>", "x".repeat(500))).len(), 60);
    }

    #[test]
    fn ports_qui_repondent() {
        let ecoute = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = ecoute.local_addr().unwrap().port();
        assert!(ports_ouverts("127.0.0.1").contains(&port));
        drop(ecoute);
        assert!(!ports_ouverts("127.0.0.1").contains(&port));
        assert!(ports_ouverts("nom-qui-n-existe-pas.invalid").is_empty());
    }
}
