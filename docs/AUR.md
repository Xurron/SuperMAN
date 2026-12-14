# Publier superman sur l'AUR

Le PKGBUILD (`packaging/aur/PKGBUILD`) construit depuis l'archive d'un tag
GitHub, compile le corpus JSON dans le binaire et installe aussi
`/usr/share/superman/corpus.json` (corpus par défaut, modèle pour
`~/.config/superman/corpus.json`). Il a été testé avec `makepkg` sur une archive
locale identique (`git archive`) : construction, tests et paquet OK.

Le nom `superman` est libre sur l'AUR (vérifié le 14/12/2026).

## 1. Héberger le code publiquement (une fois)

```bash
cd ~/game/superman
gh repo create Xurron/superman --public --source . --push   # ou créer le dépôt sur github.com puis :
# git remote add origin git@github.com:Xurron/superman.git && git push -u origin main
```

Si le dépôt est ailleurs, changez `url=` dans le PKGBUILD (l'URL d'archive
`$url/archive/refs/tags/v$pkgver.tar.gz` est celle de GitHub).

## 2. Publier une version

```bash
git tag v0.1.0 && git push origin v0.1.0
cd packaging/aur
sed -i 's/<VOTRE_EMAIL>/vous@exemple.org/' PKGBUILD   # ligne Maintainer
updpkgsums                    # remplace sha256sums=('SKIP') par la vraie somme (paquet pacman-contrib)
makepkg -sf                   # test : construit et lance cargo test
makepkg --printsrcinfo > .SRCINFO
```

## 3. Pousser sur l'AUR (une fois le compte créé)

1. Créer un compte sur https://aur.archlinux.org et y ajouter sa clé SSH
   publique (`~/.ssh/id_ed25519.pub`) dans « My Account ».
2. Puis :

```bash
git clone ssh://aur@aur.archlinux.org/superman.git /tmp/aur-superman
cp packaging/aur/PKGBUILD packaging/aur/.SRCINFO /tmp/aur-superman/
cd /tmp/aur-superman
git add PKGBUILD .SRCINFO
git commit -m "superman 0.1.0"
git push
```

Installation ensuite : `yay -S superman` (ou `paru -S superman`).

## Mettre à jour

Nouveau tag `vX.Y.Z`, puis dans le PKGBUILD : `pkgver=X.Y.Z`, `pkgrel=1`,
`updpkgsums`, `makepkg --printsrcinfo > .SRCINFO`, commit + push vers l'AUR.
Pour changer seulement le corpus : modifier `corpus/corpus.json` (vérifier avec
`cargo test`), publier une nouvelle version.
