param(
    [string]$Proxy = 'http://127.0.0.1:7897',
    [switch]$StageOnly
)

$ErrorActionPreference = 'Stop'
$toolsRoot = Join-Path $PSScriptRoot 'build/personal-tools'
$sciterCommit = 'f33df075d9eb2f8d252cb88f1b2c8096e56197ed'
$sciterRoot = "https://raw.githubusercontent.com/c-smile/sciter-sdk/$sciterCommit"
$sciterHash = '4D97528E157C55EF1FABE9E37A9697116AB66660D7DA6163F90A3A7ABF80DD56'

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
    $sciter = Get-PackageFile 'sciter-x64-f33df075.dll' "$sciterRoot/bin.win/x64/sciter.dll" $sciterHash
    $sciterLicense = Get-PackageFile 'sciter-f33df075-license.htm' "$sciterRoot/license.htm"
    $displayDriver = Get-PackageFile 'usbmmidd_v2.zip' 'https://github.com/rustdesk-org/rdev/releases/download/usbmmidd_v2/usbmmidd_v2.zip'

    Invoke-Checked python @('-c', 'import brotli')
    Invoke-Checked python @('res/inline-sciter.py')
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
    Copy-Item -LiteralPath 'target/release-lite/rustdesk.exe' -Destination (Join-Path $bundle $entrypoint)
    Copy-Item -LiteralPath 'target/release/dylib_virtual_display.dll', 'LICENCE' -Destination $bundle
    Copy-Item -LiteralPath $sciter -Destination (Join-Path $bundle 'sciter.dll')
    Copy-Item -LiteralPath $sciterLicense -Destination (Join-Path $bundle 'Sciter-license.htm')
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
        Invoke-Checked cargo @('build', '--locked', '--profile', 'release-lite', '-p', 'rustdesk-portable-packer', '--features', 'personal-lite')
    } finally {
        if ($null -ne $previousMetadata) {
            [IO.File]::WriteAllBytes((Resolve-Path -LiteralPath $metadata), $previousMetadata)
        } elseif (Test-Path -LiteralPath $metadata) {
            Remove-Item -LiteralPath $metadata
        }
    }
    $portableExe = Join-Path $stage $entrypoint
    Copy-Item -LiteralPath 'target/release-lite/rustdesk-portable-packer.exe' -Destination $portableExe
    Invoke-Checked python @('check-personal-package.py', $bundle, $portableExe, $package, '--entrypoint', $entrypoint)
    if ($StageOnly) {
        Write-Host "Staged EXE: $portableExe"
        return
    }
    $currentExe = Join-Path $outputRoot $entrypoint
    Move-Item -LiteralPath $portableExe -Destination $currentExe -Force
    Get-ChildItem -LiteralPath $outputRoot -Directory |
        Where-Object { $_.Name -match '^\d{8}-\d{6}$' } |
        ForEach-Object { Remove-PersonalVersion $_.FullName }
    Write-Host "Portable EXE: $currentExe"
} finally {
    Pop-Location
}

