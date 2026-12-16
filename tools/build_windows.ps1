# Run on Windows 10/11 x64 with the Rust MSVC toolchain and C++ Build Tools.
[CmdletBinding()]
param(
    [switch]$Release = $true,
    [string]$BundleDir = 'dist\bvn-native-windows-x86_64',
    [string]$AssetRoot
)

$ErrorActionPreference = 'Stop'
$Workspace = Split-Path -Parent $PSScriptRoot
$Version = '0.1.0-phase6b2.2b'
$FixtureName = 'bvn_3600f_replay_fixture_v15.json'

Push-Location -LiteralPath $Workspace
try {
    if (Test-Path -LiteralPath $BundleDir) {
        throw "Bundle output already exists. Choose a new directory: $BundleDir"
    }

    $BuildArgs = @('build', '--locked')
    $Profile = 'debug'
    if ($Release) {
        $BuildArgs += '--release'
        $Profile = 'release'
    }
    & cargo @BuildArgs
    if ($LASTEXITCODE -ne 0) {
        throw "Cargo build failed (exit code $LASTEXITCODE)."
    }

    $ExePath = Join-Path $Workspace "target\$Profile\bvn-native.exe"
    $FixturePath = Join-Path (Join-Path $Workspace 'tests\fixtures') $FixtureName
    foreach ($RequiredFile in @($ExePath, $FixturePath)) {
        if (!(Test-Path -LiteralPath $RequiredFile -PathType Leaf)) {
            throw "Missing required file: $RequiredFile"
        }
    }

    if ($PSBoundParameters.ContainsKey('AssetRoot')) {
        $LocalAssets = (Resolve-Path -LiteralPath $AssetRoot).ProviderPath
        & $ExePath --asset-root $LocalAssets --verify-replay-fixture $FixturePath
        if ($LASTEXITCODE -ne 0) {
            throw "Deterministic replay verification failed (exit code $LASTEXITCODE)."
        }
    }

    $Output = New-Item -ItemType Directory -Path $BundleDir
    $OutputPath = $Output.FullName
    try {
        Copy-Item -LiteralPath $ExePath, $FixturePath -Destination $OutputPath
        $Version | Set-Content -LiteralPath (Join-Path $OutputPath 'VERSION') -Encoding Ascii
        @"
BVN Native Online $Version

Run the engine with a prepared local asset directory:
  bvn-native.exe --asset-root <your-workspace>

Verify the packaged replay with those same assets:
  bvn-native.exe --asset-root <your-workspace> --verify-replay-fixture $FixtureName
"@ | Set-Content -LiteralPath (Join-Path $OutputPath 'README.txt') -Encoding Ascii
    } catch {
        Remove-Item -LiteralPath $OutputPath -Recurse -Force
        throw
    }
    Write-Host "Windows engine staged at $OutputPath"
} finally {
    Pop-Location
}
