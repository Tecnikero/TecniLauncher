//! Descripción completa y galería de un modpack, como en su web.
//!
//! Modrinth la da en Markdown y CurseForge en HTML. Las dos se pasan a HTML y de ahí a una lista
//! de bloques sencillos (títulos, párrafos, listas, imágenes, enlaces). La interfaz dibuja solo
//! esos bloques: nunca recibe HTML, así que no puede colarse un script, un iframe ni un estilo.
//!
//! - Los enlaces solo pueden ser `https://` y se abren en el navegador del sistema.
//! - Las imágenes, solo por `https://` (como en la web del modpack; la CSP de la app permite
//!   imágenes `https:`, nunca scripts). Una imagen dentro de un enlace conserva ese enlace.
//! - Hay límites de tamaño para que una descripción enorme no cuelgue la ventana.

use serde::Serialize;
use serde_json::Value;

use crate::{cf_data, enc, parse, st, Api, Source, CF, MR};
use kero_minecraft::McError;

const MAX_BLOCKS: usize = 400;
const MAX_TEXT: usize = 4000;
const MAX_GALLERY: usize = 40;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Inline {
    Text { text: String, bold: bool, italic: bool },
    Code { text: String },
    Link { text: String, url: String },
    Break,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Block {
    Heading { level: u8, inlines: Vec<Inline> },
    Paragraph { inlines: Vec<Inline> },
    Quote { inlines: Vec<Inline> },
    List { ordered: bool, items: Vec<Vec<Inline>> },
    Code { text: String },
    Image { url: String, alt: String, link: Option<String> },
    Rule,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryImage {
    pub url: String,
    pub thumb: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackDetails {
    pub body: Vec<Block>,
    pub gallery: Vec<GalleryImage>,
}

/// Enlace que se puede abrir: `https://` con un servidor y sin espacios ni caracteres de control.
pub fn link_ok(url: &str) -> bool {
    url.len() <= 2000
        && url
            .strip_prefix("https://")
            .and_then(|r| r.split(['/', '?', '#']).next())
            .is_some_and(|host| !host.is_empty() && !host.contains('@'))
        && !url.chars().any(|c| c.is_control() || c.is_whitespace() || c == '"' || c == '\\')
}

fn image_ok(url: &str) -> bool {
    link_ok(url)
}

/// Descripción completa y galería.
pub fn details(api: &dyn Api, src: Source, pack_id: &str) -> Result<PackDetails, McError> {
    match src {
        Source::Modrinth => {
            let p = parse(&api.get(&format!("{MR}/project/{}", enc(pack_id)))?)?;
            let gallery = p
                .get("gallery")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|g| {
                    // `url` viene reducida (miniatura); `raw_url` es la original.
                    let thumb = st(g, "url");
                    let url = Some(st(g, "raw_url")).filter(|u| image_ok(u)).unwrap_or_else(|| thumb.clone());
                    (image_ok(&url) && image_ok(&thumb)).then(|| GalleryImage { url, thumb, title: st(g, "title") })
                })
                .take(MAX_GALLERY)
                .collect();
            Ok(PackDetails { body: from_markdown(&st(&p, "body")), gallery })
        }
        Source::Curseforge => {
            let html = cf_data(&api.get(&format!("{CF}/mods/{}/description", enc(pack_id)))?)?;
            let m = cf_data(&api.get(&format!("{CF}/mods/{}", enc(pack_id)))?)?;
            let gallery = m
                .get("screenshots")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|g| {
                    let url = st(g, "url");
                    let thumb = Some(st(g, "thumbnailUrl")).filter(|u| image_ok(u)).unwrap_or_else(|| url.clone());
                    (image_ok(&url) && image_ok(&thumb)).then(|| GalleryImage { url, thumb, title: st(g, "title") })
                })
                .take(MAX_GALLERY)
                .collect();
            Ok(PackDetails { body: from_html(html.as_str().unwrap_or_default()), gallery })
        }
    }
}

/// Markdown (con HTML dentro, como lo usa Modrinth) a bloques.
pub fn from_markdown(md: &str) -> Vec<Block> {
    use pulldown_cmark::{html, Options, Parser};
    let mut out = String::new();
    html::push_html(&mut out, Parser::new_ext(md, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH));
    from_html(&out)
}

// --- HTML a bloques -----------------------------------------------------------------------------

enum Token<'a> {
    Text(String),
    Open(String, &'a str),
    Close(String),
}

fn decode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest[..rest.len().min(12)].find(';');
        let Some(end) = end else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..end];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
            }
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) if !c.is_control() || c == '\n' => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn tokens(html: &str) -> Vec<Token<'_>> {
    let mut out = Vec::new();
    let mut i = 0;
    let b = html.as_bytes();
    let mut skip: Option<String> = None;
    while i < b.len() {
        if b[i] == b'<' {
            if html[i..].starts_with("<!--") {
                i = html[i..].find("-->").map_or(b.len(), |e| i + e + 3);
                continue;
            }
            let Some(end) = html[i..].find('>').map(|e| i + e) else { break };
            let inner = &html[i + 1..end];
            i = end + 1;
            let (close, inner) = match inner.strip_prefix('/') {
                Some(r) => (true, r),
                None => (false, inner),
            };
            let name_end = inner.find(|c: char| c.is_whitespace() || c == '/').unwrap_or(inner.len());
            let name = inner[..name_end].to_ascii_lowercase();
            if name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric()) {
                continue;
            }
            if let Some(s) = &skip {
                if close && *s == name {
                    skip = None;
                }
                continue;
            }
            if !close && matches!(name.as_str(), "script" | "style" | "iframe" | "noscript" | "template" | "svg" | "object") {
                skip = Some(name);
                continue;
            }
            out.push(if close { Token::Close(name) } else { Token::Open(name, &inner[name_end..]) });
        } else {
            let end = html[i..].find('<').map_or(b.len(), |e| i + e);
            if skip.is_none() {
                out.push(Token::Text(decode(&html[i..end])));
            }
            i = end;
        }
    }
    out
}

