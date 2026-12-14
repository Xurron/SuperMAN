# superman

Recherche interactive, dans le terminal, de la documentation des **primitives
système**, des **fonctions de la bibliothèque C** et des **threads POSIX**,
d'après la « Notice simplifiée » de Pierre David (Université de Strasbourg,
CC BY-NC 4.0).

- 212 fiches (355 fonctions) avec la même information que la notice : synopsis,
  paramètres, valeur de retour, description intégrale, tableaux de constantes,
  structures, erreurs, remarques ;
- des **notions** de programmation C/système expliquées (errno, descripteurs,
  signaux, fork/exec, sockets, IPC, threads, mutex…) ;
- un aide-mémoire des **bases du langage C** (types, opérateurs, conditions,
  boucles, fonctions, pointeurs, tableaux, chaînes, structures, listes chaînées,
  fichiers, saisie robuste, tri, maths, compilation séparée, Makefile, gdb…) et
  de **bash** (variables et guillemets, tests, boucles, fonctions, expansions,
  redirections, grep/sed/awk/find, getopts, trap…) pour écrire de petits
  programmes et scripts sans aide extérieure ;
- un ou plusieurs **exemples complets** par fiche, vérifiés avec
  `gcc -Wall -Wextra`, copiables en une touche ;
- une recherche par score : nom exact, préfixe, segment (`mutex` →
  `pthread_mutex_lock`), fautes de frappe (`frok`), initiales (`pmlock`), mots de
  la description en français ou en anglais (« créer un processus », « create
  process ») ;
- rapide : le corpus est **compilé dans le binaire** (build.rs génère des
  `static` Rust depuis le JSON), rien n'est analysé au lancement ; une recherche
  prend environ 0,1 ms.

## Utilisation

```
superman                     interface interactive
superman fork                interface, requête « fork » déjà tapée
superman -s créer processus  liste les résultats (sans interface)
superman -m pthread_create   affiche la fiche dans le terminal
superman -x fork > fork.c    code brut de l'exemple 1 (-x fork 2 : exemple 2)
superman --bench             temps de chargement et de recherche
```

Dans l'interface :

| touche | action |
|---|---|
| (frappe) | recherche à chaque touche |
| ↑ ↓, ^N ^P | résultat précédent / suivant |
| ^Début, ^Fin | premier / dernier résultat |
| PgUp PgDn, ^D ^E, Maj+↑↓, molette | faire défiler la fiche |
| ^↑ ^↓ | rubrique précédente / suivante (Synopsis, Exemples, Voir aussi…) |
| Début, Fin | haut / bas de la fiche |
| Tab, Maj+Tab | exemple suivant / précédent |
| ^Y | copier l'exemple sélectionné |
| ^S | copier `#include` + prototypes |
| Entrée | mode lecture plein écran (j/k, espace/b, d/u, [ ], n/p, y, 1-9, J/K, q ou /) |
| ^F, Alt+1…7 | filtre : tout, primitives, bibliothèque, threads, langage C, bash, notions |
| ^W, ^U | effacer un mot, toute la requête |
| Échap | effacer la requête, puis quitter |
| ← →, Entrée | choisir un renvoi « Voir aussi », l'ouvrir |
| ^B, Alt+← / Alt+→ | fiche précédente / suivante |
| F1 ou ? | aide |

À la souris : clic sur un résultat (double-clic : mode lecture), sur un renvoi
« Voir aussi » (l'ouvre), sur le titre d'un exemple (le sélectionne ; double-clic :
le copie), sur « filtre » (filtre suivant) ou sur un raccourci de la barre du bas ;
molette sur la liste ou la fiche, glisser la barre de défilement, clic droit pour
revenir, clic milieu pour copier l'exemple.

La copie passe par `wl-copy` (Wayland), `xclip`/`xsel` (X11) et la séquence
OSC 52 (la plupart des terminaux, SSH compris).

## Corpus

`corpus/corpus.json` suit le schéma décrit dans [docs/SCHEMA.md](docs/SCHEMA.md).
Il est compilé dans le binaire ; pour en utiliser un autre sans recompiler :

```
superman --corpus mon_corpus.json
SUPERMAN_CORPUS=mon_corpus.json superman
cp /usr/share/superman/corpus.json ~/.config/superman/corpus.json   # puis éditer
```

Pour l'intégrer au binaire : `SUPERMAN_CORPUS=mon_corpus.json cargo build --release`.

### Notions hors notice (langage C, bash)

Les notions des fichiers `corpus/parts/notions_*.json` (`notions_c_*.json` :
bases du langage C ; `notions_bash_*.json` : scripts bash) ne viennent pas du
PDF : elles sont marquées `origin: "ajout"` et ajoutées par `merge_corpus.py`
après celles de la notice. `check_part.py` compile les exemples C avec gcc et
vérifie les scripts (première ligne `#!/usr/bin/env bash`) avec `bash -n` et,
s'il est installé, `shellcheck`. Les notions de catégorie `Bash` sont colorées
comme du shell ; dans un texte, un bloc ```` ```bash ```` l'est aussi.

### Reconstruire le corpus depuis le PDF

```
pdftotext -layout source/manuel.pdf source/manuel.txt
python3 tools/split_pdf.py source/manuel.txt corpus/raw/raw_entries.json   # découpage brut
# … corpus/parts/*.json produits d'après docs/AGENT_BRIEF.md
python3 tools/check_part.py corpus/parts/entries_1.json                   # schéma + gcc sur les exemples
python3 tools/merge_corpus.py                                              # → corpus/corpus.json
```

## Construire

```
cargo build --release      # binaire : target/release/superman
cargo test                 # dont le test de classement des recherches
```

## Licences

Au premier lancement, superman affiche la source du corpus et sa licence
(rappel : F1, `superman --licence` ; la source est aussi citée en bas de l'écran
et à la fin de `superman -m`).

Code : MIT (LICENSE). Corpus : CC BY-NC 4.0, d'après la notice de Pierre David
(LICENSE-corpus.md).
