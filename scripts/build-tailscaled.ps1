param(
    [string]$Version = "v1.106.7",
    [string]$SrcDir = "_tailscale-src",
    [string]$OutDir = "src-tauri\binaries",
    [string]$FromLocal = ""
)

$ErrorActionPreference = "Stop"

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$OutFile = Join-Path (Resolve-Path $OutDir) "tailscaled-x86_64-pc-windows-msvc.exe"

if ($FromLocal -ne "") {
    if (-not (Test-Path $FromLocal)) {
        throw "Local tailscaled binary not found: $FromLocal"
    }
    Write-Host "==> Staging local tailscaled from $FromLocal -> $OutFile"
    Copy-Item -Path $FromLocal -Destination $OutFile -Force
    & $OutFile --version
    exit 0
}

if ($Version -eq "latest") {
    $rel = Invoke-RestMethod -Uri "https://api.github.com/repos/tailscale/tailscale/releases/latest" -Headers @{ "User-Agent" = "tailscale-rust-ui" }
    $Version = $rel.tag_name
    if (-not $Version) {
        throw "Failed to resolve latest Tailscale release tag"
    }
}

Write-Host "==> Tailscale version: $Version"

if (Test-Path (Join-Path $SrcDir ".git")) {
    $currentTag = (& git -C $SrcDir describe --tags --exact-match 2>$null)
    if ($currentTag -ne $Version) {
        Write-Host "==> Updating $SrcDir from '$currentTag' to '$Version'"
        & git -C $SrcDir fetch --depth 1 origin tag $Version
        if ($LASTEXITCODE -ne 0) { throw "git fetch failed" }
        & git -C $SrcDir checkout --force FETCH_HEAD
        if ($LASTEXITCODE -ne 0) { throw "git checkout failed" }
    }
} else {
    if (Test-Path $SrcDir) { Remove-Item -Recurse -Force $SrcDir }
    & git clone --depth 1 --branch $Version https://github.com/tailscale/tailscale.git $SrcDir
    if ($LASTEXITCODE -ne 0) { throw "git clone failed" }
}

Push-Location $SrcDir
try {
    $env:CGO_ENABLED = "0"
    $env:GOOS = "windows"
    $env:GOARCH = "amd64"

    $mkOut = & go run ./cmd/mkversion
    if ($LASTEXITCODE -ne 0) { throw "cmd/mkversion failed" }
    $vars = @{}
    foreach ($line in $mkOut) {
        if ($line -match '^([A-Z_]+)="?(.*?)"?$') {
            $vars[$matches[1]] = $matches[2]
        }
    }
    $vLong = $vars["VERSION_LONG"]
    $vShort = $vars["VERSION_SHORT"]
    $vHash = $vars["VERSION_GIT_HASH"]
    Write-Host "==> mkversion: short=$vShort long=$vLong hash=$vHash"

    $ldflags = "-w -s -X tailscale.com/version.longStamp=$vLong -X tailscale.com/version.shortStamp=$vShort -X tailscale.com/version.gitCommitStamp=$vHash"
    & go build -tags=ts_include_cli -trimpath -ldflags $ldflags -o $OutFile ./cmd/tailscaled
    if ($LASTEXITCODE -ne 0) { throw "go build tailscaled failed" }
} finally {
    Pop-Location
}

$item = Get-Item $OutFile
Write-Host ("==> Built {0} ({1:N2} MB)" -f $item.FullName, ($item.Length / 1MB))
& $OutFile --version
$prev = $env:TS_BE_CLI
$env:TS_BE_CLI = "true"
try {
    & $OutFile version --help | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "TS_BE_CLI check failed" }
} finally {
    if ($null -eq $prev) { Remove-Item Env:TS_BE_CLI -ErrorAction SilentlyContinue } else { $env:TS_BE_CLI = $prev }
}
Write-Host "==> Done."
