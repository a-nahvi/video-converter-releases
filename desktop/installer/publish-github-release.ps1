[CmdletBinding()]
param([ValidatePattern('^[0-9a-f]{40}$')][string]$ReleaseCommit)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'release-files.ps1')
$repository = (Get-Content -LiteralPath (Join-Path $PSScriptRoot 'github-repository.txt') -Raw).Trim()
if ($repository -notmatch '^[a-zA-Z0-9-]+/[a-zA-Z0-9_.-]+$') { throw 'Set the GitHub repository in github-repository.txt.' }
$owner = $repository.Split('/')[0]
$api = 'https://api.github.com'
$repoUrl = "$api/repos/$repository"
$token = $env:GH_TOKEN
if (!$token) {
    $previous = $env:GCM_INTERACTIVE
    try {
        $env:GCM_INTERACTIVE = 'Never'
        $credentialRequest = @('protocol=https', 'host=github.com', "username=$owner", '', '') -join "`n"
        $credential = $credentialRequest | git credential-manager get
        if ($LASTEXITCODE -ne 0) { throw 'Git Credential Manager could not read the saved GitHub sign-in.' }
        $password = $credential | Where-Object { $_.StartsWith('password=') } | Select-Object -First 1
        if ($password) { $token = $password.Substring(9) }
    } finally { $env:GCM_INTERACTIVE = $previous }
}
if (!$token) { throw "Sign in to GitHub as $owner with Git Credential Manager, or supply a publisher GH_TOKEN locally." }
$headers = @{ Authorization = "Bearer $token"; Accept = 'application/vnd.github+json'; 'X-GitHub-Api-Version' = '2026-03-10' }

function Invoke-GitHubApi {
    param([string]$Uri, [string]$Method = 'Get', $Body, [string]$AssetFile, [int[]]$Expected = @(200))
    $timeout = if ($AssetFile) { 600 } else { 30 }
    $request = @{ Uri = $Uri; Method = $Method; Headers = $headers; UserAgent = 'VideoConverter-Publisher'; TimeoutSec = $timeout; MaximumRedirection = 0; SkipHttpErrorCheck = $true }
    if ($AssetFile) {
        $request.InFile = $AssetFile
        $request.ContentType = 'application/octet-stream'
    } elseif ($null -ne $Body) {
        $request.Body = $Body | ConvertTo-Json -Depth 10 -Compress
        $request.ContentType = 'application/json; charset=utf-8'
    }
    $data = Invoke-RestMethod @request -StatusCodeVariable responseCode
    if ($responseCode -notin $Expected) { throw "GitHub $Method $([Uri]::new($Uri).AbsolutePath) returned HTTP $responseCode." }
    [pscustomobject]@{ Status = $responseCode; Body = $data }
}

$account = (Invoke-GitHubApi "$api/user").Body
if ($account.login -ne $owner) { throw "The active GitHub account must be $owner." }
$repo = (Invoke-GitHubApi $repoUrl).Body
if ($repo.visibility -ne 'public' -or $repo.full_name -ne $repository) { throw 'The destination must be the configured public release repository.' }

$dist = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../dist')).Path
$manifestPath = Join-Path $dist 'latest.json'
$manifest = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
$version = $manifest.version
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'The release manifest must have a stable version.' }
$tag = "v$version"
$packages = @(Get-ReleasePackages $version)
$releaseDownloads = "https://github.com/$repository/releases/download/$tag"
foreach ($package in $packages) {
    $signature = (Get-Content -LiteralPath (Join-Path $dist ($package.Name + '.sig')) -Raw).Trim()
    $platform = $manifest.platforms.($package.Target)
    if (!$signature -or $platform.url -cne "$releaseDownloads/$($package.Name)" -or $platform.signature -cne $signature) {
        throw "Build the matching signed package before publishing: $($package.Name)"
    }
}
$sourceName = 'VideoConverter-FFmpeg-linux-source.tar.xz'
$checksumName = 'SHA256SUMS.txt'
$hashes = @{}
$expectedChecksums = foreach ($name in @($packages.Name) + $sourceName) {
    $hashes[$name] = (Get-FileHash -LiteralPath (Join-Path $dist $name) -Algorithm SHA256).Hash.ToLowerInvariant()
    "$($hashes[$name])  $name"
}
$publishedChecksums = (Get-Content -LiteralPath (Join-Path $dist $checksumName) -Raw).TrimEnd()
if ($publishedChecksums -cne ($expectedChecksums -join "`n")) { throw 'The local release checksums differ from the packages.' }
$names = @($packages.Name) + @($sourceName, $checksumName, 'latest.json')

