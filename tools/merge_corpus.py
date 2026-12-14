#!/usr/bin/env python3
"""Fusionne corpus/parts/*.json en corpus/corpus.json et vérifie la couverture du PDF."""
import json, glob, os, sys
root = os.path.join(os.path.dirname(__file__), "..")
P = lambda *a: os.path.join(root, *a)

# Résumés coupés en fin de ligne dans le PDF (césure) : texte complet.
SUMMARY_FIX = {
    "sigemptyset": "manipulation des masques de signaux",
    "pthread_mutex_lock": "verrouille un mutex",
    "pthread_mutexattr_gettype": "type de mutex",
    "pthread_rwlockattr_getpshared": "attribut de partage entre processus",
    "pthread_barrierattr_getpshared": "attribut de partage entre processus",
}

entries = []
for i in range(1, 6):
    entries += json.load(open(P(f"corpus/parts/entries_{i}.json"), encoding="utf-8"))["entries"]
notions = json.load(open((sys.argv[1] if len(sys.argv)>1 else P("corpus/parts/notions.json")), encoding="utf-8"))
# Notions supplémentaires (hors notice) : bases du langage C, bash…
# corpus/parts/notions_*.json → {"notions": [...]}, ajoutées après celles de la notice.
for extra in sorted(glob.glob(P("corpus/parts/notions_*.json"))):
    notions["notions"] += json.load(open(extra, encoding="utf-8"))["notions"]
ids = [n["id"] for n in notions["notions"]]
dup = {i for i in ids if ids.count(i) > 1}
if dup:
    sys.exit(f"ids de notions en double : {dup}")
for e in entries:
    if e["id"] in SUMMARY_FIX:
        e["summary"] = SUMMARY_FIX[e["id"]]

raw = [b for i in range(1, 6) for b in json.load(open(P(f"corpus/raw/chunk_{i}.json"), encoding="utf-8"))]
want = [b["id"] for b in raw]; got = [e["id"] for e in entries]
if want != got:
    sys.exit(f"entrées manquantes/en trop : {set(want) ^ set(got)}")
for b, e in zip(raw, entries):
    if b["names"] != e["names"]:
        sys.exit(f"{b['id']} : names modifiés {b['names']} → {e['names']}")

# Notes de bas de page du PDF, égarées par l'extraction dans shm_unlink / brk.
FOOTNOTES = {
    "1.12": "Note : par exemple, Linux représente les objets de mémoire partagée comme des fichiers dans /dev/shm/, alors que l’implémentation de FreeBSD ne fait pas une telle correspondance.",
    "1.13": "Note : par exemple, Linux représente les objets sémaphores comme des fichiers dans /dev/shm/ (comme pour les objets de mémoire partagée, voir page 41), alors que l’implémentation de FreeBSD ne fait pas une telle correspondance.",
}
for sec in notions["sections"]:
    if sec["id"] in FOOTNOTES and "FreeBSD" not in sec.get("intro", ""):
        sec["intro"] = (sec.get("intro", "").rstrip() + "\n\n" + FOOTNOTES[sec["id"]]).lstrip()

corpus = {
    "meta": {
        "title": "Notice simplifiée — Primitives système et fonctions de bibliothèque",
        "source": "Université de Strasbourg, Systèmes d'exploitation, 2025-2026",
        "author": "Pierre David",
        "license": "CC BY-NC 4.0 (https://creativecommons.org/licenses/by-nc/4.0/)",
        "url": "https://gitlab.com/pdagog/ens",
        "schema_version": 1,
    },
    "chapters": notions["chapters"],
    "sections": notions["sections"],
    "entries": entries,
    "notions": notions["notions"],
}
json.dump(corpus, open(P("corpus/corpus.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
print(f"corpus.json : {len(entries)} entrées, {sum(len(e['names']) for e in entries)} fonctions, "
      f"{len(corpus['notions'])} notions, {len(corpus['sections'])} sections")
