#!/usr/bin/env python3
"""Découpe le texte (pdftotext -layout) de la notice en blocs bruts :
chapitres, sections (texte d'introduction = notions) et entrées de fonctions.
Sortie : corpus/raw/raw_entries.json (entrée de la construction du corpus)."""
import json, re, sys, textwrap

src, out = sys.argv[1], sys.argv[2]
text = open(src, encoding="utf-8").read()
pages = text.split("\f")

ENTRY = re.compile(r"^\s*([a-z_][a-z_0-9]*(?:, [a-z_][a-z_0-9]*)*) — (.+?)\s*$")
SECTION = re.compile(r"^\s*(\d)\.(\d+)\s{2,}(\S.*?)\s*$")
CHAPTER = re.compile(r"^\s*Chapitre (\d)\s*$")
PAGENUM = re.compile(r"^\s*\d+\s*$")

blocks, cur = [], None
chapter = section = None
pending_chapter = False
start_page = 9  # le corps commence page 9 (après la table des matières)
for pno, page in enumerate(pages, start=1):
    if pno < start_page:
        continue
    lines = page.split("\n")
    # retire le numéro de page en pied
    while lines and (not lines[-1].strip() or PAGENUM.match(lines[-1])):
        lines.pop()
    for line in lines:
        if line.strip() == "Index" and pno > 80:
            cur = None; chapter = None; break
        m = CHAPTER.match(line)
        if m:
            chapter = {"num": int(m.group(1)), "title": None}
            pending_chapter = True
            cur = {"kind": "chapter", "chapter": int(m.group(1)), "page": pno, "lines": []}
            blocks.append(cur); continue
        if pending_chapter and line.strip():
            chapter["title"] = line.strip(); cur["title"] = line.strip(); pending_chapter = False; continue
        if chapter is None:
            continue
        m = SECTION.match(line)
        if m and int(m.group(1)) == chapter["num"]:
            section = {"id": f"{m.group(1)}.{m.group(2)}", "title": m.group(3)}
            cur = {"kind": "section", "chapter": chapter["num"], "chapter_title": chapter["title"],
                   "section": section["id"], "section_title": section["title"], "page": pno, "lines": []}
            blocks.append(cur); continue
        m = ENTRY.match(line)
        if m and section:
            names = [n.strip() for n in m.group(1).split(",")]
            cur = {"kind": "entry", "names": names, "summary": m.group(2), "chapter": chapter["num"],
                   "chapter_title": chapter["title"], "section": section["id"],
                   "section_title": section["title"], "page": pno, "lines": []}
            blocks.append(cur); continue
        if cur is not None:
            cur["lines"].append(line)
    if chapter is None and pno > 80:
        break

for b in blocks:
    b["raw"] = textwrap.dedent("\n".join(b.pop("lines"))).strip("\n")
    b["raw"] = re.sub(r"\n{3,}", "\n\n", b["raw"])
json.dump(blocks, open(out, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
kinds = {}
for b in blocks: kinds[b["kind"]] = kinds.get(b["kind"], 0) + 1
print(kinds, file=sys.stderr)
