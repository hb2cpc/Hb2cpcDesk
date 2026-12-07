param(
    [switch]$Check,
    [string]$Proxy = 'http://127.0.0.1:7897'
)

$ErrorActionPreference = 'Stop'
$repoRoot = $PSScriptRoot
$originalEnvironment = @{}
foreach ($name in @('HTTP_PROXY', 'HTTPS_PROXY', 'PATH', 'LIBCLANG_PATH', 'VCPKG_ROOT',
        'VCPKG_DEFAULT_TRIPLET', 'VCPKG_DEFAULT_HOST_TRIPLET', 'VCPKG_VISUAL_STUDIO_PATH',
        'VCPKG_MAX_CONCURRENCY', 'CARGO_HOME', 'CARGO_BUILD_JOBS', 'PUB_CACHE', 'APPDATA', 'FLUTTER_SUPPRESS_ANALYTICS', 'RUST_LOG')) {
    $originalEnvironment[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
}

function Invoke-Checked([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$Program failed with exit code $LASTEXITCODE"
    }
}

function Remove-PersonalVersion([string]$Path) {
    $buildRoot = [IO.Path]::GetFullPath((Join-Path $repoRoot 'build/personal'))
    $target = Get-Item -LiteralPath $Path -Force
    if ((Split-Path $target.FullName) -ne $buildRoot -or
            $target.Name -notmatch '^\d{8}-\d{6}$' -or -not $target.PSIsContainer) {
        throw "Refusing to remove a path outside personal version directories: $Path"
    }
    $links = @($target, (Get-Item -LiteralPath $buildRoot -Force)) +
        @(Get-ChildItem -LiteralPath $target.FullName -Recurse -Force)
    if ($links | Where-Object { $_.Attributes -band [IO.FileAttributes]::ReparsePoint }) {
        throw "Refusing to remove a version containing filesystem links: $Path"
    }
    Remove-Item -LiteralPath $target.FullName -Recurse -Force
}

Push-Location $repoRoot
try {
    if (Test-Path (Join-Path $repoRoot 'build/personal-tools/flutter/bin/flutter.bat')) {
        . (Join-Path $repoRoot 'personal-env.ps1')
    }
    $missing = @()
    foreach ($program in @('python', 'cargo', 'rustc', 'flutter', 'cmake', 'git')) {
        if (-not (Get-Command $program -ErrorAction SilentlyContinue)) {
            $missing += "$program is not on PATH"
        }
    }
    if (-not $env:LIBCLANG_PATH -or -not (Test-Path (Join-Path $env:LIBCLANG_PATH 'libclang.dll'))) {
        $missing += 'Set LIBCLANG_PATH to the LLVM bin directory containing libclang.dll'
    }
    if (-not $env:VCPKG_ROOT -or -not (Test-Path (Join-Path $env:VCPKG_ROOT 'vcpkg.exe'))) {
        $missing += 'Set VCPKG_ROOT to a bootstrapped vcpkg checkout'
    } else {
        foreach ($library in @('vpx', 'opus', 'aom', 'yuv', 'jpeg', 'avcodec', 'avformat', 'avutil', 'libmfx')) {
            if (-not (Test-Path (Join-Path $env:VCPKG_ROOT "installed/x64-windows-static/lib/$library.lib"))) {
                $missing += "Missing vcpkg library: $library.lib (x64-windows-static)"
            }
        }
    }
    $needsBridge = -not (Test-Path 'src/bridge_generated.rs') -or
        -not (Test-Path 'src/bridge_generated.io.rs') -or
        -not (Test-Path 'flutter/lib/generated_bridge.dart') -or
        -not (Test-Path 'flutter/lib/generated_bridge.freezed.dart')
    if ($needsBridge) {
        foreach ($program in @('cargo-expand', 'flutter_rust_bridge_codegen')) {
            if (-not (Get-Command $program -ErrorAction SilentlyContinue)) {
                $missing += "$program is needed to generate the Flutter bridge"
            }
        }
    }
    if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') {
        $missing += 'This personal packaging script currently targets Windows x64'
    }
    if ($missing.Count -gt 0) {
        throw ("Build prerequisites are missing:`n - " + ($missing -join "`n - ") +
            "`nSee docs/personal-build.md.")
    }
    if ($Check) {
        Write-Host 'Personal Windows x64 build prerequisites are available.'
        return
    }
    if ($Proxy) {
        $env:HTTP_PROXY = $Proxy
        $env:HTTPS_PROXY = $Proxy
    }
    $flutterVersion = (& flutter --version --machine | Out-String) | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0 -or $flutterVersion.frameworkVersion -ne '3.24.5') {
        throw 'Use Flutter 3.24.5 for this Windows x64 package and its matching RustDesk engine'
    }
    $gitCommand = (Get-Command git).Source
    $gitRoot = Split-Path (Split-Path $gitCommand)
    $env:PATH = (Join-Path $gitRoot 'usr/bin') + ';' + $env:PATH
    $gitBash = Join-Path $gitRoot 'usr/bin/bash.exe'
    if (Test-Path -LiteralPath $gitBash) {
        Invoke-Checked -Program $gitBash -Arguments @('--noprofile', '--norc', '-c',
            'export PATH=/mingw64/bin:/usr/bin:$PATH; git submodule update --init --recursive')
    } else {
        Invoke-Checked -Program git -Arguments @('submodule', 'update', '--init', '--recursive')
    }
    Push-Location flutter
    try {
        Invoke-Checked -Program flutter -Arguments @('pub', 'get')
    } finally {
        Pop-Location
    }
    if ($needsBridge) {
        $env:RUST_LOG = 'info'
        Invoke-Checked -Program flutter_rust_bridge_codegen -Arguments @(
            '--rust-input', './src/flutter_ffi.rs',
            '--dart-output', './flutter/lib/generated_bridge.dart',
            '--c-output', './flutter/macos/Runner/bridge_generated.h',
            '--llvm-path', (Split-Path $env:LIBCLANG_PATH)
        )
    }
    Invoke-Checked -Program flutter -Arguments @('precache', '--windows')
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $outputRoot = [IO.Path]::GetFullPath((Join-Path $repoRoot 'build/personal'))
    $outputDir = Join-Path $outputRoot $stamp
    New-Item -ItemType Directory -Path $outputDir -Force | Out-Null
    $engineArchive = Join-Path $outputDir 'windows-x64-release.zip'
    $engineArgs = @{
        Uri = 'https://github.com/rustdesk/engine/releases/download/main/windows-x64-release.zip'
        OutFile = $engineArchive
        UseBasicParsing = $true
    }
    if ($Proxy) { $engineArgs.Proxy = $Proxy }
    Invoke-WebRequest @engineArgs
    $engineDir = Join-Path $outputDir 'engine'
    Expand-Archive -LiteralPath $engineArchive -DestinationPath $engineDir
    $flutterCommand = (Get-Command flutter).Source
    $flutterRoot = Split-Path (Split-Path $flutterCommand)
    $engineCache = Join-Path $flutterRoot 'bin/cache/artifacts/engine/windows-x64-release'
    # The custom runtime must use snapshots generated by its own gen_snapshot.exe.
    Copy-Item -Path (Join-Path $engineDir '*') -Destination $engineCache -Force
    # Flutter caches artifact dependencies by engine.version, unchanged by this engine.
    $flutterBuildCache = Join-Path $repoRoot 'flutter/.dart_tool/flutter_build'
    if (Test-Path -LiteralPath $flutterBuildCache) {
        Get-ChildItem -LiteralPath $flutterBuildCache -Filter 'aot_elf_release.stamp' -File -Recurse |
            Remove-Item -Force
    }
    Invoke-Checked -Program python -Arguments @('build.py', '--flutter', '--personal', '--hwcodec', '--vram', '--skip-portable-pack')

    $bundle = [IO.Path]::GetFullPath((Join-Path $outputDir 'RustDeskPersonal'))
    New-Item -ItemType Directory -Path $bundle -Force | Out-Null
    Copy-Item -Path 'flutter/build/windows/x64/runner/Release/*' -Destination $bundle -Recurse
    Invoke-Checked -Program python -Arguments @('check-personal-snapshot.py', $bundle)

    # Optional printer payloads are omitted; virtual display support stays packaged.
    foreach ($item in @('drivers/RustDeskPrinterDriver', 'printer_driver_adapter.dll')) {
        $target = [IO.Path]::GetFullPath((Join-Path $bundle $item))
        if (-not $target.StartsWith($bundle + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
            throw 'Packaging path escaped the output directory'
        }
        if (Test-Path -LiteralPath $target) {
            Remove-Item -LiteralPath $target -Recurse -Force
        }
    }
    if (-not (Test-Path (Join-Path $bundle 'usbmmidd_v2/x64'))) {
        $archive = Join-Path $outputDir 'usbmmidd_v2.zip'
        $downloadArgs = @{
            Uri = 'https://github.com/rustdesk-org/rdev/releases/download/usbmmidd_v2/usbmmidd_v2.zip'
            OutFile = $archive
            UseBasicParsing = $true
        }
        if ($Proxy) { $downloadArgs.Proxy = $Proxy }
        Invoke-WebRequest @downloadArgs
        Expand-Archive -LiteralPath $archive -DestinationPath $bundle
    }
    if (-not (Test-Path (Join-Path $bundle 'dylib_virtual_display.dll'))) {
        throw 'The virtual display library is missing from the bundle'
    }
    Copy-Item -LiteralPath 'LICENCE' -Destination $bundle
    Invoke-Checked -Program python -Arguments @('-m', 'pip', 'install', '-r', 'libs/portable/requirements.txt')
    Invoke-Checked -Program python -Arguments @('libs/portable/generate.py', '-f', $bundle, '-o', 'libs/portable', '-e', 'rustdesk.exe')
    $portableExe = Join-Path $outputDir 'RustDeskPersonal.exe'
    Copy-Item -LiteralPath 'target/release/rustdesk-portable-packer.exe' -Destination $portableExe
    Invoke-Checked -Program python -Arguments @('check-personal-package.py', $bundle, $portableExe, 'libs/portable/data.bin')
    $currentExe = Join-Path $outputRoot 'RustDeskPersonal.exe'
    Move-Item -LiteralPath $portableExe -Destination $currentExe -Force
    foreach ($version in Get-ChildItem -LiteralPath $outputRoot -Directory |
            Where-Object { $_.Name -match '^\d{8}-\d{6}$' }) {
        Remove-PersonalVersion -Path $version.FullName
    }
    Write-Host "Portable EXE: $currentExe"
} finally {
    foreach ($name in $originalEnvironment.Keys) {
        if ($null -eq $originalEnvironment[$name]) {
            if (Test-Path -LiteralPath "Env:$name") {
                Remove-Item -LiteralPath "Env:$name"
            }
        } else {
            Set-Item -LiteralPath "Env:$name" -Value $originalEnvironment[$name]
        }
    }
    Pop-Location
}
