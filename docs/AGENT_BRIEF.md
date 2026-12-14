# Consignes de construction du corpus (pour les sous-agents)

Projet : /home/xurron/game/superman. Langue du corpus : **français**.
Source : « Notice simplifiée — Primitives système et fonctions de bibliothèque » (PDF,
texte dans source/manuel.txt, obtenu par `pdftotext -layout`, pages séparées par \f).

1. Lis docs/SCHEMA.md (le schéma, à respecter exactement) et docs/example_entry.json
   (une entrée de référence complète, valide : prends-la comme modèle de qualité).
2. Ton fichier d'entrée (brut) contient des blocs extraits du PDF avec `id`, `names`,
   `kind`, `summary`, `section`, `page`, `raw`. **Garde `id`, `names`, `kind`, `summary`,
   `section`, `page` tels quels.**
3. Fidélité : `description` doit contenir TOUTE l'information du texte `raw` (pas de
   résumé, pas d'omission) ; tu peux recoller les lignes coupées et les mots coupés
   (« identifi-cateurs »), mettre les noms de fonctions/constantes entre `backticks`,
   transformer les listes « — » en `- `. Les tableaux du PDF vont dans `tables` (et la
   description y renvoie). Les champs de structures (`short l_type ; // ...`) vont dans
   `structs`. Les « / / » du PDF sont des « // ». Si le texte brut semble abîmé (tableau
   en colonnes mêlées), regarde source/manuel.txt autour de la page indiquée.
4. `prototypes` : une par nom de `names`, déclaration C propre (`int dup2(int ancien, int nouveau);`),
   `params` avec description précise (déduite du PDF, complétée si le PDF est muet),
   `returns` avec `success` et `error` (null si aucune erreur possible).
5. `examples` : au moins 1 (2 si l'entrée regroupe des fonctions d'usage différent),
   **programmes C complets, courts, idiomatiques, avec gestion d'erreur**, en français dans
   les commentaires/messages. Ils doivent compiler sans erreur ni avertissement avec
   `gcc -std=gnu17 -Wall -Wextra -fsyntax-only`. Si la fonction a disparu des en-têtes
   modernes (ex. `gets`, `stime`, `getdirentries`, `profil`…), mets `"compiles": false`
   et montre l'usage + l'alternative moderne. Exemples du PDF : `"origin": "pdf"`.
6. `keywords` : 6 à 15 mots-clés FR et EN (synonymes, concepts, constantes importantes)
   pour qu'une recherche « créer un processus », « fork », « duplicate fd »… trouve l'entrée.
7. `see_also` : noms de fonctions mentionnées par le texte ou très liées.
8. Écris ton résultat dans le fichier de sortie indiqué : `{"entries": [...]}` (ou la
   forme demandée), JSON UTF-8 indenté. Écris par morceaux si besoin (le fichier final
   doit être un seul JSON valide). Puis lance
   `python3 tools/check_part.py <fichier>` et corrige jusqu'à « OK ».
9. Ne touche à aucun autre fichier du projet.
