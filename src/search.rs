//! Moteur de recherche par score.
//!
//! Chaque fiche est indexée une fois (texte normalisé : minuscules, sans
//! accents). Une requête est découpée en mots (les mots vides « un », « de »…
//! sont ignorés) et chaque mot est cherché dans plusieurs champs pondérés :
//!
//! | champ               | correspondances (score décroissant)                         |
//! |---------------------|--------------------------------------------------------------|
//! | noms de fonctions   | exacte, préfixe, segment `a_b_c`, sous-chaîne, faute de frappe, sous-séquence floue |
//! | résumé / titre      | mot exact, préfixe, faute de frappe                         |
//! | mots-clés           | mot exact, préfixe, faute de frappe                         |
//! | texte complet       | mot ou préfixe, pondéré tf·idf                              |
//!
//! Le score d'une fiche est la somme des scores de chaque mot ; un mot de la
//! requête introuvable divise le score par deux (ET souple), et la requête
//! entière retrouvée telle quelle dans le résumé ou un mot-clé donne un bonus.

use crate::corpus::Doc;
use crate::model::*;
use std::collections::HashMap;

/// Minuscules, accents retirés ; tout ce qui n'est pas [a-z0-9_] devient espace.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let c = match c {
            'à' | 'â' | 'ä' | 'á' | 'À' | 'Â' | 'Ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'î' | 'ï' | 'í' | 'Î' | 'Ï' => 'i',
            'ô' | 'ö' | 'ó' | 'Ô' | 'Ö' => 'o',
            'ù' | 'û' | 'ü' | 'ú' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            'ÿ' => 'y',
            'œ' | 'Œ' => {
                out.push_str("oe");
                continue;
            }
            c if c.is_ascii_alphanumeric() || c == '_' => c.to_ascii_lowercase(),
            _ => ' ',
        };
        out.push(c);
    }
    out
}

/// Racinisation minimale (pluriels) : appliquée à l'index et à la requête.
fn stem(w: &str) -> &str {
    if w.len() > 4 && (w.ends_with('s') || w.ends_with('x')) && !w.ends_with("ss") {
        &w[..w.len() - 1]
    } else {
        w
    }
}

const STOPWORDS: &[&str] = &[
    "a", "au", "aux", "avec", "ce", "ces", "comment", "d", "dans", "de", "des", "du", "en", "est",
    "et", "l", "la", "le", "les", "leur", "ou", "par", "pour", "qui", "que", "quoi", "sa", "se",
    "son", "sur", "un", "une", "the", "of", "to", "how", "an", "in", "on", "for", "and", "or",
    "is", "with", "faire", "veux", "je", "on", "mon", "ma", "mes",
];

fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(' ').filter(|w| !w.is_empty())
}

struct DocIndex {
    notion_id: Option<String>,
    names: Vec<String>,
    name_parts: Vec<String>,
    title_words: Vec<String>,
    title_text: String,
    kw_words: Vec<String>,
    kw_phrases: Vec<String>,
    section_words: Vec<String>,
}

/// Index inversé du texte complet : vocabulaire trié (recherche de préfixe par
/// dichotomie) et, pour chaque mot, la liste (fiche, fréquence).
pub struct Index {
    pub docs: Vec<Doc>,
    idx: Vec<DocIndex>,
    vocab: Vec<String>,
    idf: Vec<f32>,
    postings: Vec<Vec<(u32, u16)>>,
    /// Nom (fonction, prototype, id d'entrée ou de notion) → fiche, pour « Voir aussi ».
    links: HashMap<String, usize>,
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub doc: usize,
    pub score: f32,
}

fn push_text(buf: &mut String, s: &str) {
    buf.push(' ');
    buf.push_str(s);
}

fn tables_text(buf: &mut String, tables: &[Table]) {
    for t in tables {
        if let Some(ti) = &t.title {
            push_text(buf, ti);
        }
        for r in t.rows.iter() {
            for c in r.iter() {
                push_text(buf, c);
            }
        }
    }
}

