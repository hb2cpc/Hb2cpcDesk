param(
    [string]$Proxy = 'http://127.0.0.1:7897',
    [switch]$Portable,
    [switch]$StageOnly
)

$ErrorActionPreference = 'Stop'
$toolsRoot = Join-Path $PSScriptRoot 'build/personal-tools'

function Invoke-Checked([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$Program failed with exit code $LASTEXITCODE"
    }
}

function Get-PackageFile([string]$File, [string]$Uri, [string]$Sha256) {
    $path = Join-Path $toolsRoot $File
    if (-not (Test-Path -LiteralPath $path)) {
        $download = @{ Uri = $Uri; OutFile = "$path.partial"; UseBasicParsing = $true }
        if ($Proxy) { $download.Proxy = $Proxy }
        Invoke-WebRequest @download
        if ($Sha256 -and (Get-FileHash -LiteralPath $download.OutFile).Hash -ne $Sha256) {
            throw "Unexpected SHA-256 for $File"
        }
        Move-Item -LiteralPath $download.OutFile -Destination $path
    }
    if ($Sha256 -and (Get-FileHash -LiteralPath $path).Hash -ne $Sha256) {
        throw "Unexpected SHA-256 for $path"
    }
    return $path
}

function Remove-PersonalVersion([string]$Path) {
    $target = Get-Item -LiteralPath $Path -Force
    if ((Split-Path $target.FullName) -ne $outputRoot -or
            $target.Name -notmatch '^\d{8}-\d{6}$' -or -not $target.PSIsContainer) {
        throw "Refusing to remove a path outside the build versions: $Path"
    }
    $items = @($target) + @(Get-ChildItem -LiteralPath $target.FullName -Recurse -Force)
    if ($items | Where-Object { $_.Attributes -band [IO.FileAttributes]::ReparsePoint }) {
        throw "Refusing to remove a version containing filesystem links: $Path"
    }
    Remove-Item -LiteralPath $target.FullName -Recurse -Force
}

Push-Location $PSScriptRoot
try {
    if (Test-Path -LiteralPath (Join-Path $toolsRoot 'vcpkg')) {
        . .\personal-env.ps1
    }
    if ($Proxy) {
        $env:HTTP_PROXY = $Proxy
        $env:HTTPS_PROXY = $Proxy
    }
    $env:PYTHONUTF8 = '1'
    New-Item -ItemType Directory -Path $toolsRoot -Force | Out-Null
    $displayDriver = Get-PackageFile 'usbmmidd_v2.zip' 'https://github.com/rustdesk-org/rdev/releases/download/usbmmidd_v2/usbmmidd_v2.zip'

    Invoke-Checked python @('-c', 'import brotli')
    Invoke-Checked cargo @('build', '--locked', '--profile', 'release-lite', '--features', 'personal-lite,hwcodec', '--bin', 'rustdesk')
    Invoke-Checked cargo @('build', '--locked', '--release', '-p', 'dylib_virtual_display')

    $outputRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot 'build/personal'))
    $root = New-Item -ItemType Directory -Path $outputRoot -Force
    if ($root.Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw "Refusing to use a linked build directory: $outputRoot"
    }
    $stage = Join-Path $outputRoot (Get-Date -Format 'yyyyMMdd-HHmmss')
    New-Item -ItemType Directory -Path $stage | Out-Null
    $bundle = Join-Path $stage 'bundle'
    New-Item -ItemType Directory -Path $bundle | Out-Null
    $entrypoint = 'Hb2cpcDesk.exe'
    $version = (Get-Content -LiteralPath 'res/personal/version.txt' -Raw).Trim()
    $kinds = [ordered]@{ setup = 'personal-setup' }
    if ($Portable) { $kinds['portable'] = 'personal-lite' }
    $packages = @()
    Copy-Item -LiteralPath 'target/release-lite/rustdesk.exe' -Destination (Join-Path $bundle $entrypoint)
    Copy-Item -LiteralPath 'target/release/dylib_virtual_display.dll', 'LICENCE' -Destination $bundle
    Expand-Archive -LiteralPath $displayDriver -DestinationPath $bundle

    $package = 'libs/portable/data.bin'
    $metadata = 'libs/portable/app_metadata.toml'
    $previousMetadata = $null
    if (Test-Path -LiteralPath $metadata) {
        $previousMetadata = [IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $metadata))
    }
    try {
        Invoke-Checked python @('libs/portable/generate.py', '-f', $bundle, '-e', $entrypoint, '--package', $package)
        $timestamp = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        Set-Content -LiteralPath $metadata -Value "timestamp = $timestamp" -Encoding ASCII
        foreach ($kind in $kinds.Keys) {
            Invoke-Checked cargo @('build', '--locked', '--profile', 'release-lite', '-p', 'rustdesk-portable-packer', '--features', $kinds[$kind])
            $staged = Join-Path $stage "Hb2cpcDesk-win-x64-$version-$kind.exe"
            Copy-Item -LiteralPath 'target/release-lite/rustdesk-portable-packer.exe' -Destination $staged
            $packages += $staged
        }
    } finally {
        if ($null -ne $previousMetadata) {
            [IO.File]::WriteAllBytes((Resolve-Path -LiteralPath $metadata), $previousMetadata)
        } elseif (Test-Path -LiteralPath $metadata) {
            Remove-Item -LiteralPath $metadata
        }
    }
    foreach ($staged in $packages) {
        Invoke-Checked python @('check-personal-package.py', $bundle, $staged, $package, '--entrypoint', $entrypoint)
    }
    if ($StageOnly) {
        Write-Host "Staged: $($packages -join ', ')"
        return
    }
    $current = $packages | ForEach-Object {
        Move-Item -LiteralPath $_ -Destination $outputRoot -Force
        Join-Path $outputRoot (Split-Path $_ -Leaf)
    }
    # An older package beside the new one is easily mistaken for it.
    Get-ChildItem -LiteralPath $outputRoot -File |
        Where-Object { $_.Name -match '^Hb2cpcDesk(-Setup|-win-x64-[\d.]+-(setup|portable))?\.exe$' -and $_.FullName -notin $current } |
        ForEach-Object { Remove-Item -LiteralPath $_.FullName -Force; Write-Host "Removed old package: $($_.Name)" }
    Get-ChildItem -LiteralPath $outputRoot -Directory |
        Where-Object { $_.Name -match '^\d{8}-\d{6}$' } |
        ForEach-Object { Remove-PersonalVersion $_.FullName }
    Write-Host "Windows package: $($current -join ', ')"
} finally {
    Pop-Location
}

