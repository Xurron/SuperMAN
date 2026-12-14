//! Interface interactive plein écran.

use crate::clipboard;
use crate::corpus::{Doc, Kind};
use crate::model::Corpus;
use crate::render::{self, theme::*};
use crate::search::{Hit, Index};
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::layout::{Constraint, Layout, Margin, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
};
use ratatui::{DefaultTerminal, Frame};
use std::time::{Duration, Instant};
use unicode_width::UnicodeWidthStr;

/// Filtres (^F, Alt+1…7, clic sur « filtre »). `Kind::Notion` retient toutes les notions.
const FILTERS: [(Option<Kind>, &str); 7] = [
    (None, "tout"),
    (Some(Kind::Syscall), "primitives"),
    (Some(Kind::Libc), "bibliothèque"),
    (Some(Kind::Pthread), "threads"),
    (Some(Kind::CLang), "langage C"),
    (Some(Kind::Bash), "bash"),
    (Some(Kind::Notion), "notions"),
];

fn filter_keeps(f: Kind, k: Kind) -> bool {
    if f == Kind::Notion { k.is_notion() } else { f == k }
}

/// Délai maximal entre deux clics pour un double-clic.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

struct App {
    corpus: &'static Corpus,
    source: String,
    index: Index,
    index_time: Duration,
    query: String,
    hits: Vec<Hit>,
    search_time: Duration,
    sel: usize,
    list_off: usize,
    filter: usize,
    scroll: usize,
    example: usize,
    zoom: bool,
    help: bool,
    toast: Option<(String, Instant)>,
    cache: Option<(usize, usize, Option<usize>, render::Rendered)>,
    /// Renvoi « Voir aussi » sélectionné (← →), ouvert par Entrée.
    link_sel: Option<usize>,
    /// Historique des renvois suivis : (requête, filtre, fiche).
    history: Vec<(String, usize, usize)>,
    /// Fiches quittées par « retour », rouvertes par Alt+→.
    future: Vec<(String, usize, usize)>,
    /// Avis de licence du premier lancement.
    first_run: bool,
    // zones du dernier rendu (pour la souris)
    list_area: Rect,
    detail_area: Rect,
    detail_h: usize,
    /// Zone cliquable « filtre : … » de la barre de recherche.
    filter_area: Rect,
    /// Raccourcis cliquables de la barre du bas : (x début, x fin, touche simulée).
    footer: Vec<(u16, u16, KeyEvent)>,
    footer_y: u16,
    /// Dernier clic gauche (colonne, ligne, instant) pour détecter le double-clic.
    last_click: Option<(u16, u16, Instant)>,
    /// Glisser sur la barre de défilement de la fiche en cours.
    dragging: bool,
}

impl App {
    fn refresh(&mut self) {
        let t = Instant::now();
        let mut hits = self.index.search(&self.query);
        if let Some(k) = FILTERS[self.filter].0 {
            hits.retain(|h| filter_keeps(k, self.index.docs[h.doc].kind()));
        }
        self.search_time = t.elapsed();
        self.hits = hits;
        self.sel = 0;
        self.list_off = 0;
        self.reset_detail();
    }

    fn reset_detail(&mut self) {
        self.scroll = 0;
        self.example = 0;
        self.link_sel = None;
    }

    /// ← → : choisit un renvoi « Voir aussi » et fait défiler jusqu'à lui.
    fn select_link(&mut self, delta: isize) {
        let Some((_, _, _, r)) = &self.cache else { return };
        let n = r.links.len();
        if n == 0 {
            self.notify("Pas de renvoi « Voir aussi » sur cette fiche".into());
            return;
        }
        let next = match self.link_sel {
            None if delta > 0 => 0,
            None => n - 1,
            Some(k) => (k as isize + delta).rem_euclid(n as isize) as usize,
        };
        if let Some(l) = r.links_line {
            let max = r.lines.len().saturating_sub(self.detail_h);
            let visible = self.scroll..self.scroll + self.detail_h;
            if !visible.contains(&(l + 2)) {
                self.scroll = l.saturating_sub(self.detail_h / 2).min(max);
            }
        }
        self.link_sel = Some(next);
    }

    /// Ouvre une fiche (renvoi) en la mettant en tête des résultats.
    fn open_doc(&mut self, target: usize) {
        if let Some((cur, _)) = self.current() {
            self.history.push((self.query.clone(), self.filter, cur));
        }
        self.future.clear();
        self.show_doc(target);
    }

    fn show_doc(&mut self, target: usize) {
        self.query = match self.index.docs[target] {
            Doc::Entry(e) => e.names[0].to_string(),
            Doc::Notion(n) => n.title.to_string(),
        };
        self.filter = 0;
        self.refresh();
        match self.hits.iter().position(|h| h.doc == target) {
            Some(p) => self.sel = p,
            None => {
                self.hits.insert(0, Hit { doc: target, score: 0.0 });
                self.sel = 0;
            }
        }
        self.reset_detail();
    }

    fn back(&mut self) {
        let Some(prev) = self.history.pop() else {
            self.notify("Historique vide".into());
            return;
        };
        if let Some((cur, _)) = self.current() {
            self.future.push((self.query.clone(), self.filter, cur));
        }
        self.restore(prev);
    }

    fn forward(&mut self) {
        let Some(next) = self.future.pop() else {
            self.notify("Pas de fiche suivante".into());
            return;
        };
        if let Some((cur, _)) = self.current() {
            self.history.push((self.query.clone(), self.filter, cur));
        }
        self.restore(next);
    }

    fn restore(&mut self, (q, f, doc): (String, usize, usize)) {
        self.query = q;
        self.filter = f;
        self.refresh();
        match self.hits.iter().position(|h| h.doc == doc) {
            Some(p) => self.sel = p,
            None => {
                self.hits.insert(0, Hit { doc, score: 0.0 });
                self.sel = 0;
            }
        }
        self.reset_detail();
    }

