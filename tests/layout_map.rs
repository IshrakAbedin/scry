//! T4.3: mapping backend detections to domain layout regions (SPEC §2.2; D-24). Pure logic,
//! tested on synthetic detector output: no model needed.

use proptest::prelude::*;
use scry::document::{BBox, RegionClass};
use scry::error::Error;
use scry::layout::{DEFAULT_LAYOUT_THRESHOLD, LayoutRegion, RawRegion, to_layout_regions};

fn raw(label: &str, score: f32, bbox: [f32; 4]) -> RawRegion {
    RawRegion {
        label: label.to_owned(),
        score,
        bbox,
    }
}

const PAGE: (u32, u32) = (1000, 1400);

#[test]
fn keeps_reading_order_and_numbers_from_one() {
    let regions = to_layout_regions(
        &[
            raw("doc_title", 0.95, [100.0, 50.0, 900.0, 120.0]),
            raw("text", 0.9, [100.0, 150.0, 900.0, 400.0]),
            raw("table", 0.85, [100.0, 450.0, 900.0, 900.0]),
        ],
        PAGE,
        DEFAULT_LAYOUT_THRESHOLD,
    )
    .unwrap();
    assert_eq!(
        regions,
        [
            LayoutRegion {
                order: 1,
                class: RegionClass::DocTitle,
                bbox: BBox::new(100.0, 50.0, 900.0, 120.0),
                score: f64::from(0.95f32)
            },
            LayoutRegion {
                order: 2,
                class: RegionClass::Text,
                bbox: BBox::new(100.0, 150.0, 900.0, 400.0),
                score: f64::from(0.9f32)
            },
            LayoutRegion {
                order: 3,
                class: RegionClass::Table,
                bbox: BBox::new(100.0, 450.0, 900.0, 900.0),
                score: f64::from(0.85f32)
            },
        ]
    );
}

#[test]
fn threshold_drops_low_scores_and_order_closes_the_gap() {
    let regions = to_layout_regions(
        &[
            raw("text", 0.5, [0.0, 0.0, 10.0, 10.0]),
            raw("text", 0.49, [0.0, 20.0, 10.0, 30.0]),
            raw("text", 0.7, [0.0, 40.0, 10.0, 50.0]),
        ],
        PAGE,
        0.5,
    )
    .unwrap();
    let kept: Vec<(u32, f64)> = regions.iter().map(|r| (r.order, r.bbox.y1())).collect();
    assert_eq!(
        kept,
        [(1, 0.0), (2, 40.0)],
        "0.5 is kept (inclusive), 0.49 is dropped"
    );
}

#[test]
fn default_threshold_matches_the_reference_config() {
    assert_eq!(DEFAULT_LAYOUT_THRESHOLD, 0.3);
}

#[test]
fn boxes_are_clipped_to_the_page_and_normalised() {
    let regions = to_layout_regions(
        &[
            raw("image", 0.9, [-20.0, -5.0, 1200.0, 300.0]),
            raw("text", 0.9, [500.0, 900.0, 100.0, 800.0]), // inverted corners
        ],
        PAGE,
        0.3,
    )
    .unwrap();
    assert_eq!(regions[0].bbox, BBox::new(0.0, 0.0, 1000.0, 300.0));
    assert_eq!(regions[1].bbox, BBox::new(100.0, 800.0, 500.0, 900.0));
}

#[test]
fn degenerate_and_off_page_boxes_are_dropped() {
    let regions = to_layout_regions(
        &[
            raw("text", 0.9, [10.0, 10.0, 10.0, 50.0]), // zero width
            raw("text", 0.9, [1100.0, 10.0, 1200.0, 50.0]), // entirely off the page
            raw("text", 0.9, [f32::NAN, 10.0, 20.0, 50.0]), // not a number
            raw("text", f32::NAN, [0.0, 0.0, 20.0, 50.0]), // no usable score
            raw("footer", 0.9, [10.0, 1300.0, 990.0, 1390.0]),
        ],
        PAGE,
        0.3,
    )
    .unwrap();
    assert_eq!(regions.len(), 1);
    assert_eq!(
        (regions[0].order, regions[0].class),
        (1, RegionClass::Footer)
    );
}

#[test]
fn unknown_label_is_a_model_mismatch_error() {
    let err =
        to_layout_regions(&[raw("hologram", 0.9, [0.0, 0.0, 5.0, 5.0])], PAGE, 0.3).unwrap_err();
    assert!(
        matches!(
            err,
            Error::Inference {
                stage: "layout",
                ..
            }
        ),
        "{err:?}"
    );
    assert!(err.to_string().contains("hologram"), "{err}");
}

#[test]
fn every_model_label_maps_to_its_class() {
    for class in RegionClass::ALL {
        let regions =
            to_layout_regions(&[raw(class.label(), 0.9, [0.0, 0.0, 5.0, 5.0])], PAGE, 0.3).unwrap();
        assert_eq!(regions[0].class, *class);
    }
}

proptest! {
    #[test]
    fn output_is_always_on_page_non_empty_and_numbered(
        boxes in prop::collection::vec(
            (0usize..RegionClass::ALL.len(), 0.0f32..=1.0, -500.0f32..1500.0, -500.0f32..1900.0, -500.0f32..1500.0, -500.0f32..1900.0),
            0..40,
        ),
        threshold in 0.0f32..=1.0,
    ) {
        let input: Vec<RawRegion> = boxes
            .iter()
            .map(|&(c, s, a, b, x, y)| raw(RegionClass::ALL[c].label(), s, [a, b, x, y]))
            .collect();
        let out = to_layout_regions(&input, PAGE, threshold).unwrap();
        prop_assert!(out.len() <= input.len());
        for (i, r) in out.iter().enumerate() {
            prop_assert_eq!(r.order as usize, i + 1);
            prop_assert!(r.score >= f64::from(threshold));
            prop_assert!(r.bbox.x1() >= 0.0 && r.bbox.y1() >= 0.0);
            prop_assert!(r.bbox.x2() <= f64::from(PAGE.0) && r.bbox.y2() <= f64::from(PAGE.1));
            prop_assert!(r.bbox.width() > 0.0 && r.bbox.height() > 0.0);
        }
    }
}
