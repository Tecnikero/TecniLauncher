//! Ficha completa de un modpack: su descripción larga y su galería, como en la página del sitio.
//!
//! Modrinth la escribe en Markdown (a menudo con HTML dentro) y CurseForge en HTML. La ventana no
//! dibuja HTML crudo, así que aquí se pasa todo a bloques (títulos, párrafos, listas, citas) con
//! trozos de texto con formato (negrita, cursiva, código), enlaces e imágenes. Los scripts, estilos
//! y marcos se quitan. Un enlace no va como dirección a la ventana: va por su número en `links`, y
//! solo Rust lo abre (en el navegador del sistema).
//!
//! La galería solo trae imágenes de los servidores de cada sitio (`cdn.modrinth.com` y
//! `media.forgecdn.net`). Las imágenes de la descripción pueden ser de cualquier servidor `https`,
//! como en la página del modpack.

use std::collections::HashMap;

use kero_addons::Api;
use kero_minecraft::McError;
use serde::Serialize;
use serde_json::Value;

use crate::{cf_data, enc, parse, st, Source, CF, MR};

/// Como mucho se devuelven estos bloques, este texto, estas imágenes y estos enlaces.
const MAX_BLOCKS: usize = 400;
const MAX_CHARS: usize = 60_000;
const MAX_IMAGES: usize = 24;
const MAX_INLINE_IMAGES: usize = 80;
const MAX_LINKS: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockKind {
    /// Título (`level` 1 a 6).
    H,
    /// Párrafo.
    P,
    /// Punto de una lista.
    Li,
    /// Cita.
    Quote,
}

/// Un trozo de texto con el mismo formato, o una imagen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Span {
    pub text: String,
    #[serde(skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub code: bool,
    /// Número del enlace en [`PackDetails::links`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<usize>,
    /// Imagen (`https`); `text` es su texto alternativo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub img: Option<String>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TextBlock {
    pub kind: BlockKind,
    /// Nivel del título (1 a 6). 0 en los demás bloques.
    pub level: u8,
    pub spans: Vec<Span>,
}

