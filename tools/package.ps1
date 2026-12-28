#requires -Version 7.4
# Builds the per-user Windows installer with the corresponding Rust sources.
# -ArchiveInstalled only bundles an already built and deployed pair with matching
# hashes. Use it after the normal tests and hardware checks on the live build.
[CmdletBinding()]
param([switch]$ArchiveInstalled)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$previousFlags = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location $root
try {
    # Keep absolute user and workspace paths out of Rust panic locations, including dependencies.
    $flags = @(
        if ($previousFlags) { $previousFlags }
        elseif ($env:RUSTFLAGS) { $env:RUSTFLAGS -split '\s+' | Where-Object { $_ } }
        "--remap-path-prefix=$env:USERPROFILE=/user"
        "--remap-path-prefix=$root=/rustsynapse"
    )
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    if (!$ArchiveInstalled) {
        cargo fmt --all -- --check
        cargo clippy --locked --release --all-targets --all-features -- -D warnings
        cargo test --locked --release --all-targets
        cargo build --locked --release --bin rustsynapse
    }
    $meta = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
    $version = $meta.packages[0].version
    $dist = Join-Path $root 'dist'
    $null = New-Item -ItemType Directory -Force -Path $dist
    $bin = Join-Path $dist 'RustSynapse.exe'
    $built = Join-Path $meta.target_directory 'release\rustsynapse.exe'
    $data = [IO.File]::ReadAllBytes($built)
    foreach ($encoding in [Text.Encoding]::UTF8, [Text.Encoding]::Unicode) {
        if ($encoding.GetString($data) -match '(?i)[a-z]:[\\/]Users[\\/]') {
            throw 'The binary still contains a Windows user path.'
        }
    }
    if ($ArchiveInstalled) {
        if ((Get-FileHash -LiteralPath $bin).Hash -ne (Get-FileHash -LiteralPath $built).Hash) {
            throw 'The installed application differs from the release build.'
        }
        $stamp = (Get-Item -LiteralPath $built).LastWriteTimeUtc
        $parts = Get-ChildItem -LiteralPath 'src','assets','Cargo.toml','Cargo.lock','build.rs','rustpilot.json' -Recurse -File
        if ($parts | Where-Object LastWriteTimeUtc -GT $stamp) {
            throw 'The release build predates a source file.'
        }
    } else {
        Copy-Item -LiteralPath $built -Destination $bin
    }
    if (git status --porcelain --untracked-files=normal) { throw 'Commit the matching sources before distribution.' }
    & "$PSScriptRoot\Build-Installer.ps1" -Dist $dist -Output $dist
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previousFlags
    Pop-Location
}