impl Index {
    pub fn new(corpus: &'static Corpus) -> Index {
        let docs = crate::corpus::docs(corpus);
        let mut idx = Vec::with_capacity(docs.len());
        let mut ids: HashMap<String, u32> = HashMap::new();
        let mut post: Vec<Vec<(u32, u16)>> = Vec::new();
        for (di, d) in docs.iter().enumerate() {
            let (names, title, kws, body): (Vec<String>, String, &[S], String) = match d {
                Doc::Entry(e) => {
                    let mut b = String::new();
                    push_text(&mut b, &e.description);
                    for p in e.prototypes.iter() {
                        push_text(&mut b, &p.declaration);
                        for q in p.params.iter() {
                            push_text(&mut b, &q.description);
                        }
                        push_text(&mut b, &p.returns.success);
                    }
                    tables_text(&mut b, &e.tables);
                    for s in e.structs.iter() {
                        push_text(&mut b, &s.name);
                        for f in s.fields.iter() {
                            push_text(&mut b, &f.name);
                            push_text(&mut b, &f.description);
                        }
                    }
                    for x in e.errors.iter() {
                        push_text(&mut b, &x.name);
                    }
                    for n in e.notes.iter() {
                        push_text(&mut b, n);
                    }
                    // Les prototypes regroupés (execve dans « exec », bzero dans memset…)
                    // sont cherchables comme des noms.
                    let mut names: Vec<String> = e.names.iter().map(|n| fold(n)).collect();
                    for p in e.prototypes.iter() {
                        let f = fold(&p.name);
                        if !names.contains(&f) {
                            names.push(f);
                        }
                    }
                    (names, e.summary.to_string(), &e.keywords[..], b)
                }
                Doc::Notion(n) => {
                    let mut b = String::new();
                    push_text(&mut b, &n.content);
                    if let Some(p) = &n.pdf_text {
                        push_text(&mut b, p);
                    }
                    tables_text(&mut b, &n.tables);
                    // Les notions n'ont pas de « nom de fonction » : leur id ne compte
                    // qu'en correspondance exacte (voir notion_id).
                    let names = Vec::new();
                    (names, format!("{} {} {}", n.title, n.category, n.summary), &n.keywords[..], b)
                }
            };
            let section_words = match d {
                Doc::Entry(e) => crate::corpus::section_title(corpus, &e.section)
                    .map(|t| words(&fold(t)).map(|w| stem(w).to_string()).collect())
                    .unwrap_or_default(),
                Doc::Notion(_) => Vec::new(),
            };
            let name_parts = names
                .iter()
                .flat_map(|n| n.split(['_', ' ', '-']).filter(|p| p.len() > 1).map(String::from))
                .collect();
            let title_text = fold(&title);
            let title_words = words(&title_text).map(|w| stem(w).to_string()).collect();
            let kw_phrases: Vec<String> = kws.iter().map(|k| fold(k).trim().to_string()).collect();
            let mut kw_words: Vec<String> = kw_phrases
                .iter()
                .flat_map(|k| words(k).map(|w| stem(w).to_string()).collect::<Vec<_>>())
                .collect();
            kw_words.sort();
            kw_words.dedup();
            let mut doc_words: Vec<u32> = words(&fold(&body))
                .filter(|w| w.len() > 1)
                .map(|w| {
                    let w = stem(w);
                    match ids.get(w) {
                        Some(&id) => id,
                        None => {
                            let id = post.len() as u32;
                            ids.insert(w.to_string(), id);
                            post.push(Vec::new());
                            id
                        }
                    }
                })
                .collect();
            doc_words.sort_unstable();
            for run in doc_words.chunk_by(|a, b| a == b) {
                post[run[0] as usize].push((di as u32, run.len().min(u16::MAX as usize) as u16));
            }
            let notion_id = match d {
                Doc::Notion(n) => Some(fold(&n.id).replace(' ', "_")),
                Doc::Entry(_) => None,
            };
            idx.push(DocIndex {
                notion_id,
                names,
                name_parts,
                title_words,
                title_text,
                kw_words,
                kw_phrases,
                section_words,
            });
        }
        // Vocabulaire trié : les préfixes deviennent des plages contiguës.
        let n = docs.len() as f32;
        let mut vocab: Vec<(String, u32)> = ids.into_iter().collect();
        vocab.sort_unstable();
        let idf = vocab.iter().map(|(_, id)| (1.0 + n / post[*id as usize].len() as f32).ln()).collect();
        let postings = vocab.iter().map(|(_, id)| std::mem::take(&mut post[*id as usize])).collect();
        let vocab = vocab.into_iter().map(|(w, _)| w).collect();
        let mut links = HashMap::new();
        // Priorité : noms de fiches, puis ids, puis prototypes regroupés.
        for (i, d) in docs.iter().enumerate().rev() {
            if let Doc::Entry(e) = d {
                for p in e.prototypes.iter() {
                    links.insert(p.name.to_string(), i);
                }
            }
        }
        for (i, d) in docs.iter().enumerate().rev() {
            match d {
                Doc::Entry(e) => {
                    links.insert(e.id.to_string(), i);
                    for n in e.names.iter() {
                        links.insert(n.to_string(), i);
                    }
                }
                Doc::Notion(n) => {
                    links.insert(n.id.to_string(), i);
                }
            }
        }
        Index { docs, idx, vocab, idf, postings, links }
    }