impl TextBlock {
    /// El texto sin formato (imágenes fuera).
    pub fn plain(&self) -> String {
        self.spans
            .iter()
            .filter(|s| s.img.is_none())
            .map(|s| s.text.as_str())
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryImage {
    /// Imagen grande.
    pub url: String,
    /// Miniatura (puede ser la misma).
    pub thumb: String,
    pub title: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PackDetails {
    pub blocks: Vec<TextBlock>,
    pub gallery: Vec<GalleryImage>,
    /// Enlaces de la descripción (`http`/`https`), por número.
    pub links: Vec<String>,
}

/// Descripción larga y galería de un modpack.
pub fn details(api: &dyn Api, src: Source, pack_id: &str) -> Result<PackDetails, McError> {
    match src {
        Source::Modrinth => {
            let p = parse(&api.get(&format!("{MR}/project/{}", enc(pack_id)))?)?;
            let mut items: Vec<&Value> = p
                .get("gallery")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .collect();
            // La destacada primero; luego el orden que puso el autor.
            items.sort_by_key(|g| {
                (
                    g.get("featured").and_then(Value::as_bool) != Some(true),
                    g.get("ordering").and_then(Value::as_i64).unwrap_or(0),
                )
            });
            let gallery = items
                .into_iter()
                .filter_map(|g| {
                    let url = st(g, "url");
                    image_ok(&url).then(|| GalleryImage {
                        thumb: url.clone(),
                        url,
                        title: st(g, "title"),
                    })
                })
                .take(MAX_IMAGES)
                .collect();
            let (blocks, links) = to_blocks(&st(&p, "body"), "https://modrinth.com");
            Ok(PackDetails {
                blocks,
                gallery,
                links,
            })
        }
        Source::Curseforge => {
            let html = cf_data(&api.get(&format!("{CF}/mods/{}/description", enc(pack_id)))?)?
                .as_str()
                .unwrap_or_default()
                .to_owned();
            let m = cf_data(&api.get(&format!("{CF}/mods/{}", enc(pack_id)))?)?;
            let gallery = m
                .get("screenshots")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|s| {
                    let url = st(s, "url");
                    let thumb = Some(st(s, "thumbnailUrl"))
                        .filter(|t| image_ok(t))
                        .unwrap_or_else(|| url.clone());
                    image_ok(&url).then(|| GalleryImage {
                        url,
                        thumb,
                        title: st(s, "title"),
                    })
                })
                .take(MAX_IMAGES)
                .collect();
            let (blocks, links) = to_blocks(&html, "https://www.curseforge.com");
            Ok(PackDetails {
                blocks,
                gallery,
                links,
            })
        }
    }
}

/// Galería: solo imágenes `https` de los servidores de imágenes de Modrinth y CurseForge.
pub fn image_ok(url: &str) -> bool {
    ["https://cdn.modrinth.com/", "https://media.forgecdn.net/"]
        .iter()
        .any(|p| url.starts_with(p))
        && clean_url(url)
}

/// Sin espacios, comillas, `<`, `>`, `\` ni caracteres de control.
fn clean_url(u: &str) -> bool {
    u.len() < 2048
        && !u
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "\"'<>\\`".contains(c))
}

/// Enlace que se puede abrir en el navegador: `http` o `https` y nada raro.
pub fn link_ok(u: &str) -> bool {
    (u.starts_with("https://") || u.starts_with("http://")) && u.len() > 8 && clean_url(u)
}

/// Completa una dirección relativa del sitio (`/mod/sodium`) y la comprueba.
fn absolute(u: &str, base: &str) -> Option<String> {
    let u = u.trim();
    let full = if u.starts_with("//") {
        format!("https:{u}")
    } else if u.starts_with('/') {
        format!("{base}{u}")
    } else {
        u.to_owned()
    };
    link_ok(&full).then_some(full)
}

// --- Markdown/HTML a bloques ---------------------------------------------------------------------

/// Pasa Markdown o HTML (o una mezcla) a bloques con formato. `base` completa las direcciones
/// relativas. Devuelve los bloques y la lista de enlaces.
pub fn to_blocks(src: &str, base: &str) -> (Vec<TextBlock>, Vec<String>) {
    let md = html_to_md(src);
    // Definiciones de enlaces por referencia: `[ref]: https://…`.
    let mut refs = HashMap::new();
    let mut lines = Vec::new();
    for line in md.lines() {
        if let Some((name, url)) = reference(line.trim()) {
            refs.insert(name.to_lowercase(), url.to_owned());
            continue;
        }
        lines.push(line);
    }
    let mut b = Builder {
        base,
        refs,
        blocks: Vec::new(),
        links: Vec::new(),
        chars: 0,
        images: 0,
    };
    let mut para = String::new();
    let mut quote = false;
    let mut in_code = false;
    let mut hard_break = false;
    for raw in lines {
        let line = raw.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            b.flush(&mut para, quote);
            in_code = !in_code;
            continue;
        }
        if in_code {
            // El código se muestra tal cual, una línea por párrafo.
            if !line.is_empty() {
                b.code_line(line);
            }
            continue;
        }
        if line.is_empty() || is_rule(line) {
            b.flush(&mut para, quote);
            continue;
        }
        if let Some((level, h)) = heading(line) {
            b.flush(&mut para, quote);
            b.block(BlockKind::H, level, h);
            continue;
        }
        if let Some(li) = list_item(line) {
            b.flush(&mut para, quote);
            b.block(BlockKind::Li, 0, li);
            continue;
        }
        let is_quote = line.starts_with('>');
        if is_quote != quote {
            b.flush(&mut para, quote);
            quote = is_quote;
        }
        let line = if is_quote {
            line.trim_start_matches('>').trim()
        } else {
            line
        };
        let line = table_row(line);
        if !para.is_empty() {
            // Dos espacios al final de la línea anterior (o `<br>`): salto de línea forzado.
            para.push(if hard_break { '\n' } else { ' ' });
        }
        para.push_str(&line);
        hard_break = raw.ends_with("  ");
    }
    b.flush(&mut para, quote);
    (b.blocks, b.links)
}

