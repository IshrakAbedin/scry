//! Device selection (SPEC §3): which device each model stage runs on.
//!
//! `select` is a pure function of the requested device and the probe results, so every case
//! is unit-testable with fake probes. `probe_system` holds the real probes (D-40): the CUDA
//! driver API with the `cuda`/`cuda-probe` features, Candle's Metal device on macOS.

use crate::cli::DeviceArg;
use crate::error::Error;

/// Minimum CUDA compute capability: `oar-ocr-vl`'s CUDA kernels and flash-attention need
/// Ampere or newer (DECISIONS.md D-12).
pub const MIN_COMPUTE_CAPABILITY: (u32, u32) = (8, 0);

/// What the user asked for, after flag → `SCRY_DEVICE` → default resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requested {
    Auto,
    Gpu,
    Cpu,
}

/// A device a stage runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Cpu,
    Cuda { ordinal: usize },
    Metal,
}

/// GPU backends a build can contain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Cuda,
    Metal,
}

/// One GPU found by probing, with the outcome of initialising it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpuCandidate {
    Cuda {
        ordinal: usize,
        name: String,
        compute_capability: (u32, u32),
        init: Result<(), String>,
    },
    Metal {
        name: String,
        init: Result<(), String>,
    },
}

/// Everything selection needs to know about the machine and the build.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Probes {
    /// GPU backends compiled into this binary.
    pub compiled: Vec<Backend>,
    /// GPUs found, in preference order.
    pub gpus: Vec<GpuCandidate>,
}

/// The device of each model stage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagePlan {
    pub layout: Device,
    pub recognize: Device,
    /// Why `auto` chose the CPU, for a one-time note in the UI. `None` otherwise.
    pub cpu_reason: Option<String>,
}

/// Probe this machine and build (DECISIONS.md D-40).
pub fn probe_system() -> Probes {
    let mut compiled = Vec::new();
    if cfg!(feature = "cuda") {
        compiled.push(Backend::Cuda);
    }
    if cfg!(target_os = "macos") {
        compiled.push(Backend::Metal);
    }
    let mut gpus = cuda_gpus();
    gpus.extend(metal_gpus());
    Probes { compiled, gpus }
}

/// Every CUDA device the driver reports, with its name and compute capability. Devices that
/// meet `MIN_COMPUTE_CAPABILITY` are also initialised through Candle, so a broken CUDA
/// install shows up here rather than mid-run. No driver means no devices.
#[cfg(feature = "cuda-probe")]
fn cuda_gpus() -> Vec<GpuCandidate> {
    use cudarc::driver::{CudaContext, result};

    let count = match CudaContext::device_count() {
        Ok(n) => usize::try_from(n).unwrap_or(0),
        Err(_) => return Vec::new(),
    };
    (0..count)
        .map(|ordinal| {
            let fallback_name = || {
                i32::try_from(ordinal)
                    .ok()
                    .and_then(|i| result::device::get(i).ok())
                    .and_then(|dev| result::device::get_name(dev).ok())
                    .unwrap_or_else(|| format!("CUDA device {ordinal}"))
            };
            match CudaContext::new(ordinal) {
                Err(e) => GpuCandidate::Cuda {
                    ordinal,
                    name: fallback_name(),
                    compute_capability: (0, 0),
                    init: Err(e.to_string()),
                },
                Ok(ctx) => {
                    let name = ctx.name().unwrap_or_else(|_| fallback_name());
                    let compute_capability = ctx
                        .compute_capability()
                        .map(|(major, minor)| {
                            (
                                u32::try_from(major).unwrap_or(0),
                                u32::try_from(minor).unwrap_or(0),
                            )
                        })
                        .unwrap_or((0, 0));
                    // Only devices scry could use are initialised for real.
                    let init = if compute_capability >= MIN_COMPUTE_CAPABILITY {
                        init_cuda(ordinal)
                    } else {
                        Ok(())
                    };
                    GpuCandidate::Cuda {
                        ordinal,
                        name,
                        compute_capability,
                        init,
                    }
                }
            }
        })
        .collect()
}

#[cfg(not(feature = "cuda-probe"))]
fn cuda_gpus() -> Vec<GpuCandidate> {
    Vec::new()
}

#[cfg(feature = "cuda")]
fn init_cuda(ordinal: usize) -> Result<(), String> {
    candle_core::Device::new_cuda(ordinal)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(all(feature = "cuda-probe", not(feature = "cuda")))]
fn init_cuda(_ordinal: usize) -> Result<(), String> {
    Err("this build of scry has no CUDA kernels (build with --features cuda)".to_owned())
}

