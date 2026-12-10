//! T7.1: real accelerator probes, checked on real hardware. Gated: `SCRY_GPU_TESTS=1`
//! (AGENTS.md §3), and they need a GPU build (`--features cuda`, or macOS for Metal).
//!
//! `SCRY_GPU_TESTS=1 cargo test --release --features cuda --test gpu -- --ignored`

mod common;

use std::process::Command;

use scry::device::{Backend, GpuCandidate, Requested, gpu_usability, probe_system, select};

fn gpu_tests_enabled() -> bool {
    std::env::var("SCRY_GPU_TESTS").is_ok_and(|v| v == "1")
}

/// `(name, (major, minor))` for each GPU `nvidia-smi` lists, or `None` without it.
fn nvidia_smi() -> Option<Vec<(String, (u32, u32))>> {
    let out = Command::new("nvidia-smi")
        .args(["--query-gpu=name,compute_cap", "--format=csv,noheader"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    Some(
        text.lines()
            .filter_map(|line| {
                let (name, cap) = line.rsplit_once(',')?;
                let (major, minor) = cap.trim().split_once('.')?;
                Some((
                    name.trim().to_owned(),
                    (major.parse().ok()?, minor.parse().ok()?),
                ))
            })
            .collect(),
    )
}

#[test]
#[ignore = "needs a GPU build and hardware; set SCRY_GPU_TESTS=1"]
fn cuda_probe_matches_nvidia_smi() {
    if !gpu_tests_enabled() {
        return;
    }
    let Some(expected) = nvidia_smi() else {
        eprintln!("nvidia-smi not found; skipping");
        return;
    };
    if !cfg!(feature = "cuda-probe") {
        eprintln!("not a CUDA build (--features cuda or cuda-probe); skipping");
        return;
    }
    let probes = probe_system();
    assert_eq!(
        probes.compiled.contains(&Backend::Cuda),
        cfg!(feature = "cuda")
    );
    let found: Vec<(String, (u32, u32))> = probes
        .gpus
        .iter()
        .filter_map(|gpu| match gpu {
            GpuCandidate::Cuda {
                name,
                compute_capability,
                ..
            } => Some((name.clone(), *compute_capability)),
            GpuCandidate::Metal { .. } => None,
        })
        .collect();
    assert_eq!(found, expected, "probe {probes:?}");
}

/// A GPU that the probe says is usable really runs the layout model, with the same result as
/// the CPU (needs the models too).
#[test]
#[ignore = "needs a GPU build, hardware and models; set SCRY_GPU_TESTS=1"]
fn layout_runs_on_the_gpu_like_on_the_cpu() {
    if !gpu_tests_enabled() || !common::model_tests_enabled() {
        return;
    }
    let Some(device) = probe_system()
        .gpus
        .iter()
        .find_map(|g| gpu_usability(g).ok())
    else {
        eprintln!("no usable GPU; skipping");
        return;
    };
    use scry::layout::LayoutDetector;
    use scry::layout::oar::{OarLayoutDetector, PostProcessing};
    let page = image::open(common::fixture("layout-page.png"))
        .unwrap()
        .to_rgb8();
    let detect = |device| {
        OarLayoutDetector::load(&common::models_dir(), device, 0.3, PostProcessing::PaddleX)
            .unwrap()
            .detect(&page)
            .unwrap()
    };
    let (gpu, cpu) = (detect(device), detect(scry::device::Device::Cpu));
    assert_eq!(gpu.len(), cpu.len());
    for (g, c) in gpu.iter().zip(&cpu) {
        assert_eq!(g.label, c.label);
        for (a, b) in g.bbox.iter().zip(&c.bbox) {
            assert!((a - b).abs() <= 2.0, "{g:?} vs {c:?}");
        }
    }
}

#[test]
#[ignore = "needs a GPU build and hardware; set SCRY_GPU_TESTS=1"]
fn auto_uses_a_usable_gpu_and_explains_otherwise() {
    if !gpu_tests_enabled() {
        return;
    }
    let probes = probe_system();
    let plan = select(Requested::Auto, &probes).unwrap();
    match probes.gpus.iter().find_map(|g| gpu_usability(g).ok()) {
        Some(device) => {
            assert_eq!((plan.layout, plan.recognize), (device, device));
            assert!(plan.cpu_reason.is_none());
        }
        None => {
            let reason = plan.cpu_reason.expect("auto explains the CPU fallback");
            eprintln!("CPU fallback: {reason}");
            assert!(select(Requested::Gpu, &probes).is_err());
        }
    }
}
