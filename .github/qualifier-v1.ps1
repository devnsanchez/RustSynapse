#requires -Version 7.4
# Appeler une fois par job GitHub hébergé windows-2025, sans jeton dans le step.
# Un job neuf et un autre avec la précédente version publique pour chaque produit.
# Les deux fichiers sont déjà téléchargés. Aucun client ni désinstalleur n'est lancé.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('rustsynapse')][string]$App,
    [Parameter(Mandatory)][ValidateSet('fresh','upgrade')][string]$Mode,
    [Parameter(Mandatory)][string]$Package,
    [Parameter(Mandatory)][string]$Sha256,
    [Parameter(Mandatory)][string]$Version,
    [Parameter(Mandatory)][string]$ExeSha256,
    [string]$PreviousPackage,
    [string]$PreviousSha256,
    [string]$PreviousVersion
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (!$IsWindows -or ![Environment]::Is64BitProcess -or
    $env:CI -cne 'true' -or $env:GITHUB_ACTIONS -cne 'true' -or
    $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:RUNNER_OS -cne 'Windows' -or
    $env:RUNNER_ARCH -cne 'X64' -or (Get-CimInstance Win32_OperatingSystem).ProductType -ne 3 -or
    [Environment]::OSVersion.Version.Build -ne 26100 -or
    $env:GITHUB_REPOSITORY -cnotmatch '^devnsanchez/RustSynapse$' -or
    $env:GITHUB_REF -cne 'refs/heads/main' -or $env:GITHUB_EVENT_NAME -cne 'workflow_dispatch' -or
    $env:GITHUB_SHA -cnotmatch '^[0-9a-f]{40}$' -or $env:GITHUB_RUN_ID -notmatch '^[0-9]+$' -or
    !$env:RUNNER_TEMP -or !$env:GITHUB_WORKSPACE -or $env:GH_TOKEN -or $env:GITHUB_TOKEN) {
    throw 'Ce banc exige un job GitHub hébergé windows-2025 sur la branche principale, sans jeton.'
}

# Ne jamais laisser un chemin ou un condensat de workflow choisir à lui seul un EXE.
$case = @{
    Name='RustSynapse'; Binary='RustSynapse.exe'; Data='RustSynapse'
    Key='RustPilot\Installations\rustsynapse'; Upgrade='{41EE7C58-C82A-5366-A125-AA63C34FB950}'
    Old='0.10.9'; Baseline='09ad8ea55470a7263da73b25749e0c14aab67f5b6b07b6916de154e745532bd1'
    Setup='feeafbeff42376c375195072b67feec4e010fabd85013bde990791dc56fcce0f'
    Exe='5ae00998f5caa274a9e0ee71d0d451958c0aabf790dcd44a8c02add478cc51ff'
}
$upgrade = $Mode -eq 'upgrade'
$msi = $case.ContainsKey('Upgrade')
if ($Version -cne '1.0.0' -or $Sha256 -ne $case.Setup -or $ExeSha256 -ne $case.Exe) {
    throw 'Version ou empreinte hors du périmètre validé.'
}
if ($upgrade) {
    if (!$PreviousPackage -or $PreviousVersion -cne $case.Old -or $PreviousSha256 -ne $case.Baseline) {
        throw 'Référence publique antérieure incorrecte.'
    }
} elseif ($PreviousPackage -or $PreviousVersion -or $PreviousSha256) {
    throw 'Aucune référence antérieure en installation neuve.'
}

function Assert-PlainPath([string]$Path) {
    $entry = Get-Item -LiteralPath $Path -Force
    while ($entry) {
        if ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Lien de fichiers interdit.' }
        $entry = if ($entry -is [IO.DirectoryInfo]) { $entry.Parent } else { $entry.Directory }
    }
}