/// The system's default Metal device, if Candle can open it.
#[cfg(target_os = "macos")]
fn metal_gpus() -> Vec<GpuCandidate> {
    let init = candle_core::Device::new_metal(0)
        .map(|_| ())
        .map_err(|e| e.to_string());
    vec![GpuCandidate::Metal {
        name: "Apple GPU".to_owned(),
        init,
    }]
}

#[cfg(not(target_os = "macos"))]
fn metal_gpus() -> Vec<GpuCandidate> {
    Vec::new()
}

impl Device {
    /// The device string the model backend (`oar-ocr-vl`) understands.
    pub fn backend_name(self) -> String {
        match self {
            Device::Cpu => "cpu".to_owned(),
            Device::Cuda { ordinal } => format!("cuda:{ordinal}"),
            Device::Metal => "metal".to_owned(),
        }
    }
}

impl std::fmt::Display for Device {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Device::Cpu => f.write_str("CPU"),
            Device::Cuda { ordinal } => write!(f, "CUDA {ordinal}"),
            Device::Metal => f.write_str("Metal"),
        }
    }
}

/// Whether one probed GPU can be used, and if not, why.
pub fn gpu_usability(gpu: &GpuCandidate) -> Result<Device, String> {
    usable(gpu).ok_or_else(|| candidate_reason(gpu))
}

/// Resolve the requested device: the `--device` flag, else `SCRY_DEVICE`, else auto.
/// An empty env var counts as unset; an invalid one is a usage error (only when it is used).
pub fn requested_device(flag: Option<DeviceArg>, env: Option<&str>) -> Result<Requested, Error> {
    if let Some(flag) = flag {
        return Ok(match flag {
            DeviceArg::Auto => Requested::Auto,
            DeviceArg::Gpu => Requested::Gpu,
            DeviceArg::Cpu => Requested::Cpu,
        });
    }
    match env.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        None | Some("") | Some("auto") => Ok(Requested::Auto),
        Some("gpu") => Ok(Requested::Gpu),
        Some("cpu") => Ok(Requested::Cpu),
        Some(other) => Err(Error::Usage(format!(
            "SCRY_DEVICE=`{other}` is not one of auto, gpu, cpu"
        ))),
    }
}

/// Choose the device for each stage. Both stages run on Candle, so they share one device.
pub fn select(requested: Requested, probes: &Probes) -> Result<StagePlan, Error> {
    let both = |device| StagePlan {
        layout: device,
        recognize: device,
        cpu_reason: None,
    };
    if requested == Requested::Cpu {
        return Ok(both(Device::Cpu));
    }
    if let Some(device) = probes.gpus.iter().find_map(usable) {
        return Ok(both(device));
    }
    let reason = unavailable_reason(probes);
    match requested {
        Requested::Gpu => Err(Error::GpuUnavailable { reason }),
        _ => Ok(StagePlan {
            cpu_reason: Some(reason),
            ..both(Device::Cpu)
        }),
    }
}

fn usable(gpu: &GpuCandidate) -> Option<Device> {
    match gpu {
        GpuCandidate::Cuda {
            ordinal,
            compute_capability,
            init: Ok(()),
            ..
        } if *compute_capability >= MIN_COMPUTE_CAPABILITY => {
            Some(Device::Cuda { ordinal: *ordinal })
        }
        GpuCandidate::Metal { init: Ok(()), .. } => Some(Device::Metal),
        _ => None,
    }
}

fn unavailable_reason(probes: &Probes) -> String {
    if probes.gpus.is_empty() {
        if probes.compiled.is_empty() {
            return "this build of scry has no GPU support".to_owned();
        }
        return probes
            .compiled
            .iter()
            .map(|backend| match backend {
                Backend::Cuda => "no CUDA GPU found",
                Backend::Metal => "no Metal GPU found",
            })
            .collect::<Vec<_>>()
            .join("; ");
    }
    probes
        .gpus
        .iter()
        .map(candidate_reason)
        .collect::<Vec<_>>()
        .join("; ")
}

fn candidate_reason(gpu: &GpuCandidate) -> String {
    let (min_major, min_minor) = MIN_COMPUTE_CAPABILITY;
    match gpu {
        GpuCandidate::Cuda {
            name, init: Err(e), ..
        }
        | GpuCandidate::Metal { name, init: Err(e) } => format!("{name}: {e}"),
        GpuCandidate::Cuda {
            name,
            compute_capability: (major, minor),
            ..
        } => format!(
            "{name} has compute capability {major}.{minor}; scry needs \
                 {min_major}.{min_minor} or newer"
        ),
        GpuCandidate::Metal { name, .. } => format!("{name} is not usable"),
    }
}
