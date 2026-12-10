//! The Markdown writer (SPEC §2.4; DECISIONS.md D-29).

use crate::document::{Content, Document, Page, Region, RegionClass};

/// Render a document as Markdown: regions in reading order, page furniture left out.
pub fn render(document: &Document) -> String {
    let multi_page = document.pages.len() > 1;
    let mut blocks = Vec::new();
    for page in &document.pages {
        if multi_page {
            blocks.push(format!("<!-- page {} -->", page.number));
        }
        blocks.extend(page_blocks(page));
    }
    let mut out = blocks.join("\n\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// Page furniture: kept in JSON, left out of Markdown and text.
pub fn is_furniture(class: RegionClass) -> bool {
    matches!(
        class,
        RegionClass::Header
            | RegionClass::Footer
            | RegionClass::Number
            | RegionClass::HeaderImage
            | RegionClass::FooterImage
    )
}

fn page_blocks(page: &Page) -> Vec<String> {
    page.regions
        .iter()
        .filter(|r| !is_furniture(r.class))
        .filter_map(|r| region_block(page, r))
        .collect()
}

/// `\r\n` and `\r` to `\n`, trailing spaces per line removed, outer blank lines trimmed.
pub fn normalise_text(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

fn one_line(text: &str) -> String {
    normalise_text(text)
        .lines()
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Percent-encode the characters a CommonMark link destination cannot hold raw, or that
/// viewers would read as URL syntax (space, controls, `<>()[]`, `#`, `?`, `%`, …), so a
/// figure path from any input name links to its file (D-48). Non-ASCII stays as is.
fn link_escape(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for c in segment.chars() {
        if c.is_ascii_control() || " \"#%()<>?[\\]^`{|}".contains(c) {
            out.push_str(&format!("%{:02X}", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

fn non_empty(s: String) -> Option<String> {
    (!s.is_empty()).then_some(s)
}

fn region_block(page: &Page, region: &Region) -> Option<String> {
    match &region.content {
        Content::Text { text } => {
            let body = non_empty(normalise_text(text))?;
            Some(match region.class {
                RegionClass::DocTitle => format!("# {}", one_line(&body)),
                RegionClass::ParagraphTitle => format!("## {}", one_line(&body)),
                _ => body,
            })
        }
        Content::Formula { latex } => {
            let latex = non_empty(normalise_text(latex))?;
            Some(if region.class == RegionClass::InlineFormula {
                format!("${latex}$")
            } else {
                format!("$$\n{latex}\n$$")
            })
        }
        Content::Table { html } => {
            let html = non_empty(normalise_text(html))?;
            Some(html_table_to_markdown(&html).unwrap_or(html))
        }
        Content::Chart { text } => non_empty(normalise_text(text)),
        Content::Figure { path: Some(path) } => {
            let parts: Vec<_> = path
                .components()
                .map(|c| link_escape(&c.as_os_str().to_string_lossy()))
                .collect();
            Some(format!("![{}]({})", region.class.label(), parts.join("/")))
        }
        Content::Figure { path: None } => {
            let b = &region.bbox;
            Some(format!(
                "<!-- {}: page {}, region {}, bbox [{}, {}, {}, {}] -->",
                region.class.label(),
                page.number,
                region.id,
                b.x1(),
                b.y1(),
                b.x2(),
                b.y2()
            ))
        }
    }
}

/// Convert a simple HTML table (rows of `td`/`th`, optional `thead`/`tbody`/`tfoot`, `br`)
/// into a pipe table whose first row is the header. Returns `None` for anything else
/// (merged cells, nested tables, unknown tags, text outside cells), so the caller keeps HTML.
pub fn html_table_to_markdown(html: &str) -> Option<String> {
    let rows: Vec<Vec<String>> = html_table_rows(html)?
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|cell| cell.replace('\n', "<br>").replace('|', "\\|"))
                .collect()
        })
        .collect();
    let columns = rows.iter().map(Vec::len).max().filter(|&n| n > 0)?;
    let line = |cells: &[String]| {
        let mut padded: Vec<&str> = cells.iter().map(String::as_str).collect();
        padded.resize(columns, "");
        format!("| {} |", padded.join(" | "))
    };
    let mut lines = vec![line(&rows[0]), line(&vec!["---".to_owned(); columns])];
    lines.extend(rows[1..].iter().map(|r| line(r)));
    Some(lines.join("\n"))
}

/// The cells of a simple HTML table, row by row, as plain text (`br` becomes `\n`). `None`
/// for merged cells, nested tables, unknown tags or text outside cells.
pub fn html_table_rows(html: &str) -> Option<Vec<Vec<String>>> {
    let html = html.trim();
    if !html.starts_with("<table") {
        return None;
    }
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Option<Vec<String>> = None;
    let mut cell: Option<String> = None;
    let (mut opened, mut closed) = (false, false);
    let mut rest = html;
    while !rest.is_empty() {
        let lt = rest.find('<').unwrap_or(rest.len());
        let (text, after) = rest.split_at(lt);
        match cell.as_mut() {
            Some(c) => c.push_str(text),
            None if !text.trim().is_empty() => return None,
            None => {}
        }
        if after.is_empty() {
            break;
        }
        let gt = after.find('>')?;
        let tag = &after[1..gt];
        rest = &after[gt + 1..];
        if closed {
            return None; // anything after </table>
        }
        let closing = tag.starts_with('/');
        let tag = tag.trim_start_matches('/').trim_end_matches('/');
        let (name, attrs) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
        match (name.to_ascii_lowercase().as_str(), closing) {
            ("table", false) if !opened => opened = true,
            ("table", true) => closed = true,
            ("thead" | "tbody" | "tfoot", _) => {}
            ("tr", false) if row.is_none() => row = Some(Vec::new()),
            ("tr", true) => rows.push(row.take()?),
            ("td" | "th", false) if cell.is_none() && row.is_some() => {
                if attrs.to_ascii_lowercase().contains("span") {
                    return None;
                }
                cell = Some(String::new());
            }
            ("td" | "th", true) => {
                let text = cell.take()?;
                row.as_mut()?.push(cell_text(&text));
            }
            ("br", false) if cell.is_some() => cell.as_mut()?.push('\n'),
            _ => return None,
        }
    }
    (closed && !rows.is_empty() && row.is_none() && cell.is_none()).then_some(rows)
}

fn cell_text(raw: &str) -> String {
    let decoded = raw
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&");
    decoded
        .split('\n')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}