fn attr(attrs: &str, key: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let mut from = 0;
    while let Some(p) = lower[from..].find(key).map(|p| from + p) {
        let before_ok = p == 0 || lower.as_bytes()[p - 1].is_ascii_whitespace();
        let after = lower[p + key.len()..].trim_start();
        if before_ok && after.starts_with('=') {
            let start = attrs.len() - after.len() + 1;
            let v = attrs[start..].trim_start();
            let val = match v.chars().next() {
                Some(q @ ('"' | '\'')) => v[1..].split(q).next().unwrap_or(""),
                _ => v.split(|c: char| c.is_whitespace() || c == '>').next().unwrap_or(""),
            };
            return Some(decode(val).trim().to_owned());
        }
        from = p + key.len();
    }
    None
}

#[derive(Default)]
struct Builder {
    blocks: Vec<Block>,
    inlines: Vec<Inline>,
    bold: u32,
    italic: u32,
    link: Option<(String, String)>,
    heading: Option<u8>,
    quote: u32,
    lists: Vec<(bool, Vec<Vec<Inline>>)>,
    pre: Option<String>,
    inline_code: Option<String>,
    text_len: usize,
}

impl Builder {
    fn full(&self) -> bool {
        self.blocks.len() >= MAX_BLOCKS
    }

    fn text(&mut self, t: &str) {
        if let Some(p) = &mut self.pre {
            p.push_str(t);
            return;
        }
        if let Some(c) = &mut self.inline_code {
            c.push_str(t);
            return;
        }
        // Como un navegador: los espacios y saltos seguidos cuentan como uno.
        let mut s = String::new();
        let mut space = false;
        for c in t.chars() {
            if c.is_whitespace() {
                space = true;
            } else {
                if space && (!s.is_empty() || !self.inlines.is_empty()) {
                    s.push(' ');
                }
                space = false;
                s.push(c);
            }
        }
        // Solo espacios entre dos elementos (por ejemplo entre dos enlaces): cuentan como uno.
        if space && (!s.is_empty() || (!self.inlines.is_empty() && !self.ends_with_space())) {
            s.push(' ');
        }
        if s.is_empty() || self.text_len > MAX_TEXT {
            return;
        }
        self.text_len += s.len();
        if let Some((text, _)) = &mut self.link {
            text.push_str(&s);
            return;
        }
        let (bold, italic) = (self.bold > 0, self.italic > 0);
        if let Some(Inline::Text { text, bold: b, italic: i }) = self.inlines.last_mut() {
            if *b == bold && *i == italic {
                text.push_str(&s);
                return;
            }
        }
        self.inlines.push(Inline::Text { text: s, bold, italic });
    }

    fn ends_with_space(&self) -> bool {
        match (&self.link, self.inlines.last()) {
            (Some((t, _)), _) => t.is_empty() || t.ends_with(' '),
            (None, Some(Inline::Text { text, .. })) => text.ends_with(' '),
            (None, Some(Inline::Break)) => true,
            _ => false,
        }
    }

