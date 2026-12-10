# Full verification gate (AGENTS.md §4). Run from anywhere; exits non-zero on the first failure.
# Set $env:SCRY_MODEL_TESTS = "1" to also run the gated model tests (needs weights in models/).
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
    Invoke-Step cargo @("clippy", "--all-targets", "--all-features", "--", "-D", "warnings")
    Invoke-Step cargo @("test", "--all-targets")
    if ($env:SCRY_MODEL_TESTS -eq "1") {
        Invoke-Step cargo @("test", "--release", "--", "--ignored")
    }
    if (Test-Path "tools/tests") {
        Invoke-Step (Join-Path $RepoRoot "scripts/uv.ps1") @("run", "pytest", "tools/tests")
    }
    Write-Host "`n==> gate passed"
}
finally {
    Pop-Location
}
