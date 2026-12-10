//! T2.4: `--pages` syntax `1-3,7,10-` (1-based, inclusive, open-ended ranges allowed).

use proptest::prelude::*;
use scry::ingest::pages::{PageRangeError, PageRanges};

fn parse(s: &str) -> Result<PageRanges, PageRangeError> {
    s.parse()
}

#[test]
fn parses_documented_example() {
    let ranges = parse("1-3,7,10-").unwrap();
    assert_eq!(ranges.resolve(12).unwrap(), vec![1, 2, 3, 7, 10, 11, 12]);
    assert_eq!(ranges.to_string(), "1-3,7,10-");
}

#[test]
fn accepts_whitespace_overlaps_and_any_order() {
    let ranges = parse(" 5 , 1 - 2 ,2-3, 5-").unwrap();
    assert_eq!(ranges.resolve(6).unwrap(), vec![1, 2, 3, 5, 6]);
}

#[test]
fn single_page_and_degenerate_range() {
    assert_eq!(parse("4").unwrap().resolve(9).unwrap(), vec![4]);
    assert_eq!(parse("4-4").unwrap().resolve(9).unwrap(), vec![4]);
}

#[test]
fn pages_beyond_the_end_are_ignored_but_an_empty_selection_is_an_error() {
    assert_eq!(parse("1-3").unwrap().resolve(2).unwrap(), vec![1, 2]);
    assert_eq!(parse("2,9").unwrap().resolve(2).unwrap(), vec![2]);
    assert_eq!(
        parse("5-").unwrap().resolve(3),
        Err(PageRangeError::NoPagesSelected {
            ranges: "5-".into(),
            page_count: 3
        })
    );
}

#[test]
fn rejects_malformed_input_with_specific_errors() {
    let cases = [
        ("", "empty"),
        ("  ", "empty"),
        ("1,,2", "empty item"),
        ("1,", "empty item"),
        ("0", "pages start at 1"),
        ("0-3", "pages start at 1"),
        ("3-1", "reversed"),
        ("-3", "start"),
        ("a", "not a page number"),
        ("1-b", "not a page number"),
        ("1-2-3", "not a page number"),
        ("99999999999", "not a page number"),
        ("1.5", "not a page number"),
    ];
    for (input, needle) in cases {
        let err = parse(input).expect_err(input).to_string();
        assert!(
            err.contains(needle),
            "{input:?}: expected {needle:?} in {err:?}"
        );
    }
}

#[test]
fn cli_reports_invalid_pages_as_usage_error() {
    let err = scry::cli::parse_from(["scry", "--pages", "3-1", "x.pdf"]).unwrap_err();
    assert_eq!(err.exit_code(), 2);
    assert!(err.to_string().contains("--pages"), "{err}");
}

/// A random valid spec: up to 6 items, each `a`, `a-b` or `a-`.
fn spec_strategy() -> impl Strategy<Value = String> {
    let item = (1u32..60, 0u32..10, 0u8..3).prop_map(|(a, len, kind)| match kind {
        0 => a.to_string(),
        1 => format!("{a}-{}", a + len),
        _ => format!("{a}-"),
    });
    prop::collection::vec(item, 1..6).prop_map(|items| items.join(","))
}

proptest! {
    #[test]
    fn display_round_trips(spec in spec_strategy()) {
        let ranges = parse(&spec).unwrap();
        prop_assert_eq!(parse(&ranges.to_string()).unwrap(), ranges);
    }

    #[test]
    fn resolve_is_sorted_unique_in_bounds_and_matches_contains(
        spec in spec_strategy(),
        count in 1u32..80,
    ) {
        let ranges = parse(&spec).unwrap();
        let expected: Vec<u32> = (1..=count).filter(|&p| ranges.contains(p)).collect();
        match ranges.resolve(count) {
            Ok(pages) => {
                prop_assert!(!pages.is_empty());
                prop_assert_eq!(pages, expected);
            }
            Err(PageRangeError::NoPagesSelected { .. }) => prop_assert!(expected.is_empty()),
            Err(other) => prop_assert!(false, "unexpected error {other}"),
        }
    }

    #[test]
    fn arbitrary_text_never_panics(s in ".{0,40}") {
        let _ = parse(&s);
    }
}
