//! T5.4: the Markdown writer (SPEC §2.4; D-29).

use std::path::PathBuf;

use scry::document::{BBox, Content, Document, Page, Region, RegionClass, Source};
use scry::output::markdown::{html_table_to_markdown, render};

fn region(order: u32, class: RegionClass, content: Content) -> Region {
    Region {
        id: order,
        class,
        bbox: BBox::new(
            10.0,
            20.0 * f64::from(order),
            500.0,
            20.0 * f64::from(order) + 15.0,
        ),
        polygon: None,
        score: 0.9,
        order,
        source: Source::Ocr,
        content,
    }
}

fn text(s: &str) -> Content {
    Content::Text { text: s.to_owned() }
}

#[test]
fn simple_html_table_becomes_a_pipe_table() {
    let html =
        "<table><tr><td>Quarter</td><td>Pages</td></tr><tr><td>Q1</td><td>1|350</td></tr></table>";
    assert_eq!(
        html_table_to_markdown(html).unwrap(),
        "| Quarter | Pages |\n| --- | --- |\n| Q1 | 1\\|350 |"
    );
}

#[test]
fn header_cells_entities_and_ragged_rows_are_handled() {
    let html = "<table><thead><tr><th>A &amp; B</th><th>C</th></tr></thead><tbody><tr><td>x&lt;y</td></tr></tbody></table>";
    assert_eq!(
        html_table_to_markdown(html).unwrap(),
        "| A & B | C |\n| --- | --- |\n| x<y |  |"
    );
}

#[test]
fn merged_cells_or_odd_markup_keep_the_html() {
    assert_eq!(
        html_table_to_markdown("<table><tr><td colspan=\"2\">x</td></tr></table>"),
        None
    );
    assert_eq!(
        html_table_to_markdown("<table><tr><td rowspan=2>x</td></tr></table>"),
        None
    );
    assert_eq!(
        html_table_to_markdown("<table><tr><td><table></table></td></tr></table>"),
        None
    );
    assert_eq!(html_table_to_markdown("not a table"), None);
    assert_eq!(html_table_to_markdown("<table></table>"), None);
}

fn sample() -> Document {
    let page1 = Page {
        number: 1,
        width: 1700,
        height: 2200,
        regions: vec![
            region(1, RegionClass::Header, text("ACME Quarterly")),
            region(2, RegionClass::DocTitle, text("Annual Report")),
            region(3, RegionClass::ParagraphTitle, text("1. Results")),
            region(4, RegionClass::Text, text("Revenue grew.\nCosts fell.")),
            region(
                5,
                RegionClass::DisplayFormula,
                Content::Formula {
                    latex: "E = mc^2".into(),
                },
            ),
            region(
                6,
                RegionClass::InlineFormula,
                Content::Formula {
                    latex: "x_1".into(),
                },
            ),
            region(
                7,
                RegionClass::Table,
                Content::Table {
                    html:
                        "<table><tr><td>Q</td><td>N</td></tr><tr><td>Q1</td><td>3</td></tr></table>"
                            .into(),
                },
            ),
            region(
                8,
                RegionClass::Table,
                Content::Table {
                    html: "<table><tr><td colspan=\"2\">merged</td></tr></table>".into(),
                },
            ),
            region(9, RegionClass::Image, Content::Figure { path: None }),
            region(10, RegionClass::FigureTitle, text("Figure 1: Growth")),
            region(
                11,
                RegionClass::Chart,
                Content::Chart {
                    text: "Year | Value\n2024 | 3".into(),
                },
            ),
            region(
                12,
                RegionClass::Image,
                Content::Figure {
                    path: Some(PathBuf::from("report_figures").join("p1-r12.png")),
                },
            ),
            region(13, RegionClass::Footnote, text("¹ Unaudited.")),
            region(14, RegionClass::Number, text("1")),
            region(15, RegionClass::Footer, text("Confidential")),
        ],
    };
    let page2 = Page {
        number: 2,
        width: 1700,
        height: 2200,
        regions: vec![Region {
            source: Source::Native,
            score: 1.0,
            ..region(
                1,
                RegionClass::Text,
                text("Native text layer.\r\nSecond line.  \n"),
            )
        }],
    };
    let empty = Page {
        number: 3,
        width: 1700,
        height: 2200,
        regions: vec![],
    };
    Document {
        input: PathBuf::from("report.pdf"),
        pages: vec![page1, page2, empty],
    }
}

#[test]
fn document_snapshot() {
    insta::assert_snapshot!("markdown_document", render(&sample()));
}

#[test]
fn single_page_has_no_page_markers_and_one_trailing_newline() {
    let doc = Document {
        input: PathBuf::from("a.png"),
        pages: vec![Page {
            number: 1,
            width: 10,
            height: 10,
            regions: vec![region(1, RegionClass::Text, text(" hi "))],
        }],
    };
    assert_eq!(render(&doc), "hi\n");
}

// A figure folder is named after the input, so it can hold spaces and other characters a
// CommonMark link destination does not allow raw (D-48).
#[test]
fn figure_links_are_valid_markdown_destinations_for_any_input_name() {
    let link_for = |dir: &str| {
        let doc = Document {
            input: PathBuf::from("a.png"),
            pages: vec![Page {
                number: 1,
                width: 10,
                height: 10,
                regions: vec![region(
                    3,
                    RegionClass::Image,
                    Content::Figure {
                        path: Some(PathBuf::from(dir).join("p1-r3.png")),
                    },
                )],
            }],
        };
        render(&doc)
    };
    assert_eq!(
        link_for("field report_figures"),
        "![image](field%20report_figures/p1-r3.png)\n"
    );
    assert_eq!(
        link_for("a (draft) <v2> #1 100%_figures"),
        "![image](a%20%28draft%29%20%3Cv2%3E%20%231%20100%25_figures/p1-r3.png)\n"
    );
    // Non-ASCII stays readable: CommonMark allows it, and viewers resolve it.
    assert_eq!(
        link_for("café_figures"),
        "![image](café_figures/p1-r3.png)\n"
    );
}

#[test]
fn empty_document_is_empty() {
    let doc = Document {
        input: PathBuf::from("a.png"),
        pages: vec![],
    };
    assert_eq!(render(&doc), "");
}
