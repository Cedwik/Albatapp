'use strict';
// Albatapp : la même page sert de vitrine publique (GitHub Pages) et de portail privé (Zima).
// Le mode est écrit dans <body data-mode> par le serveur ou par la publication.

const B = document.body.dataset;
const PORTAIL = B.mode === 'portail';
const S = { applis: [], editeur: {}, sites: {}, controle: 0, ports: { releve: 0, liste: [] }, ouvertes: new Set(), portsVisibles: false, erreur: '' };

function h(tag, attrs, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v == null || v === false) continue;
    if (k === 'text') e.textContent = v;
    else if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else e.setAttribute(k, v === true ? '' : v);
  }
  for (const k of kids.flat()) if (k != null && k !== false) e.append(k);
  return e;
}
const p2 = n => String(n).padStart(2, '0');
const txt = (v, max) => (typeof v === 'string' ? v.slice(0, max || 400) : '');

// ---------- Données : tout ce qui arrive est vérifié avant d'être affiché ----------

function lireAppli(a) {
  if (!a || typeof a !== 'object' || !/^[a-z0-9-]{1,30}$/.test(a.id || '')) return null;
  const lien = txt(a.lien, 300);
  return {
    id: a.id,
    nom: txt(a.nom, 40) || a.id,
    phrase: txt(a.phrase, 120),
    description: txt(a.description, 600),
    icone: /^images\/[A-Za-z0-9._-]{1,60}$/.test(a.icone || '') ? a.icone : '',
    pour: Array.isArray(a.pour) ? a.pour.slice(0, 6).map(x => txt(x, 24)).filter(Boolean) : [],
    vitrine: a.vitrine === true,
    etat: ['playstore', 'apk', 'bientot', 'presentation'].includes(a.etat) ? a.etat : 'bientot',
    lien: lien.startsWith('https://') ? lien : '',
    version: txt(a.version, 20),
    date: txt(a.date, 20),
    nouveautes: Array.isArray(a.nouveautes) ? a.nouveautes.slice(0, 5).map(n => ({
      version: txt(n && n.version, 20), date: txt(n && n.date, 20),
      points: Array.isArray(n && n.points) ? n.points.slice(0, 8).map(x => txt(x, 300)).filter(Boolean) : []
    })).filter(n => n.points.length) : []
  };
}

function lireSite(s) {
  if (!s || typeof s !== 'object' || !/^[a-z0-9-]{1,30}$/.test(s.id || '')) return null;
  let url = '';
  if (Number.isInteger(s.port) && s.port > 0 && s.port < 65536) url = 'http://' + location.hostname + ':' + s.port + '/';
  else if (typeof s.adresse === 'string') {
    try { const u = new URL(s.adresse); if (u.protocol === 'https:' || u.protocol === 'http:') url = u.href; } catch (e) { /* adresse refusée */ }
  }
  if (!url) return null;
  return { id: s.id, url, port: Number.isInteger(s.port) ? s.port : 0, repond: s.repond === true, controle: Number(s.controle) || 0, version: txt(s.version, 40), appli: txt(s.appli, 40), maj: txt(s.maj, 40) };
}

async function charger() {
  try {
    const r = await fetch('applis.json', { cache: 'no-cache' });
    if (!r.ok) throw new Error('liste');
    const d = await r.json();
    S.applis = (Array.isArray(d.applis) ? d.applis : []).map(lireAppli).filter(Boolean).filter(a => PORTAIL || a.vitrine);
    const e = d.editeur || {};
    S.editeur = { nom: txt(e.nom, 80), adresse: txt(e.adresse, 200), courriel: /^[^\s@<>]+@[^\s@<>]+$/.test(e.courriel || '') ? e.courriel : '' };
    S.erreur = '';
  } catch (err) {
    S.erreur = 'La liste des applications n\'a pas pu être lue. Rechargez la page.';
  }
  const cible = location.hash.slice(1);
  if (S.applis.some(a => a.id === cible)) S.ouvertes.add(cible);
  afficher();
  verifier();
  if (cible && S.ouvertes.has(cible)) { const l = document.getElementById(cible); if (l) l.scrollIntoView(); }
}

