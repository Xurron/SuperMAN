//! Génère, à la compilation, le corpus sous forme de données Rust statiques.
//!
//! Le JSON (`corpus/corpus.json`, ou `$SUPERMAN_CORPUS`) est lu et validé avec
//! les mêmes types que l'application (src/model.rs), puis traduit en un fichier
//! `corpus_gen.rs` fait uniquement de `static` : au lancement, l'application
//! n'a rien à analyser ni à allouer pour disposer du corpus.

use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt::Write as _;
use std::{env, fs, path::PathBuf};

#[allow(dead_code)]
mod model {
    include!("src/model.rs");
}
use model::*;

/// Accumulateur des `static` générés (un par liste).
struct Gen {
    statics: String,
    n: usize,
}

trait Emit {
    fn ty() -> String;
    fn emit(&self, g: &mut Gen) -> String;
}

impl Emit for Cow<'static, str> {
    fn ty() -> String {
        "S".into()
    }
    fn emit(&self, _: &mut Gen) -> String {
        // Debug de str produit un littéral Rust valide (échappements compris).
        format!("Cow::Borrowed({:?})", self.as_ref())
    }
}
impl Emit for u32 {
    fn ty() -> String {
        "u32".into()
    }
    fn emit(&self, _: &mut Gen) -> String {
        self.to_string()
    }
}
impl Emit for bool {
    fn ty() -> String {
        "bool".into()
    }
    fn emit(&self, _: &mut Gen) -> String {
        self.to_string()
    }
}
impl<T: Emit> Emit for Option<T> {
    fn ty() -> String {
        format!("Option<{}>", T::ty())
    }
    fn emit(&self, g: &mut Gen) -> String {
        match self {
            Some(v) => format!("Some({})", v.emit(g)),
            None => "None".into(),
        }
    }
}
impl<T: Emit + Clone> Emit for Cow<'static, [T]> {
    fn ty() -> String {
        format!("L<{}>", T::ty())
    }
    fn emit(&self, g: &mut Gen) -> String {
        if self.is_empty() {
            return "Cow::Borrowed(&[])".into();
        }
        let items: Vec<String> = self.iter().map(|v| v.emit(g)).collect();
        let name = format!("L{}", g.n);
        g.n += 1;
        let _ = writeln!(
            g.statics,
            "static {name}: [{}; {}] = [{}];",
            T::ty(),
            items.len(),
            items.join(",")
        );
        format!("Cow::Borrowed(&{name})")
    }
}

macro_rules! emit_struct {
    ($t:ident { $($f:ident),* $(,)? }) => {
        impl Emit for $t {
            fn ty() -> String { stringify!($t).into() }
            fn emit(&self, g: &mut Gen) -> String {
                let mut s = String::from(concat!(stringify!($t), " {"));
                $( let v = self.$f.emit(g); let _ = write!(s, "{}: {},", stringify!($f), v); )*
                s.push('}');
                s
            }
        }
    };
}
emit_struct!(Corpus { meta, chapters, sections, entries, notions });
emit_struct!(Meta { title, source, author, license, url, schema_version });
emit_struct!(Chapter { num, title, intro });
emit_struct!(Section { id, chapter, title, page, intro });
emit_struct!(Entry {
    id, names, kind, summary, section, page, headers, prototypes, description, tables, structs,
    errors, notes, see_also, examples, keywords
});
emit_struct!(Prototype { name, declaration, params, returns });
emit_struct!(Param { name, ty, description });
emit_struct!(Returns { ty, success, error, description });
emit_struct!(Table { title, columns, rows });
emit_struct!(Struct { name, fields });
emit_struct!(Field { ty, name, description });
emit_struct!(ErrorCode { name, description });
emit_struct!(Example { title, code, explanation, origin, compiles });
emit_struct!(Notion {
    id, title, category, section, page, summary, content, pdf_text, tables, examples, related,
    keywords
});

fn main() {
    println!("cargo:rerun-if-env-changed=SUPERMAN_CORPUS");
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let path = env::var("SUPERMAN_CORPUS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| manifest.join("corpus/corpus.json"));
    println!("cargo:rerun-if-changed={}", path.display());
    println!("cargo:rerun-if-changed=src/model.rs");

    let text = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("lecture du corpus {} : {e}", path.display()));
    let corpus: Corpus = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("corpus {} invalide : {e}", path.display()));

    // Validation minimale : identifiants uniques, chaque entrée a un nom.
    let mut ids = HashSet::new();
    for e in corpus.entries.iter() {
        assert!(!e.names.is_empty(), "entrée {} sans nom", e.id);
        assert!(ids.insert(format!("e:{}", e.id)), "id d'entrée en double : {}", e.id);
    }
    for n in corpus.notions.iter() {
        assert!(ids.insert(format!("n:{}", n.id)), "id de notion en double : {}", n.id);
    }

    let mut g = Gen { statics: String::new(), n: 0 };
    let root = corpus.emit(&mut g);
    let out = format!(
        "// Fichier généré par build.rs depuis {} — ne pas modifier.\n{}\npub static CORPUS: Corpus = {};\n",
        path.file_name().unwrap().to_string_lossy(),
        g.statics,
        root
    );
    let dest = PathBuf::from(env::var("OUT_DIR").unwrap()).join("corpus_gen.rs");
    fs::write(dest, out).expect("écriture de corpus_gen.rs");
}
