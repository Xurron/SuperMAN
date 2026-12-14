//! Mise en forme d'une fiche en lignes stylées (TUI et sortie texte).

use crate::corpus::{self, Doc};
use crate::model::*;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

pub mod theme {
    use ratatui::style::Color;
    pub const ACCENT: Color = Color::Rgb(0x5f, 0xd7, 0xff);
    pub const ACCENT2: Color = Color::Rgb(0xd7, 0x87, 0xff);
    pub const GREEN: Color = Color::Rgb(0x87, 0xdf, 0x87);
    pub const YELLOW: Color = Color::Rgb(0xff, 0xd7, 0x5f);
    pub const ORANGE: Color = Color::Rgb(0xff, 0xaf, 0x5f);
    pub const RED: Color = Color::Rgb(0xff, 0x6b, 0x6b);
    pub const SHELL: Color = Color::Rgb(0x5f, 0xd7, 0xaf);
    pub const DIM: Color = Color::Rgb(0x80, 0x88, 0x99);
    pub const TEXT: Color = Color::Rgb(0xdd, 0xe1, 0xe8);
    pub const CODE_BG: Color = Color::Rgb(0x1c, 0x20, 0x28);
    pub const BORDER: Color = Color::Rgb(0x4a, 0x55, 0x68);
}
use theme::*;

/// Résultat du rendu : lignes + position (ligne) de chaque exemple.
pub struct Rendered {
    pub lines: Vec<Line<'static>>,
    pub example_lines: Vec<usize>,
    /// Fiches cibles des renvois « Voir aussi » cliquables, dans l'ordre.
    pub links: Vec<usize>,
    /// Ligne du titre « Voir aussi ».
    pub links_line: Option<usize>,
    /// Lignes des titres de rubrique (━ Synopsis, ━ Exemples…), pour ^↑ ^↓.
    pub headings: Vec<usize>,
    /// Zones des renvois : (ligne, colonne début, colonne fin, n° du renvoi), pour la souris.
    pub link_spans: Vec<(usize, usize, usize, usize)>,
}

/// Contexte des renvois : résolution des noms et renvoi sélectionné.
pub struct LinkCtx<'a> {
    pub index: &'a crate::search::Index,
    pub selected: Option<usize>,
}

fn st(c: Color) -> Style {
    Style::new().fg(c)
}

pub fn kind_label(tag: &str) -> &'static str {
    match tag {
        "sys" => "Primitive système",
        "lib" => "Bibliothèque standard",
        "thr" => "Threads POSIX",
        "C" => "Langage C",
        "sh" => "Bash",
        _ => "Notion",
    }
}

pub fn kind_color(tag: &str) -> Color {
    match tag {
        "sys" => ACCENT,
        "lib" => GREEN,
        "thr" => ORANGE,
        "C" => YELLOW,
        "sh" => SHELL,
        _ => ACCENT2,
    }
}

/// Retour à la ligne glouton de segments stylés, avec indentation.
/// Les mots sont formés à travers les segments (`(`+`O_CREAT` reste collé).
fn wrap(segs: &[(String, Style)], width: usize, indent: usize, hang: usize) -> Vec<Line<'static>> {
    let width = width.max(indent + 10);
    // 1. mots = suites de morceaux stylés sans espace
    let mut words: Vec<Vec<(String, Style)>> = vec![Vec::new()];
    for (text, style) in segs {
        for (i, part) in text.split(' ').enumerate() {
            if i > 0 && !words.last().unwrap().is_empty() {
                words.push(Vec::new());
            }
            if !part.is_empty() {
                words.last_mut().unwrap().push((part.to_string(), *style));
            }
        }
    }
    // 2. remplissage glouton
    let mut lines = Vec::new();
    let mut cur: Vec<Span<'static>> = vec![Span::raw(" ".repeat(indent))];
    let mut col = indent;
    let mut empty = true;
    for w in words.into_iter().filter(|w| !w.is_empty()) {
        let ww: usize = w.iter().map(|(t, _)| t.width()).sum();
        if !empty && col + 1 + ww > width {
            lines.push(Line::from(std::mem::take(&mut cur)));
            cur.push(Span::raw(" ".repeat(hang)));
            col = hang;
            empty = true;
        }
        if !empty {
            cur.push(Span::styled(" ", w[0].1));
            col += 1;
        }
        for (t, style) in w {
            // Mot plus long que la ligne : coupure brutale.
            let mut rest = t.as_str();
            while col + rest.width() > width && rest.chars().count() > 1 && col < width {
                let room = width - col;
                let cut = rest.char_indices().nth(room).map_or(rest.len(), |(i, _)| i);
                cur.push(Span::styled(rest[..cut].to_string(), style));
                lines.push(Line::from(std::mem::take(&mut cur)));
                cur.push(Span::raw(" ".repeat(hang)));
                col = hang;
                rest = &rest[cut..];
            }
            col += rest.width();
            cur.push(Span::styled(rest.to_string(), style));
        }
        empty = false;
    }
    lines.push(Line::from(cur));
    lines
}

