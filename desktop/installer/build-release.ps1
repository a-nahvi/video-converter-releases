[CmdletBinding()]
param(
    [string]$Notes = 'نسخهٔ تازهٔ مبدل ویدیو',
    [switch]$ReuseWindowsInstaller
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'release-files.ps1')
$tauri = Join-Path $PSScriptRoot '../src-tauri'
$dist = Join-Path $PSScriptRoot '../dist'
$signer = Join-Path $PSScriptRoot 'signer'
$publisher = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'VideoConverter.Publisher'
$keyFile = Join-Path $publisher 'signing-key.dpapi'
$config = Get-Content -LiteralPath (Join-Path $tauri 'tauri.conf.json') -Raw | ConvertFrom-Json
$version = $config.version
$repository = (Get-Content -LiteralPath (Join-Path $PSScriptRoot 'github-repository.txt') -Raw).Trim()
$publicKey = $config.plugins.updater.pubkey
if (!$publicKey -or $repository -notmatch '^[a-zA-Z0-9-]+/[a-zA-Z0-9_.-]+$' -or !(Test-Path -LiteralPath $keyFile -PathType Leaf)) {
    throw 'Configure the GitHub repository and restore the publisher signing identity before building a release.'
}
$packages = @(Get-ReleasePackages $version)
$sourceName = 'VideoConverter-FFmpeg-linux-source.tar.xz'
New-Item -ItemType Directory -Path $dist -Force | Out-Null
foreach ($name in @($packages[1..3].Name) + $sourceName) {
    if (!(Test-Path -LiteralPath (Join-Path $dist $name) -PathType Leaf)) {
        throw "Place the exact Linux build in desktop/dist before signing this release: $name"
    }
}

$windowsInstaller = Join-Path $dist $packages[0].Name
if (!$ReuseWindowsInstaller) {
    Push-Location $tauri
    try {
        cargo tauri build --no-bundle --ci -- --locked
        if ($LASTEXITCODE -ne 0) { throw 'The release application build failed.' }
        cargo tauri bundle --bundles nsis --config tauri.bundle.json --ci --no-sign
        if ($LASTEXITCODE -ne 0) { throw 'The NSIS package build failed.' }
    } finally { Pop-Location }
    $bundle = Join-Path $tauri "target/release/bundle/nsis/Video Converter_$($version)_x64-setup.exe"
    Copy-Item -LiteralPath $bundle -Destination $windowsInstaller -Force
} elseif (!(Test-Path -LiteralPath $windowsInstaller -PathType Leaf)) {
    throw "The existing Windows installer was not found: $windowsInstaller"
}

cargo build --locked --release --manifest-path (Join-Path $signer 'Cargo.toml')
if ($LASTEXITCODE -ne 0) { throw 'The release signer build failed.' }

$secure = (Get-Content -LiteralPath $keyFile -Raw).Trim() | ConvertTo-SecureString
$pointer = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure)
$previousPrivate = $env:TAURI_SIGNING_PRIVATE_KEY
$previousPublic = $env:VC_UPDATER_PUBLIC_KEY
try {
    $env:TAURI_SIGNING_PRIVATE_KEY = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($pointer)
    $env:VC_UPDATER_PUBLIC_KEY = $publicKey
    foreach ($package in $packages) {
        & (Join-Path $signer 'target/release/video-converter-release-signer.exe') (Join-Path $dist $package.Name) $version
        if ($LASTEXITCODE -ne 0) { throw "The versioned update signature failed for $($package.Name)." }
    }
} finally {
    [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($pointer)
    $env:TAURI_SIGNING_PRIVATE_KEY = $previousPrivate
    $env:VC_UPDATER_PUBLIC_KEY = $previousPublic
}

$manifest = [ordered]@{
    version = $version
    notes = $Notes
    platforms = [ordered]@{}
}
foreach ($package in $packages) {
    $manifest.platforms[$package.Target] = [ordered]@{
        signature = (Get-Content -LiteralPath (Join-Path $dist ($package.Name + '.sig')) -Raw).Trim()
        url = "https://github.com/$repository/releases/download/v$version/$($package.Name)"
    }
}
$manifest | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $dist 'latest.json') -Encoding utf8NoBOM
$checksums = foreach ($name in @($packages.Name) + $sourceName) {
    $hash = (Get-FileHash -LiteralPath (Join-Path $dist $name) -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $name"
}
($checksums -join "`n") + "`n" | Set-Content -LiteralPath (Join-Path $dist 'SHA256SUMS.txt') -NoNewline -Encoding utf8NoBOM
Write-Output "Release $version is ready in $dist for publish-github-release.ps1."