// ---------- Dates ----------

function jour(iso) {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso || '');
  return m ? m[3] + '/' + m[2] + '/' + m[1] : '';
}
function moment(iso) {
  const d = new Date(iso || '');
  return isNaN(d) ? '' : p2(d.getDate()) + '/' + p2(d.getMonth() + 1) + ' à ' + p2(d.getHours()) + ':' + p2(d.getMinutes());
}

// ---------- Une ligne du tableau ----------

const ETATS_VITRINE = {
  playstore: ['ok', 'Disponible'],
  apk: ['ok', 'Disponible'],
  bientot: ['attente', 'Bientôt disponible'],
  presentation: ['eteint', 'En préparation']
};

function etatDe(a) {
  if (!PORTAIL) return ETATS_VITRINE[a.etat];
  const s = S.sites[a.id];
  if (!s) return ['eteint', 'Appli seule, pas de site'];
  if (!s.controle) return ['attente', 'Contrôle en cours'];
  return s.repond ? ['ok', 'En ligne'] : ['panne', 'Ne répond pas'];
}

function versionDe(a) {
  const s = PORTAIL && S.sites[a.id];
  const out = [];
  const appli = (s && s.appli) || a.version;
  if (appli) out.push('appli ' + appli);
  if (s && s.version && s.version !== 'dev') out.push('site ' + (/^\d+$/.test(s.version) ? 'n° ' + s.version : s.version));
  const quand = (s && moment(s.maj)) || jour(a.date);
  if (quand) out.push('mis à jour le ' + quand);
  return out;
}

function action(a) {
  if (PORTAIL) {
    const s = S.sites[a.id];
    return s ? h('a', { class: 'bouton', href: s.url, rel: 'noopener noreferrer' }, 'Ouvrir ', h('span', { class: 'cache', text: a.nom })) : null;
  }
  if (a.lien && a.etat === 'playstore') return h('a', { class: 'bouton', href: a.lien, rel: 'noopener noreferrer' }, 'Voir sur Google Play');
  if (a.lien && a.etat === 'apk') return h('a', { class: 'bouton', href: a.lien, rel: 'noopener noreferrer' }, 'Télécharger l\'appli');
  return null;
}

function ligne(a) {
  const [voyant, libelle] = etatDe(a);
  const ouverte = S.ouvertes.has(a.id);
  const detail = 'detail-' + a.id;
  return h('li', { class: 'ligne' + (ouverte ? ' ouverte' : ''), id: a.id },
    h('div', { class: 'tete' },
      a.icone ? h('img', { class: 'icone', src: a.icone, alt: '', width: 56, height: 56, loading: 'lazy' })
        : h('span', { class: 'icone lettre', 'aria-hidden': 'true', text: a.nom.charAt(0) }),
      h('div', { class: 'qui' }, h('h2', { text: a.nom }), h('p', { text: a.phrase })),
      h('div', { class: 'etat' },
        h('span', { class: 'voyant ' + voyant }, h('i', { 'aria-hidden': 'true' }), libelle),
        h('span', { class: 'versions' }, versionDe(a).map(t => h('span', { text: t })))),
      h('div', { class: 'gestes' },
        action(a),
        h('button', { class: 'plus', type: 'button', 'aria-expanded': String(ouverte), 'aria-controls': detail,
          onclick: () => { ouverte ? S.ouvertes.delete(a.id) : S.ouvertes.add(a.id); afficher(); const b = document.querySelector('#' + a.id + ' .plus'); if (b) b.focus(); } },
          ouverte ? 'Refermer' : 'En savoir plus', h('span', { class: 'cache', text: ' sur ' + a.nom })))),
    ouverte ? h('div', { class: 'detail', id: detail },
      h('div', { class: 'texte' },
        h('p', { text: a.description }),
        a.pour.length ? h('p', { class: 'pour' }, 'Pour ', a.pour.join(', ').replace(/, ([^,]*)$/, ' et $1'), '.') : null),
      a.nouveautes.length ? h('div', { class: 'nouveautes' },
        h('h3', { text: 'Dernières nouveautés' }),
        a.nouveautes.map(n => h('div', { class: 'cran' },
          h('p', { class: 'quand' }, [n.version && (/^\d/.test(n.version) ? 'Version ' + n.version : n.version), jour(n.date)].filter(Boolean).join(', ')),
          h('ul', null, n.points.map(t => h('li', { text: t })))))) : null) : null);
}

