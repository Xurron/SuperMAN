//! Accès au corpus : compilé dans le binaire (par défaut) ou chargé depuis un JSON.

use crate::model::*;
use std::borrow::Cow;
use std::path::{Path, PathBuf};

#[allow(clippy::all)]
mod generated {
    use super::*;
    include!(concat!(env!("OUT_DIR"), "/corpus_gen.rs"));
}

/// Corpus compilé dans le binaire : aucune analyse au lancement.
pub fn embedded() -> &'static Corpus {
    &generated::CORPUS
}

/// Charge un corpus JSON (même schéma), pour remplacer le corpus intégré.
pub fn from_file(path: &Path) -> Result<&'static Corpus, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{} : {e}", path.display()))?;
    let c: Corpus =
        serde_json::from_str(&text).map_err(|e| format!("{} : JSON invalide : {e}", path.display()))?;
    // Le corpus vit jusqu'à la fin du programme : on le « fuit » volontairement
    // pour obtenir les mêmes références 'static que le corpus compilé.
    Ok(Box::leak(Box::new(c)))
}

/// Ordre de recherche : --corpus, $SUPERMAN_CORPUS, ~/.config/superman/corpus.json,
/// sinon le corpus compilé.
pub fn resolve(cli: Option<&Path>) -> Result<(&'static Corpus, Cow<'static, str>), String> {
    if let Some(p) = cli {
        return Ok((from_file(p)?, p.display().to_string().into()));
    }
    if let Some(p) = std::env::var_os("SUPERMAN_CORPUS") {
        let p = PathBuf::from(p);
        return Ok((from_file(&p)?, p.display().to_string().into()));
    }
    let cfg = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    if let Some(cfg) = cfg {
        let p = cfg.join("superman/corpus.json");
        if p.is_file() {
            return Ok((from_file(&p)?, p.display().to_string().into()));
        }
    }
    Ok((embedded(), "intégré".into()))
}

/// Une fiche consultable : fonction(s) du PDF ou notion.
#[derive(Clone, Copy, Debug)]
pub enum Doc {
    Entry(&'static Entry),
    Notion(&'static Notion),
}

impl Doc {
    pub fn title(&self) -> String {
        match self {
            Doc::Entry(e) => e.names.join(", "),
            Doc::Notion(n) => n.title.to_string(),
        }
    }
    pub fn summary(&self) -> &str {
        match self {
            Doc::Entry(e) => &e.summary,
            Doc::Notion(n) => &n.summary,
        }
    }
    pub fn examples(&self) -> &'static [Example] {
        match self {
            Doc::Entry(e) => &e.examples,
            Doc::Notion(n) => &n.examples,
        }
    }
    /// Étiquette courte : sys, lib, thr, C (notion de langage C), sh (bash) ou not (autre notion).
    pub fn tag(&self) -> &'static str {
        match self {
            Doc::Entry(e) => match e.kind.as_ref() {
                "syscall" => "sys",
                "libc" => "lib",
                "pthread" => "thr",
                _ => "?",
            },
            Doc::Notion(n) if n.category == "Bash" => "sh",
            Doc::Notion(n) if n.category == "Langage C" || n.category.starts_with("C —") => "C",
            Doc::Notion(_) => "not",
        }
    }
    pub fn kind(&self) -> Kind {
        match self.tag() {
            "sys" => Kind::Syscall,
            "lib" => Kind::Libc,
            "thr" => Kind::Pthread,
            "C" => Kind::CLang,
            "sh" => Kind::Bash,
            _ => Kind::Notion,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Syscall,
    Libc,
    Pthread,
    /// Notions du langage C (bases, pointeurs, programmes pratiques).
    CLang,
    /// Notions de scripts bash.
    Bash,
    /// Autres notions (système).
    Notion,
}

impl Kind {
    /// Les notions C et bash sont aussi des notions (filtre « notions »).
    pub fn is_notion(self) -> bool {
        matches!(self, Kind::CLang | Kind::Bash | Kind::Notion)
    }
}

/// Toutes les fiches, dans l'ordre du document puis les notions.
pub fn docs(c: &'static Corpus) -> Vec<Doc> {
    c.entries.iter().map(Doc::Entry).chain(c.notions.iter().map(Doc::Notion)).collect()
}

pub fn section_title(c: &'static Corpus, id: &str) -> Option<&'static str> {
    c.sections.iter().find(|s| s.id == id).map(|s| s.title.as_ref())
}
