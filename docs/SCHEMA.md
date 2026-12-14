# Schéma du corpus SuperMAN (`corpus/corpus.json`)

Le corpus reprend **fidèlement** la « Notice simplifiée — Primitives système et
fonctions de bibliothèque » (Pierre David, Université de Strasbourg, 2025-2026,
CC BY-NC 4.0). Tout ce qui figure dans le PDF doit s'y retrouver ; ce qui est
ajouté (exemples, explications des notions) est marqué comme tel.

## Racine

```jsonc
{
  "meta":     { "title", "source", "author", "license", "url", "schema_version": 1 },
  "chapters": [ Chapter ],
  "sections": [ Section ],
  "entries":  [ Entry ],     // une entrée = un bloc « nom, nom — résumé » du PDF
  "notions":  [ Notion ]     // notions de C / système vues dans le document, expliquées
}
```

## Chapter / Section

```jsonc
{ "num": 1, "title": "Les primitives système", "intro": "texte fidèle" }
{ "id": "1.4", "chapter": 1, "title": "Accès aux fichiers", "page": 12, "intro": "texte fidèle" }
```

## Entry

| champ | type | rôle |
|---|---|---|
| `id` | string | identifiant unique (pré-attribué, ex. `close`, `close-sockets`) |
| `names` | string[] | toutes les fonctions du bloc, dans l'ordre du PDF |
| `kind` | `"syscall"` \| `"libc"` \| `"pthread"` | chapitre 1, 2 ou 3 |
| `summary` | string | le résumé après le tiret « — » |
| `section`, `page` | string, int | section (`"1.4"`) et page PDF |
| `headers` | string[] | `#include` nécessaires, sans `<>` (`"unistd.h"`) |
| `prototypes` | Prototype[] | une par fonction déclarée |
| `description` | Text | texte du PDF, **intégral**, remis en forme |
| `tables` | Table[] | tableaux du PDF (constantes, flags, formats…) |
| `structs` | Struct[] | structures décrites (`struct flock`, `struct stat`…) |
| `errors` | Error[] | codes `errno` spécifiques cités par le PDF pour cette entrée |
| `notes` | string[] | avertissements (« Attention : … », obsolète, non portable…) |
| `see_also` | string[] | noms de fonctions citées (« voir … », « obtenu par … ») |
| `examples` | Example[] | au moins 1, prêts à copier |
| `keywords` | string[] | mots-clés FR **et** EN pour la recherche (synonymes) |

### Prototype

```jsonc
{
  "name": "access",
  "declaration": "int access(const char *chemin, int motif);",
  "params": [
    { "name": "chemin", "type": "const char *", "description": "chemin du fichier à tester" },
    { "name": "motif",  "type": "int",          "description": "combinaison de R_OK, W_OK, X_OK ou F_OK" }
  ],
  "returns": {
    "type": "int",
    "success": "0 si l'accès est permis",
    "error": "-1, errno positionné",
    "description": "texte du PDF sur la valeur de retour (optionnel)"
  }
}
```

Pour un `void`, `returns.success` = `"rien"` et `error` = `null`. Les fonctions
variadiques ont un paramètre `{ "name": "...", "type": "...", "description": … }`.

### Text (description, intro, content)

Texte brut avec une mise en forme minimale que l'app sait rendre :
- paragraphes séparés par une ligne vide ;
- listes : lignes commençant par `- ` (sous-liste : 2 espaces puis `- `) ;
- code en ligne entre accents graves : `` `O_CREAT` `` ;
- bloc de code entre lignes ```` ``` ```` (```` ```bash ```` ou ```` ```c ```` précise le
  langage pour la coloration ; par défaut : C, ou shell dans une notion `Bash`).
Les retours à la ligne au milieu d'une phrase du PDF sont supprimés, les coupures
de mots (« iden-tificateurs ») recollées. **Aucune information du PDF ne doit
disparaître** (les tableaux peuvent passer dans `tables`).

### Table / Struct / Error / Example

```jsonc
{ "title": "Bits du motif", "columns": ["Constante","Valeur","Signification"],
  "rows": [["R_OK","04","lecture"], ...] }
{ "name": "struct flock", "fields": [ { "type": "short", "name": "l_type", "description": "F_RDLCK, F_WRLCK ou F_UNLCK" } ] }
{ "name": "EINTR", "description": "..." }
{ "title": "Tester si un fichier est lisible",
  "code": "#include <stdio.h>\n...",          // programme complet compilable de préférence
  "explanation": "1-2 phrases",
  "origin": "pdf" | "ajout" }                  // "pdf" si l'exemple vient du document
// Un exemple dont la première ligne est « #!/usr/bin/env bash » est un script :
// il est coloré comme du shell et vérifié par bash -n (et shellcheck).
```

## Notion

```jsonc
{
  "id": "errno",
  "title": "errno et la gestion des erreurs",
  "category": "Erreurs",              // Fichiers, Processus, Signaux, Mémoire, Langage C, Threads, Réseau, IPC, Temps, Erreurs, Portabilité…
                                      // hors notice : « C — … » (bases du langage C, étiquette C) et « Bash » (étiquette sh)
  "section": "1.2", "page": 10,       // null si notion transverse
  "summary": "une phrase",
  "content": Text,                    // explication pédagogique (reprend le PDF + éclaircit)
  "pdf_text": Text | null,            // texte original de la section si la notion en provient
  "tables": [ Table ],
  "examples": [ Example ],
  "related": ["perror", "strerror"],  // ids d'entrées ou de notions
  "keywords": [...]
}
```