    /// Cierra el párrafo (o el elemento de lista) en curso.
    fn flush(&mut self) {
        self.close_link();
        while matches!(self.inlines.last(), Some(Inline::Break)) {
            self.inlines.pop();
        }
        if let Some(Inline::Text { text, .. }) = self.inlines.last_mut() {
            let t = text.trim_end().len();
            text.truncate(t);
            if t == 0 {
                self.inlines.pop();
            }
        }
        self.text_len = 0;
        let inlines = std::mem::take(&mut self.inlines);
        if inlines.iter().all(|i| matches!(i, Inline::Text { text, .. } if text.trim().is_empty())) {
            return;
        }
        if let Some((_, items)) = self.lists.last_mut() {
            items.push(inlines);
            return;
        }
        if self.full() {
            return;
        }
        self.blocks.push(match (self.heading, self.quote > 0) {
            (Some(level), _) => Block::Heading { level, inlines },
            (None, true) => Block::Quote { inlines },
            _ => Block::Paragraph { inlines },
        });
    }

    fn close_link(&mut self) {
        if let Some((text, url)) = self.link.take() {
            let text = text.trim().to_owned();
            if text.is_empty() {
                return;
            }
            if link_ok(&url) {
                self.inlines.push(Inline::Link { text, url });
            } else if let Some(Inline::Text { text: prev, bold: false, italic: false }) = self.inlines.last_mut() {
                prev.push_str(&text);
            } else {
                self.inlines.push(Inline::Text { text, bold: false, italic: false });
            }
        }
    }

    fn push_block(&mut self, b: Block) {
        self.flush();
        if !self.full() {
            self.blocks.push(b);
        }
    }

    fn image(&mut self, url: Option<String>, alt: String) {
        let Some(url) = url.filter(|u| image_ok(u)) else { return };
        // Imagen dentro de un enlace (botones de Discord, vídeos…): la imagen lleva el enlace.
        // El enlace queda sin dirección: si además tiene texto, ese texto sale normal.
        let link = self.link.as_mut().map(|(_, href)| std::mem::take(href)).filter(|h| link_ok(h));
        let open = self.link.take();
        // Una imagen dentro de una lista se queda fuera de ella, justo después.
        let list = self.lists.pop();
        self.push_block(Block::Image { url, alt: alt.chars().take(200).collect(), link });
        if let Some(l) = list {
            self.lists.push(l);
        }
        self.link = open;
    }
}