    fn set_filter(&mut self, f: usize) {
        self.filter = f % FILTERS.len();
        self.refresh();
        self.notify(format!("Filtre : {}", FILTERS[self.filter].1));
    }

    /// ^↑ ^↓ : rubrique précédente / suivante de la fiche (Synopsis, Exemples…).
    fn goto_heading(&mut self, delta: isize) {
        let Some((_, _, _, r)) = &self.cache else { return };
        let max = r.lines.len().saturating_sub(self.detail_h);
        // La rubrique « courante » est celle dont le titre est en haut de la vue.
        let target = if delta > 0 {
            r.headings.iter().find(|&&h| h > self.scroll)
        } else {
            r.headings.iter().rev().find(|&&h| h < self.scroll)
        };
        match target {
            Some(&h) => self.scroll = h.min(max),
            None if delta < 0 => self.scroll = 0,
            None => self.scroll = max,
        }
    }

    fn select_sel(&mut self, i: usize) {
        if i < self.hits.len() && i != self.sel {
            self.sel = i;
            self.reset_detail();
        }
    }

    fn open_link(&mut self) -> bool {
        let Some(k) = self.link_sel else { return false };
        let Some((_, _, _, r)) = &self.cache else { return false };
        let Some(&t) = r.links.get(k) else { return false };
        self.open_doc(t);
        true
    }

    fn current(&self) -> Option<(usize, Doc)> {
        self.hits.get(self.sel).map(|h| (h.doc, self.index.docs[h.doc]))
    }

    fn rendered(&mut self, width: usize) -> Option<&render::Rendered> {
        let (i, doc) = self.current()?;
        let ls = self.link_sel;
        let stale = !matches!(&self.cache, Some((ci, cw, cl, _)) if *ci == i && *cw == width && *cl == ls);
        if stale {
            let ctx = render::LinkCtx { index: &self.index, selected: ls };
            self.cache = Some((i, width, ls, render::render(doc, self.corpus, width, &ctx)));
        }
        self.cache.as_ref().map(|(_, _, _, r)| r)
    }

    fn move_sel(&mut self, delta: isize) {
        if self.hits.is_empty() {
            return;
        }
        let n = self.hits.len() as isize;
        let next = (self.sel as isize + delta).clamp(0, n - 1) as usize;
        if next != self.sel {
            self.sel = next;
            self.reset_detail();
        }
    }

    fn scroll_by(&mut self, delta: isize) {
        let max = self.cache.as_ref().map_or(0, |(_, _, _, r)| r.lines.len().saturating_sub(self.detail_h));
        self.scroll = (self.scroll as isize + delta).clamp(0, max as isize) as usize;
    }

    fn goto_example(&mut self, delta: isize) {
        let Some((_, doc)) = self.current() else { return };
        let n = doc.examples().len();
        if n == 0 {
            return;
        }
        self.example = (self.example as isize + delta).rem_euclid(n as isize) as usize;
        if let Some((_, _, _, r)) = &self.cache {
            if let Some(&l) = r.example_lines.get(self.example) {
                let max = r.lines.len().saturating_sub(self.detail_h);
                self.scroll = l.saturating_sub(1).min(max);
            }
        }
    }

    fn notify(&mut self, msg: String) {
        self.toast = Some((msg, Instant::now()));
    }

    fn copy_example(&mut self) {
        let Some((_, doc)) = self.current() else { return };
        let ex = doc.examples();
        if let Some(e) = ex.get(self.example) {
            let how = clipboard::copy(&e.code);
            self.notify(format!("Exemple {} copié ({how}) : {}", self.example + 1, e.title));
        } else {
            self.notify("Pas d'exemple pour cette fiche".into());
        }
    }

    fn copy_synopsis(&mut self) {
        let Some((_, Doc::Entry(e))) = self.current() else {
            self.notify("Pas de synopsis pour une notion".into());
            return;
        };
        let mut s = String::new();
        for h in e.headers.iter() {
            s += &format!("#include <{h}>\n");
        }
        for p in e.prototypes.iter() {
            s += &p.declaration;
            s.push('\n');
        }
        let how = clipboard::copy(&s);
        self.notify(format!("Synopsis de {} copié ({how})", e.names[0]));
    }