$branch = (Invoke-GitHubApi "$repoUrl/git/ref/heads/$($repo.default_branch)").Body
if (!$ReleaseCommit) { $ReleaseCommit = $branch.object.sha }
if ($branch.object.sha -ne $ReleaseCommit) { throw 'The built source commit is not at the head of the default branch.' }
$reference = Invoke-GitHubApi "$repoUrl/git/ref/tags/$tag" -Expected @(200, 404)
if ($reference.Status -eq 200 -and ($reference.Body.object.type -ne 'commit' -or $reference.Body.object.sha -ne $ReleaseCommit)) {
    throw "The $tag tag already points to different source."
}

$releases = (Invoke-GitHubApi "$repoUrl/releases?per_page=100").Body
$release = $releases | Where-Object { $_.tag_name -eq $tag } | Select-Object -First 1
if (!$release) {
    Write-Output "Preparing the $tag release draft."
    $releaseBody = @'
## Windows x64

[![Get Video Converter from the Microsoft Store](https://get.microsoft.com/images/en-us%20dark.svg)](https://apps.microsoft.com/detail/9MSWN39VTKMW)

[Install free from Microsoft Store · نصب رایگان از استور](https://apps.microsoft.com/detail/9MSWN39VTKMW) — Updates come through the Store.

### [Download the Windows installer · دانلود ویندوز]({0}/{1})

Choose an installation folder or upgrade an existing installation in place. This edition supports signed updates from GitHub Releases.

## Linux x64 · لینوکس

| Package | Install | Download |
| --- | --- | --- |
| AppImage | Make the file executable and run it | [AppImage]({0}/{2}) |
| DEB | Ubuntu and Debian | [DEB]({0}/{3}) |
| RPM | Fedora | [RPM]({0}/{4}) |

AppImage supports in-app updates. DEB and RPM users can get the new package from the Updates page and install it with their system package manager.

## What's changed

{5}

## Verification and bundled components

[SHA-256 checksums]({0}/SHA256SUMS.txt) · [Linux FFmpeg source]({0}/{6})
'@ -f $releaseDownloads, $packages[0].Name, $packages[1].Name, $packages[2].Name, $packages[3].Name, $manifest.notes, $sourceName
    $release = (Invoke-GitHubApi "$repoUrl/releases" -Method Post -Expected 201 -Body @{
        tag_name = $tag
        target_commitish = $ReleaseCommit
        name = "Video Converter $version · Windows and Linux"
        body = $releaseBody
        draft = $true
    }).Body
}
foreach ($assetName in $names) {
    $file = Join-Path $dist $assetName
    $hash = if ($hashes.ContainsKey($assetName)) { $hashes[$assetName] } else { (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant() }
    $digest = "sha256:$hash"
    $asset = $release.assets | Where-Object { $_.name -ceq $assetName } | Select-Object -First 1
    if ($asset -and $asset.state -eq 'uploaded' -and $asset.digest -eq $digest) { continue }
    if (!$release.draft) { throw "The published $tag release has a different $assetName. Build a new version." }
    if ($asset -and $asset.state -eq 'starter' -and $asset.size -eq 0) {
        $null = Invoke-GitHubApi "$repoUrl/releases/assets/$($asset.id)" -Method Delete -Expected 204
        $asset = $null
    }
    if ($asset) { throw "The $tag draft already contains a different $assetName." }
    $package = $packages | Where-Object { $_.Name -ceq $assetName } | Select-Object -First 1
    $uploadUrl = "https://uploads.github.com/repos/$repository/releases/$($release.id)/assets?name=$([Uri]::EscapeDataString($assetName))"
    if ($package) { $uploadUrl += "&label=$([Uri]::EscapeDataString($package.Label))" }
    Write-Output "Uploading $assetName to the release draft."
    $uploaded = (Invoke-GitHubApi $uploadUrl -Method Post -Expected 201 -AssetFile $file).Body
    if ($uploaded.state -ne 'uploaded' -or $uploaded.digest -ne $digest) { throw "GitHub did not confirm the upload of $assetName." }
}
if ($release.draft) {
    $null = Invoke-GitHubApi "$repoUrl/releases/$($release.id)" -Method Patch -Body @{ draft = $false; make_latest = 'true' }
}
$latest = (Invoke-GitHubApi "$repoUrl/releases/latest").Body
if ($latest.tag_name -ne $tag -or $latest.draft -or $latest.prerelease) { throw "GitHub did not mark $tag as the latest stable release." }
$publishedNames = @($latest.assets | Where-Object state -eq 'uploaded' | ForEach-Object name)
if ($names | Where-Object { $_ -cnotin $publishedNames }) { throw "The published $tag is missing release assets." }
Write-Output "Published ${tag}: $($latest.html_url)"