/// Découpe une ligne de texte en segments : `code`, **gras**, texte.
fn inline(text: &str, base: Style) -> Vec<(String, Style)> {
    let code = st(YELLOW);
    let bold = base.add_modifier(Modifier::BOLD);
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut chars = text.chars().peekable();
    let mut mode = 0; // 0 texte, 1 code, 2 gras
    while let Some(c) = chars.next() {
        if c == '`' {
            let s = match mode {
                1 => code,
                2 => bold,
                _ => base,
            };
            out.push((std::mem::take(&mut buf), s));
            mode = if mode == 1 { 0 } else { 1 };
        } else if c == '*' && chars.peek() == Some(&'*') && mode != 1 {
            chars.next();
            let s = if mode == 2 { bold } else { base };
            out.push((std::mem::take(&mut buf), s));
            mode = if mode == 2 { 0 } else { 2 };
        } else {
            buf.push(c);
        }
    }
    let s = match mode {
        1 => code,
        2 => bold,
        _ => base,
    };
    out.push((buf, s));
    out.retain(|(t, _)| !t.is_empty());
    out
}

/// Rendu d'un texte du corpus (paragraphes, listes, blocs ```).
pub fn text(out: &mut Vec<Line<'static>>, t: &str, width: usize, indent: usize) {
    text_lang(out, t, width, indent, Lang::C)
}

/// Comme `text`, avec le langage par défaut des blocs ``` (```bash, ```c le précisent).
pub fn text_lang(out: &mut Vec<Line<'static>>, t: &str, width: usize, indent: usize, default: Lang) {
    let mut in_code = false;
    let mut lang = default;
    let mut in_comment = false;
    for raw in t.lines() {
        if let Some(tag) = raw.trim_start().strip_prefix("```") {
            in_code = !in_code;
            in_comment = false;
            lang = Lang::from_tag(tag.trim()).unwrap_or(default);
            continue;
        }
        if in_code {
            out.push(match lang {
                Lang::C => code_line(raw, width, indent + 2, &mut in_comment),
                Lang::Shell => shell_line(raw, width, indent + 2),
            });
            continue;
        }
        if raw.trim().is_empty() {
            if !matches!(out.last(), Some(l) if l.width() == 0) {
                out.push(Line::default());
            }
            continue;
        }
        let lead = raw.len() - raw.trim_start().len();
        let body = raw.trim_start();
        if let Some(item) = body.strip_prefix("- ").or_else(|| body.strip_prefix("— ")) {
            let ind = indent + lead.min(6);
            let mut segs = vec![("• ".to_string(), st(ACCENT))];
            segs.extend(inline(item, st(TEXT)));
            out.extend(wrap(&segs, width, ind, ind + 2));
        } else {
            out.extend(wrap(&inline(body, st(TEXT)), width, indent + lead.min(6), indent));
        }
    }
}

// ---------------------------------------------------------------- code C

const KEYWORDS: &[&str] = &[
    "if", "else", "for", "while", "do", "return", "switch", "case", "default", "break",
    "continue", "goto", "sizeof", "typedef", "struct", "union", "enum", "static", "extern",
    "const", "volatile", "register", "inline", "restrict", "NULL",
];
const TYPES: &[&str] = &[
    "void", "int", "char", "short", "long", "unsigned", "signed", "float", "double", "bool",
    "FILE", "DIR",
];