struct Builder<'a> {
    base: &'a str,
    refs: HashMap<String, String>,
    blocks: Vec<TextBlock>,
    links: Vec<String>,
    chars: usize,
    images: usize,
}

impl Builder<'_> {
    fn full(&self) -> bool {
        self.blocks.len() >= MAX_BLOCKS || self.chars >= MAX_CHARS
    }

    fn flush(&mut self, para: &mut String, quote: bool) {
        let text = std::mem::take(para);
        let kind = if quote { BlockKind::Quote } else { BlockKind::P };
        self.block(kind, 0, &text);
    }

    fn block(&mut self, kind: BlockKind, level: u8, text: &str) {
        if self.full() || text.trim().is_empty() {
            return;
        }
        let chars: Vec<char> = text.chars().collect();
        let mut st = Inline::default();
        self.inline(&chars, None, &mut st);
        let spans = tidy(st.spans);
        if spans.is_empty() {
            return;
        }
        self.chars += spans.iter().map(|s| s.text.chars().count()).sum::<usize>();
        self.blocks.push(TextBlock { kind, level, spans });
    }

    fn code_line(&mut self, line: &str) {
        if self.full() {
            return;
        }
        self.chars += line.chars().count();
        self.blocks.push(TextBlock {
            kind: BlockKind::P,
            level: 0,
            spans: vec![Span {
                text: line.to_owned(),
                code: true,
                ..Span::default()
            }],
        });
    }

    fn add_link(&mut self, url: &str) -> Option<usize> {
        let url = absolute(url, self.base)?;
        if let Some(i) = self.links.iter().position(|l| *l == url) {
            return Some(i);
        }
        if self.links.len() >= MAX_LINKS {
            return None;
        }
        self.links.push(url);
        Some(self.links.len() - 1)
    }

    /// Formato dentro de un bloque.
    fn inline(&mut self, b: &[char], link: Option<usize>, st: &mut Inline) {
        let mut i = 0;
        while i < b.len() {
            let c = b[i];
            let next = b.get(i + 1).copied();
            let prev = if i == 0 { None } else { Some(b[i - 1]) };
            match c {
                '\\' if next.is_some_and(|n| n.is_ascii_punctuation()) => {
                    st.text(next.unwrap_or(c), link);
                    i += 2;
                }
                '`' => match find(b, i + 1, '`') {
                    Some(end) => {
                        let code: String = b[i + 1..end].iter().collect();
                        st.code(&code, link);
                        i = end + 1;
                    }
                    None => {
                        st.text(c, link);
                        i += 1;
                    }
                },
                '!' if next == Some('[') => match link_parts(b, i + 1) {
                    Some((label, target, end)) => {
                        let alt: String = label.iter().collect();
                        let url = self.target(&target);
                        if let Some(url) = url.filter(|u| u.starts_with("https://")) {
                            if self.images < MAX_INLINE_IMAGES {
                                self.images += 1;
                                st.image(&alt, url, link);
                            }
                        }
                        i = end;
                    }
                    None => {
                        st.text(c, link);
                        i += 1;
                    }
                },
                '[' => match link_parts(b, i) {
                    Some((label, target, end)) => {
                        let to = self
                            .target(&target)
                            .and_then(|u| self.add_link(&u))
                            .or(link);
                        self.inline(&label, to, st);
                        i = end;
                    }
                    None => {
                        st.text(c, link);
                        i += 1;
                    }
                },
                '<' if b[i + 1..].starts_with(&['h', 't', 't', 'p']) => {
                    // `<https://…>`.
                    match find(b, i + 1, '>') {
                        Some(end) => {
                            let url: String = b[i + 1..end].iter().collect();
                            let to = self.add_link(&url).or(link);
                            for ch in url.chars() {
                                st.text(ch, to);
                            }
                            i = end + 1;
                        }
                        None => {
                            st.text(c, link);
                            i += 1;
                        }
                    }
                }
                '*' | '_' if next == Some(c) => {
                    st.bold = !st.bold;
                    i += 2;
                }
                '~' if next == Some('~') => i += 2,
                '*' | '_' => {
                    let word = |x: Option<char>| x.is_some_and(|x| x.is_alphanumeric());
                    let opens = !st.italic && next.is_some_and(|n| !n.is_whitespace());
                    let closes = st.italic && prev.is_some_and(|p| !p.is_whitespace());
                    // `snake_case` no es cursiva.
                    let inside_word = c == '_' && word(prev) && word(next);
                    if (opens || closes) && !inside_word {
                        st.italic = !st.italic;
                    } else {
                        st.text(c, link);
                    }
                    i += 1;
                }
                _ => {
                    st.text(c, link);
                    i += 1;
                }
            }
        }
    }

    /// Dirección de `(url "título")` o de `[ref]`.
    fn target(&self, t: &Target) -> Option<String> {
        let raw = match t {
            Target::Url(u) => u.clone(),
            Target::Ref(r) => self.refs.get(&r.to_lowercase())?.clone(),
        };
        let url = raw
            .trim()
            .trim_start_matches('<')
            .split(char::is_whitespace)
            .next()
            .unwrap_or_default()
            .trim_end_matches('>')
            .to_owned();
        absolute(&url, self.base)
    }
}

