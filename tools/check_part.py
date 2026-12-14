#!/usr/bin/env python3
"""Vérifie un fichier partiel du corpus : structure + compilation des exemples
(C : gcc ; scripts commençant par « #!…sh » : bash -n, et shellcheck s'il est installé).
Usage : check_part.py fichier.json [--no-gcc]
Accepte {"entries": [...]} et/ou {"notions": [...], "sections": [...], "chapters": [...]}."""
import json, shutil, subprocess, sys, tempfile, os, concurrent.futures as cf

path = sys.argv[1]; use_gcc = "--no-gcc" not in sys.argv
data = json.load(open(path, encoding="utf-8"))
errs = []
def need(obj, key, typ, where):
    if key not in obj: errs.append(f"{where}: champ manquant '{key}'"); return None
    v = obj[key]
    if typ and v is not None and not isinstance(v, typ): errs.append(f"{where}: '{key}' doit être {typ}")
    return v

ENTRY_KEYS = {"id","names","kind","summary","section","page","headers","prototypes","description",
              "tables","structs","errors","notes","see_also","examples","keywords"}
NOTION_KEYS = {"id","title","category","section","page","summary","content","pdf_text","tables",
               "examples","related","keywords"}
examples = []
def check_examples(lst, where):
    if not isinstance(lst, list) or not lst: errs.append(f"{where}: au moins un exemple"); return
    for i, ex in enumerate(lst):
        w = f"{where}.examples[{i}]"
        for k in ("title","code","origin"): need(ex, k, str, w)
        if ex.get("origin") not in ("pdf","ajout"): errs.append(f"{w}: origin = pdf|ajout")
        extra = set(ex) - {"title","code","explanation","origin","compiles"}
        if extra: errs.append(f"{w}: champs inconnus {extra}")
        if ex.get("compiles", True): examples.append((w, ex.get("code","")))
def check_tables(lst, where):
    for i, t in enumerate(lst or []):
        w = f"{where}.tables[{i}]"
        cols = need(t, "columns", list, w); rows = need(t, "rows", list, w)
        if cols and rows:
            for r in rows:
                if len(r) != len(cols): errs.append(f"{w}: ligne {r} ≠ {len(cols)} colonnes")
                if not all(isinstance(c, str) for c in r): errs.append(f"{w}: cellules en string")

for i, e in enumerate(data.get("entries", [])):
    w = f"entries[{i}]({e.get('id')})"
    extra = set(e) - ENTRY_KEYS; miss = ENTRY_KEYS - set(e)
    if extra: errs.append(f"{w}: champs inconnus {extra}")
    if miss: errs.append(f"{w}: champs manquants {miss}")
    if e.get("kind") not in ("syscall","libc","pthread"): errs.append(f"{w}: kind")
    for p in e.get("prototypes", []):
        pw = f"{w}.{p.get('name')}"
        for k in ("name","declaration"): need(p, k, str, pw)
        for q in need(p, "params", list, pw) or []:
            for k in ("name","type","description"): need(q, k, str, pw+".param")
        r = need(p, "returns", dict, pw) or {}
        for k in ("type","success"): need(r, k, str, pw+".returns")
        if "error" not in r: errs.append(f"{pw}.returns: champ 'error' (null autorisé)")
    names = set(e.get("names", [])); pnames = {p.get("name") for p in e.get("prototypes", [])}
    if names - pnames: errs.append(f"{w}: prototypes manquants pour {names - pnames}")
    if not e.get("description"): errs.append(f"{w}: description vide")
    if len(e.get("keywords", [])) < 3: errs.append(f"{w}: au moins 3 keywords")
    check_tables(e.get("tables"), w); check_examples(e.get("examples"), w)
    for s in e.get("structs", []):
        for f in need(s, "fields", list, w+".structs") or []:
            for k in ("type","name","description"): need(f, k, str, w+".structs.field")

for i, n in enumerate(data.get("notions", [])):
    w = f"notions[{i}]({n.get('id')})"
    extra = set(n) - NOTION_KEYS; miss = NOTION_KEYS - set(n)
    if extra: errs.append(f"{w}: champs inconnus {extra}")
    if miss: errs.append(f"{w}: champs manquants {miss}")
    if len(n.get("content") or "") < 200: errs.append(f"{w}: content trop court")
    check_tables(n.get("tables"), w); check_examples(n.get("examples"), w)

def is_shell(code):
    first = code.lstrip().split("\n", 1)[0]
    return first.startswith("#!") and ("sh" in first)

def check_shell(w, code):
    with tempfile.NamedTemporaryFile("w", suffix=".sh", delete=False) as f:
        f.write(code); name = f.name
    try:
        r = subprocess.run(["bash", "-n", name], capture_output=True, text=True, timeout=30)
        if r.returncode != 0: return f"{w}: erreur de syntaxe bash\n{r.stderr.replace(name, 'ex.sh')[:800]}"
        if shutil.which("shellcheck"):
            r = subprocess.run(["shellcheck", "-S", "warning", "-s", "bash", name],
                               capture_output=True, text=True, timeout=30)
            if r.returncode != 0: return f"{w}: shellcheck\n{r.stdout.replace(name, 'ex.sh')[:800]}"
    finally:
        os.unlink(name)

def compile_one(item):
    w, code = item
    if is_shell(code): return check_shell(w, code)
    with tempfile.NamedTemporaryFile("w", suffix=".c", delete=False) as f:
        f.write(code); name = f.name
    try:
        r = subprocess.run(["gcc","-std=gnu17","-Wall","-Wextra","-fsyntax-only",name],
                           capture_output=True, text=True, timeout=30)
        out = (r.stderr or "").replace(name, "ex.c")
        if r.returncode != 0: return f"{w}: ne compile pas\n{out[:800]}"
        if "warning" in out: return f"{w}: AVERTISSEMENT gcc\n{out[:600]}"
    finally:
        os.unlink(name)
if use_gcc:
    with cf.ThreadPoolExecutor(4) as ex:
        errs += [r for r in ex.map(compile_one, examples) if r]

print(f"{path}: {len(data.get('entries',[]))} entrées, {len(data.get('notions',[]))} notions, "
      f"{len(examples)} exemples compilés")
if errs:
    print(f"{len(errs)} PROBLÈME(S) :"); [print(" -", e) for e in errs]; sys.exit(1)
print("OK")
