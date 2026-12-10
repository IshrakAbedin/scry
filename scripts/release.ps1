# Build and package a scry release for this machine (T8.1; DECISIONS.md D-42).
# Mirrors scripts/release.sh.
#
#   scripts/release.ps1 [-Cuda] [-SkipSmoke]
#
# Builds with the `dist` profile (LTO, stripped) and assembles
#   dist/scry[-cuda]-<version>-<target>/
#     scry[.exe]  bundled PDFium library  LICENSE  LICENSES/  models/README.md  README.md
# plus a .zip of it. Then copies the package to a fresh temporary folder (with spaces and
# non-ASCII characters in its path) and checks that the copy runs: `--version`, `doctor`
# (exit 4 without models, PDFium found) and a text-layer PDF.
#
# -Cuda builds the separate CUDA binary (D-40). It needs the CUDA toolkit, an nvcc-supported
# host compiler, and CUDA_COMPUTE_CAP (default 80). The smoke test then also needs the
# NVIDIA driver and CUDA runtime on this machine.
param(
    [switch]$Cuda,
    [switch]$SkipSmoke
)
$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Push-Location $RepoRoot
try {
    function Invoke-Native {
        param([string]$Exe, [string[]]$NativeArgs)
        & $Exe @NativeArgs
        if ($LASTEXITCODE -ne 0) { throw "$Exe $($NativeArgs -join ' ') exited $LASTEXITCODE" }
    }

    $version = (Select-String -Path Cargo.toml -Pattern '^version = "(.*)"$' | Select-Object -First 1).Matches[0].Groups[1].Value
    $target = ((rustc -vV) | Where-Object { $_ -like "host: *" }).Substring(6)
    $name = "scry"
    $features = @()
    if ($Cuda) {
        $name = "scry-cuda"
        $features = @("--features", "cuda")
        if (-not $env:CUDA_COMPUTE_CAP) { $env:CUDA_COMPUTE_CAP = "80" }
    }
    $exe = if ($target -like "*windows*") { "scry.exe" } else { "scry" }
    $pkg = Join-Path "dist" "$name-$version-$target"

    Write-Host "==> cargo build --profile dist $($features -join ' ')"
    Invoke-Native cargo (@("build", "--locked", "--profile", "dist") + $features)

    Write-Host "==> assembling $pkg"
    if (Test-Path $pkg) { Remove-Item -Recurse -Force $pkg }
    New-Item -ItemType Directory -Force (Join-Path $pkg "LICENSES") | Out-Null
    New-Item -ItemType Directory -Force (Join-Path $pkg "models") | Out-Null
    Copy-Item (Join-Path "target/dist" $exe) $pkg
    $lib = @("pdfium.dll", "libpdfium.so", "libpdfium.dylib") |
        Where-Object { Test-Path (Join-Path "target/dist" $_) } | Select-Object -Last 1
    if (-not $lib) { throw "no PDFium library in target/dist (see build.rs)" }
    Copy-Item (Join-Path "target/dist" $lib) $pkg
    $cached = Get-ChildItem -Recurse -File -Filter $lib ".cache/native/pdfium" | Select-Object -First 1
    Copy-Item (Join-Path $cached.DirectoryName "LICENSE") (Join-Path $pkg "LICENSES/PDFium-LICENSE")
    Invoke-Native (Join-Path $RepoRoot "scripts/uv.ps1") (@("run", "python", "tools/third_party.py",
        (Join-Path $pkg "LICENSES/THIRD-PARTY-CRATES.md"), "--filter-platform", $target) + $features)
    Copy-Item packaging/MODELS-NOTICE.md (Join-Path $pkg "LICENSES/MODELS.md")
    Copy-Item models/README.md (Join-Path $pkg "models/README.md")
    Copy-Item LICENSE (Join-Path $pkg "LICENSE")
    if (Test-Path README.md) { Copy-Item README.md (Join-Path $pkg "README.md") }
    $zip = "$pkg.zip"
    if (Test-Path $zip) { Remove-Item -Force $zip }
    Compress-Archive -Path $pkg -DestinationPath $zip
    Write-Host "    $zip"

    if (-not $SkipSmoke) {
        Write-Host "==> smoke test of the packaged binary"
        $tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("scry-smoke-" + [guid]::NewGuid())
        $home_ = Join-Path $tmp "scry tëst"
        $noModels = Join-Path $home_ "no models"
        try {
            New-Item -ItemType Directory -Force $noModels | Out-Null
            Copy-Item -Recurse $pkg (Join-Path $home_ "pkg")
            $pdf = Join-Path $home_ "ünï cödé.pdf"
            Copy-Item tests/fixtures/text-3page.pdf $pdf
            $bin = Join-Path $home_ "pkg/$exe"

            $out = & $bin --version
            if ($LASTEXITCODE -ne 0 -or "$out" -notlike "*scry $version*") { throw "--version failed: $out" }

            $env:SCRY_MODELS_DIR = $noModels
            $doctor = (& $bin doctor) -join "`n"
            if ($LASTEXITCODE -ne 4) { throw "doctor exited $LASTEXITCODE, expected 4 (models missing)" }
            if ($doctor -notmatch "ok\s+PDFium") { throw "doctor did not find the bundled PDFium:`n$doctor" }
            $text = (& $bin $pdf --progress plain) -join "`n"
            if ($LASTEXITCODE -ne 0 -or -not $text) { throw "no output for the text-layer PDF" }
            Write-Host "    --version, doctor and a text-layer PDF work from $home_\pkg"
        }
        finally {
            Remove-Item Env:SCRY_MODELS_DIR -ErrorAction SilentlyContinue
            if (Test-Path $tmp) { Remove-Item -Recurse -Force $tmp }
        }
    }
    Write-Host "==> release package done"
}
finally {
    Pop-Location
}