// ---------- Les ports occupés du Zima (portail seulement) ----------

function lirePorts(p) {
  const liste = (p && Array.isArray(p.liste) ? p.liste : []).slice(0, 2000)
    .filter(x => x && Number.isInteger(x.port) && x.port > 0 && x.port < 65536)
    .map(x => ({ port: x.port, titre: txt(x.titre, 60) }));
  return { releve: Number(p && p.releve) || 0, liste };
}

function ports() {
  const { releve, liste } = S.ports;
  const d = new Date(releve * 1000);
  const noms = {};
  for (const a of S.applis) { const s = S.sites[a.id]; if (s && s.port) noms[s.port] = a.nom; }
  const bouton = h('button', { class: 'plus', id: 'bouton-ports', type: 'button', 'aria-expanded': String(S.portsVisibles), 'aria-controls': 'ports',
    onclick: () => { S.portsVisibles = !S.portsVisibles; afficher(); document.getElementById('bouton-ports').focus(); } },
    S.portsVisibles ? 'Masquer les ports' : 'Voir les ports occupés du Zima');
  if (!S.portsVisibles) return h('section', { class: 'ports' }, bouton);
  return h('section', { class: 'ports', 'aria-labelledby': 'titre-ports' },
    bouton,
    h('div', { id: 'ports' },
    h('h2', { id: 'titre-ports', text: 'Ports occupés sur le Zima' }),
    h('p', { class: 'bilan', text: !releve ? 'Premier relevé en cours, il prend une minute ou deux.'
      : liste.length + ' port' + (liste.length > 1 ? 's répondent' : ' répond') + ', relevé à ' + p2(d.getHours()) + ':' + p2(d.getMinutes()) + '. Un port absent de cette liste est en principe libre.' }),
    liste.length ? h('ul', { class: 'liste-ports' }, liste.map(x => h('li', null,
      h('b', { text: String(x.port) }),
      noms[x.port] ? h('span', { text: noms[x.port] }) : x.titre ? h('span', { text: x.titre }) : h('span', { class: 'inconnu', text: 'Service sans page' })))) : null));
}

// ---------- La page ----------

function bilan() {
  const ids = S.applis.filter(a => S.sites[a.id]);
  if (!ids.length) return 'Aucun site n\'est déclaré sur ce portail.';
  const ok = ids.filter(a => S.sites[a.id].repond).length;
  const d = new Date(S.controle * 1000);
  const heure = S.controle ? ', contrôlé à ' + p2(d.getHours()) + ':' + p2(d.getMinutes()) : '';
  return (ok === ids.length ? (ok === 1 ? 'Le site répond' : 'Les ' + ok + ' sites répondent') : ok + ' site' + (ok > 1 ? 's' : '') + ' sur ' + ids.length + ' répond' + (ok > 1 ? 'ent' : '')) + heure + '.';
}

