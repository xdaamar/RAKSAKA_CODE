param(
    [string]$Version = "1.0.0",
    [switch]$SkipTests
)

$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $RepoRoot

try {
    if (-not $SkipTests) {
        Write-Host "==> Running workspace tests..." -ForegroundColor Cyan
        cargo test --workspace
        if ($LASTEXITCODE -ne 0) {
            throw "cargo test --workspace failed with exit code $LASTEXITCODE"
        }
    }

    Write-Host "==> Building release binary (raksaka.exe)..." -ForegroundColor Cyan
    cargo build --release -p raksaka-app
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release failed with exit code $LASTEXITCODE"
    }

    $ExePath = Join-Path $RepoRoot "target\release\raksaka.exe"
    if (-not (Test-Path $ExePath)) {
        throw "Release binary not found at $ExePath"
    }

    $DistDir = Join-Path $RepoRoot "dist"
    if (-not (Test-Path $DistDir)) {
        New-Item -ItemType Directory -Path $DistDir | Out-Null
    }

    $IsccCandidates = @()
    $CmdIscc = Get-Command iscc -ErrorAction SilentlyContinue
    if ($CmdIscc) {
        $IsccCandidates += $CmdIscc.Source
    }
    if (${env:ProgramFiles(x86)}) {
        $IsccCandidates += (Join-Path ${env:ProgramFiles(x86)} "Inno Setup 6\ISCC.exe")
    }
    if ($env:ProgramFiles) {
        $IsccCandidates += (Join-Path $env:ProgramFiles "Inno Setup 6\ISCC.exe")
    }
    if ($env:LOCALAPPDATA) {
        $IsccCandidates += (Join-Path $env:LOCALAPPDATA "Programs\Inno Setup 6\ISCC.exe")
    }

    $IsccPath = $IsccCandidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
    if (-not $IsccPath) {
        throw "Inno Setup 6 (ISCC.exe) not found. Install JRSoftware.InnoSetup (e.g. winget install --id JRSoftware.InnoSetup) and retry."
    }

    Write-Host "==> Building Windows installer with Inno Setup: $IsccPath" -ForegroundColor Cyan
    $IssPath = Join-Path $RepoRoot "installer\raksaka_setup.iss"
    & $IsccPath "/DAppVersion=$Version" $IssPath
    if ($LASTEXITCODE -ne 0) {
        throw "ISCC failed with exit code $LASTEXITCODE"
    }

    $SetupExeName = "RaksakaCode-Setup-$Version-x64.exe"
    $SetupExePath = Join-Path $DistDir $SetupExeName
    if (-not (Test-Path $SetupExePath)) {
        throw "Expected installer was not created at $SetupExePath"
    }

    Write-Host "==> Generating dist\SHA256SUMS.txt..." -ForegroundColor Cyan
    $ChecksumsPath = Join-Path $DistDir "SHA256SUMS.txt"
    $Hash = (Get-FileHash -Path $SetupExePath -Algorithm SHA256).Hash.ToLowerInvariant()
    $Lines = @("$Hash  $SetupExeName")
    Set-Content -Path $ChecksumsPath -Value $Lines -Encoding ASCII

    Write-Host "==> Release artifacts ready in ${DistDir}:" -ForegroundColor Green
    $Lines | ForEach-Object { Write-Host "    $_" }
}
finally {
    Pop-Location
}
