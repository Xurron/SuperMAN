// Modèle du corpus. Ce fichier est partagé entre l'application et build.rs
// (via `include!`) : build.rs l'utilise pour valider le JSON et générer un
// corpus Rust statique, l'application pour charger un JSON à l'exécution.
//
// Tous les textes sont des `Cow<'static, str>` et toutes les listes des
// `Cow<'static, [T]>` : le corpus compilé n'utilise que des références
// statiques (aucune allocation au démarrage), le corpus chargé depuis un
// fichier utilise des valeurs possédées.

use serde::Deserialize;
use std::borrow::Cow;

pub type S = Cow<'static, str>;
pub type L<T> = Cow<'static, [T]>;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Corpus {
    pub meta: Meta,
    #[serde(default)]
    pub chapters: L<Chapter>,
    #[serde(default)]
    pub sections: L<Section>,
    #[serde(default)]
    pub entries: L<Entry>,
    #[serde(default)]
    pub notions: L<Notion>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Meta {
    pub title: S,
    pub source: S,
    pub author: S,
    pub license: S,
    pub url: S,
    pub schema_version: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chapter {
    pub num: u32,
    pub title: S,
    #[serde(default)]
    pub intro: S,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub id: S,
    pub chapter: u32,
    pub title: S,
    pub page: u32,
    #[serde(default)]
    pub intro: S,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub id: S,
    pub names: L<S>,
    pub kind: S,
    pub summary: S,
    pub section: S,
    pub page: u32,
    #[serde(default)]
    pub headers: L<S>,
    #[serde(default)]
    pub prototypes: L<Prototype>,
    pub description: S,
    #[serde(default)]
    pub tables: L<Table>,
    #[serde(default)]
    pub structs: L<Struct>,
    #[serde(default)]
    pub errors: L<ErrorCode>,
    #[serde(default)]
    pub notes: L<S>,
    #[serde(default)]
    pub see_also: L<S>,
    #[serde(default)]
    pub examples: L<Example>,
    #[serde(default)]
    pub keywords: L<S>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prototype {
    pub name: S,
    pub declaration: S,
    #[serde(default)]
    pub params: L<Param>,
    pub returns: Returns,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Param {
    pub name: S,
    #[serde(rename = "type")]
    pub ty: S,
    #[serde(default)]
    pub description: S,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Returns {
    #[serde(rename = "type")]
    pub ty: S,
    pub success: S,
    #[serde(default)]
    pub error: Option<S>,
    #[serde(default)]
    pub description: Option<S>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    #[serde(default)]
    pub title: Option<S>,
    pub columns: L<S>,
    pub rows: L<L<S>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Struct {
    pub name: S,
    pub fields: L<Field>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    #[serde(rename = "type")]
    pub ty: S,
    pub name: S,
    #[serde(default)]
    pub description: S,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ErrorCode {
    pub name: S,
    pub description: S,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Example {
    pub title: S,
    pub code: S,
    #[serde(default)]
    pub explanation: Option<S>,
    pub origin: S,
    #[serde(default)]
    pub compiles: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notion {
    pub id: S,
    pub title: S,
    pub category: S,
    #[serde(default)]
    pub section: Option<S>,
    #[serde(default)]
    pub page: Option<u32>,
    pub summary: S,
    pub content: S,
    #[serde(default)]
    pub pdf_text: Option<S>,
    #[serde(default)]
    pub tables: L<Table>,
    #[serde(default)]
    pub examples: L<Example>,
    #[serde(default)]
    pub related: L<S>,
    #[serde(default)]
    pub keywords: L<S>,
}
