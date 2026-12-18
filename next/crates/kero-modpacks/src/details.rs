//! Ficha completa de un modpack: su descripción larga y su galería.
//!
//! Modrinth la escribe en Markdown (a menudo con HTML dentro) y CurseForge en HTML. La interfaz no
//! dibuja HTML crudo, así que aquí se pasa todo a bloques de texto plano (títulos, párrafos y
//! puntos de lista). Se quitan imágenes, enlaces (queda su texto), scripts y estilos.
//!
//! La galería solo trae imágenes de los servidores de cada sitio (`cdn.modrinth.com` y
//! `media.forgecdn.net`), que son los únicos que la ventana deja cargar.

use kero_addons::Api;
use kero_minecraft::McError;
use serde::Serialize;
use serde_json::Value;

use crate::{cf_data, enc, parse, st, Source, CF, MR};

/// Como mucho se devuelven estos bloques y este texto (descripciones enormes o mal formadas).
const MAX_BLOCKS: usize = 300;
const MAX_CHARS: usize = 40_000;
const MAX_IMAGES: usize = 24;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockKind {
    /// Título.
    H,
    /// Párrafo.
    P,
    /// Punto de una lista.
    Li,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TextBlock {
    pub kind: BlockKind,
    pub text: String,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PackDetails {
    pub blocks: Vec<TextBlock>,
    pub gallery: Vec<GalleryImage>,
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
            Ok(PackDetails {
                blocks: to_blocks(&st(&p, "body")),
                gallery,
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
            Ok(PackDetails {
                blocks: to_blocks(&html),
                gallery,
            })
        }
    }
}

/// Solo imágenes `https` de los servidores de imágenes de Modrinth y CurseForge.
pub fn image_ok(url: &str) -> bool {
    ["https://cdn.modrinth.com/", "https://media.forgecdn.net/"]
        .iter()
        .any(|p| url.starts_with(p))
        && !url.contains(['"', '\'', '\\', ' ', '<', '>'])
}

// --- Markdown/HTML a texto ----------------------------------------------------------------------

/// Pasa Markdown o HTML (o una mezcla) a bloques de texto plano.
pub fn to_blocks(src: &str) -> Vec<TextBlock> {
    let text = decode_entities(&strip_html(src));
    let mut blocks: Vec<TextBlock> = Vec::new();
    let mut para = String::new();
    let mut chars = 0usize;
    let mut push = |blocks: &mut Vec<TextBlock>, kind: BlockKind, t: &str| {
        let t = inline(t);
        if t.is_empty() || blocks.len() >= MAX_BLOCKS || chars >= MAX_CHARS {
            return;
        }
        chars += t.chars().count();
        blocks.push(TextBlock { kind, text: t });
    };
    let mut in_code = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        if line.is_empty() || is_rule(line) {
            push(&mut blocks, BlockKind::P, &std::mem::take(&mut para));
            continue;
        }
        if let Some(h) = heading(line) {
            push(&mut blocks, BlockKind::P, &std::mem::take(&mut para));
            push(&mut blocks, BlockKind::H, h);
            continue;
        }
        if let Some(li) = list_item(line) {
            push(&mut blocks, BlockKind::P, &std::mem::take(&mut para));
            push(&mut blocks, BlockKind::Li, li);
            continue;
        }
        let line = line.trim_start_matches('>').trim();
        let line = table_row(line);
        if !para.is_empty() {
            para.push(' ');
        }
        para.push_str(&line);
    }
    push(&mut blocks, BlockKind::P, &para);
    blocks
}

fn is_rule(line: &str) -> bool {
    let l: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    // `---`, `***`, `___` y la línea de separación de una tabla (`|---|:--:|`).
    (l.len() >= 3
        && l.chars().all(|c| "-*_".contains(c))
        && l.chars().all(|c| c == l.chars().next().unwrap()))
        || (l.contains('-') && l.chars().all(|c| "|-:".contains(c)))
}

fn heading(line: &str) -> Option<&str> {
    let n = line.chars().take_while(|&c| c == '#').count();
    if (1..=6).contains(&n) && line[n..].starts_with(' ') {
        Some(line[n..].trim().trim_end_matches('#').trim())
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

/// Quita el formato de Markdown dentro de una línea: imágenes, enlaces (queda el texto), negritas,
/// tachados y código.
fn inline(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let b: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        // `![alt](url)`: fuera entera.
        if c == '!' && b.get(i + 1) == Some(&'[') {
            if let Some((_, end)) = link_end(&b, i + 1) {
                i = end;
                continue;
            }
        }
        // `[texto](url)` o `[texto][ref]`: queda el texto.
        if c == '[' {
            if let Some((close, end)) = link_end(&b, i) {
                let label: String = b[i + 1..close].iter().collect();
                out.push_str(&inline(&label));
                i = end;
                continue;
            }
        }
        if (c == '*' || c == '_' || c == '~') && b.get(i + 1) == Some(&c) {
            i += 2;
            continue;
        }
        if c == '`' {
            i += 1;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn find(b: &[char], from: usize, c: char) -> Option<usize> {
    b.get(from..)?
        .iter()
        .position(|&x| x == c)
        .map(|p| p + from)
}

/// `]` que cierra el texto y fin (exclusivo) de `[...](...)` o `[...][...]` que empieza en
/// `start` (el `[`).
fn link_end(b: &[char], start: usize) -> Option<(usize, usize)> {
    // El texto puede llevar otra imagen dentro: `[![badge](img)](url)`.
    let mut depth = 0;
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
    let end = match b.get(close + 1) {
        Some('(') => ')',
        Some('[') => ']',
        _ => return None,
    };
    find(b, close + 2, end).map(|e| (close, e + 1))
}

/// Quita las etiquetas HTML y deja saltos de línea donde había bloques.
fn strip_html(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let lower = src.to_ascii_lowercase();
    let mut i = 0;
    let bytes = src.as_bytes();
    while i < src.len() {
        if bytes[i] != b'<' {
            let next = src[i..].find('<').map_or(src.len(), |p| p + i);
            out.push_str(&src[i..next]);
            i = next;
            continue;
        }
        // Comentarios.
        if lower[i..].starts_with("<!--") {
            i = lower[i..].find("-->").map_or(src.len(), |p| i + p + 3);
            continue;
        }
        let Some(tag) = tag_at(&lower, i) else {
            // Un `<` que no abre una etiqueta («a < b»).
            out.push('<');
            i += 1;
            continue;
        };
        let end = lower[i..].find('>').map_or(src.len(), |p| i + p + 1);
        let closing = lower[i + 1..].starts_with('/');
        // Scripts, estilos y similares: fuera con su contenido.
        if !closing
            && [
                "script", "style", "iframe", "noscript", "svg", "video", "audio",
            ]
            .contains(&tag.as_str())
        {
            let close = format!("</{tag}");
            i = lower[end..]
                .find(&close)
                .map(|p| end + p)
                .and_then(|p| lower[p..].find('>').map(|q| p + q + 1))
                .unwrap_or(src.len());
            continue;
        }
        match tag.as_str() {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                out.push_str(if closing { "\n\n" } else { "\n\n# " })
            }
            "li" => {
                if !closing {
                    out.push_str("\n- ");
                }
            }
            "p" | "div" | "table" | "ul" | "ol" | "blockquote" | "center" | "section" | "pre" => {
                out.push_str("\n\n")
            }
            "br" | "tr" | "hr" => out.push('\n'),
            "td" | "th" => out.push(' '),
            _ => {}
        }
        i = end;
    }
    out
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
        let semi = rest[..rest.len().min(12)].find(';');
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

    fn kinds(b: &[TextBlock]) -> Vec<(&str, &str)> {
        b.iter()
            .map(|t| {
                (
                    match t.kind {
                        BlockKind::H => "h",
                        BlockKind::P => "p",
                        BlockKind::Li => "li",
                    },
                    t.text.as_str(),
                )
            })
            .collect()
    }

    #[test]
    fn markdown_with_badges_links_and_lists() {
        let md = "[![Discord](https://img.shields.io/x.svg)](https://discord.gg/x)\n\n# Mi pack\n\nUn **modpack** de\n[aventura](https://x.y) con `120` mods.\n\n---\n\n## Incluye\n- Sodium\n* Iris\n1. Create\n\n![captura](https://cdn.modrinth.com/a.png)\n\n| Mod | Versión |\n|---|:-:|\n| JEI | 15 |\n\n```\ncódigo\n```\nFin &amp; adiós";
        assert_eq!(
            kinds(&to_blocks(md)),
            vec![
                ("h", "Mi pack"),
                ("p", "Un modpack de aventura con 120 mods."),
                ("h", "Incluye"),
                ("li", "Sodium"),
                ("li", "Iris"),
                ("li", "Create"),
                ("p", "Mod · Versión"),
                ("p", "JEI · 15"),
                ("p", "Fin & adiós"),
            ]
        );
    }

    #[test]
    fn html_from_curseforge() {
        let html = "<p><img src=\"https://media.forgecdn.net/x.png\" /></p><h2>Qué es</h2><p>Un pack <strong>difícil</strong> &mdash; 3 &lt; 4.<br>Segunda línea</p><ul><li>Uno</li><li><a href=\"https://x\">Dos</a></li></ul><script>alert(1)</script><style>p{}</style><!-- nota --><p>a < b</p>";
        assert_eq!(
            kinds(&to_blocks(html)),
            vec![
                ("h", "Qué es"),
                ("p", "Un pack difícil — 3 < 4. Segunda línea"),
                ("li", "Uno"),
                ("li", "Dos"),
                ("p", "a < b"),
            ]
        );
    }

    #[test]
    fn huge_or_broken_input_is_bounded() {
        let big = "- x\n".repeat(10_000);
        assert_eq!(to_blocks(&big).len(), MAX_BLOCKS);
        assert!(to_blocks("<p <<< &#xFFFFFFFF; &#0; [a](")
            .iter()
            .all(|b| !b.text.contains('\0')));
        assert!(to_blocks("").is_empty());
    }

    #[test]
    fn only_images_from_the_two_cdns() {
        assert!(image_ok("https://cdn.modrinth.com/data/x/images/a.png"));
        assert!(image_ok("https://media.forgecdn.net/attachments/1/2/a.png"));
        assert!(!image_ok("http://cdn.modrinth.com/a.png"));
        assert!(!image_ok("https://cdn.modrinth.com.evil.example/a.png"));
        assert!(!image_ok("https://i.imgur.com/a.png"));
        assert!(!image_ok("https://cdn.modrinth.com/a\".png"));
    }
}
