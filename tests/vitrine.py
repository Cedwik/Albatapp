#!/usr/bin/env python3
"""Prépare la vitrine publique : copie de web/, sans les applications réservées au portail.
Usage : vitrine.py <dossier de sortie> <numéro de construction>"""
import datetime, json, os, shutil, sys

sortie, numero = sys.argv[1], sys.argv[2]
if not numero.isdigit():
    sys.exit("numéro de construction refusé")
ici = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
shutil.rmtree(sortie, ignore_errors=True)
shutil.copytree(os.path.join(ici, "web"), sortie)
date = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

p = os.path.join(sortie, "index.html")
page = open(p, encoding="utf-8").read().replace("__MODE__", "vitrine").replace("__V__", numero).replace("__MAJ__", date)
assert "__" not in page
open(p, "w", encoding="utf-8").write(page)

p = os.path.join(sortie, "applis.json")
d = json.load(open(p, encoding="utf-8"))
d["applis"] = [a for a in d["applis"] if a.get("vitrine") is True]
json.dump(d, open(p, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
garder = {a["icone"] for a in d["applis"]} | {"images/albatapp.svg"}
for f in os.listdir(os.path.join(sortie, "images")):
    if "images/" + f not in garder:
        os.remove(os.path.join(sortie, "images", f))

json.dump({"version": int(numero), "maj": date}, open(os.path.join(sortie, "version.json"), "w"))
print("vitrine prête :", len(d["applis"]), "applications")