fn ident_style(w: &str, next: Option<char>) -> Style {
    if KEYWORDS.contains(&w) {
        st(ACCENT2).add_modifier(Modifier::BOLD)
    } else if TYPES.contains(&w) || w.ends_with("_t") {
        st(GREEN)
    } else if next == Some('(') {
        st(ACCENT)
    } else if w.len() > 1 && w.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
        st(ORANGE)
    } else {
        st(TEXT)
    }
}

/// Coloration syntaxique d'une ligne de C. `in_comment` suit les /* */.
pub fn code_line(line: &str, width: usize, indent: usize, in_comment: &mut bool) -> Line<'static> {
    let bg = Style::new().bg(CODE_BG);
    let mut spans = vec![Span::raw(" ".repeat(indent)), Span::styled("▎", st(BORDER))];
    let chars: Vec<char> = line.replace('\t', "    ").chars().collect();
    let mut i = 0;
    let push = |spans: &mut Vec<Span<'static>>, s: String, style: Style| {
        spans.push(Span::styled(s, style.patch(bg)));
    };
    let trimmed: String = chars.iter().collect::<String>();
    if !*in_comment && trimmed.trim_start().starts_with('#') {
        push(&mut spans, trimmed.clone(), st(ACCENT2));
        i = chars.len();
    }
    while i < chars.len() {
        let c = chars[i];
        if *in_comment {
            let start = i;
            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                i += 1;
            }
            if i < chars.len() {
                i += 2;
                *in_comment = false;
            }
            push(&mut spans, chars[start..i].iter().collect(), st(DIM).add_modifier(Modifier::ITALIC));
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            push(&mut spans, chars[i..].iter().collect(), st(DIM).add_modifier(Modifier::ITALIC));
            i = chars.len();
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            *in_comment = true;
            let start = i;
            i += 2;
            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                i += 1;
            }
            if i < chars.len() {
                i += 2;
                *in_comment = false;
            }
            push(&mut spans, chars[start..i].iter().collect(), st(DIM).add_modifier(Modifier::ITALIC));
        } else if c == '"' || c == '\'' {
            let start = i;
            i += 1;
            while i < chars.len() && chars[i] != c {
                if chars[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(chars.len());
            push(&mut spans, chars[start..i].iter().collect(), st(YELLOW));
        } else if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let w: String = chars[start..i].iter().collect();
            let next = chars[i..].iter().copied().find(|c| *c != ' ');
            let s = ident_style(&w, next);
            push(&mut spans, w, s);
        } else if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '.') {
                i += 1;
            }
            push(&mut spans, chars[start..i].iter().collect(), st(ORANGE));
        } else {
            let start = i;
            while i < chars.len()
                && !(chars[i].is_ascii_alphanumeric()
                    || matches!(chars[i], '_' | '"' | '\'' | '/'))
            {
                i += 1;
            }
            if i == start {
                i += 1;
            }
            push(&mut spans, chars[start..i].iter().collect(), st(TEXT));
        }
    }
    // Fond uniforme jusqu'au bord.
    let used: usize = spans.iter().map(|s| s.content.width()).sum();
    if width > used {
        spans.push(Span::styled(" ".repeat(width - used), bg));
    }
    Line::from(spans)
}

fn code_block(out: &mut Vec<Line<'static>>, code: &str, width: usize, indent: usize) {
    let shell = Lang::of_code(code) == Lang::Shell;
    let mut c = false;
    for l in code.trim_end_matches('\n').lines() {
        out.push(if shell { shell_line(l, width, indent) } else { code_line(l, width, indent, &mut c) });
    }
}

/// Langage d'un bloc de code (coloration).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    C,
    Shell,
}

impl Lang {
    /// Étiquette d'un bloc ``` : `bash`, `sh`, `shell`, `console`, `make` → Shell ; `c` → C.
    fn from_tag(tag: &str) -> Option<Lang> {
        match tag {
            "bash" | "sh" | "shell" | "console" | "make" | "makefile" | "Makefile" => Some(Lang::Shell),
            "c" | "C" | "h" => Some(Lang::C),
            _ => None,
        }
    }
    /// Script shell si la première ligne est un shebang `#!…sh`.
    pub fn of_code(code: &str) -> Lang {
        let first = code.trim_start().lines().next().unwrap_or("");
        if first.starts_with("#!") && first.contains("sh") { Lang::Shell } else { Lang::C }
    }
}