function afficher() {
  const e = S.editeur;
  document.getElementById('app').replaceChildren(
    h('header', { class: 'haut' },
      h('p', { class: 'marque' }, h('img', { src: 'images/albatapp.svg', alt: '', width: 28, height: 28 }), PORTAIL ? 'Portail de la maison' : 'Atelier d\'applications'),
      h('h1', { text: 'Albatapp' }),
      h('p', { class: 'accroche', text: PORTAIL ? 'Tous nos sites et nos applications, au même endroit.' : 'Des applications conçues avec l\'aide de l\'IA, pour se simplifier la vie.' }),
      PORTAIL ? h('p', { class: 'bilan', role: 'status', text: bilan() }) : null),
    h('main', null,
      S.erreur ? h('p', { class: 'alerte', role: 'alert', text: S.erreur }) : h('ul', { class: 'tableau' }, S.applis.map(ligne)),
      PORTAIL && !S.erreur ? ports() : null),
    h('footer', { class: 'bas' },
      PORTAIL ? h('p', { text: 'Portail privé : joignable à la maison et par Tailscale seulement.' })
        : e.nom ? h('p', null, 'Éditeur : ' + e.nom + (e.adresse ? ', ' + e.adresse : '') + '. ', e.courriel ? h('a', { href: 'mailto:' + e.courriel, text: e.courriel }) : null) : null));
}

// ---------- Version (pastille, standard du projet) et état des sites ----------

const V = { chargee: B.version, maj: B.maj, etat: 'ok', suivante: 0, minuterie: 0 };

function pastille() {
  let b = document.querySelector('.ver-badge');
  if (!b) {
    b = h('div', { class: 'ver-badge', role: 'status' });
    document.body.append(b);
    b.addEventListener('click', () => { if (V.etat === 'ready') location.reload(); });
  }
  const d = new Date(V.maj || '');
  const parts = ['v' + V.chargee];
  if (!isNaN(d)) parts.push(p2(d.getDate()) + '/' + p2(d.getMonth() + 1) + ' ' + p2(d.getHours()) + ':' + p2(d.getMinutes()));
  parts.push({ ok: 'à jour', busy: 'n° ' + V.suivante + ' en cours d\'installation', down: 'serveur en redémarrage…', ready: 'nouvelle version installée · recharger', dev: 'version de développement' }[V.etat]);
  b.className = 'ver-badge ' + (V.etat === 'down' ? 'busy' : V.etat);
  b.replaceChildren(h('i', { class: 'dot' }), h('span', { text: parts.join(' · ') }));
  b.title = V.etat === 'ready' ? 'Toucher pour recharger' : '';
}

async function verifier() {
  clearTimeout(V.minuterie);
  let delai = PORTAIL ? 60000 : 180000;
  try {
    const r = await fetch(PORTAIL ? 'api/etat' : 'version.json', { cache: 'no-store' });
    if (!r.ok) throw new Error('etat');
    const e = await r.json();
    const v = Number(e.version) || 0;
    if (V.chargee === 'dev' || !/^\d+$/.test(V.chargee) || !v) V.etat = 'dev';
    else if (v > +V.chargee) V.etat = 'ready';
    else if (Number(e.suivante) > v) { V.etat = 'busy'; V.suivante = Number(e.suivante); delai = 30000; }
    else V.etat = 'ok';
    if (PORTAIL) {
      const sites = {};
      for (const s of (Array.isArray(e.sites) ? e.sites : []).map(lireSite).filter(Boolean)) sites[s.id] = s;
      // on ne redessine que si quelque chose a changé (sinon le clavier perdrait sa place toutes les minutes)
      const releves = lirePorts(e.ports);
      if (JSON.stringify([sites, releves]) !== JSON.stringify([S.sites, S.ports])) {
        S.sites = sites;
        S.ports = releves;
        S.controle = Math.max(0, ...Object.values(sites).map(s => s.controle));
        afficher();
      }
    }
  } catch (err) {
    // la vitrine n'a pas de serveur : une lecture ratée ne veut rien dire
    if (PORTAIL) { V.etat = 'down'; delai = 10000; }
  }
  pastille();
  V.minuterie = setTimeout(verifier, delai);
}
document.addEventListener('visibilitychange', () => { if (!document.hidden) verifier(); });

charger();
