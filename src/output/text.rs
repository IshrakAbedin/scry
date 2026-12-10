//! The plain-text writer (SPEC §2.4; DECISIONS.md D-31).

use crate::document::{Content, Document};
use crate::output::markdown::{html_table_rows, is_furniture, normalise_text};

/// Plain text in reading order. Blocks are separated by a blank line and pages by a form feed
/// on its own line. Page furniture and figures are left out; tables become tab-separated rows.
pub fn render(document: &Document) -> String {
    let pages: Vec<String> = document
        .pages
        .iter()
        .map(|page| {
            page.regions
                .iter()
                .filter(|r| !is_furniture(r.class))
                .filter_map(|r| block(&r.content))
                .collect::<Vec<_>>()
                .join("\n\n")
        })
        .collect();
    let mut out = pages.join("\n\u{c}\n");
    if !out.trim().is_empty() {
        out.push('\n');
    } else {
        out.clear();
    }
    out
}

fn block(content: &Content) -> Option<String> {
    let text = match content {
        Content::Text { text } | Content::Chart { text } => normalise_text(text),
        Content::Formula { latex } => normalise_text(latex),
        Content::Table { html } => table_text(html),
        Content::Figure { .. } => String::new(),
    };
    (!text.is_empty()).then_some(text)
}

fn table_text(html: &str) -> String {
    match html_table_rows(html) {
        Some(rows) => rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|cell| cell.replace('\n', " "))
                    .collect::<Vec<_>>()
                    .join("\t")
            })
            .collect::<Vec<_>>()
            .join("\n"),
        None => strip_tags(html),
    }
}

/// Fallback for tables the strict reader refuses: rows end at `</tr>`, cells at `</td>` or
/// `</th>`, and every other tag is dropped.
fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(lt) = rest.find('<') {
        out.push_str(&rest[..lt]);
        let Some(gt) = rest[lt..].find('>') else {
            break;
        };
        let tag = rest[lt + 1..lt + gt].to_ascii_lowercase();
        if tag == "/tr" {
            out.push('\n');
        } else if tag == "/td" || tag == "/th" {
            out.push('\t');
        }
        rest = &rest[lt + gt + 1..];
    }
    out.push_str(rest);
    normalise_text(
        &out.lines()
            .map(|l| l.trim_end_matches('\t'))
            .collect::<Vec<_>>()
            .join("\n"),
    )
}