const SH_KEYWORDS: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "in", "do", "done", "while", "until", "case",
    "esac", "function", "return", "local", "declare", "readonly", "export", "break", "continue",
    "exit", "shift", "set", "unset", "trap", "source", "select", "time",
];

/// Coloration syntaxique (simple) d'une ligne de shell.
pub fn shell_line(line: &str, width: usize, indent: usize) -> Line<'static> {
    let bg = Style::new().bg(CODE_BG);
    let mut spans = vec![Span::raw(" ".repeat(indent)), Span::styled("▎", st(BORDER))];
    let chars: Vec<char> = line.replace('\t', "    ").chars().collect();
    let push = |spans: &mut Vec<Span<'static>>, s: String, style: Style| {
        spans.push(Span::styled(s, style.patch(bg)));
    };
    let mut i = 0;
    // Premier mot d'une commande : début de ligne, ou après | ; & ( ` $( { && ||.
    let mut cmd_pos = true;
    while i < chars.len() {
        let c = chars[i];
        let prev = if i > 0 { chars[i - 1] } else { ' ' };
        if c == '#' && (prev == ' ' || i == 0 || prev == ';') {
            push(&mut spans, chars[i..].iter().collect(), st(DIM).add_modifier(Modifier::ITALIC));
            break;
        } else if c == '\'' {
            let start = i;
            i += 1;
            while i < chars.len() && chars[i] != '\'' {
                i += 1;
            }
            i = (i + 1).min(chars.len());
            push(&mut spans, chars[start..i].iter().collect(), st(YELLOW));
            cmd_pos = false;
        } else if c == '"' {
            // Chaîne double : les $variables restent visibles.
            let start = i;
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(chars.len());
            let s: String = chars[start..i].iter().collect();
            let mut buf = String::new();
            let mut it = s.chars().peekable();
            while let Some(ch) = it.next() {
                if ch == '$' && it.peek().is_some_and(|n| n.is_ascii_alphanumeric() || matches!(n, '_' | '{' | '@' | '#' | '?')) {
                    push(&mut spans, std::mem::take(&mut buf), st(YELLOW));
                    let mut v = String::from('$');
                    if it.peek() == Some(&'{') {
                        for n in it.by_ref() {
                            v.push(n);
                            if n == '}' {
                                break;
                            }
                        }
                    } else {
                        while let Some(&n) = it.peek() {
                            if n.is_ascii_alphanumeric() || n == '_' || (v.len() == 1 && matches!(n, '@' | '#' | '?')) {
                                v.push(n);
                                it.next();
                                if v.len() == 2 && !n.is_ascii_alphanumeric() && n != '_' {
                                    break;
                                }
                            } else {
                                break;
                            }
                        }
                    }
                    push(&mut spans, v, st(ORANGE));
                } else {
                    buf.push(ch);
                }
            }
            push(&mut spans, buf, st(YELLOW));
            cmd_pos = false;
        } else if c == '$' {
            let start = i;
            i += 1;
            if i < chars.len() && chars[i] == '{' {
                while i < chars.len() && chars[i] != '}' {
                    i += 1;
                }
                i = (i + 1).min(chars.len());
            } else if i < chars.len() && (chars[i] == '(') {
                i += 1;
                if i < chars.len() && chars[i] == '(' {
                    i += 1;
                }
                push(&mut spans, chars[start..i].iter().collect(), st(ACCENT2));
                cmd_pos = true;
                continue;
            } else {
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                if i == start + 1 && i < chars.len() && matches!(chars[i], '@' | '#' | '?' | '!' | '$' | '*' | '-') {
                    i += 1;
                }
            }
            push(&mut spans, chars[start..i].iter().collect(), st(ORANGE));
            cmd_pos = false;
        } else if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '~') {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || matches!(chars[i], '_' | '-' | '.' | '/' | '~' | ':' | '+' | ',' | '%' | '@')) {
                i += 1;
            }
            let w: String = chars[start..i].iter().collect();
            let assign = chars.get(i) == Some(&'=') && cmd_pos && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            let style = if SH_KEYWORDS.contains(&w.as_str()) {
                st(ACCENT2).add_modifier(Modifier::BOLD)
            } else if assign {
                st(ORANGE)
            } else if w.starts_with('-') && !cmd_pos {
                st(GREEN)
            } else if cmd_pos {
                st(ACCENT)
            } else {
                st(TEXT)
            };
            let kw = SH_KEYWORDS.contains(&w.as_str()) && !matches!(w.as_str(), "local" | "declare" | "readonly" | "export" | "return" | "exit" | "shift" | "set" | "unset" | "trap" | "source" | "in");
            push(&mut spans, w, style);
            cmd_pos = kw;
        } else {
            let start = i;
            while i < chars.len()
                && !(chars[i].is_ascii_alphanumeric() || matches!(chars[i], '_' | '"' | '\'' | '$' | '#' | '-' | '.' | '/' | '~'))
            {
                if matches!(chars[i], '|' | ';' | '&' | '(' | '`' | '{' | '!') {
                    cmd_pos = true;
                }
                i += 1;
            }
            if i == start {
                i += 1;
            }
            push(&mut spans, chars[start..i].iter().collect(), st(TEXT));
        }
    }
    let used: usize = spans.iter().map(|s| s.content.width()).sum();
    if width > used {
        spans.push(Span::styled(" ".repeat(width - used), bg));
    }
    Line::from(spans)
}

