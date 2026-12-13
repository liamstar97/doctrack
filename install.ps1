param(
    [switch]$Global,
    [switch]$NoLsp,
    [switch]$BinariesOnly,
    [switch]$Force,
    [string]$Version = "",
    [string]$BinDir = "",
    [switch]$Help
)

$ErrorActionPreference = "Stop"

if ($Help) {
    Write-Output @"
doctrack single-command installer (Windows PowerShell)

USAGE:
    irm https://raw.githubusercontent.com/Imminent-Latency/doctrack/main/install.ps1 | iex
    .\install.ps1 [-Global] [-NoLsp] [-BinariesOnly] [-BinDir <DIR>] [-Version <TAG>] [-Force]

ENVIRONMENT:
    DOCTRACK_INSTALL_DIR        Override default ~/.local/bin install directory
    DOCTRACK_VERSION            Pin release tag
    DOCTRACK_GLOBAL             Set to 1/true for global skill install
    DOCTRACK_NO_LSP             Set to 1/true to skip doctrack-lsp
    DOCTRACK_BINARIES_ONLY      Set to 1/true to skip skill installation
    DOCTRACK_RELEASE_BASE_URL   Override GitHub Releases base URL
"@
    exit 0
}

function Test-TruthyEnv($name) {
    $v = [Environment]::GetEnvironmentVariable($name)
    if ([string]::IsNullOrWhiteSpace($v)) { return $false }
    return @("1", "true", "yes", "on") -contains $v.ToLowerInvariant()
}

if (-not $Global -and (Test-TruthyEnv "DOCTRACK_GLOBAL")) { $Global = $true }
if (-not $NoLsp -and (Test-TruthyEnv "DOCTRACK_NO_LSP")) { $NoLsp = $true }
if (-not $BinariesOnly -and (Test-TruthyEnv "DOCTRACK_BINARIES_ONLY")) { $BinariesOnly = $true }
if ([string]::IsNullOrWhiteSpace($Version)) { $Version = $env:DOCTRACK_VERSION }
if ([string]::IsNullOrWhiteSpace($BinDir)) {
    if (-not [string]::IsNullOrWhiteSpace($env:DOCTRACK_INSTALL_DIR)) {
        $BinDir = $env:DOCTRACK_INSTALL_DIR
    } else {
        $BinDir = Join-Path $HOME ".local\bin"
    }
}

$BaseUrl = if (-not [string]::IsNullOrWhiteSpace($env:DOCTRACK_RELEASE_BASE_URL)) {
    $env:DOCTRACK_RELEASE_BASE_URL.TrimEnd('/')
} else {
    "https://github.com/Imminent-Latency/doctrack/releases"
}

if (-not [Environment]::Is64BitOperatingSystem) {
    throw "Prebuilt Windows binaries currently require 64-bit Windows (x86_64)."
}

if ([string]::IsNullOrWhiteSpace($Version)) {
    $resp = Invoke-WebRequest -UseBasicParsing -Uri "$BaseUrl/latest" -MaximumRedirection 5
    $finalUri = $resp.BaseResponse.ResponseUri.AbsoluteUri.TrimEnd('/')
    $marker = "/tag/"
    $idx = $finalUri.LastIndexOf($marker)
    if ($idx -lt 0) {
        throw "Could not extract release tag from URL: $finalUri"
    }
    $Tag = $finalUri.Substring($idx + $marker.Length)
} else {
    $v = $Version.Trim()
    $Tag = if ($v.StartsWith("v")) { $v } else { "v$v" }
}

$Target = "x86_64-pc-windows-msvc"
$Folder = "doctrack-$Tag-$Target"
$Archive = "$Folder.zip"
$ArchiveUrl = "$BaseUrl/download/$Tag/$Archive"
$ChecksumsUrl = "$BaseUrl/download/$Tag/checksums.txt"

$TempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("doctrack-install-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $TempDir -Force | Out-Null

try {
    $ArchivePath = Join-Path $TempDir $Archive
    $ChecksumsPath = Join-Path $TempDir "checksums.txt"
    $ExtractDir = Join-Path $TempDir "out"

    Write-Output "Downloading $Archive ($Tag)..."
    Invoke-WebRequest -UseBasicParsing -Uri $ArchiveUrl -OutFile $ArchivePath
    Invoke-WebRequest -UseBasicParsing -Uri $ChecksumsUrl -OutFile $ChecksumsPath

    $ExpectedHash = $null
    foreach ($line in Get-Content $ChecksumsPath) {
        $parts = ($line.Trim() -split '\s+')
        if ($parts.Length -ge 2) {
            $file = $parts[1].TrimStart('*')
            if ($file -eq $Archive -or $file.EndsWith("/$Archive")) {
                $ExpectedHash = $parts[0].ToLowerInvariant()
                break
            }
        }
    }
    if (-not $ExpectedHash) {
        throw "$Archive not found in checksums.txt"
    }

    $ActualHash = (Get-FileHash -Algorithm SHA256 $ArchivePath).Hash.ToLowerInvariant()
    if ($ActualHash -ne $ExpectedHash) {
        throw "SHA256 mismatch for $Archive (expected $ExpectedHash, got $ActualHash)"
    }

    New-Item -ItemType Directory -Path $ExtractDir -Force | Out-Null
    Expand-Archive -Path $ArchivePath -DestinationPath $ExtractDir -Force

    New-Item -ItemType Directory -Path $BinDir -Force | Out-Null
    $PkgDir = Join-Path $ExtractDir $Folder
    $Bins = if ($NoLsp) { @("doctrack.exe") } else { @("doctrack.exe", "doctrack-lsp.exe") }

    foreach ($bin in $Bins) {
        $Dest = Join-Path $BinDir $bin
        $Old = "$Dest.old"
        if (Test-Path $Old) { Remove-Item -Force $Old -ErrorAction SilentlyContinue }
        if (Test-Path $Dest) { Move-Item -Force $Dest $Old -ErrorAction SilentlyContinue }
        Copy-Item -Force (Join-Path $PkgDir $bin) $Dest
    }

    Write-Output "Installed $($Bins -join ' and ') ($Tag) into $BinDir"

    if (-not $BinariesOnly) {
        $SkillArgs = @("install-skill")
        if ($Global) { $SkillArgs += "--global" }
        if ($Force) { $SkillArgs += "--force" }
        & (Join-Path $BinDir "doctrack.exe") @SkillArgs
        if ($LASTEXITCODE -ne 0) {
            throw "doctrack install-skill exited with code $LASTEXITCODE"
        }
    }

    if (Test-Path ".doctrack") {
        & (Join-Path $BinDir "doctrack.exe") migrate --check 2>$null | Out-Null
        if ($LASTEXITCODE -eq 1) {
            Write-Output ""
            Write-Output "Note: Legacy v2/v3 doctrack layout detected in this project. Preview with: doctrack migrate --dry-run"
        }
    }

    $NormalizedBinDir = [System.IO.Path]::GetFullPath($BinDir).TrimEnd('\')
    $InPath = ($env:Path -split ';') | Where-Object {
        -not [string]::IsNullOrWhiteSpace($_) -and
        ([System.IO.Path]::GetFullPath($_).TrimEnd('\') -ieq $NormalizedBinDir)
    }
    if (-not $InPath) {
        Write-Output ""
        Write-Output "Note: $BinDir is not currently on your PATH."
        Write-Output "Add it for future sessions with:"
        Write-Output "  [Environment]::SetEnvironmentVariable('Path', `"$env:Path;$BinDir`", 'User')"
    }
} finally {
    if (Test-Path $TempDir) {
        Remove-Item -Recurse -Force $TempDir -ErrorAction SilentlyContinue
    }
}