    /// Renvoie false pour quitter.
    fn key(&mut self, k: KeyEvent) -> bool {
        if k.kind == KeyEventKind::Release {
            return true;
        }
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let alt = k.modifiers.contains(KeyModifiers::ALT);
        let shift = k.modifiers.contains(KeyModifiers::SHIFT);
        if self.help || self.first_run {
            if self.first_run {
                mark_licence_seen();
            }
            self.help = false;
            self.first_run = false;
            return true;
        }
        let page = self.detail_h.saturating_sub(2).max(1) as isize;
        match k.code {
            KeyCode::Char('c' | 'q') if ctrl => return false,
            KeyCode::Char(c @ '1'..='9') if alt => {
                let f = c as usize - '1' as usize;
                if f < FILTERS.len() {
                    self.set_filter(f);
                }
            }
            KeyCode::Up if ctrl => self.goto_heading(-1),
            KeyCode::Down if ctrl => self.goto_heading(1),
            KeyCode::Home if ctrl => self.move_sel(isize::MIN / 2),
            KeyCode::End if ctrl => self.move_sel(isize::MAX / 2),
            KeyCode::Right if alt => self.forward(),
            KeyCode::Char('y') if ctrl => self.copy_example(),
            KeyCode::Char('s') if ctrl => self.copy_synopsis(),
            KeyCode::Char('f') if ctrl => self.set_filter(self.filter + 1),
            KeyCode::Char('u') if ctrl => {
                self.query.clear();
                self.refresh();
            }
            KeyCode::Char('w') if ctrl => {
                let t = self.query.trim_end().len();
                let cut = self.query[..t].rfind(' ').map_or(0, |i| i + 1);
                self.query.truncate(cut);
                self.refresh();
            }
            KeyCode::Char('n' | 'j') if ctrl => self.move_sel(1),
            KeyCode::Char('p' | 'k') if ctrl => self.move_sel(-1),
            KeyCode::Char('b') if ctrl => self.back(),
            KeyCode::Char('o') if ctrl => {
                if !self.open_link() {
                    self.select_link(1);
                }
            }
            KeyCode::Left if alt => self.back(),
            KeyCode::Left => self.select_link(-1),
            KeyCode::Right => self.select_link(1),
            KeyCode::Char('h') if self.zoom => self.select_link(-1),
            KeyCode::Char('l') if self.zoom => self.select_link(1),
            KeyCode::Char('o') if self.zoom => {
                self.open_link();
            }
            KeyCode::Char('d') if ctrl => self.scroll_by(page / 2),
            KeyCode::Char('e') if ctrl => self.scroll_by(-page / 2),
            // Mode lecture (Entrée) : touches à la « less ».
            KeyCode::Char('q' | '/') if self.zoom => self.zoom = false,
            KeyCode::Char('?') if self.zoom => self.help = true,
            KeyCode::Char('j') if self.zoom => self.scroll_by(1),
            KeyCode::Char('k') if self.zoom => self.scroll_by(-1),
            KeyCode::Char(' ' | 'f') if self.zoom => self.scroll_by(page),
            KeyCode::Char('b') if self.zoom => self.scroll_by(-page),
            KeyCode::Char('d') if self.zoom => self.scroll_by(page / 2),
            KeyCode::Char('u') if self.zoom => self.scroll_by(-page / 2),
            KeyCode::Char('}' | ']') if self.zoom => self.goto_heading(1),
            KeyCode::Char('{' | '[') if self.zoom => self.goto_heading(-1),
            KeyCode::Char('J') if self.zoom => self.move_sel(1),
            KeyCode::Char('K') if self.zoom => self.move_sel(-1),
            KeyCode::Char('B') if self.zoom => self.back(),
            KeyCode::Char('F') if self.zoom => self.forward(),
            KeyCode::Char('g') if self.zoom => self.scroll = 0,
            KeyCode::Char('G') if self.zoom => self.scroll_by(isize::MAX / 2),
            KeyCode::Char('y' | 'c') if self.zoom => self.copy_example(),
            KeyCode::Char('n') if self.zoom => self.goto_example(1),
            KeyCode::Char('p') if self.zoom => self.goto_example(-1),
            KeyCode::Char(c @ '1'..='9') if self.zoom => {
                self.example = 0;
                self.goto_example(c as isize - '1' as isize);
            }
            KeyCode::Char(_) if self.zoom => {}
            KeyCode::Char('?') if self.query.is_empty() => self.help = true,
            KeyCode::Char(c) if !ctrl && !alt => {
                self.query.push(c);
                self.refresh();
            }
            KeyCode::Backspace => {
                if self.query.pop().is_some() {
                    self.refresh();
                }
            }
            KeyCode::F(1) => self.help = true,
            KeyCode::Up if shift || alt => self.scroll_by(-3),
            KeyCode::Down if shift || alt => self.scroll_by(3),
            KeyCode::Up if self.zoom => self.scroll_by(-1),
            KeyCode::Down if self.zoom => self.scroll_by(1),
            KeyCode::Up => self.move_sel(-1),
            KeyCode::Down => self.move_sel(1),
            KeyCode::PageUp => self.scroll_by(-page),
            KeyCode::PageDown => self.scroll_by(page),
            KeyCode::Home => self.scroll = 0,
            KeyCode::End => self.scroll_by(isize::MAX / 2),
            KeyCode::Tab => self.goto_example(1),
            KeyCode::BackTab => self.goto_example(-1),
            KeyCode::Enter => {
                if !self.open_link() {
                    self.zoom = !self.zoom;
                }
            }
            KeyCode::Esc => {
                if self.link_sel.is_some() {
                    self.link_sel = None;
                } else if self.zoom {
                    self.zoom = false;
                } else if !self.query.is_empty() {
                    self.query.clear();
                    self.refresh();
                } else {
                    return false;
                }
            }
            _ => {}
        }
        true
    }

    fn mouse(&mut self, m: MouseEvent) {
        let (col, row) = (m.column, m.row);
        let p = Position { x: col, y: row };
        // Une fenêtre (aide, licence) se ferme d'un clic.
        if self.help || self.first_run {
            if matches!(m.kind, MouseEventKind::Down(_)) {
                self.key(KeyEvent::from(KeyCode::Esc));
            }
            return;
        }
        let in_list = self.list_area.contains(p) && !self.zoom;
        let in_detail = self.detail_area.contains(p);
        // Colonne de la barre de défilement : bord droit de la fiche.
        let on_scrollbar = in_detail
            && col + 1 == self.detail_area.x + self.detail_area.width
            && row > self.detail_area.y
            && row + 1 < self.detail_area.y + self.detail_area.height;
        match m.kind {
            MouseEventKind::ScrollDown if in_list => self.move_sel(1),
            MouseEventKind::ScrollUp if in_list => self.move_sel(-1),
            MouseEventKind::ScrollDown => self.scroll_by(3),
            MouseEventKind::ScrollUp => self.scroll_by(-3),
            // Clic droit : revenir à la fiche précédente (comme un navigateur).
            MouseEventKind::Down(MouseButton::Right) => self.back(),
            MouseEventKind::Down(MouseButton::Middle) => self.copy_example(),
            MouseEventKind::Down(MouseButton::Left) => {
                let double = matches!(self.last_click, Some((c, r, t)) if c == col && r == row && t.elapsed() < DOUBLE_CLICK);
                self.last_click = if double { None } else { Some((col, row, Instant::now())) };
                if on_scrollbar {
                    self.dragging = true;
                    self.scroll_to_row(row);
                } else if in_list {
                    if row > self.list_area.y {
                        let i = self.list_off + (row - self.list_area.y - 1) as usize;
                        self.select_sel(i);
                        // Double-clic : lecture plein écran.
                        if double && i == self.sel {
                            self.zoom = true;
                        }
                    }
                } else if in_detail {
                    self.click_detail(col, row, double);
                } else if self.filter_area.contains(p) {
                    self.set_filter(self.filter + 1);
                } else if row == self.footer_y {
                    if let Some(&(_, _, k)) = self.footer.iter().find(|(a, b, _)| (*a..*b).contains(&col)) {
                        self.key(k);
                    }
                } else if row < self.detail_area.y && self.zoom {
                    // Clic sur la barre de recherche : quitte le mode lecture.
                    self.zoom = false;
                }
            }
            MouseEventKind::Drag(MouseButton::Left) if self.dragging => self.scroll_to_row(row),
            MouseEventKind::Up(_) => self.dragging = false,
            _ => {}
        }
    }