#[derive(Default)]
struct Inline {
    spans: Vec<Span>,
    bold: bool,
    italic: bool,
}

impl Inline {
    fn same_style(&self, s: &Span, link: Option<usize>) -> bool {
        s.img.is_none()
            && !s.code
            && s.bold == self.bold
            && s.italic == self.italic
            && s.link == link
    }

    fn text(&mut self, c: char, link: Option<usize>) {
        let c = if c.is_whitespace() && c != '\n' { ' ' } else { c };
        let same = self.spans.last().is_some_and(|s| self.same_style(s, link));
        if !same {
            self.spans.push(Span {
                bold: self.bold,
                italic: self.italic,
                link,
                ..Span::default()
            });
        }
        if let Some(s) = self.spans.last_mut() {
            s.text.push(c);
        }
    }

    fn code(&mut self, code: &str, link: Option<usize>) {
        self.spans.push(Span {
            text: code.to_owned(),
            bold: self.bold,
            italic: self.italic,
            code: true,
            link,
            img: None,
        });
    }

    fn image(&mut self, alt: &str, url: String, link: Option<usize>) {
        self.spans.push(Span {
            text: alt.trim().to_owned(),
            link,
            img: Some(url),
            ..Span::default()
        });
    }
}

/// Junta espacios repetidos, quita los de los extremos y los trozos vacíos.
fn tidy(spans: Vec<Span>) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let mut last_space = true;
    for mut s in spans {
        if s.img.is_some() {
            out.push(s);
            last_space = false;
            continue;
        }
        let mut t = String::with_capacity(s.text.len());
        for c in s.text.chars() {
            if c == '\n' {
                // Salto de línea forzado: se queda.
                while t.ends_with(' ') {
                    t.pop();
                }
                t.push('\n');
                last_space = true;
            } else if c == ' ' {
                if !last_space {
                    t.push(' ');
                }
                last_space = true;
            } else {
                t.push(c);
                last_space = false;
            }
        }
        s.text = t;
        if !s.text.is_empty() {
            out.push(s);
        }
    }
    // Espacios y saltos al final del bloque.
    while let Some(last) = out.last_mut() {
        if last.img.is_some() {
            break;
        }
        let trimmed = last.text.trim_end().len();
        last.text.truncate(trimmed);
        if last.text.is_empty() {
            out.pop();
        } else {
            break;
        }
    }
    if let Some(first) = out.first_mut() {
        if first.img.is_none() {
            first.text = first.text.trim_start().to_owned();
        }
    }
    out.retain(|s| s.img.is_some() || !s.text.is_empty());
    out
}