// ---------------------------------------------------------------- blocs

fn heading(out: &mut Vec<Line<'static>>, title: &str, width: usize) {
    if !matches!(out.last(), Some(l) if l.width() == 0) {
        out.push(Line::default());
    }
    let bar = width.saturating_sub(title.width() + 3);
    out.push(Line::from(vec![
        Span::styled("━ ", st(ACCENT2)),
        Span::styled(title.to_string(), st(ACCENT2).add_modifier(Modifier::BOLD)),
        Span::styled(format!(" {}", "─".repeat(bar)), st(BORDER)),
    ]));
}

fn table(out: &mut Vec<Line<'static>>, t: &Table, width: usize, indent: usize) {
    if let Some(ti) = &t.title {
        out.push(Line::from(Span::styled(
            format!("{}{}", " ".repeat(indent), ti),
            st(TEXT).add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        )));
    }
    let n = t.columns.len();
    if n == 0 {
        return;
    }
    let avail = width.saturating_sub(indent + 3 * (n - 1)).max(n * 6);
    let natural: Vec<usize> = (0..n)
        .map(|i| {
            t.rows
                .iter()
                .map(|r| r.get(i).map_or(0, |c| c.width()))
                .chain([t.columns[i].width()])
                .max()
                .unwrap_or(1)
        })
        .collect();
    // Colonnes étroites à leur largeur naturelle (plafonnée), la dernière prend le reste.
    let mut w: Vec<usize> = natural.iter().map(|&x| x.min(28)).collect();
    let fixed: usize = w[..n - 1].iter().sum();
    w[n - 1] = natural[n - 1].min(avail.saturating_sub(fixed).max(12));
    let sep = Span::styled(" │ ", st(BORDER));
    let row = |cells: Vec<&str>, style: Style, out: &mut Vec<Line<'static>>| {
        let wrapped: Vec<Vec<String>> = cells
            .iter()
            .zip(&w)
            .map(|(c, &cw)| {
                wrap(&[(c.to_string(), Style::new())], cw, 0, 0)
                    .into_iter()
                    .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>())
                    .collect()
            })
            .collect();
        let h = wrapped.iter().map(Vec::len).max().unwrap_or(1);
        for k in 0..h {
            let mut spans = vec![Span::raw(" ".repeat(indent))];
            for (i, col) in wrapped.iter().enumerate() {
                if i > 0 {
                    spans.push(sep.clone());
                }
                let s = col.get(k).cloned().unwrap_or_default();
                let pad = w[i].saturating_sub(s.width());
                let style = if i == 0 && style == st(TEXT) { st(YELLOW) } else { style };
                spans.push(Span::styled(s, style));
                if i + 1 < n {
                    spans.push(Span::raw(" ".repeat(pad)));
                }
            }
            out.push(Line::from(spans));
        }
    };
    row(
        t.columns.iter().map(|c| c.as_ref()).collect(),
        st(ACCENT).add_modifier(Modifier::BOLD),
        out,
    );
    let total: usize = w.iter().sum::<usize>() + 3 * (n - 1);
    out.push(Line::from(Span::styled(
        format!("{}{}", " ".repeat(indent), "─".repeat(total)),
        st(BORDER),
    )));
    for r in t.rows.iter() {
        row(r.iter().map(|c| c.as_ref()).collect(), st(TEXT), out);
    }
}