    /// Barre de défilement : la ligne cliquée donne la position dans la fiche.
    fn scroll_to_row(&mut self, row: u16) {
        let top = self.detail_area.y + 1;
        let h = self.detail_area.height.saturating_sub(2).max(1) as usize;
        let max = self.cache.as_ref().map_or(0, |(_, _, _, r)| r.lines.len().saturating_sub(self.detail_h));
        let y = row.saturating_sub(top) as usize;
        self.scroll = (y * max + (h - 1) / 2) / (h - 1).max(1);
        self.scroll = self.scroll.min(max);
    }

    /// Clic dans la fiche : renvoi « Voir aussi » → ouvert ; titre d'exemple →
    /// sélectionné (double-clic : copié).
    fn click_detail(&mut self, col: u16, row: u16, double: bool) {
        let Some((_, _, _, r)) = &self.cache else { return };
        let top = self.detail_area.y + 1;
        let left = self.detail_area.x + 2;
        if row < top || col < left {
            return;
        }
        let line = self.scroll + (row - top) as usize;
        let c = (col - left) as usize;
        if let Some(&(_, _, _, k)) = r.link_spans.iter().find(|&&(l, a, b, _)| l == line && (a..b).contains(&c)) {
            self.link_sel = Some(k);
            self.open_link();
            return;
        }
        if let Some(i) = r.example_lines.iter().position(|&l| l == line) {
            self.example = i;
            if double {
                self.copy_example();
            } else {
                self.notify(format!("Exemple {} sélectionné (double-clic ou ^Y : copier)", i + 1));
            }
        }
    }
}

fn block<'a>(title: &'a str, color: Color) -> Block<'a> {
    Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(BORDER))
        .title(Line::from(vec![
            Span::styled("┤", Style::new().fg(BORDER)),
            Span::styled(title, Style::new().fg(color).add_modifier(Modifier::BOLD)),
            Span::styled("├", Style::new().fg(BORDER)),
        ]))
}

fn truncate(s: &str, w: usize) -> String {
    if s.width() <= w {
        return s.to_string();
    }
    let mut out = String::new();
    for c in s.chars() {
        if out.width() + 2 > w {
            break;
        }
        out.push(c);
    }
    out.push('…');
    out
}

fn fmt_dur(d: Duration) -> String {
    if d.as_micros() < 1000 {
        format!("{} µs", d.as_micros())
    } else {
        format!("{:.1} ms", d.as_secs_f64() * 1000.0)
    }
}