    /// Fiche désignée par un nom de « Voir aussi » (fonction, prototype, id).
    pub fn link(&self, name: &str) -> Option<usize> {
        self.links.get(name.trim().trim_end_matches("()")).copied()
    }

    /// Recherche ; requête vide = toutes les fiches dans l'ordre du document.
    pub fn search(&self, query: &str) -> Vec<Hit> {
        let q = fold(query);
        let toks: Vec<&str> = words(&q).filter(|w| !STOPWORDS.contains(w)).collect();
        let toks: Vec<&str> = if toks.is_empty() { words(&q).collect() } else { toks };
        if toks.is_empty() {
            return (0..self.docs.len()).map(|doc| Hit { doc, score: 0.0 }).collect();
        }
        let phrase = toks.join(" ");
        let bodies: Vec<Vec<f32>> = toks.iter().map(|t| self.body_scores(stem(t))).collect();
        let mut hits = Vec::new();
        for (i, d) in self.idx.iter().enumerate() {
            let mut total = 0.0;
            let mut missed = 0;
            for (t, body) in toks.iter().zip(&bodies) {
                let s = self.score_token(d, t, body[i]);
                if s <= 0.0 {
                    missed += 1;
                }
                total += s;
            }
            if total <= 0.0 {
                continue;
            }
            if toks.len() > 1
                && (d.title_text.contains(&phrase) || d.kw_phrases.iter().any(|k| k.contains(&phrase)))
            {
                total += 40.0;
            }
            for _ in 0..missed {
                total *= 0.5;
            }
            hits.push(Hit { doc: i, score: total });
        }
        hits.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.doc.cmp(&b.doc)));
        hits
    }

    /// Score « texte complet » de chaque fiche pour un mot : mots du vocabulaire
    /// égaux au mot (ou commençant par lui, dès 4 lettres), pondérés tf·idf.
    fn body_scores(&self, st: &str) -> Vec<f32> {
        let mut out = vec![0.0f32; self.docs.len()];
        let start = self.vocab.partition_point(|w| w.as_str() < st);
        for (k, w) in self.vocab[start..].iter().enumerate() {
            let exact = w == st;
            if !exact && !(st.len() >= 4 && w.starts_with(st)) {
                break;
            }
            let k = start + k;
            let weight = if exact { 1.0 } else { 0.6 };
            for &(doc, tf) in &self.postings[k] {
                let s = 6.0 * (1.0 + (tf as f32).ln()) * self.idf[k] * weight;
                let o = &mut out[doc as usize];
                *o = o.max(s);
            }
        }
        for o in &mut out {
            *o = o.min(25.0);
        }
        out
    }

    fn score_token(&self, d: &DocIndex, tok: &str, body: f32) -> f32 {
        let st = stem(tok);
        let name = d
            .names
            .iter()
            .map(|n| name_score(n, tok))
            .chain(d.name_parts.iter().map(|p| {
                if p == tok {
                    65.0
                } else if tok.len() >= 3 && p.starts_with(tok) {
                    50.0
                } else {
                    0.0
                }
            }))
            .fold(0.0, f32::max)
            .max(if d.notion_id.as_deref() == Some(tok) { 100.0 } else { 0.0 });
        let title = word_score(&d.title_words, st, 40.0, 30.0, 18.0);
        let kw = word_score(&d.kw_words, st, 45.0, 32.0, 20.0);
        // Mot du titre de section du PDF (« Tubes », « Signaux »…) : petit bonus.
        let section = if d.section_words.iter().any(|w| w == st) { 15.0 } else { 0.0 };
        let (hi, lo) = if title > kw { (title, kw) } else { (kw, title) };
        name + 0.75 * hi + 0.3 * lo + body + section
    }
}