fn examples(out: &mut Vec<Line<'static>>, ex: &[Example], width: usize, pos: &mut Vec<usize>) {
    if ex.is_empty() {
        return;
    }
    heading(out, "Exemples", width);
    for (i, e) in ex.iter().enumerate() {
        out.push(Line::default());
        pos.push(out.len());
        let mut head = vec![
            Span::styled(format!(" {} ", i + 1), Style::new().fg(Color::Black).bg(ACCENT)),
            Span::styled(format!(" {}", e.title), st(TEXT).add_modifier(Modifier::BOLD)),
        ];
        if e.origin == "pdf" {
            head.push(Span::styled("  [notice]", st(GREEN)));
        }
        if e.compiles == Some(false) {
            head.push(Span::styled("  [obsolète : ne compile plus]", st(RED)));
        }
        out.push(Line::from(head));
        if let Some(x) = &e.explanation {
            out.extend(wrap(&inline(x, st(DIM)), width, 2, 2));
        }
        code_block(out, &e.code, width, 1);
    }
}

pub fn render(doc: Doc, corpus: &'static Corpus, width: usize, lk: &LinkCtx) -> Rendered {
    let width = width.max(30);
    let mut out = Vec::new();
    let mut pos = Vec::new();
    let mut links = Vec::new();
    let mut links_line = None;
    let tag = doc.tag();
    match doc {
        Doc::Entry(e) => {
            let mut head = Vec::new();
            for (i, n) in e.names.iter().enumerate() {
                if i > 0 {
                    head.push(Span::styled(", ", st(DIM)));
                }
                head.push(Span::styled(n.to_string(), st(kind_color(tag)).add_modifier(Modifier::BOLD)));
            }
            head.push(Span::styled(" — ", st(DIM)));
            head.push(Span::styled(e.summary.to_string(), st(TEXT)));
            out.extend(wrap_spans(head, width));
            let sec = corpus::section_title(corpus, &e.section).unwrap_or("");
            out.push(Line::from(Span::styled(
                format!("{} · {} {} · page {}", kind_label(tag), e.section, sec, e.page),
                st(DIM),
            )));

            heading(&mut out, "Synopsis", width);
            let mut c = false;
            for h in e.headers.iter() {
                out.push(code_line(&format!("#include <{h}>"), width, 1, &mut c));
            }
            for p in e.prototypes.iter() {
                for l in p.declaration.lines() {
                    out.push(code_line(l, width, 1, &mut c));
                }
            }

            let with_params: Vec<&Prototype> = e.prototypes.iter().filter(|p| !p.params.is_empty()).collect();
            if !with_params.is_empty() {
                heading(&mut out, "Paramètres", width);
                for p in &with_params {
                    if e.prototypes.len() > 1 {
                        out.push(Line::from(Span::styled(
                            format!(" {}", p.name),
                            st(ACCENT).add_modifier(Modifier::BOLD),
                        )));
                    }
                    let nw = p.params.iter().map(|q| q.name.width()).max().unwrap_or(0).min(14);
                    for q in p.params.iter() {
                        let mut segs = vec![
                            (format!("{:<nw$}", q.name), st(YELLOW).add_modifier(Modifier::BOLD)),
                            (format!(" {} ", q.ty.trim()), st(GREEN)),
                            ("· ".into(), st(DIM)),
                        ];
                        segs.extend(inline(&q.description, st(TEXT)));
                        out.extend(wrap(&segs, width, 2, 4 + nw));
                    }
                }
            }

            heading(&mut out, "Valeur de retour", width);
            for p in e.prototypes.iter() {
                let r = &p.returns;
                let mut segs = vec![];
                if e.prototypes.len() > 1 {
                    segs.push((format!("{} ", p.name), st(ACCENT).add_modifier(Modifier::BOLD)));
                }
                segs.push((format!("{} ", r.ty), st(GREEN)));
                segs.push(("✔ ".into(), st(GREEN)));
                segs.extend(inline(&r.success, st(TEXT)));
                out.extend(wrap(&segs, width, 1, 3));
                if let Some(err) = &r.error {
                    let mut segs = vec![("  ✘ ".to_string(), st(RED))];
                    segs.extend(inline(err, st(TEXT)));
                    out.extend(wrap(&segs, width, 1, 5));
                }
                if let Some(d) = &r.description {
                    text(&mut out, d, width, 3);
                }
            }

            heading(&mut out, "Description", width);
            text(&mut out, &e.description, width, 1);

            if !e.tables.is_empty() {
                heading(&mut out, "Tableaux", width);
                for t in e.tables.iter() {
                    out.push(Line::default());
                    table(&mut out, t, width, 1);
                }
            }
            for s in e.structs.iter() {
                heading(&mut out, &format!("Structure {}", s.name), width);
                let tw = s.fields.iter().map(|f| f.ty.width()).max().unwrap_or(0);
                let nw = s.fields.iter().map(|f| f.name.width()).max().unwrap_or(0);
                for f in s.fields.iter() {
                    let mut segs = vec![
                        (format!("{:<tw$} ", f.ty), st(GREEN)),
                        (format!("{:<nw$}", f.name), st(YELLOW)),
                        ("  // ".into(), st(DIM)),
                    ];
                    segs.extend(inline(&f.description, st(DIM)));
                    out.extend(wrap(&segs, width, 2, 7 + tw + nw));
                }
            }
            if !e.errors.is_empty() {
                heading(&mut out, "Erreurs", width);
                for x in e.errors.iter() {
                    let mut segs = vec![(format!("{} ", x.name), st(RED).add_modifier(Modifier::BOLD))];
                    segs.extend(inline(&x.description, st(TEXT)));
                    out.extend(wrap(&segs, width, 1, 3));
                }
            }
            if !e.notes.is_empty() {
                heading(&mut out, "À savoir", width);
                for n in e.notes.iter() {
                    let mut segs = vec![("⚠ ".to_string(), st(YELLOW))];
                    segs.extend(inline(n, st(TEXT)));
                    out.extend(wrap(&segs, width, 1, 3));
                }
            }
            examples(&mut out, &e.examples, width, &mut pos);
            see_also(&mut out, &e.see_also, width, lk, &mut links, &mut links_line);
        }
        Doc::Notion(n) => {
            out.extend(wrap_spans(
                vec![
                    Span::styled(n.title.to_string(), st(ACCENT2).add_modifier(Modifier::BOLD)),
                    Span::styled(" — ", st(DIM)),
                    Span::styled(n.summary.to_string(), st(TEXT)),
                ],
                width,
            ));
            let mut meta = format!("Notion · {}", n.category);
            if let Some(s) = &n.section {
                let t = corpus::section_title(corpus, s).unwrap_or("");
                meta += &format!(" · {s} {t}");
            }
            if let Some(p) = n.page {
                meta += &format!(" · page {p}");
            }
            out.push(Line::from(Span::styled(meta, st(DIM))));
            heading(&mut out, "Explication", width);
            let lang = if tag == "sh" { Lang::Shell } else { Lang::C };
            text_lang(&mut out, &n.content, width, 1, lang);
            if let Some(p) = &n.pdf_text {
                heading(&mut out, "Texte de la notice", width);
                text(&mut out, p, width, 1);
            }
            for t in n.tables.iter() {
                out.push(Line::default());
                table(&mut out, t, width, 1);
            }
            examples(&mut out, &n.examples, width, &mut pos);
            see_also(&mut out, &n.related, width, lk, &mut links, &mut links_line);
        }
    }
    out.push(Line::default());
    let headings = out
        .iter()
        .enumerate()
        .filter(|(_, l)| l.spans.first().is_some_and(|s| s.content == "━ "))
        .map(|(i, _)| i)
        .collect();
    // Zones cliquables des renvois : un renvoi commence par « → » et se poursuit
    // (titre de notion de plusieurs mots, éventuellement sur la ligne suivante)
    // tant que le style souligné / surligné continue.
    let mut link_spans = Vec::new();
    if let Some(start) = links_line {
        let mut k: Option<usize> = None;
        for (li, l) in out.iter().enumerate().skip(start + 1) {
            let mut col = 0;
            for sp in &l.spans {
                let w = sp.content.width();
                let is_link = sp.style.add_modifier.contains(Modifier::UNDERLINED) || sp.style.bg == Some(YELLOW);
                if sp.content.starts_with('→') {
                    k = Some(k.map_or(0, |k| k + 1));
                }
                if let Some(k) = k.filter(|_| is_link && sp.content.trim() != "") {
                    link_spans.push((li, col, col + w, k));
                }
                col += w;
            }
        }
    }
    Rendered { lines: out, example_lines: pos, links, links_line, headings, link_spans }
}

