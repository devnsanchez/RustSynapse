#requires -Version 7.4
# Entrée unique de signature pour le paquet Windows livré par ce dépôt.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Path,
    [Parameter(Mandatory)][string]$Version,
    [switch]$VerifyOnly
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($Version -cnotmatch '\A[0-9]+\.[0-9]+\.[0-9]+\z') { throw 'Version non reconnue.' }
$expected = "RustPilot-rustsynapse-$Version-windows-x64.msi"
$file = Get-Item -LiteralPath $Path -Force
if ($file.Name -cne $expected -or $file.PSIsContainer -or $file.Length -lt 4096 -or
    ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Installateur non reconnu.' }
$pin = $env:RUSTSUITE_SIGNER_SHA256
if (!$pin -or $pin -notmatch '\A[0-9a-f]{64}\z' -or $pin -match '\A0+\z') { throw 'Certificat public requis.' }
$ci = $env:GITHUB_ACTIONS -ceq 'true'
if ($ci -and ($env:GITHUB_REPOSITORY -cne 'devnsanchez/RustSynapse' -or
    $env:GITHUB_REF -cne 'refs/heads/main' -or $env:GITHUB_EVENT_NAME -cne 'workflow_dispatch' -or
    $env:RUNNER_ENVIRONMENT -cne 'github-hosted')) { throw 'Origine de fabrication refusée.' }
$kits = Get-ItemPropertyValue 'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots' -Name KitsRoot10
$tool = Get-ChildItem -Path (Join-Path $kits 'bin\10.*\x64\signtool.exe') -File |
    Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
if (!$tool) { throw 'SignTool indisponible.' }
$toolSig = Get-AuthenticodeSignature -LiteralPath $tool.FullName
if ($toolSig.Status -ne 'Valid' -or $toolSig.SignerCertificate.Subject -notmatch '(^|, )O=Microsoft Corporation(,|$)') {
    throw 'SignTool non vérifié.'
}
function Get-PublisherFingerprint($Certificate) {
    $Certificate.GetCertHashString([Security.Cryptography.HashAlgorithmName]::SHA256).ToLowerInvariant()
}
if (!$VerifyOnly) {
    if ((Get-AuthenticodeSignature -LiteralPath $file.FullName).Status -ne 'NotSigned') {
        throw 'Fichier déjà signé ou endommagé.'
    }
    if ($ci) {
        if ($env:RUSTSUITE_ESIGNER_ID -notmatch '\A[A-Za-z0-9._-]{1,128}\z' -or
            $env:RUSTSUITE_ESIGNER_STORE -notmatch '\A[^|\r\n]+\|[^\r\n]+\z' -or
            [string]::IsNullOrWhiteSpace($env:RUSTSUITE_ESIGNER_TOTP)) { throw 'Accès eSigner incomplet.' }
        $jar = Join-Path $env:RUNNER_TEMP 'rustsuite-jsign-7.7.jar'
        Invoke-WebRequest 'https://github.com/ebourg/jsign/releases/download/7.7/jsign-7.7.jar' -OutFile $jar
        if ((Get-FileHash -LiteralPath $jar).Hash -ne '61045bff112a523422fc0a8aa90b45c3606666608ad07b180809adc25dea4db1') {
            throw 'Outil de signature différent de la référence.'
        }
        $java = (Get-Command java.exe -CommandType Application | Select-Object -First 1).Source
        $options = @('-jar', $jar, 'sign', '--storetype', 'ESIGNER', '--alias', $env:RUSTSUITE_ESIGNER_ID,
            '--storepass', 'env:RUSTSUITE_ESIGNER_STORE', '--keypass', 'env:RUSTSUITE_ESIGNER_TOTP',
            '--alg', 'SHA-256', '--tsmode', 'RFC3161', '--tsaurl', 'http://ts.ssl.com')
        & $java @options $file.FullName *> $null
    } else {
        $cert = @(Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert | Where-Object {
            $_.HasPrivateKey -and (Get-PublisherFingerprint $_) -eq $pin -and
            $_.Subject -ne $_.Issuer -and $_.Verify()
        })
        if ($cert.Count -ne 1) { throw 'Certificat éditeur indisponible.' }
        & $tool.FullName sign /q /s My /sha1 $cert[0].Thumbprint /fd SHA256 /tr 'http://timestamp.digicert.com' /td SHA256 $file.FullName
    }
    if ($LASTEXITCODE) { throw 'Échec de la signature.' }
}
$guard = [IO.File]::Open($file.FullName, 'Open', 'Read', 'Read')
try {
    $s = Get-AuthenticodeSignature -LiteralPath $file.FullName
    if ($s.Status -ne 'Valid' -or $s.SignatureType -ne 'Authenticode' -or !$s.TimeStamperCertificate -or
        !$s.SignerCertificate -or $s.SignerCertificate.Subject -eq $s.SignerCertificate.Issuer -or
        (Get-PublisherFingerprint $s.SignerCertificate) -ne $pin -or
        '1.3.6.1.5.5.7.3.3' -notin @($s.SignerCertificate.EnhancedKeyUsageList.ObjectId)) {
        throw 'Signature, horodatage ou éditeur non conforme.'
    }
    & $tool.FullName verify /q /pa /all /tw $file.FullName | Out-Null
    if ($LASTEXITCODE) { throw 'Vérification de la signature impossible.' }
    (Get-FileHash -InputStream $guard -Algorithm SHA256).Hash.ToLowerInvariant()
} finally { $guard.Dispose() }
