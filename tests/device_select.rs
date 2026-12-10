//! T2.5: device selection is a pure function of (requested device, probe results).

use scry::cli::DeviceArg;
use scry::device::{
    Backend, Device, GpuCandidate, Probes, Requested, StagePlan, requested_device, select,
};
use scry::error::{Error, ExitStatus};

fn ampere(ordinal: usize) -> GpuCandidate {
    GpuCandidate::Cuda {
        ordinal,
        name: "NVIDIA GeForce RTX 3060".into(),
        compute_capability: (8, 6),
        init: Ok(()),
    }
}

fn pascal() -> GpuCandidate {
    GpuCandidate::Cuda {
        ordinal: 0,
        name: "NVIDIA GeForce GTX 1060".into(),
        compute_capability: (6, 1),
        init: Ok(()),
    }
}

fn broken_cuda() -> GpuCandidate {
    GpuCandidate::Cuda {
        ordinal: 0,
        name: "NVIDIA RTX A4000".into(),
        compute_capability: (8, 6),
        init: Err("CUDA driver version is insufficient".into()),
    }
}

fn apple() -> GpuCandidate {
    GpuCandidate::Metal {
        name: "Apple M3".into(),
        init: Ok(()),
    }
}

fn probes(backends: &[Backend], gpus: Vec<GpuCandidate>) -> Probes {
    Probes {
        compiled: backends.to_vec(),
        gpus,
    }
}

fn on(device: Device) -> StagePlan {
    StagePlan {
        layout: device,
        recognize: device,
        cpu_reason: None,
    }
}

#[test]
fn flag_beats_env_beats_auto() {
    let table = [
        (None, None, Requested::Auto),
        (None, Some(""), Requested::Auto),
        (None, Some("gpu"), Requested::Gpu),
        (None, Some(" CPU "), Requested::Cpu),
        (Some(DeviceArg::Cpu), Some("gpu"), Requested::Cpu),
        (Some(DeviceArg::Gpu), None, Requested::Gpu),
        (Some(DeviceArg::Auto), Some("cpu"), Requested::Auto),
    ];
    for (flag, env, expected) in table {
        assert_eq!(
            requested_device(flag, env).unwrap(),
            expected,
            "{flag:?} {env:?}"
        );
    }
}

#[test]
fn invalid_env_value_is_a_usage_error() {
    let err = requested_device(None, Some("tpu")).unwrap_err();
    assert_eq!(err.exit_status(), ExitStatus::Usage);
    assert!(err.to_string().contains("SCRY_DEVICE"), "{err}");
    // An explicit flag makes the env var irrelevant, even when it is invalid.
    assert_eq!(
        requested_device(Some(DeviceArg::Cpu), Some("tpu")).unwrap(),
        Requested::Cpu
    );
}

#[test]
fn truth_table_for_usable_gpus() {
    let cuda = probes(&[Backend::Cuda], vec![ampere(0)]);
    let metal = probes(&[Backend::Metal], vec![apple()]);
    let table = [
        (Requested::Auto, &cuda, on(Device::Cuda { ordinal: 0 })),
        (Requested::Gpu, &cuda, on(Device::Cuda { ordinal: 0 })),
        (Requested::Cpu, &cuda, on(Device::Cpu)),
        (Requested::Auto, &metal, on(Device::Metal)),
        (Requested::Gpu, &metal, on(Device::Metal)),
        (Requested::Cpu, &metal, on(Device::Cpu)),
    ];
    for (requested, probes, expected) in table {
        assert_eq!(
            select(requested, probes).unwrap(),
            expected,
            "{requested:?}"
        );
    }
}

#[test]
fn first_usable_gpu_wins() {
    let p = probes(&[Backend::Cuda], vec![pascal(), ampere(1)]);
    assert_eq!(
        select(Requested::Auto, &p).unwrap(),
        on(Device::Cuda { ordinal: 1 })
    );
}

#[test]
fn auto_falls_back_to_cpu_with_a_reason() {
    let table = [
        (probes(&[], vec![]), "no GPU support"),
        (probes(&[Backend::Cuda], vec![]), "no CUDA GPU found"),
        (probes(&[Backend::Metal], vec![]), "no Metal GPU found"),
        (
            probes(&[Backend::Cuda], vec![pascal()]),
            "compute capability 6.1",
        ),
        (
            probes(&[Backend::Cuda], vec![broken_cuda()]),
            "driver version is insufficient",
        ),
    ];
    for (p, needle) in table {
        let plan = select(Requested::Auto, &p).unwrap();
        assert_eq!((plan.layout, plan.recognize), (Device::Cpu, Device::Cpu));
        let reason = plan.cpu_reason.expect("auto on CPU explains why");
        assert!(reason.contains(needle), "expected {needle:?} in {reason:?}");
    }
}

#[test]
fn pre_ampere_reason_names_the_gpu_and_the_requirement() {
    let plan = select(Requested::Auto, &probes(&[Backend::Cuda], vec![pascal()])).unwrap();
    let reason = plan.cpu_reason.unwrap();
    assert!(
        reason.contains("GTX 1060") && reason.contains("8.0"),
        "{reason}"
    );
}

#[test]
fn gpu_request_without_usable_gpu_fails_with_exit_5() {
    for p in [
        probes(&[], vec![]),
        probes(&[Backend::Cuda], vec![pascal()]),
        probes(&[Backend::Cuda], vec![broken_cuda()]),
    ] {
        let err = select(Requested::Gpu, &p).unwrap_err();
        assert!(matches!(err, Error::GpuUnavailable { .. }), "{err}");
        assert_eq!(err.exit_status(), ExitStatus::GpuUnavailable);
    }
}

#[test]
fn cpu_request_never_needs_a_reason() {
    let plan = select(Requested::Cpu, &probes(&[], vec![])).unwrap();
    assert_eq!(plan, on(Device::Cpu));
}

// T7.1: the probe reports exactly the GPU backends compiled into this build (D-40).
#[test]
fn probe_reports_the_compiled_backends() {
    use scry::device::{Backend, probe_system};
    let probes = probe_system();
    assert_eq!(
        probes.compiled.contains(&Backend::Cuda),
        cfg!(feature = "cuda")
    );
    assert_eq!(
        probes.compiled.contains(&Backend::Metal),
        cfg!(target_os = "macos")
    );
}
