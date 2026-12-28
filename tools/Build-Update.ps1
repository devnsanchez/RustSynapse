#requires -Version 7.0
# Windows x64 CI. Build from a clean checkout and leave packaging to the workflow.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$previousFlags = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location -LiteralPath $root
try {
    $flags = @()
    if ($previousFlags) { $flags += $previousFlags }
    elseif ($env:RUSTFLAGS) { $flags += -split $env:RUSTFLAGS }
    foreach ($path in @($env:USERPROFILE,$env:CARGO_HOME,$env:RUSTUP_HOME,$root)) {
        if (!$path) { continue }
        $prefix = $path.TrimEnd('\','/')
        $flags += "--remap-path-prefix=$prefix=/src"
        $flags += "--remap-path-prefix=$($prefix.Replace('\', '/'))=/src"
    }
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    $outDir = Join-Path $root 'update-out'
    if (Test-Path -LiteralPath $outDir) {
        $dir = Get-Item -LiteralPath $outDir -Force
        if (!$dir.PSIsContainer -or ($dir.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            (Get-ChildItem -LiteralPath $outDir -Force | Select-Object -First 1)) {
            throw 'Expected an empty update-out directory.'
        }
    }
    $target = 'x86_64-pc-windows-msvc'
    & cargo.exe build --release --locked --bin rustsynapse --target $target --target-dir target
    if ($LASTEXITCODE -ne 0) { throw 'RustSynapse release build failed.' }
    $null = [IO.Directory]::CreateDirectory($outDir)
    $exe = Get-Item -LiteralPath "target\$target\release\rustsynapse.exe"
    $payload = [Text.Encoding]::UTF8.GetString([IO.File]::ReadAllBytes($exe.FullName)).Replace([string][char]0, '').Replace('\','/')
    if ($payload -match '[A-Za-z]:/+(?:Users|Documents and Settings)/') { throw 'Chemin de profil détecté dans le programme.' }
    if ($exe.VersionInfo.OriginalFilename -cne 'RustSynapse.exe' -or
        $exe.VersionInfo.ProductName -cne 'RustSynapse' -or
        $exe.VersionInfo.FileDescription -cne 'RustSynapse') { throw 'Identité Windows inattendue.' }
    Copy-Item -LiteralPath $exe.FullName -Destination "$outDir\RustSynapse.exe"
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previousFlags
    Pop-Location
}
