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

    $PortableStage = Join-Path $DistDir "_portable_stage"
    if (Test-Path $PortableStage) {
        Remove-Item -Recurse -Force $PortableStage
    }
    New-Item -ItemType Directory -Path $PortableStage | Out-Null

    Copy-Item $ExePath (Join-Path $PortableStage "raksaka.exe") -Force
    Copy-Item (Join-Path $RepoRoot "README.md") (Join-Path $PortableStage "README.md") -Force
    Copy-Item (Join-Path $RepoRoot "LICENSE") (Join-Path $PortableStage "LICENSE") -Force

    $PortableZip = Join-Path $DistDir "RaksakaCode-Portable-$Version-x64.zip"
    if (Test-Path $PortableZip) {
        Remove-Item -Force $PortableZip
    }

    Write-Host "==> Creating portable archive: $PortableZip" -ForegroundColor Cyan
    Compress-Archive -Path (Join-Path $PortableStage "*") -DestinationPath $PortableZip -CompressionLevel Optimal
    Remove-Item -Recurse -Force $PortableStage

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
    if ($IsccPath) {
        Write-Host "==> Building Windows installer with Inno Setup: $IsccPath" -ForegroundColor Cyan
        $IssPath = Join-Path $RepoRoot "installer\raksaka_setup.iss"
        & $IsccPath "/DAppVersion=$Version" $IssPath
        if ($LASTEXITCODE -ne 0) {
            throw "ISCC failed with exit code $LASTEXITCODE"
        }
    } else {
        Write-Warning "Inno Setup 6 (iscc.exe) not found. Skipping setup .exe compilation."
    }

    Write-Host "==> Generating dist\SHA256SUMS.txt..." -ForegroundColor Cyan
    $ChecksumsPath = Join-Path $DistDir "SHA256SUMS.txt"
    $Artifacts = Get-ChildItem -Path $DistDir -File | Where-Object {
        $_.Name -ne "SHA256SUMS.txt" -and ($_.Extension -eq ".zip" -or $_.Extension -eq ".exe")
    } | Sort-Object Name

    $Lines = @()
    foreach ($Artifact in $Artifacts) {
        $Hash = (Get-FileHash -Path $Artifact.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        $Lines += "$Hash  $($Artifact.Name)"
    }
    Set-Content -Path $ChecksumsPath -Value $Lines -Encoding ASCII

    Write-Host "==> Release artifacts ready in ${DistDir}:" -ForegroundColor Green
    $Lines | ForEach-Object { Write-Host "    $_" }
}
finally {
    Pop-Location
}