/// HTML a bloques. Solo se entiende lo necesario para leer; todo lo demás se ignora.
pub fn from_html(html: &str) -> Vec<Block> {
    let mut b = Builder::default();
    for t in tokens(html) {
        if b.full() {
            break;
        }
        match t {
            Token::Text(s) => b.text(&s),
            Token::Open(name, attrs) => match name.as_str() {
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    b.flush();
                    b.heading = Some(name.as_bytes()[1] - b'0');
                }
                "p" | "div" | "center" | "section" | "article" | "tr" | "table" | "figure" | "details" | "summary" => b.flush(),
                "td" | "th" => b.text(" "),
                "br" => {
                    if b.pre.is_some() {
                        b.text("\n");
                    } else if !b.inlines.is_empty() {
                        b.close_link();
                        b.inlines.push(Inline::Break);
                    }
                }
                "strong" | "b" => b.bold += 1,
                "em" | "i" => b.italic += 1,
                "code" if b.pre.is_none() => b.inline_code = Some(String::new()),
                "pre" => {
                    b.flush();
                    b.pre = Some(String::new());
                }
                "a" => {
                    b.close_link();
                    b.link = Some((String::new(), attr(attrs, "href").unwrap_or_default()));
                }
                "img" => {
                    let alt = attr(attrs, "alt").unwrap_or_default();
                    b.image(attr(attrs, "src"), alt);
                }
                "ul" | "ol" => {
                    b.flush();
                    b.lists.push((name == "ol", Vec::new()));
                }
                "li" => b.flush(),
                "hr" => b.push_block(Block::Rule),
                "blockquote" => {
                    b.flush();
                    b.quote += 1;
                }
                _ => {}
            },
            Token::Close(name) => match name.as_str() {
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    b.flush();
                    b.heading = None;
                }
                "p" | "div" | "center" | "section" | "article" | "tr" | "table" | "figure" | "details" | "summary" | "li" => b.flush(),
                "strong" | "b" => b.bold = b.bold.saturating_sub(1),
                "em" | "i" => b.italic = b.italic.saturating_sub(1),
                "code" => {
                    if let Some(c) = b.inline_code.take() {
                        if !c.trim().is_empty() {
                            b.close_link();
                            b.inlines.push(Inline::Code { text: c.trim().chars().take(500).collect() });
                        }
                    }
                }
                "pre" => {
                    if let Some(p) = b.pre.take() {
                        let text: String = p.trim_matches('\n').chars().take(MAX_TEXT).collect();
                        if !text.trim().is_empty() {
                            b.push_block(Block::Code { text });
                        }
                    }
                }
                "a" => b.close_link(),
                "ul" | "ol" => {
                    b.flush();
                    if let Some((ordered, items)) = b.lists.pop() {
                        if !items.is_empty() {
                            // Una lista dentro de otra se aplana en la de fuera.
                            if let Some((_, outer)) = b.lists.last_mut() {
                                outer.extend(items);
                            } else if !b.full() {
                                b.blocks.push(Block::List { ordered, items });
                            }
                        }
                    }
                }
                "blockquote" => {
                    b.flush();
                    b.quote = b.quote.saturating_sub(1);
                }
                _ => {}
            },
        }
    }
    b.flush();
    while let Some((ordered, items)) = b.lists.pop() {
        if !items.is_empty() && !b.full() {
            b.blocks.push(Block::List { ordered, items });
        }
    }
    b.blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn txt(t: &str) -> Inline {
        Inline::Text { text: t.into(), bold: false, italic: false }
    }

    #[test]
    fn nada_peligroso_llega_a_la_interfaz() {
        let b = from_html(
            r#"<p onclick="x()">Hola <script>alert(1)</script><a href="javascript:alert(1)">mal</a>
            <a href="https://ok.com/a">bien</a></p><iframe src="https://evil"></iframe>
            <style>p{}</style><a href="https://discord.gg/x"><img src="https://i.ibb.co/x.png" alt="foto"></a>
            <img src="https://cdn.modrinth.com/a.png" onerror="x()"><img src="data:image/png;base64,AAA">"#,
        );
        assert_eq!(
            b,
            vec![
                Block::Paragraph {
                    inlines: vec![
                        txt("Hola mal "),
                        Inline::Link { text: "bien".into(), url: "https://ok.com/a".into() },
                    ]
                },
                Block::Image { url: "https://i.ibb.co/x.png".into(), alt: "foto".into(), link: Some("https://discord.gg/x".into()) },
                Block::Image { url: "https://cdn.modrinth.com/a.png".into(), alt: String::new(), link: None },
            ]
        );
        let json = serde_json::to_string(&b).unwrap();
        assert!(!json.contains("script") && !json.contains("javascript") && !json.contains("onerror"));
    }

    #[test]
    fn markdown_de_modrinth() {
        let b = from_markdown(
            "# Mi pack\n\nTexto **fuerte** y *suave* con `código`.\n\n- uno\n- [dos](https://modrinth.com)\n\n<center><img src=\"https://cdn.modrinth.com/b.png\"></center>\n\n---\n\n> cita\n\n```\nbloque\n```",
        );
        assert_eq!(b[0], Block::Heading { level: 1, inlines: vec![txt("Mi pack")] });
        assert_eq!(
            b[1],
            Block::Paragraph {
                inlines: vec![
                    txt("Texto "),
                    Inline::Text { text: "fuerte".into(), bold: true, italic: false },
                    txt(" y "),
                    Inline::Text { text: "suave".into(), bold: false, italic: true },
                    txt(" con "),
                    Inline::Code { text: "código".into() },
                    txt("."),
                ]
            }
        );
        assert_eq!(
            b[2],
            Block::List {
                ordered: false,
                items: vec![vec![txt("uno")], vec![Inline::Link { text: "dos".into(), url: "https://modrinth.com".into() }]]
            }
        );
        assert_eq!(b[3], Block::Image { url: "https://cdn.modrinth.com/b.png".into(), alt: String::new(), link: None });
        assert_eq!(b[4], Block::Rule);
        assert_eq!(b[5], Block::Quote { inlines: vec![txt("cita")] });
        assert_eq!(b[6], Block::Code { text: "bloque".into() });
    }

    #[test]
    fn entidades_y_limites() {
        assert_eq!(decode("a &amp; b &lt;3 &#233; &#x41; &bogus; &"), "a & b <3 é A &bogus; &");
        let big = "<p>x</p>".repeat(MAX_BLOCKS * 2);
        assert_eq!(from_html(&big).len(), MAX_BLOCKS);
        assert!(from_html("<p>sin cerrar <b>nada").len() == 1);
        assert!(link_ok("https://www.curseforge.com/minecraft"));
        assert!(!link_ok("https://user@evil.com"));
        assert!(!link_ok("http://x.com"));
        assert!(!image_ok("http://cdn.modrinth.com/a.png"));
        assert!(image_ok("https://media.forgecdn.net/attachments/1/2/a.png"));
    }
}
