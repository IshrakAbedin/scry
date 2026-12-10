//! T4.1: the `LayoutDetector` seam and its fake (SPEC §2.2, AGENTS.md §8).

use image::RgbImage;
use scry::error::Error;
use scry::layout::{FakeLayoutDetector, LayoutDetector, RawRegion};

fn raw(label: &str, score: f32, bbox: [f32; 4]) -> RawRegion {
    RawRegion {
        label: label.to_owned(),
        score,
        bbox,
    }
}

#[test]
fn fake_returns_its_regions_in_order_and_records_pages() {
    let regions = vec![
        raw("doc_title", 0.9, [10.0, 10.0, 200.0, 40.0]),
        raw("text", 0.8, [10.0, 50.0, 200.0, 90.0]),
    ];
    let fake = FakeLayoutDetector::new(regions.clone());
    let page = RgbImage::new(300, 400);
    assert_eq!(fake.detect(&page).unwrap(), regions);
    assert_eq!(fake.detect(&RgbImage::new(30, 40)).unwrap(), regions);
    assert_eq!(fake.seen_pages(), [(300, 400), (30, 40)]);
}

#[test]
fn fake_can_fail_like_a_real_backend() {
    let fake = FakeLayoutDetector::failing("out of memory");
    let err = fake.detect(&RgbImage::new(1, 1)).unwrap_err();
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
    assert!(err.to_string().contains("out of memory"), "{err}");
}

#[test]
fn detectors_are_usable_as_trait_objects_across_threads() {
    fn assert_send_sync<T: Send + Sync + ?Sized>() {}
    assert_send_sync::<dyn LayoutDetector>();
    let boxed: Box<dyn LayoutDetector> = Box::new(FakeLayoutDetector::new(vec![]));
    assert!(boxed.detect(&RgbImage::new(2, 2)).unwrap().is_empty());
}
