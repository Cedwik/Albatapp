# Albatapp

Un seul dépôt, deux sites, la même page :

- **La vitrine publique** (GitHub Pages) : présente les applications marquées `"vitrine": true`. Aucune adresse de la maison.
- **Le portail privé** (sur le Zima, par Tailscale) : toutes les applications, un bouton « Ouvrir » vers chaque site, et pour chacun un voyant (en ligne ou non), sa version et sa date de mise à jour.

## Ce que contient le dépôt
- `web/` : la page (`index.html`, `app.css`, `app.js`), les icônes, et **`applis.json`**, la liste des applications.
- `portail/` : le serveur du portail (Rust). Il sert la page et demande chaque minute aux sites du Zima s'ils répondent.
- `tests/` : `test_portail.py` (contrôles par HTTP), `vitrine.py` (prépare la vitrine publique).
- `Dockerfile`, `zimaos-app.yaml`, `.github/workflows/publier.yml`.

## Ajouter ou changer une application
Tout se passe dans `web/applis.json` : nom, phrase, description, icône (dans `web/images/`), version, date, nouveautés.
- `"vitrine": true` : visible sur le site public. `false` : seulement sur le portail.
- `"etat"` (vitrine) : `bientot`, `presentation`, `playstore` ou `apk` ; pour les deux derniers, mettre l'adresse dans `"lien"` (https).
- `"editeur"` : nom, adresse et courriel. Une fois remplis, ils s'affichent en bas de la vitrine (mentions légales).

Pour que le portail montre le voyant d'un site : ajouter `nom=port` à `PORTAIL_SITES` (le nom est l'`id` de `applis.json`).

## Mise en ligne
À chaque envoi sur `main`, GitHub lance les contrôles, puis publie l'image `ghcr.io/cedwik/albatapp` (reprise par Watchtower sur le Zima) et la vitrine sur GitHub Pages.

1. GitHub : **Settings > Pages > Source : GitHub Actions** (une seule fois).
2. GitHub : rendre le paquet `albatapp` public (comme pour les autres sites).
3. ZimaOS : App Store > Installer une application personnalisée > Importer `zimaos-app.yaml`. Port **18470** (à changer s'il est pris).

## Sécurité
- Le portail ne garde et n'écrit rien ; il n'accepte que la lecture. Il n'ouvre aucun port sur Internet : maison et Tailscale seulement.
- Il n'a pas de code d'accès : il ne montre que des noms, des versions et des liens. Chaque site garde sa propre connexion.
- Le portail liste aussi les **ports occupés du Zima** (relevé toutes les dix minutes) : un simple essai de connexion sur chaque port, sans accès à Docker. Il ne voit ni les ports réservés à la machine elle-même (127.0.0.1) ni l'UDP.
- Ce qu'un site dit de lui (version, date, titre de page) est filtré avant d'être affiché. Les adresses surveillées viennent seulement du réglage `PORTAIL_SITES`.
- Page sans script ni police venus d'ailleurs ; règles strictes du navigateur (CSP). Conteneur sans root, en lecture seule, sans aucune capacité.
- Police Bricolage Grotesque (licence OFL, `web/polices/`).

## Lancer en local
```
cd portail && cargo build --release && cd ..
PORTAIL_WEB=web PORTAIL_HOTE=127.0.0.1 PORTAIL_SITES="nidpie=8420" portail/target/release/albatapp-portail
python3 tests/test_portail.py
```