fn see_also(
    out: &mut Vec<Line<'static>>,
    list: &[S],
    width: usize,
    lk: &LinkCtx,
    links: &mut Vec<usize>,
    links_line: &mut Option<usize>,
) {
    if list.is_empty() {
        return;
    }
    heading(out, "Voir aussi", width);
    *links_line = Some(out.len() - 1);
    let mut segs = Vec::new();
    let mut seen = Vec::new();
    for s in list.iter() {
        let target = lk.index.link(s);
        if let Some(t) = target {
            if seen.contains(&t) {
                continue; // deux noms du même bloc (dup, dup2) : un seul renvoi
            }
            seen.push(t);
        }
        if !segs.is_empty() {
            segs.push(("  ".to_string(), st(DIM)));
        }
        match target {
            Some(t) => {
                // Une notion s'affiche par son titre, une fiche par le nom cité.
                let label = match lk.index.docs[t] {
                    Doc::Notion(n) => n.title.to_string(),
                    Doc::Entry(_) => s.to_string(),
                };
                let k = links.len();
                links.push(t);
                let style = if lk.selected == Some(k) {
                    Style::new().fg(Color::Black).bg(YELLOW).add_modifier(Modifier::BOLD)
                } else {
                    st(ACCENT).add_modifier(Modifier::UNDERLINED)
                };
                segs.push((format!("→{label}"), style));
            }
            // Fonction citée mais absente de la notice : texte simple.
            None => segs.push((s.to_string(), st(DIM))),
        }
    }
    out.extend(wrap(&segs, width, 1, 1));
}