fn draw(f: &mut Frame, app: &mut App) {
    let [top, mid, bottom] =
        Layout::vertical([Constraint::Length(3), Constraint::Min(5), Constraint::Length(1)]).areas(f.area());

    // ---- barre de recherche
    let stats = format!(
        " {} résultat{} · {} · filtre : {} ",
        app.hits.len(),
        if app.hits.len() > 1 { "s" } else { "" },
        fmt_dur(app.search_time),
        FILTERS[app.filter].1
    );
    let search = block(" superman ", ACCENT).title(
        Line::from(Span::styled(stats.clone(), Style::new().fg(DIM))).right_aligned(),
    );
    let inner = search.inner(top);
    f.render_widget(search, top);
    let sw = stats.width() as u16;
    app.filter_area = Rect { x: (top.x + top.width).saturating_sub(sw + 1), y: top.y, width: sw, height: 1 };
    let mut q = vec![Span::styled(" ", Style::new().fg(ACCENT2).add_modifier(Modifier::BOLD))];
    if app.query.is_empty() {
        q.push(Span::styled(
            "nom de fonction, mots de la description, notion…  (F1 : aide)",
            Style::new().fg(DIM).add_modifier(Modifier::ITALIC),
        ));
    } else {
        q.push(Span::styled(app.query.clone(), Style::new().fg(TEXT).add_modifier(Modifier::BOLD)));
    }
    f.render_widget(Paragraph::new(Line::from(q)), inner);
    if !app.zoom && !app.help {
        // Le curseur suit le texte : 1 colonne de marge (« ␣ ») + largeur de la requête.
        f.set_cursor_position((inner.x + 1 + app.query.width() as u16, inner.y));
    }

    // ---- liste + fiche
    let (list_area, detail_area) = if app.zoom {
        (Rect::default(), mid)
    } else {
        let lw = (mid.width * 2 / 5).clamp(28.min(mid.width), 56);
        let [a, b] = Layout::horizontal([Constraint::Length(lw), Constraint::Min(20)]).areas(mid);
        (a, b)
    };
    app.list_area = list_area;
    app.detail_area = detail_area;

    if !app.zoom {
        let lb = block(" résultats ", GREEN);
        let li = lb.inner(list_area);
        f.render_widget(lb, list_area);
        let h = li.height as usize;
        if app.sel < app.list_off {
            app.list_off = app.sel;
        } else if app.sel >= app.list_off + h {
            app.list_off = app.sel + 1 - h;
        }
        let top_score = app.hits.first().map_or(1.0, |h| h.score.max(1.0));
        let w = li.width as usize;
        let lines: Vec<Line> = app
            .hits
            .iter()
            .enumerate()
            .skip(app.list_off)
            .take(h)
            .map(|(i, hit)| {
                let doc = app.index.docs[hit.doc];
                let tag = doc.tag();
                let selected = i == app.sel;
                let base = if selected { Style::new().bg(Color::Rgb(0x2a, 0x33, 0x45)) } else { Style::new() };
                let meter = if app.query.trim().is_empty() {
                    "     ".to_string()
                } else {
                    let n = ((hit.score / top_score) * 5.0).round().clamp(1.0, 5.0) as usize;
                    format!("{}{}", "■".repeat(n), "·".repeat(5 - n))
                };
                let name = match doc {
                    Doc::Entry(e) => e.names.join(", "),
                    Doc::Notion(n) => n.title.to_string(),
                };
                let name_w = (w.saturating_sub(12) * 3 / 5).max(8);
                let name = truncate(&name, name_w);
                let rest = w.saturating_sub(4 + name.width() + 1 + 7);
                let summary = truncate(doc.summary(), rest);
                let pad = w.saturating_sub(4 + name.width() + 1 + summary.width() + 6);
                Line::from(vec![
                    Span::styled(if selected { "▌" } else { " " }, base.fg(render::kind_color(tag))),
                    Span::styled(format!("{tag:<3} "), base.fg(render::kind_color(tag))),
                    Span::styled(
                        name,
                        base.fg(if selected { Color::White } else { TEXT }).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(format!(" {summary}"), base.fg(DIM)),
                    Span::styled(" ".repeat(pad), base),
                    Span::styled(format!(" {meter}"), base.fg(YELLOW)),
                ])
            })
            .collect();
        if lines.is_empty() {
            f.render_widget(
                Paragraph::new(Line::from(Span::styled(" aucun résultat", Style::new().fg(DIM)))),
                li,
            );
        } else {
            f.render_widget(Paragraph::new(lines), li);
        }
    }

    // ---- fiche
    let dw = detail_area.width.saturating_sub(4) as usize;
    app.detail_h = detail_area.height.saturating_sub(2) as usize;
    let cur = app.current();
    let n_ex = cur.map_or(0, |(_, d)| d.examples().len());
    let ex_info = if n_ex > 0 { format!(" exemple {}/{} ", app.example + 1, n_ex) } else { String::new() };
    let title = cur.map(|(_, d)| format!(" {} ", truncate(&d.title(), 40))).unwrap_or(" fiche ".into());
    let color = cur.map_or(ACCENT, |(_, d)| render::kind_color(d.tag()));
    let detail_h = app.detail_h;
    let scroll = app.scroll;
    if let Some(r) = app.rendered(dw) {
        let total = r.lines.len();
        let pct = if total <= detail_h { 100 } else { (scroll + detail_h) * 100 / total };
        let db = block(&title, color).title(
            Line::from(Span::styled(format!("{ex_info}─ {pct}% "), Style::new().fg(DIM))).right_aligned(),
        );
        let di = db.inner(detail_area);
        f.render_widget(db, detail_area);
        let view: Vec<Line> = r.lines.iter().skip(scroll).take(detail_h).cloned().collect();
        f.render_widget(Paragraph::new(view), di.inner(Margin { horizontal: 1, vertical: 0 }));
        if total > detail_h {
            let mut sb = ScrollbarState::new(total.saturating_sub(detail_h)).position(scroll);
            f.render_stateful_widget(
                Scrollbar::new(ScrollbarOrientation::VerticalRight)
                    .begin_symbol(None)
                    .end_symbol(None)
                    .thumb_style(Style::new().fg(color))
                    .track_style(Style::new().fg(BORDER)),
                detail_area.inner(Margin { horizontal: 0, vertical: 1 }),
                &mut sb,
            );
        }
    } else {
        f.render_widget(block(" fiche ", ACCENT), detail_area);
    }

    // ---- aide en bas (chaque raccourci est cliquable)
    let ke = KeyEvent::from;
    let kc = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
    let keys: Vec<(&str, &str, KeyEvent)> = if app.zoom {
        vec![
            ("j/k ↑↓", "défiler", ke(KeyCode::Down)),
            ("[ ]", "rubrique", ke(KeyCode::Char(']'))),
            ("n/p", "exemple", ke(KeyCode::Char('n'))),
            ("y", "copier", ke(KeyCode::Char('y'))),
            ("h/l o", "voir aussi", ke(KeyCode::Char('l'))),
            ("B/F", "retour/suivant", ke(KeyCode::Char('B'))),
            ("q Échap", "retour", ke(KeyCode::Esc)),
        ]
    } else {
        vec![
            ("↑↓", "choisir", ke(KeyCode::Down)),
            ("PgUp/PgDn", "défiler", ke(KeyCode::PageDown)),
            ("^↑↓", "rubrique", KeyEvent::new(KeyCode::Down, KeyModifiers::CONTROL)),
            ("Tab", "exemple", ke(KeyCode::Tab)),
            ("^Y", "copier", kc('y')),
            ("^S", "synopsis", kc('s')),
            ("←→ ↵", "voir aussi", ke(KeyCode::Right)),
            ("^B", "retour", kc('b')),
            ("^F", "filtre", kc('f')),
            ("F1", "aide", ke(KeyCode::F(1))),
            ("Échap", "effacer/quitter", ke(KeyCode::Esc)),
        ]
    };
    let mut spans = Vec::new();
    app.footer.clear();
    app.footer_y = bottom.y;
    if let Some((msg, t)) = &app.toast {
        if t.elapsed() < Duration::from_secs(3) {
            spans.push(Span::styled(format!(" ✔ {msg} "), Style::new().fg(Color::Black).bg(GREEN)));
        }
    }
    if spans.is_empty() {
        let mut x = bottom.x;
        for (k, v, ev) in &keys {
            let a = format!(" {k} ");
            let b = format!(" {v} ");
            let w = (a.width() + b.width()) as u16;
            app.footer.push((x, x + w, *ev));
            x += w;
            spans.push(Span::styled(a, Style::new().fg(Color::Black).bg(ACCENT)));
            spans.push(Span::styled(b, Style::new().fg(DIM)));
        }
    }
    let used: u16 = spans.iter().map(|s| s.content.width() as u16).sum();
    f.render_widget(Paragraph::new(Line::from(spans)), bottom);
    // Attribution permanente (licence CC BY : citer la source), si la place le permet.
    let attrib = format!(" Source : {} · {} ", app.corpus.meta.author, short_licence(&app.corpus.meta.license));
    let aw = attrib.width() as u16;
    if bottom.width >= used + aw + 2 {
        let r = Rect { x: bottom.x + bottom.width - aw, width: aw, ..bottom };
        f.render_widget(Paragraph::new(Span::styled(attrib, Style::new().fg(DIM))), r);
    }

    if app.help {
        draw_help(f, app);
    }
    if app.first_run {
        draw_licence(f, app);
    }
}

/// « CC BY-NC 4.0 (https://…) » → « CC BY-NC 4.0 ».
fn short_licence(l: &str) -> &str {
    l.split(" (").next().unwrap_or(l).trim()
}

/// Texte de l'avis de source et de licence (premier lancement, --licence).
pub fn licence_text(c: &Corpus) -> Vec<String> {
    let m = &c.meta;
    vec![
        format!("Les fiches et les notions de superman proviennent de la « {} »", m.title),
        format!("de {} ({}), disponible sur {}.", m.author, m.source, m.url),
        String::new(),
        format!("Ce contenu est diffusé sous licence {}.", m.license),
        "Vous pouvez le partager et l'adapter en citant l'auteur, sans usage commercial.".into(),
        String::new(),
        "Le texte d'origine a été remis en forme pour la recherche ; les coquilles relevées".into(),
        "sont signalées dans les fiches. Les exemples de code et les explications de notions".into(),
        "marqués « ajout » ont été écrits pour superman et suivent la même licence.".into(),
        String::new(),
        "Ce rappel reste disponible avec F1 (aide) et `superman --licence`.".into(),
    ]
}

fn state_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/state")))
        .map(|d| d.join("superman"))
}