fn name_score(n: &str, t: &str) -> f32 {
    if n == t {
        return 100.0;
    }
    if n.starts_with(t) {
        return 72.0 + 20.0 * t.len() as f32 / n.len() as f32;
    }
    let mut best: f32 = 0.0;
    if t.len() >= 2 && n.contains(t) {
        best = 45.0 + 10.0 * t.len() as f32 / n.len() as f32;
    }
    if t.len() >= 4 {
        let max = if t.len() >= 7 { 2 } else { 1 };
        if let Some(d) = damerau(n, t, max) {
            best = best.max(if d == 1 { 50.0 } else { 35.0 });
        }
    }
    if best == 0.0 && t.len() >= 3 {
        best = subsequence(n, t);
    }
    best
}

fn word_score(ws: &[String], t: &str, exact: f32, prefix: f32, typo: f32) -> f32 {
    let mut best: f32 = 0.0;
    for w in ws {
        if w == t {
            return exact;
        }
        if t.len() >= 3 && w.starts_with(t) {
            best = best.max(prefix);
        } else if t.len() >= 5 && best < typo && damerau(w, t, 1).is_some() {
            best = typo;
        }
    }
    best
}

/// Correspondance floue (sous-séquence) : `pmlk` → `pthread_mutex_lock`.
/// 0 si les lettres ne sont pas toutes présentes dans l'ordre.
fn subsequence(n: &str, t: &str) -> f32 {
    let nb = n.as_bytes();
    let mut pos = Vec::with_capacity(t.len());
    let mut j = 0;
    for &c in t.as_bytes() {
        while j < nb.len() && nb[j] != c {
            j += 1;
        }
        if j == nb.len() {
            return 0.0;
        }
        pos.push(j);
        j += 1;
    }
    // Bonus si les lettres tombent en début de segment (après '_').
    let starts = pos.iter().filter(|&&p| p == 0 || nb[p - 1] == b'_').count() as f32;
    let span = (pos[pos.len() - 1] - pos[0] + 1) as f32;
    let density = t.len() as f32 / span;
    (12.0 + 18.0 * density + 4.0 * starts - pos[0] as f32).clamp(5.0, 40.0)
}