fn wrap_spans(spans: Vec<Span<'static>>, width: usize) -> Vec<Line<'static>> {
    let segs: Vec<(String, Style)> = spans.into_iter().map(|s| (s.content.into_owned(), s.style)).collect();
    wrap(&segs, width, 0, 2)
}

// ---------------------------------------------------------------- ANSI

/// Convertit des lignes stylées en texte ANSI (ou brut) pour la sortie standard.
pub fn to_ansi(lines: &[Line<'static>], color: bool) -> String {
    let mut s = String::new();
    for l in lines {
        for sp in &l.spans {
            if color {
                let mut codes = Vec::new();
                if let Some(Color::Rgb(r, g, b)) = sp.style.fg {
                    codes.push(format!("38;2;{r};{g};{b}"));
                }
                if let Some(Color::Rgb(r, g, b)) = sp.style.bg {
                    codes.push(format!("48;2;{r};{g};{b}"));
                }
                if sp.style.add_modifier.contains(Modifier::BOLD) {
                    codes.push("1".into());
                }
                if sp.style.add_modifier.contains(Modifier::ITALIC) {
                    codes.push("3".into());
                }
                if codes.is_empty() {
                    s.push_str(&sp.content);
                } else {
                    s += &format!("\x1b[{}m{}\x1b[0m", codes.join(";"), sp.content);
                }
            } else {
                s.push_str(&sp.content);
            }
        }
        if !color {
            while s.ends_with(' ') {
                s.pop();
            }
        }
        s.push('\n');
    }
    s
}