fn licence_seen() -> bool {
    state_dir().is_none_or(|d| d.join("licence-vue").exists())
}

fn mark_licence_seen() {
    if let Some(d) = state_dir() {
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::write(d.join("licence-vue"), "avis de source et de licence affiché\n");
    }
}

fn draw_licence(f: &mut Frame, app: &App) {
    let area = f.area();
    let w = 92.min(area.width.saturating_sub(2));
    let h = 19.min(area.height.saturating_sub(2));
    let r = Rect { x: (area.width - w) / 2, y: (area.height - h) / 2, width: w, height: h };
    f.render_widget(Clear, r);
    let mut lines: Vec<Line> = vec![Line::default()];
    for t in licence_text(app.corpus) {
        lines.push(Line::from(Span::styled(format!(" {t}"), Style::new().fg(TEXT))));
    }
    lines.push(Line::default());
    lines.push(Line::from(Span::styled(
        " Appuyez sur une touche pour commencer.",
        Style::new().fg(YELLOW).add_modifier(Modifier::BOLD),
    )));
    f.render_widget(
        Paragraph::new(lines)
            .block(block(" source et licence ", YELLOW))
            .wrap(ratatui::widgets::Wrap { trim: false }),
        r,
    );
}

fn draw_help(f: &mut Frame, app: &App) {
    let area = f.area();
    let w = 80.min(area.width.saturating_sub(4));
    let h = 40.min(area.height.saturating_sub(2));
    let r = Rect { x: (area.width - w) / 2, y: (area.height - h) / 2, width: w, height: h };
    f.render_widget(Clear, r);
    let m = &app.corpus.meta;
    let k = |a: &str, b: &str| {
        Line::from(vec![
            Span::styled(format!("  {a:<16}"), Style::new().fg(YELLOW)),
            Span::styled(b.to_string(), Style::new().fg(TEXT)),
        ])
    };
    let lines = vec![
        Line::from(Span::styled(" Recherche", Style::new().fg(ACCENT2).add_modifier(Modifier::BOLD))),
        k("tapez", "nom (fork, pthread_mutex…), faute tolérée (frok), initiales"),
        k("", "(pmlock), ou mots de la description (« créer processus »)"),
        k("^W / ^U", "effacer un mot / toute la requête"),
        k("^F  Alt+1…7", "filtre : tout, primitives, bibliothèque, threads,"),
        k("", "langage C, bash, notions (ou clic sur « filtre »)"),
        k("↑↓  ^N/^P", "résultat suivant / précédent"),
        k("^Début / ^Fin", "premier / dernier résultat"),
        Line::default(),
        Line::from(Span::styled(" Fiche", Style::new().fg(ACCENT2).add_modifier(Modifier::BOLD))),
        k("PgUp/PgDn ^D/^E", "défiler (Maj+↑↓ ou molette : 3 lignes)"),
        k("^↑ / ^↓", "rubrique précédente / suivante (Synopsis, Exemples…)"),
        k("Début / Fin", "haut / bas de la fiche"),
        k("Tab / Maj+Tab", "exemple suivant / précédent"),
        k("^Y", "copier l'exemple sélectionné (presse-papiers)"),
        k("^S", "copier #include + prototypes"),
        k("← →", "choisir un renvoi « Voir aussi », Entrée l'ouvre"),
        k("^B  Alt+←", "revenir à la fiche précédente"),
        k("Alt+→", "fiche suivante (après un retour)"),
        Line::default(),
        Line::from(Span::styled(" Mode lecture (Entrée)", Style::new().fg(ACCENT2).add_modifier(Modifier::BOLD))),
        k("j/k  espace/b", "ligne / page ; d/u demi-page ; g/G début/fin"),
        k("[ ]  n/p  1-9", "rubrique ; exemple ; exemple n° ; y copier"),
        k("h/l  o", "choisir / ouvrir un renvoi ; B/F retour/suivant"),
        k("J/K", "résultat suivant / précédent ; q, / ou Échap : sortir"),
        Line::default(),
        Line::from(Span::styled(" Souris", Style::new().fg(ACCENT2).add_modifier(Modifier::BOLD))),
        k("clic", "résultat, renvoi, titre d'exemple, « filtre », raccourci en bas"),
        k("double-clic", "résultat : lecture ; titre d'exemple : copier"),
        k("molette", "liste ou fiche (selon le pointeur) ; barre : glisser"),
        k("clic droit", "fiche précédente ; clic milieu : copier l'exemple"),
        Line::default(),
        Line::from(Span::styled(" Divers", Style::new().fg(ACCENT2).add_modifier(Modifier::BOLD))),
        k("Échap", "effacer la requête, puis quitter (^C / ^Q aussi)"),
        k("Maj+souris", "sélection de texte du terminal"),
        Line::default(),
        Line::from(Span::styled(
            format!("  Corpus : {} · index {}", app.source, fmt_dur(app.index_time)),
            Style::new().fg(DIM),
        )),
        Line::from(Span::styled(format!("  {} — {}", m.title, m.author), Style::new().fg(DIM))),
        Line::from(Span::styled(format!("  {} · {}", m.license, m.url), Style::new().fg(DIM))),
    ];
    f.render_widget(
        Paragraph::new(lines).block(block(" aide ", ACCENT2)).wrap(ratatui::widgets::Wrap { trim: false }),
        r,
    );
}

