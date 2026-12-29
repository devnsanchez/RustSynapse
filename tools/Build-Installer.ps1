#requires -Version 7.0
# Les fichiers à distribuer sont énumérés dans le manifeste WiX.
[CmdletBinding()]
param(
    [string]$Dist = (Join-Path $PSScriptRoot '..\update-out'),
    [string]$Output = (Join-Path $PSScriptRoot '..'),
    [string]$Wix,
    [string]$Archive
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$Dist = (Resolve-Path -LiteralPath $Dist).Path
$version = (Select-String -Path "$root\Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if ($version -notmatch '^\d{1,3}\.\d{1,3}\.\d{1,5}$') { throw 'Version MSI invalide.' }
$target = Join-Path $root 'target'
$null = [IO.Directory]::CreateDirectory($Output)
$msi = Join-Path $Output "RustPilot-rustsynapse-$version-windows-x64.msi"
if (!(Test-Path -LiteralPath "$Dist\RustSynapse.exe" -PathType Leaf)) { throw 'Programme absent.' }
if (!$Wix) {
    # Utiliser la version validée de WiX sans modifier les outils globaux de la machine.
    $tools = Join-Path $target ("wix-ci-" + [guid]::NewGuid().ToString('N'))
    [void][IO.Directory]::CreateDirectory($tools)
    $zip = Join-Path $tools 'wix.nupkg'
    $url = 'https://api.nuget.org/v3-flatcontainer/wix/5.0.2/wix.5.0.2.nupkg'
    $sha256 = 'f30ef0c74e2a986126539c5780be93ac24e8136eaf723b1937b26272703ae173'
    Invoke-WebRequest -Uri $url -OutFile $zip -MaximumRetryCount 3
    if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $sha256) {
        throw 'Empreinte du paquet NuGet WiX incorrecte.'
    }
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, $tools)
    $wix = Join-Path $tools 'tools\net6.0\any\wix.dll'
    if (!(Test-Path -LiteralPath $wix -PathType Leaf)) { throw 'WiX absent du paquet.' }
}
Copy-Item -LiteralPath "$root\LICENSE" -Destination $Dist
# Sources correspondantes AGPL, sans les profils ni les exécutables.
& git -C $root archive --format=zip "--output=$Dist\sources.zip" HEAD
if ($LASTEXITCODE) { throw 'Création des sources impossible.' }
$sources = [IO.Compression.ZipFile]::OpenRead((Join-Path $Dist 'sources.zip'))
try {
    if ($sources.Entries.FullName -match '^assets/.*\.(?:png|jpe?g)$') {
        throw 'Les photos locales sont exclues des sources distribuées.'
    }
    foreach ($required in 'src/product/art.rs','assets/RustSynapse.ico','rustpilot.json','LICENSE') {
        if (!$sources.GetEntry($required)) { throw "Source absente du paquet : $required" }
    }
} finally {
    $sources.Dispose()
}
& dotnet $Wix build "$PSScriptRoot\Windows.wxs" -arch x64 -d "Version=$version" -d "Root=$root" -d "Dist=$Dist" -pdbtype none -o $msi
if ($LASTEXITCODE -or !(Test-Path -LiteralPath $msi)) { throw 'Échec de création du MSI.' }
Get-FileHash -LiteralPath $msi
