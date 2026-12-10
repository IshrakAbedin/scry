# Full verification gate (AGENTS.md §4). Run from anywhere; exits non-zero on the first failure.
# Set $env:SCRY_MODEL_TESTS = "1" to also run the gated model tests (needs weights in models/).
# Set $env:SCRY_GPU_TESTS = "1" to also lint and run the GPU tests with SCRY_GPU_FEATURES
# (default `cuda` off macOS; needs the CUDA toolkit and a supported host compiler; D-40).
# Mirrors scripts/check.sh.
$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Push-Location $RepoRoot
try {
    function Invoke-Step {
        param([string]$Exe, [string[]]$StepArgs)
        Write-Host "`n==> $Exe $($StepArgs -join ' ')"
        & $Exe @StepArgs
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
    Invoke-Step cargo @("fmt", "--all", "--", "--check")
    # Default features (the CPU build; Metal on macOS). GPU features are a separate step (D-40).
    Invoke-Step cargo @("clippy", "--all-targets", "--", "-D", "warnings")
    Invoke-Step cargo @("test", "--all-targets")
    if ($env:SCRY_MODEL_TESTS -eq "1") {
        Invoke-Step cargo @("test", "--release", "--", "--ignored")
    }
    if ($env:SCRY_GPU_TESTS -eq "1") {
        $defaultGpu = if ($IsMacOS) { "" } else { "cuda" }
        $gpuFeatures = if ($null -ne $env:SCRY_GPU_FEATURES) { $env:SCRY_GPU_FEATURES } else { $defaultGpu }
        Invoke-Step cargo @("clippy", "--all-targets", "--features", $gpuFeatures, "--target-dir", "target/gpu", "--", "-D", "warnings")
        Invoke-Step cargo @("test", "--release", "--features", $gpuFeatures, "--target-dir", "target/gpu", "--test", "gpu", "--", "--ignored")
    }
    if (Test-Path "tools/tests") {
        Invoke-Step (Join-Path $RepoRoot "scripts/uv.ps1") @("run", "pytest", "tools/tests")
    }
    Write-Host "`n==> gate passed"
}
finally {
    Pop-Location
}