enum Target {
    Url(String),
    Ref(String),
}

fn find(b: &[char], from: usize, c: char) -> Option<usize> {
    b.get(from..)?.iter().position(|&x| x == c).map(|p| p + from)
}

/// `[texto](destino)` o `[texto][ref]` que empieza en `start` (el `[`): texto, destino y fin
/// (exclusivo).
fn link_parts(b: &[char], start: usize) -> Option<(Vec<char>, Target, usize)> {
    // El texto puede llevar otra imagen dentro: `[![badge](img)](url)`.
    let mut depth = 0i32;
    let mut close = None;
    for (j, &c) in b.iter().enumerate().skip(start) {
        match c {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(j);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close?;
    let label = b[start + 1..close].to_vec();
    match b.get(close + 1) {
        Some('(') => {
            // Paréntesis dentro de la dirección (Wikipedia…).
            let mut depth = 0i32;
            for (j, &c) in b.iter().enumerate().skip(close + 1) {
                match c {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            let url: String = b[close + 2..j].iter().collect();
                            return Some((label, Target::Url(url), j + 1));
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        Some('[') => {
            let end = find(b, close + 2, ']')?;
            let r: String = b[close + 2..end].iter().collect();
            let r = if r.is_empty() {
                label.iter().collect()
            } else {
                r
            };
            Some((label, Target::Ref(r), end + 1))
        }
        _ => None,
    }
}

/// `[ref]: https://…` (definición de un enlace por referencia).
fn reference(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix('[')?;
    let (name, rest) = rest.split_once("]:")?;
    let url = rest.split_whitespace().next()?;
    (!name.is_empty()
        && !name.starts_with('^')
        && (url.starts_with("http") || url.starts_with('/')))
    .then_some((name, url))
}

fn is_rule(line: &str) -> bool {
    let l: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    let first = l.chars().next().unwrap_or(' ');
    // `---`, `***`, `___` y la línea de separación de una tabla (`|---|:--:|`).
    (l.len() >= 3 && "-*_".contains(first) && l.chars().all(|c| c == first))
        || (l.contains('-') && l.chars().all(|c| "|-:".contains(c)))
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let n = line.chars().take_while(|&c| c == '#').count();
    if (1..=6).contains(&n) && line[n..].starts_with(' ') {
        Some((n as u8, line[n..].trim().trim_end_matches('#').trim()))
    } else {
        None
    }
}

fn list_item(line: &str) -> Option<&str> {
    for p in ["- ", "* ", "+ ", "• "] {
        if let Some(rest) = line.strip_prefix(p) {
            return Some(rest.trim_start_matches("[ ] ").trim_start_matches("[x] "));
        }
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if (1..=3).contains(&digits) {
        let rest = &line[digits..];
        if let Some(r) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some(r);
        }
    }
    None
}

/// `| a | b |` → `a · b`.
fn table_row(line: &str) -> String {
    if line.starts_with('|') && line.ends_with('|') && line.len() > 1 {
        line.trim_matches('|')
            .split('|')
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    } else {
        line.to_owned()
    }
}

// --- HTML a Markdown ----------------------------------------------------------------------------

/// Pasa el HTML a Markdown (lo que entiende el resto): bloques a saltos de línea, `<b>` a `**`,
/// `<a href>` a `[…](…)`, `<img>` a `![…](…)`. Quita scripts, estilos y comentarios.
fn html_to_md(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let lower = src.to_ascii_lowercase();
    let bytes = src.as_bytes();
    let mut hrefs: Vec<Option<String>> = Vec::new();
    let mut i = 0;
    while i < src.len() {
        if bytes[i] != b'<' {
            let next = src[i..].find('<').map_or(src.len(), |p| p + i);
            out.push_str(&decode_entities(&src[i..next]));
            i = next;
            continue;
        }
        if lower[i..].starts_with("<!--") {
            i = lower[i..].find("-->").map_or(src.len(), |p| i + p + 3);
            continue;
        }
        let Some(tag) = tag_at(&lower, i) else {
            // Un `<` que no abre una etiqueta («a < b», `<https://…>`).
            out.push('<');
            i += 1;
            continue;
        };
        let end = lower[i..].find('>').map_or(src.len(), |p| i + p + 1);
        let closing = lower[i + 1..].starts_with('/');
        let attrs = &src[i..end];
        const DROP: [&str; 10] = [
            "script", "style", "iframe", "noscript", "svg", "video", "audio", "object", "template",
            "head",
        ];
        if !closing && DROP.contains(&tag.as_str()) {
            let close = format!("</{tag}");
            i = lower[end..]
                .find(&close)
                .map(|p| end + p)
                .and_then(|p| lower[p..].find('>').map(|q| p + q + 1))
                .unwrap_or(src.len());
            continue;
        }
        match (tag.as_str(), closing) {
            ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", false) => {
                let n = (tag.as_bytes()[1] - b'0') as usize;
                out.push_str("\n\n");
                out.push_str(&"#".repeat(n));
                out.push(' ');
            }
            ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", true) => out.push_str("\n\n"),
            ("li", false) => out.push_str("\n- "),
            (
                "p" | "div" | "table" | "ul" | "ol" | "center" | "section" | "article" | "pre"
                | "details" | "summary",
                _,
            ) => out.push_str("\n\n"),
            ("blockquote", false) => out.push_str("\n\n> "),
            ("blockquote", true) => out.push_str("\n\n"),
            ("br", _) => out.push_str("  \n"),
            ("tr", _) => out.push('\n'),
            ("hr", _) => out.push_str("\n\n---\n\n"),
            ("td" | "th", false) => out.push_str(" | "),
            ("strong" | "b", _) => out.push_str("**"),
            ("em" | "i", _) => out.push('*'),
            ("code" | "kbd", _) => out.push('`'),
            ("a", false) => {
                let href = attr(attrs, "href");
                if href.is_some() {
                    out.push('[');
                }
                hrefs.push(href);
            }
            ("a", true) => {
                if let Some(Some(h)) = hrefs.pop() {
                    out.push_str("](");
                    out.push_str(&h.replace(['(', ')', ' '], ""));
                    out.push(')');
                }
            }
            ("img", _) => {
                if let Some(src) = attr(attrs, "src") {
                    let alt = attr(attrs, "alt")
                        .unwrap_or_default()
                        .replace(['[', ']'], "");
                    out.push_str(&format!("![{alt}]({})", src.replace(['(', ')', ' '], "")));
                }
            }
            _ => {}
        }
        i = end;
    }
    out
}

/// Valor de un atributo (`href="…"`, `src='…'` o sin comillas), con entidades resueltas.
fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(p) = lower[from..].find(name) {
        let at = from + p;
        from = at + name.len();
        let before = lower[..at].chars().last();
        if !before.is_some_and(char::is_whitespace) {
            continue;
        }
        let rest = tag[from..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else {
            continue;
        };
        let rest = rest.trim_start();
        let value = match rest.chars().next() {
            Some(q @ ('"' | '\'')) => rest[1..].split(q).next().unwrap_or_default(),
            _ => rest
                .split(|c: char| c.is_whitespace() || c == '>')
                .next()
                .unwrap_or_default(),
        };
        let v = decode_entities(value).trim().to_owned();
        return (!v.is_empty()).then_some(v);
    }
    None
}

/// Nombre de la etiqueta que empieza en `i` (`<p ...>`, `</p>`), en minúsculas.
fn tag_at(lower: &str, i: usize) -> Option<String> {
    let rest = &lower[i + 1..];
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect();
    let after = rest[name.len()..].chars().next();
    (!name.is_empty()
        && name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && matches!(after, Some('>' | ' ' | '/' | '\n' | '\t' | '\r')))
    .then_some(name)
}

fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        rest = &rest[p..];
        let window = rest.char_indices().nth(12).map_or(rest.len(), |(i, _)| i);
        let semi = rest[..window].find(';');
        let decoded = semi.and_then(|e| {
            let name = &rest[1..e];
            let c = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" | "#39" => Some('\''),
                "nbsp" => Some(' '),
                "ndash" => Some('–'),
                "mdash" => Some('—'),
                "hellip" => Some('…'),
                "rsquo" | "lsquo" => Some('\''),
                "rdquo" | "ldquo" => Some('"'),
                "copy" => Some('©'),
                _ => name
                    .strip_prefix("#x")
                    .or_else(|| name.strip_prefix("#X"))
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32)
                    .filter(|c| !c.is_control() || *c == '\n'),
            };
            c.map(|c| (c, e + 1))
        });
        match decoded {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const MR_BASE: &str = "https://modrinth.com";

    fn plain(src: &str) -> Vec<(&'static str, String)> {
        to_blocks(src, MR_BASE)
            .0
            .iter()
            .map(|t| {
                (
                    match t.kind {
                        BlockKind::H => "h",
                        BlockKind::P => "p",
                        BlockKind::Li => "li",
                        BlockKind::Quote => "q",
                    },
                    t.plain(),
                )
            })
            .collect()
    }

    #[test]
    fn markdown_like_the_modrinth_page() {
        let md = "[![How to install](https://cdn.modrinth.com/how.svg)](https://fo.example/install) [![Discord](https://img.shields.io/discord.svg)](https://discord.gg/x)\n\nA simple Minecraft modpack.\n\n![FO review](https://i.imgur.com/review.png)\n\n*By using this modpack, [you agree](https://fo.example/terms).*\n\n## Performance\nFabulously Optimized is **faster**, thanks to [modern mods][mods] like\nSodium and `Lithium`.\n\n[mods]: https://modrinth.com/mods\n\n- Uno\n1. Dos\n\n> Cita\n\n| Mod | Versión |\n|---|:-:|\n| JEI | 15 |\n\n```\ncódigo\n```\nmy_mod_name y 5 * 3 = 15";
        let (blocks, links) = to_blocks(md, MR_BASE);
        assert_eq!(
            links,
            [
                "https://fo.example/install",
                "https://discord.gg/x",
                "https://fo.example/terms",
                "https://modrinth.com/mods"
            ]
        );
        // Botones de arriba: dos imágenes con su enlace.
        let badges = &blocks[0].spans;
        assert_eq!(badges.len(), 3, "{badges:?}");
        assert_eq!(
            badges[0].img.as_deref(),
            Some("https://cdn.modrinth.com/how.svg")
        );
        assert_eq!(badges[0].link, Some(0));
        assert_eq!(badges[2].link, Some(1));
        // La imagen grande.
        assert_eq!(
            blocks[2].spans[0].img.as_deref(),
            Some("https://i.imgur.com/review.png")
        );
        // Cursiva con enlace dentro.
        let terms = &blocks[3].spans;
        assert!(terms.iter().all(|s| s.italic), "{terms:?}");
        assert_eq!(
            terms.iter().find(|s| s.link == Some(2)).unwrap().text,
            "you agree"
        );
        assert_eq!((blocks[4].kind, blocks[4].level), (BlockKind::H, 2));
        let perf = &blocks[5].spans;
        assert!(perf.iter().any(|s| s.bold && s.text == "faster"));
        assert!(perf
            .iter()
            .any(|s| s.link == Some(3) && s.text == "modern mods"));
        assert!(perf.iter().any(|s| s.code && s.text == "Lithium"));
        assert_eq!(
            plain(md)[6..],
            [
                ("li", "Uno".to_owned()),
                ("li", "Dos".to_owned()),
                ("q", "Cita".to_owned()),
                ("p", "Mod · Versión".to_owned()),
                ("p", "JEI · 15".to_owned()),
                ("p", "código".to_owned()),
                ("p", "my_mod_name y 5 * 3 = 15".to_owned()),
            ]
        );
    }

    #[test]
    fn html_from_curseforge() {
        let html = "<p><a href=\"https://www.curseforge.com/linkout?x=1\"><img src=\"https://media.forgecdn.net/x.png\" alt=\"Logo\" width=\"300\" /></a></p><h2>Qué es</h2><p>Un pack <strong>difícil</strong> &mdash; 3 &lt; 4.<br>Segunda línea</p><ul><li>Uno</li><li><a href='/minecraft/mc-mods/jei'>Dos</a></li></ul><script>alert(1)</script><style>p{}</style><!-- nota --><p>a < b</p><p><a href=\"javascript:alert(1)\">malo</a> <img src=\"http://inseguro.example/a.png\"></p>";
        let (blocks, links) = to_blocks(html, "https://www.curseforge.com");
        assert_eq!(
            blocks[0].spans[0].img.as_deref(),
            Some("https://media.forgecdn.net/x.png")
        );
        assert_eq!(blocks[0].spans[0].text, "Logo");
        assert_eq!(
            links,
            [
                "https://www.curseforge.com/linkout?x=1",
                "https://www.curseforge.com/minecraft/mc-mods/jei"
            ]
        );
        let texts: Vec<_> = blocks.iter().map(TextBlock::plain).collect();
        assert_eq!(
            texts[1..],
            [
                "Qué es",
                "Un pack difícil — 3 < 4.\nSegunda línea",
                "Uno",
                "Dos",
                "a < b",
                "malo"
            ]
        );
        assert!(blocks[2]
            .spans
            .iter()
            .any(|s| s.bold && s.text == "difícil"));
        // `javascript:` no es un enlace y la imagen `http` no se carga.
        assert!(blocks
            .last()
            .unwrap()
            .spans
            .iter()
            .all(|s| s.link.is_none() && s.img.is_none()));
    }

    #[test]
    fn huge_or_broken_input_is_bounded() {
        let big = "- x\n".repeat(10_000);
        assert_eq!(to_blocks(&big, MR_BASE).0.len(), MAX_BLOCKS);
        let (b, _) = to_blocks("<p <<< &#xFFFFFFFF; &#0; [a]( **x _y `z &ééééééééééé;", MR_BASE);
        assert!(b.iter().all(|b| !b.plain().contains('\0')));
        assert!(to_blocks("", MR_BASE).0.is_empty());
        let many = (0..1000)
            .map(|i| format!("[a](https://x.example/{i}) "))
            .collect::<String>();
        assert!(to_blocks(&many, MR_BASE).1.len() <= MAX_LINKS);
    }

    #[test]
    fn only_clean_links_and_images() {
        assert!(image_ok("https://cdn.modrinth.com/data/x/images/a.png"));
        assert!(image_ok("https://media.forgecdn.net/attachments/1/2/a.png"));
        assert!(!image_ok("http://cdn.modrinth.com/a.png"));
        assert!(!image_ok("https://cdn.modrinth.com.evil.example/a.png"));
        assert!(!image_ok("https://i.imgur.com/a.png"));
        assert!(!image_ok("https://cdn.modrinth.com/a\".png"));
        assert!(link_ok("https://modrinth.com/mod/sodium"));
        assert!(!link_ok("javascript:alert(1)"));
        assert!(!link_ok("file:///etc/passwd"));
        assert!(!link_ok("https://x.example/a b"));
        assert_eq!(
            absolute("/mod/x", MR_BASE).as_deref(),
            Some("https://modrinth.com/mod/x")
        );
        assert_eq!(
            absolute("//cdn.example/a", MR_BASE).as_deref(),
            Some("https://cdn.example/a")
        );
    }
}
