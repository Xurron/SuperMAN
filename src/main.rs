//! superman — recherche interactive dans la notice des primitives système et
//! fonctions de bibliothèque C (P. David, Université de Strasbourg).

mod clipboard;
mod corpus;
#[allow(dead_code)] // champs lus seulement depuis le JSON
mod model;
mod render;
mod search;
mod tui;

use corpus::Doc;
use search::Index;
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

const HELP: &str = "\
superman — documentation C système (primitives, bibliothèque, threads POSIX),
           bases du langage C et de bash

USAGE
  superman [REQUÊTE…]            interface interactive (requête initiale facultative)
  superman -s, --search REQ…     liste les meilleurs résultats et quitte
  superman -m, --man NOM         affiche la fiche de NOM (fonction ou notion)
  superman -x, --example NOM [N] affiche le code brut de l'exemple N (1 par défaut)
                                 ex. : superman -x fork > fork.c
  superman -l, --list            liste toutes les fiches
      --corpus FICHIER.json      utilise ce corpus au lieu du corpus intégré
      --dump-corpus              écrit le corpus intégré (JSON) sur la sortie
      --bench                    mesure chargement et recherche
      --licence                  source et licence du corpus (CC BY-NC 4.0)
  -h, --help | -V, --version

Corpus : --corpus, sinon $SUPERMAN_CORPUS, sinon ~/.config/superman/corpus.json,
sinon le corpus compilé dans le binaire (aucun chargement au démarrage).
";

enum Mode {
    Tui,
    Search,
    Man,
    Example,
    List,
    Bench,
    Dump,
    Licence,
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let mut mode = Mode::Tui;
    let mut corpus_path: Option<PathBuf> = None;
    let mut rest: Vec<String> = Vec::new();
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" => {
                print!("{HELP}");
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("superman {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "-s" | "--search" => mode = Mode::Search,
            "-m" | "--man" => mode = Mode::Man,
            "-x" | "--example" => mode = Mode::Example,
            "-l" | "--list" => mode = Mode::List,
            "--bench" => mode = Mode::Bench,
            "--dump-corpus" => mode = Mode::Dump,
            "--licence" | "--license" => mode = Mode::Licence,
            "--corpus" => match args.next() {
                Some(p) => corpus_path = Some(p.into()),
                None => return fail("--corpus attend un fichier"),
            },
            _ => rest.push(a),
        }
    }

    let t0 = std::time::Instant::now();
    let (corpus, source) = match corpus::resolve(corpus_path.as_deref()) {
        Ok(c) => c,
        Err(e) => return fail(&e),
    };
    let load = t0.elapsed();

    match mode {
        Mode::Tui => match tui::run(corpus, source.into_owned(), rest.join(" ")) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => fail(&e.to_string()),
        },
        Mode::Licence => {
            for l in tui::licence_text(corpus) {
                println!("{l}");
            }
            ExitCode::SUCCESS
        }
        Mode::Dump => {
            if corpus_path.is_some() || source != "intégré" {
                return fail("--dump-corpus n'écrit que le corpus intégré");
            }
            print!("{}", include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/corpus/corpus.json")));
            ExitCode::SUCCESS
        }
        Mode::List => {
            let mut out = std::io::stdout().lock();
            for d in corpus::docs(corpus) {
                let _ = writeln!(out, "{:<3}  {:<40} {}", d.tag(), d.title(), d.summary());
            }
            ExitCode::SUCCESS
        }
        Mode::Search => {
            let ix = Index::new(corpus);
            let hits = ix.search(&rest.join(" "));
            let color = std::io::stdout().is_terminal();
            let mut out = std::io::stdout().lock();
            for h in hits.iter().take(15) {
                let d = ix.docs[h.doc];
                if color {
                    let _ = writeln!(
                        out,
                        "\x1b[2m{:>6.1}\x1b[0m  {:<3}  \x1b[1m{}\x1b[0m — {}",
                        h.score,
                        d.tag(),
                        d.title(),
                        d.summary()
                    );
                } else {
                    let _ = writeln!(out, "{:>6.1}  {:<3}  {} — {}", h.score, d.tag(), d.title(), d.summary());
                }
            }
            if hits.is_empty() { ExitCode::FAILURE } else { ExitCode::SUCCESS }
        }
        Mode::Man | Mode::Example => {
            let Some(name) = rest.first() else { return fail("nom attendu") };
            let ix = Index::new(corpus);
            let doc = find(&ix, name);
            let Some(doc) = doc else { return fail(&format!("aucune fiche pour « {name} »")) };
            if let Mode::Example = mode {
                let n: usize = rest.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
                match doc.examples().get(n.saturating_sub(1)) {
                    Some(e) => {
                        print!("{}", e.code);
                        ExitCode::SUCCESS
                    }
                    None => fail(&format!("{} n'a que {} exemple(s)", doc.title(), doc.examples().len())),
                }
            } else {
                let color = std::io::stdout().is_terminal();
                let width = terminal_width().unwrap_or(100).min(120);
                let r = render::render(doc, corpus, width.saturating_sub(2), &render::LinkCtx { index: &ix, selected: None });
                let _ = std::io::stdout().write_all(render::to_ansi(&r.lines, color).as_bytes());
                let m = &corpus.meta;
                let src = format!("Source : {}, {} — {}", m.author, m.title, m.license);
                if color {
                    println!("\x1b[2m{src}\x1b[0m");
                } else {
                    println!("{src}");
                }
                ExitCode::SUCCESS
            }
        }
        Mode::Bench => {
            let t = std::time::Instant::now();
            let ix = Index::new(corpus);
            let idx = t.elapsed();
            let qs = ["fork", "créer un processus", "pmlock", "sigacton", "mémoire partagée", "e", "pthread"];
            let t = std::time::Instant::now();
            let n = 200;
            for _ in 0..n {
                for q in qs {
                    std::hint::black_box(ix.search(q));
                }
            }
            let per = t.elapsed() / (n * qs.len() as u32);
            for q in qs {
                let t = std::time::Instant::now();
                for _ in 0..n {
                    std::hint::black_box(ix.search(q));
                }
                println!("  {:<22} {:?}", format!("« {q} »"), t.elapsed() / n);
            }
            println!("corpus ({source}) : {load:?}");
            println!("index : {idx:?} ({} fiches)", ix.docs.len());
            println!("recherche : {per:?} par requête en moyenne");
            ExitCode::SUCCESS
        }
    }
}

/// Fiche par nom exact (fonction, id d'entrée, id de notion), sinon meilleur résultat.
fn find(ix: &Index, name: &str) -> Option<Doc> {
    let exact = ix.docs.iter().find(|d| match d {
        Doc::Entry(e) => e.id == name || e.names.iter().any(|n| n == name),
        Doc::Notion(n) => n.id == name,
    });
    exact.copied().or_else(|| ix.search(name).first().map(|h| ix.docs[h.doc]))
}

fn terminal_width() -> Option<usize> {
    ratatui::crossterm::terminal::size().ok().map(|(w, _)| w as usize)
}

fn fail(msg: &str) -> ExitCode {
    eprintln!("superman : {msg}");
    ExitCode::FAILURE
}