function Open-PinnedPackage([string]$Path, [string]$Digest) {
    $extension = if ($msi) { '.msi' } else { '.exe' }
    if ($Path -notmatch '^[a-z]:\\[^:]+$' -or [IO.Path]::GetExtension($Path) -ne $extension) {
        throw 'Fichier local absolu requis.'
    }
    $resolved = (Get-Item -LiteralPath $Path -Force).FullName
    $roots = @($env:RUNNER_TEMP, $env:GITHUB_WORKSPACE)
    if (!($roots | Where-Object { $resolved.StartsWith([IO.Path]::GetFullPath($_).TrimEnd('\') + '\', 'OrdinalIgnoreCase') })) {
        throw 'Paquet hors des répertoires du job.'
    }
    Assert-PlainPath $resolved
    $stream = [IO.File]::Open($resolved, 'Open', 'Read', 'Read')
    try {
        if ((Get-FileHash -InputStream $stream -Algorithm SHA256).Hash -ne $Digest) { throw 'Empreinte du paquet incorrecte.' }
        return $stream
    } catch { $stream.Dispose(); throw }
}

function Get-MsiIdentity([string]$Path, [string]$ExpectedVersion) {
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $db = $null
    try {
        $db = $installer.OpenDatabase($Path, 0)
        if ($db.SummaryInformation(0).Property(7) -cnotmatch '^x64;') { throw 'Architecture MSI incorrecte.' }
        $view = $db.OpenView('SELECT `Property`,`Value` FROM `Property`')
        $properties = @{}
        try {
            [void]$view.Execute()
            while ($row = $view.Fetch()) { $properties[$row.StringData(1)] = $row.StringData(2) }
        } finally { [void]$view.Close() }
        if ($properties.ProductName -cne $case.Name -or $properties.UpgradeCode -ne $case.Upgrade -or
            $properties.ProductVersion -cne $ExpectedVersion -or $properties.MSIRESTARTMANAGERCONTROL -ne 'Disable' -or
            $properties.ProductCode -notmatch '^\{[a-f0-9-]{36}\}$' -or $properties['ALLUSERS']) {
            throw 'Identité ou portée MSI incorrecte.'
        }
        $customAction = $false
        $view = $db.OpenView('SELECT `Name` FROM `_Tables`')
        try {
            [void]$view.Execute()
            while ($row = $view.Fetch()) {
                if ($row.StringData(1) -eq 'CustomAction') { $customAction = $true }
                if ($row.StringData(1) -in 'ServiceControl','ServiceInstall','SelfReg','BindImage','Binary') {
                    throw 'Composant actif inattendu dans le MSI.'
                }
            }
        } finally { [void]$view.Close() }
        if ($customAction) { throw 'Action MSI inattendue.' }
        $view = $db.OpenView('SELECT `Name`,`Data` FROM `Icon`')
        try {
            [void]$view.Execute()
            $row = $view.Fetch()
            if (!$row -or $row.StringData(1) -cne $properties.ARPPRODUCTICON) { throw 'Icône MSI introuvable.' }
            $size = $row.DataSize(2)
            if ($size -le 0 -or $size -gt 2097152) { throw 'Taille de ressource invalide.' }
            $bytes = [Text.Encoding]::Latin1.GetBytes($row.ReadStream(2, $size, 1))
            if ($bytes.Length -ne $size -or $view.Fetch()) { throw 'Flux de ressource invalide.' }
            $icon = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
        } finally { [void]$view.Close() }
        return @{ Code=$properties.ProductCode; Icon=$icon }
    } finally {
        if ($db) { [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($db) }
        [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($installer)
    }
}

$local = [Environment]::GetFolderPath('LocalApplicationData')
if (!$local -or $local -ne $env:LOCALAPPDATA) { throw 'Environnement de test incorrect.' }
$directory = Join-Path $local "Programs\$($case.Name)"
$binary = Join-Path $directory $case.Binary
$dataDir = Join-Path $local $case.Data
$windowsInstaller = New-Object -ComObject WindowsInstaller.Installer
$registry = "HKCU:\Software\$($case.Key)"
$linkName = "$($case.Name).lnk"
$links = @(Join-Path ([Environment]::GetFolderPath('Programs')) $linkName)
$empty = @($directory, $dataDir, $registry)
foreach ($path in ($empty + $links)) {
    if (Test-Path -LiteralPath $path) { throw 'État initial non vierge.' }
}

function Assert-Shortcut([string]$Path, [string]$MsiIconHash) {
    if (!(Test-Path -LiteralPath $Path -PathType Leaf)) { throw 'Raccourci absent.' }
    Assert-PlainPath $Path
    # Lecture seule du lien existant. Ne pas appeler Save ni ouvrir sa cible.
    $shell = New-Object -ComObject WScript.Shell
    $link = $null
    try {
        $link = $shell.CreateShortcut($Path)
        if ($link.TargetPath -ne $binary -or $link.Arguments) { throw 'Cible du raccourci incorrecte.' }
        $icon = [Environment]::ExpandEnvironmentVariables([string]$link.IconLocation)
        if ($icon -match ',\s*(-?\d+)$' -and [int]$Matches[1] -ne 0) { throw 'Index incorrect.' }
        $icon = ($icon -replace ',\s*0$','').Trim('"')
        if ($MsiIconHash) {
            if (!$icon -or (Get-FileHash -LiteralPath $icon).Hash -ne $MsiIconHash) {
                throw 'Icône du raccourci différente de celle du MSI.'
            }
        } elseif ($icon -and $icon -ne $binary) { throw 'Icône NSIS étrangère à la cible.' }
    } finally {
        if ($link) { [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($link) }
        [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($shell)
    }
}

function Assert-Closed {
    if ((Get-Process -Name ([IO.Path]::GetFileNameWithoutExtension($case.Binary)) -ErrorAction SilentlyContinue) -or
        (Get-Event -SourceIdentifier $watch -ErrorAction SilentlyContinue)) {
        throw 'Démarrage du client détecté.'
    }
}

function Install-CheckedPackage([IO.FileStream]$Stream, [string]$ExpectedVersion, [string]$ExpectedDigest) {
    Assert-Closed
    $file = $Stream.Name
    $iconDigest = ''
    if ($msi) {
        $identity = Get-MsiIdentity $file $ExpectedVersion
        $iconDigest = $identity.Icon
        $productCode = $identity.Code
        if ($windowsInstaller.ProductState($productCode) -ne -1) { throw 'Code de produit déjà installé.' }
        $tool = Join-Path $env:SystemRoot 'System32\msiexec.exe'
        $arguments = @('/i', ('"' + $file + '"'), '/qn', '/norestart', 'REBOOT=ReallySuppress', 'MSIRESTARTMANAGERCONTROL=Disable')
    }
    $setup = Start-Process -FilePath $tool -ArgumentList $arguments -WindowStyle Hidden -Wait -PassThru
    if ($setup.ExitCode -ne 0) { throw "Échec de l’installation, code $($setup.ExitCode)." }
    Assert-Closed
    # La clé Uninstall de HKCU ne recense pas tous les produits MSI par utilisateur.
    $family = @($windowsInstaller.RelatedProducts($case.Upgrade))
    if ($family.Count -ne 1 -or $family[0] -ne $productCode -or
        $windowsInstaller.ProductState($productCode) -ne 5 -or
        $windowsInstaller.ProductInfo($productCode, 'ProductName') -cne $case.Name -or
        $windowsInstaller.ProductInfo($productCode, 'VersionString') -cne $ExpectedVersion) {
        throw 'Version ou nom incorrect dans les programmes installés.'
    }
    if ($msi) {
        if ((Get-ItemPropertyValue -LiteralPath $registry -Name Version) -cne $ExpectedVersion -or
            (Get-ItemPropertyValue -LiteralPath $registry -Name StartMenu) -ne 1) { throw 'Registre MSI incohérent.' }
    }
    Assert-PlainPath $binary
    $info = [Diagnostics.FileVersionInfo]::GetVersionInfo($binary)
    $hash = (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash
    if ($info.ProductName -cne $case.Name -or $info.ProductVersion -cne $ExpectedVersion -or
        ($ExpectedDigest -and $ExpectedDigest -ne $hash)) { throw 'Version ou empreinte installée incorrecte.' }
    foreach ($path in $links) { Assert-Shortcut $path $iconDigest }
    Write-Host "$App $ExpectedVersion EXE SHA256 $hash / $($links.Count) raccourci(s) conforme(s)"
    return $productCode
}

$watch = 'qualification-' + [guid]::NewGuid().ToString('N')
$next = Open-PinnedPackage $Package $case.Setup
$old = $null
$subscribed = $false
try {
    if ($upgrade) { $old = Open-PinnedPackage $PreviousPackage $case.Baseline }
    # Observation passive des démarrages, y compris d'un processus déjà terminé.
    $null = Register-CimIndicationEvent -SourceIdentifier $watch -Query "SELECT * FROM Win32_ProcessStartTrace WHERE ProcessName='$($case.Binary)'"
    $subscribed = $true
    if ($upgrade) {
        $previousKey = Install-CheckedPackage $old $PreviousVersion ''
        [void][IO.Directory]::CreateDirectory($dataDir)
        Assert-PlainPath $dataDir
        $profileFiles = 'profil-fictif.json'
        $markers = @{}
        foreach ($name in $profileFiles) {
            $marker = Join-Path $dataDir $name
            if (Test-Path -LiteralPath $marker) {
                throw 'Profil déjà présent.'
            }
            $sample = @{ qualification = [guid]::NewGuid().ToString('N') } | ConvertTo-Json -Compress
            [IO.File]::WriteAllText($marker, $sample)
            $markers[$marker] = (Get-FileHash -LiteralPath $marker).Hash
        }
    }
    $currentKey = Install-CheckedPackage $next $Version $case.Exe
    if ($upgrade) {
        if ($msi -and ($previousKey -eq $currentKey -or ($windowsInstaller.ProductState($previousKey) -ne -1))) {
            throw 'Ancienne version MSI encore enregistrée.'
        }
        foreach ($marker in $markers.Keys) {
            Assert-PlainPath $marker
            if ((Get-FileHash -LiteralPath $marker).Hash -ne $markers[$marker]) { throw 'Profil fictif altéré.' }
        }
        Write-Host "Mise à niveau depuis $PreviousVersion, témoins du profil conservés."
    }
    Start-Sleep -Seconds 2
    Assert-Closed
    Write-Host "$App $Mode $Version $Sha256 OK (Windows Server $([Environment]::OSVersion.Version))"
} finally {
    if ($subscribed) { Unregister-Event -SourceIdentifier $watch }
    if ($old) { $old.Dispose() }
    $next.Dispose()
}