pub fn run(corpus: &'static Corpus, source: String, initial_query: String) -> std::io::Result<()> {
    let t = Instant::now();
    let index = Index::new(corpus);
    let index_time = t.elapsed();
    let mut app = App {
        corpus,
        source,
        index,
        index_time,
        query: initial_query,
        hits: Vec::new(),
        search_time: Duration::ZERO,
        sel: 0,
        list_off: 0,
        filter: 0,
        scroll: 0,
        example: 0,
        zoom: false,
        help: false,
        toast: None,
        cache: None,
        link_sel: None,
        history: Vec::new(),
        future: Vec::new(),
        first_run: !licence_seen(),
        list_area: Rect::default(),
        detail_area: Rect::default(),
        detail_h: 10,
        filter_area: Rect::default(),
        footer: Vec::new(),
        footer_y: 0,
        last_click: None,
        dragging: false,
    };
    app.refresh();

    let mut terminal = ratatui::init();
    execute!(std::io::stdout(), EnableMouseCapture)?;
    let res = event_loop(&mut terminal, &mut app);
    let _ = execute!(std::io::stdout(), DisableMouseCapture);
    ratatui::restore();
    res
}

fn event_loop(terminal: &mut DefaultTerminal, app: &mut App) -> std::io::Result<()> {
    loop {
        terminal.draw(|f| draw(f, app))?;
        // Réveil périodique seulement si un message temporaire doit disparaître.
        let timeout = match &app.toast {
            Some((_, t)) if t.elapsed() < Duration::from_secs(3) => Duration::from_millis(250),
            _ => Duration::from_secs(3600),
        };
        if !event::poll(timeout)? {
            continue;
        }
        match event::read()? {
            Event::Key(k) => {
                if !app.key(k) {
                    return Ok(());
                }
            }
            Event::Mouse(m) => app.mouse(m),
            _ => {}
        }
        // Absorbe les événements en rafale (frappe rapide, molette) avant de redessiner.
        while event::poll(Duration::ZERO)? {
            match event::read()? {
                Event::Key(k) => {
                    if !app.key(k) {
                        return Ok(());
                    }
                }
                Event::Mouse(m) => app.mouse(m),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::KeyEvent;

    fn app(q: &str) -> App {
        let corpus = crate::corpus::embedded();
        let mut a = App {
            corpus,
            source: "test".into(),
            index: Index::new(corpus),
            index_time: Duration::ZERO,
            query: q.into(),
            hits: Vec::new(),
            search_time: Duration::ZERO,
            sel: 0,
            list_off: 0,
            filter: 0,
            scroll: 0,
            example: 0,
            zoom: false,
            help: false,
            toast: None,
            cache: None,
            link_sel: None,
            history: Vec::new(),
            future: Vec::new(),
            first_run: false,
            list_area: Rect::default(),
            detail_area: Rect::default(),
            detail_h: 10,
            filter_area: Rect::default(),
            footer: Vec::new(),
            footer_y: 0,
            last_click: None,
            dragging: false,
        };
        a.refresh();
        a
    }

    fn screen(a: &mut App, w: u16, h: u16) -> String {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| draw(f, a)).unwrap();
        let buf = t.backend().buffer().clone();
        let mut s = String::new();
        for y in 0..h {
            for x in 0..w {
                s.push_str(buf[(x, y)].symbol());
            }
            s.push('\n');
        }
        s
    }

    #[test]
    fn rendu_ecran_et_touches() {
        let mut a = app("fork");
        let s = screen(&mut a, 140, 40);
        if let Ok(dir) = std::env::var("SUPERMAN_SNAPSHOT") {
            std::fs::write(format!("{dir}/fork.txt"), &s).unwrap();
        }
        assert!(s.contains("fork"));
        assert!(s.contains("Synopsis"));
        // Tab va à l'exemple 1, la fiche défile.
        a.key(KeyEvent::from(KeyCode::Tab));
        let _ = screen(&mut a, 140, 40);
        // Petit terminal : pas de panique.
        for (w, h) in [(20, 6), (40, 10), (80, 24)] {
            let mut b = app("pthread mutex");
            let _ = screen(&mut b, w, h);
            b.zoom = true;
            let _ = screen(&mut b, w, h);
            b.help = true;
            let _ = screen(&mut b, w, h);
        }
        // Voir aussi : → sélectionne, Entrée ouvre, ^B revient.
        let mut l = app("fork");
        let _ = screen(&mut l, 140, 40);
        l.key(KeyEvent::from(KeyCode::Right));
        assert_eq!(l.link_sel, Some(0));
        let _ = screen(&mut l, 140, 40);
        let before = l.current().unwrap().0;
        l.key(KeyEvent::from(KeyCode::Enter));
        assert!(!l.zoom, "Entrée sur un renvoi ouvre la fiche, pas le mode lecture");
        assert_ne!(l.current().unwrap().0, before);
        l.key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::CONTROL));
        assert_eq!(l.current().unwrap().0, before);
        assert_eq!(l.query, "fork");
        // Avis de licence : affiché puis fermé par une touche.
        let mut m = app("");
        m.first_run = true;
        let s = screen(&mut m, 120, 40);
        assert!(s.contains("CC BY-NC"));
        // Filtre notions puis effacement.
        let mut c = app("");
        c.key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));
        assert_eq!(c.filter, 1);
        assert!(c.key(KeyEvent::from(KeyCode::Esc)) == false);
    }

    #[test]
    fn curseur_colle_a_la_saisie() {
        let mut a = app("array");
        let mut t = Terminal::new(TestBackend::new(120, 30)).unwrap();
        t.draw(|f| draw(f, &mut a)).unwrap();
        let pos = t.get_cursor_position().unwrap();
        let buf = t.backend().buffer().clone();
        // Le dernier caractère tapé est juste avant le curseur, la case du curseur est vide.
        assert_eq!(buf[(pos.x - 1, pos.y)].symbol(), "y");
        assert_eq!(buf[(pos.x, pos.y)].symbol(), " ");
        // Avec des caractères accentués (largeur 1 chacun).
        let mut a = app("créer");
        t.draw(|f| draw(f, &mut a)).unwrap();
        let pos = t.get_cursor_position().unwrap();
        assert_eq!(t.backend().buffer()[(pos.x - 1, pos.y)].symbol(), "r");
    }

    #[test]
    fn navigation_clavier_et_souris() {
        let mouse = |kind, column, row| MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE };
        // ^↓ : rubrique suivante.
        let mut a = app("fork");
        let _ = screen(&mut a, 140, 40);
        a.key(KeyEvent::new(KeyCode::Down, KeyModifiers::CONTROL));
        assert!(a.scroll > 0, "^↓ fait défiler jusqu'à la rubrique suivante");
        a.key(KeyEvent::new(KeyCode::Up, KeyModifiers::CONTROL));
        assert_eq!(a.scroll, 0);
        // Alt+n : choix direct du filtre.
        a.key(KeyEvent::new(KeyCode::Char('7'), KeyModifiers::ALT));
        assert_eq!(FILTERS[a.filter].1, "notions");
        assert!(a.hits.iter().all(|h| a.index.docs[h.doc].kind().is_notion()));
        // Clic sur un renvoi « Voir aussi » : ouvre la fiche ; clic droit : retour ; Alt+→ : suivant.
        let mut l = app("fork");
        let _ = screen(&mut l, 140, 40);
        l.key(KeyEvent::from(KeyCode::End)); // tout en bas : « Voir aussi » visible
        let _ = screen(&mut l, 140, 40);
        let (line, c0, _, _) = l.cache.as_ref().unwrap().3.link_spans[0];
        let row = l.detail_area.y + 1 + (line - l.scroll) as u16;
        let col = l.detail_area.x + 2 + c0 as u16 + 1;
        let before = l.current().unwrap().0;
        l.mouse(mouse(MouseEventKind::Down(MouseButton::Left), col, row));
        let after = l.current().unwrap().0;
        assert_ne!(after, before, "le clic sur un renvoi ouvre la fiche");
        l.mouse(mouse(MouseEventKind::Down(MouseButton::Right), 10, 10));
        assert_eq!(l.current().unwrap().0, before);
        l.key(KeyEvent::new(KeyCode::Right, KeyModifiers::ALT));
        assert_eq!(l.current().unwrap().0, after);
        // Double-clic sur un résultat : mode lecture.
        let mut d = app("pthread");
        let _ = screen(&mut d, 140, 40);
        let (x, y) = (d.list_area.x + 3, d.list_area.y + 2);
        d.mouse(mouse(MouseEventKind::Down(MouseButton::Left), x, y));
        assert_eq!(d.sel, 1);
        d.mouse(mouse(MouseEventKind::Down(MouseButton::Left), x, y));
        assert!(d.zoom);
        // Clic sur un raccourci de la barre du bas (^F filtre).
        let mut f = app("");
        let _ = screen(&mut f, 200, 40);
        let &(x0, _, _) = f.footer.iter().find(|(_, _, k)| k.code == KeyCode::Char('f')).unwrap();
        f.mouse(mouse(MouseEventKind::Down(MouseButton::Left), x0, f.footer_y));
        assert_eq!(f.filter, 1);
    }
}