/// Distance de Damerau-Levenshtein (transpositions adjacentes), bornée :
/// `None` si elle dépasse `max`.
fn damerau(a: &str, b: &str, max: usize) -> Option<usize> {
    let a = a.as_bytes();
    let b = b.as_bytes();
    if a.len().abs_diff(b.len()) > max || a.is_empty() || b.is_empty() {
        return None;
    }
    // Filtre rapide pour une seule erreur : elle ne peut pas toucher à la fois
    // les deux premières lettres des deux mots.
    if max == 1 && a.len() > 1 && b.len() > 1 {
        let (a0, a1, b0, b1) = (a[0], a[1], b[0], b[1]);
        if a0 != b0 && a1 != b1 && a1 != b0 && a0 != b1 {
            return None;
        }
    }
    let (n, m) = (a.len(), b.len());
    const CAP: usize = 48;
    if m >= CAP {
        return None;
    }
    // Trois lignes de la matrice sur la pile : aucune allocation.
    let mut prev2 = [0usize; CAP];
    let mut prev = [0usize; CAP];
    let mut cur = [0usize; CAP];
    for (j, v) in prev.iter_mut().enumerate().take(m + 1) {
        *v = j;
    }
    for i in 1..=n {
        cur[0] = i;
        let mut row_min = cur[0];
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(prev2[j - 2] + 1);
            }
            cur[j] = v;
            row_min = row_min.min(v);
        }
        if row_min > max {
            return None;
        }
        std::mem::swap(&mut prev2, &mut prev);
        std::mem::swap(&mut prev, &mut cur);
    }
    let d = prev[m];
    (d <= max).then_some(d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::corpus;

    #[test]
    fn fold_retire_accents() {
        assert_eq!(fold("Créer un Processus!"), "creer un processus ");
        assert_eq!(fold("pthread_mutex_lock"), "pthread_mutex_lock");
    }

    #[test]
    fn damerau_borne() {
        assert_eq!(damerau("fork", "frok", 1), Some(1));
        assert_eq!(damerau("malloc", "maloc", 1), Some(1));
        assert_eq!(damerau("fork", "exec", 1), None);
    }

    #[test]
    fn subsequence_floue() {
        assert!(subsequence("pthread_mutex_lock", "pml") > 0.0);
        assert_eq!(subsequence("fork", "kf"), 0.0);
    }

    fn index() -> Index {
        Index::new(corpus::embedded())
    }

    /// Rang (0 = premier) de la fiche qui contient `name` parmi ses noms / son id.
    fn rank(ix: &Index, q: &str, name: &str) -> Option<usize> {
        ix.search(q).iter().position(|h| match ix.docs[h.doc] {
            Doc::Entry(e) => e.names.iter().any(|n| n == name) || e.id == name,
            Doc::Notion(n) => n.id == name,
        })
    }

    /// Jeu de requêtes réalistes : (requête, fiche attendue, rang maximal toléré).
    const CASES: &[(&str, &str, usize)] = &[
        // noms exacts
        ("fork", "fork", 0),
        ("malloc", "malloc", 0),
        ("printf", "printf", 0),
        ("snprintf", "printf", 0),
        ("pthread_cond_wait", "pthread_cond_wait", 0),
        ("socket", "socket", 0),
        ("sigaction", "sigaction", 0),
        ("waitpid", "wait", 0),
        ("lstat", "stat", 0),
        ("dup2", "dup", 0),
        // préfixes, segments, flou
        ("pthread_mutex", "pthread_mutex_lock", 2),
        ("mutex lock", "pthread_mutex_lock", 0),
        ("sem wait", "sem_wait", 1),
        ("rwlock rd", "pthread_rwlock_rdlock", 1),
        ("getaddr", "getaddrinfo", 0),
        ("pmlock", "pthread_mutex_lock", 4),
        // fautes de frappe
        ("frok", "fork", 1),
        ("maloc", "malloc", 1),
        ("sigacton", "sigaction", 1),
        ("pthread_creat", "pthread_create", 0),
        // recherche dans les descriptions (FR)
        ("créer un processus", "fork", 2),
        ("dupliquer un descripteur", "dup", 2),
        ("envoyer un signal", "kill", 2),
        ("répertoire courant", "getcwd", 3),
        ("changer les droits d'un fichier", "chmod", 2),
        ("lire une ligne", "getline", 3),
        ("allouer de la mémoire", "malloc", 3),
        ("attendre la fin d'un processus fils", "wait", 2),
        ("convertir une chaîne en entier", "strtol", 3),
        ("ordre des octets réseau", "htonl", 2),
        ("variable d'environnement", "getenv", 2),
        // (la notion bash « trap, mktemp » est aussi une bonne réponse)
        ("fichier temporaire", "mkstemp", 4),
        ("projeter un fichier en mémoire", "mmap", 2),
        ("tube", "pipe", 1),
        // recherche en anglais (mots-clés)
        ("create process", "fork", 2),
        ("read directory", "readdir", 3),
        ("thread join", "pthread_join", 1),
        // notions
        ("errno", "errno", 0),
        ("zombie", "wait-zombies-orphelins", 0),
        ("ordre des octets", "adresses-ordre-octets", 0),
        ("async signal safe", "fonctions-async-signal-safe", 0),
        ("variadique", "fonctions-variadiques", 1),
        ("uid effectif réel", "uid-gid-setuid", 2),
        // notions de langage C et de bash
        ("boucle for", "c-boucles", 1),
        ("pointeur", "c-pointeurs", 1),
        ("liste chainee", "c-listes-chainees", 0),
        ("lire un fichier ligne", "c-fichiers-texte", 0),
        ("makefile", "c-makefile", 0),
        ("qsort", "c-tri-recherche", 0),
        ("bash tableau", "bash-tableaux", 0),
        ("redirection", "bash-redirections", 0),
        ("getopts", "bash-getopts", 2),
        ("if bash", "bash-if-case", 0),
    ];

    #[test]
    fn classement_des_requetes() {
        let ix = index();
        let mut fails = Vec::new();
        for &(q, want, max) in CASES {
            match rank(&ix, q, want) {
                Some(r) if r <= max => {}
                r => {
                    let top: Vec<String> =
                        ix.search(q).iter().take(5).map(|h| ix.docs[h.doc].title()).collect();
                    fails.push(format!("« {q} » → {want} au rang {r:?} (max {max}) ; top : {top:?}"));
                }
            }
        }
        assert!(fails.is_empty(), "{} échec(s) :\n{}", fails.len(), fails.join("\n"));
    }

    #[test]
    fn liens_voir_aussi() {
        let ix = index();
        let title = |n: &str| ix.link(n).map(|i| ix.docs[i].title());
        assert_eq!(title("execve").as_deref(), Some("exec"));
        assert_eq!(title("waitpid").as_deref(), Some("wait, waitpid"));
        assert!(title("errno").is_some());
        // Au moins 90 % des renvois du corpus mènent à une fiche.
        let (mut ok, mut all) = (0, 0);
        for d in &ix.docs {
            let list = match d {
                Doc::Entry(e) => &e.see_also[..],
                Doc::Notion(n) => &n.related[..],
            };
            for s in list {
                all += 1;
                ok += usize::from(ix.link(s).is_some());
            }
        }
        assert!(ok * 10 >= all * 9, "{ok}/{all} renvois résolus");
    }

    #[test]
    fn requete_vide_liste_tout() {
        let ix = index();
        assert_eq!(ix.search("").len(), ix.docs.len());
        assert!(ix.search("zzzzqqqq").is_empty());
    }

    #[test]
    fn recherche_rapide() {
        let ix = index();
        let qs = ["fork", "créer un processus", "pmlock", "sigacton", "mémoire partagée", "e"];
        let t = std::time::Instant::now();
        let n = 50;
        for _ in 0..n {
            for q in qs {
                std::hint::black_box(ix.search(q));
            }
        }
        let per = t.elapsed() / (n * qs.len() as u32);
        // Largement sous la frame (16 ms), même en debug.
        assert!(per.as_millis() < 15, "recherche trop lente : {per:?}");
    }
}
