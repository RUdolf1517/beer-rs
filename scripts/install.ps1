$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

function Add-InstallPath {
    param([string]$CurrentPath, [string]$Directory)

    foreach ($entry in ($CurrentPath -split ';')) {
        $expanded = [Environment]::ExpandEnvironmentVariables($entry.Trim().Trim('"'))
        if ($expanded.TrimEnd('\') -ieq $Directory.TrimEnd('\')) {
            return $CurrentPath
        }
    }

    if ([string]::IsNullOrEmpty($CurrentPath)) {
        return $Directory
    }
    return "$($CurrentPath.TrimEnd(';'));$Directory"
}

$architecture = $env:PROCESSOR_ARCHITEW6432
if (-not $architecture) {
    $architecture = $env:PROCESSOR_ARCHITECTURE
}
if ($env:OS -ne 'Windows_NT' -or $architecture -ne 'AMD64') {
    throw 'This installer supports Windows x64.'
}

$installDir = Join-Path $env:LOCALAPPDATA 'Programs\beer-rs'
$destination = Join-Path $installDir 'beer-rs.exe'
$staging = Join-Path $installDir ('.install-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $staging -Force | Out-Null

try {
    $releaseUrl = if ($env:BEER_RS_BASE_URL) {
        $env:BEER_RS_BASE_URL.TrimEnd('/')
    } else {
        'https://github.com/RUdolf1517/beer-rs/releases/latest/download'
    }
    $asset = 'beer-windows-x64-portable.exe'
    $checksums = Join-Path $staging 'checksums.txt'
    $binary = Join-Path $staging 'beer-rs.exe'

    Invoke-WebRequest -UseBasicParsing -TimeoutSec 120 -Uri "$releaseUrl/$asset.sha256" -OutFile $checksums
    $pattern = '^([0-9a-fA-F]{64})[ \t]+\*?' + [regex]::Escape($asset) + '$'
    $entries = @(Get-Content -LiteralPath $checksums | ForEach-Object {
        $entry = [regex]::Match($_, $pattern)
        if ($entry.Success) {
            $entry.Groups[1].Value
        }
    })
    if ($entries.Count -ne 1) {
        throw "Expected one SHA-256 entry for $asset."
    }

    Invoke-WebRequest -UseBasicParsing -TimeoutSec 120 -Uri "$releaseUrl/$asset" -OutFile $binary
    if ((Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash -ine $entries[0]) {
        throw "SHA-256 mismatch for $asset."
    }
    $version = & $binary --version
    if ($LASTEXITCODE -ne 0 -or $version -notmatch '^beer-rs \S+$') {
        throw 'The downloaded executable did not identify itself as beer-rs.'
    }

    if ([IO.File]::Exists($destination)) {
        [IO.File]::Replace($binary, $destination, (Join-Path $staging 'previous.exe'))
    } else {
        [IO.File]::Move($binary, $destination)
    }

    $env:Path = Add-InstallPath -CurrentPath $env:Path -Directory $installDir
    try {
        $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
        $updatedPath = Add-InstallPath -CurrentPath $userPath -Directory $installDir
        if ($updatedPath -ne $userPath) {
            [Environment]::SetEnvironmentVariable('Path', $updatedPath, 'User')
        }
    } catch {
        Write-Warning "Could not save your user PATH. In a new terminal, run '$destination' directly."
    }

    Write-Output "Installed $version in $installDir"
    Write-Output 'Run: beer-rs'
} finally {
    Remove-Item -LiteralPath $staging -Recurse -Force
}
