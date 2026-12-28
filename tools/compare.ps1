#requires -Version 7.4
# Rust Anything comparison. Reads no user settings and never touches a USB device.
param([switch]$RecordOnly)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$revision = '11bd494e2ae88a85f68acab33d2946f093cef8df'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$work = Join-Path $root ('.local\checks\' + [guid]::NewGuid().ToString('N'))
$repo = Join-Path $root '.local\OpenSynapse'
$null = New-Item -ItemType Directory -Force -Path "$work\reference","$work\run"

function New-InputCase([string[]]$Arguments) {
    $name = $Arguments -join '-'
    @{ name = $name.Substring(0, [Math]::Min(48, $name.Length)); args = $Arguments } | ConvertTo-Json -Compress
}

Push-Location $work
try {
    if (-not (Test-Path -LiteralPath "$repo\.git")) {
        $repo = "$work\upstream"
        git init -q $repo
        git -C $repo fetch --quiet --depth 1 https://github.com/A1mAssist/OpenSynapse.git $revision
    }

    # Export the pinned Git objects, never the upstream project's working files.
    git -C $repo archive -o "$work\protocols.zip" "${revision}:src/OpenSynapse.Windows/Protocols" -- `
        RazerFeatureReport.cs RazerHidStandardProtocol.cs RazerHidLightingProtocol.cs RazerHidMappingProtocol.cs `
        RazerHidMouseProtocol.cs RazerHidMouseProtocol.Parsing.cs RazerHidMouseProtocol.Polling.cs
    Expand-Archive -LiteralPath protocols.zip -DestinationPath protocols
    npx.cmd -y rust-anything@6.4.0 analyze protocols --lang csharp --json --out plan.json
    $summary = (Get-Content -Raw plan.json | ConvertFrom-Json).summary
    $summary | Format-List
    if ($summary.units -ne 7 -or $summary.parse_errors) { throw 'Incomplete C# analysis.' }

    # Select complete method bodies by line number at this exact revision. Compile
    # them in one partial class so the adapter can call private CreateExtended.
    Copy-Item -LiteralPath protocols\RazerFeatureReport.cs,"$PSScriptRoot\Reference.cs" -Destination reference
    $standard = Get-Content protocols\RazerHidStandardProtocol.cs
    $mouse = Get-Content protocols\RazerHidMouseProtocol.cs
    $read = Get-Content protocols\RazerHidMouseProtocol.Parsing.cs
    $poll = Get-Content protocols\RazerHidMouseProtocol.Polling.cs
    $mapping = Get-Content protocols\RazerHidMappingProtocol.cs
    $light = Get-Content protocols\RazerHidLightingProtocol.cs
    @(
        $standard[3..10]                       # namespace, request, constants
        $standard[254..263]                    # Arguments
        $standard[295..($standard.Count-1)]    # Create, enums, settings
        $mouse[47..48]                         # RazerHidMouseProtocol
        $mouse[81..104]                        # SetDpi
        $mouse[371..403]                       # encoders, DPI bounds, high/low bytes
        $read[87..91]                          # ParseBatteryPercent
        $poll[12..14]                          # PrefersHighRate
        $poll[41..80]                          # SetPollingRate
        $light[9]                              # BlackWidowV475
        $light[42..44]                         # WriteRegion
        $light[265..271]                       # WaveWireDirection
        $light[310..349]                       # CreateExtended
        '}'
        $mapping[24..46]                       # mapping class and constants
        $mapping[63..78]                       # GetAssignment, GetKeyAssignment
        $mapping[153..171]                     # SetAssignment, SetKeyAssignment
        $mapping[230..256]                     # CreateAssignmentRequest
        '}'
    ) | Set-Content reference\Methods.cs
    @'
<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <OutputType>Exe</OutputType>
    <TargetFramework>net9.0</TargetFramework>
    <ImplicitUsings>enable</ImplicitUsings>
    <Nullable>enable</Nullable>
  </PropertyGroup>
</Project>
'@ | Set-Content reference\Reference.csproj
    dotnet build reference\Reference.csproj -c Release -o run --nologo

    Set-Location run
    @(
        New-InputCase @('battery')
        foreach ($dpi in 99,100,250,255,256,300,800,1600,12500,20000,20001) {
            New-InputCase @('dpi','63',"$dpi")
        }
        foreach ($hz in 125,250,500,1000,2000) {
            New-InputCase @('poll','63',"$hz")
        }
        foreach ($device in 'mouse','keyboard') {
            foreach ($mode in 'Off','Spectrum','Static','BreathingSingle') {
                New-InputCase @('effect','63',$device,$mode,'A40CFF')
            }
            New-InputCase @('effect','159',$device,'Static','00FF00')
            New-InputCase @('effect','0',$device,'BreathingSingle','FF0000')
        }
        foreach ($device in 'mouse','keyboard','wireless') {
            $tx = if ($device -eq 'wireless') { '159' } else { '63' }
            foreach ($speed in 1,4) {
                New-InputCase @('effect',$tx,$device,'Reactive','A40CFF',"$speed")
            }
            if ($device -eq 'mouse') { continue }
            foreach ($direction in 1,2) {
                New-InputCase @('effect',$tx,$device,'Wave','000000','2',"$direction")
            }
            foreach ($speed in 1,3) {
                New-InputCase @('effect',$tx,$device,'StarlightDual','A40CFF',"$speed",'1','09EB81')
            }
        }
        # Compare request bytes only. No handle or hardware exchange.
        foreach ($layer in 0,1) {
            New-InputCase @('map','1','mouse','4',"$layer",'read')
            New-InputCase @('map','2','mouse','14',"$layer",'read')
            New-InputCase @('map','3','keyboard','17',"$layer",'read')
            New-InputCase @('map','5','keyboard','119',"$layer",'read')
        }
        New-InputCase @('map','1','mouse','4','0','hs','0C01')
        New-InputCase @('map','2','mouse','5','1','double','0B01')
        New-InputCase @('map','3','mouse','3','0','left','0134')
        New-InputCase @('map','4','mouse','9','1','dpi','0601')
        New-InputCase @('map','5','mouse','10','0','cycle','0607')
        New-InputCase @('map','2','mouse','11','1','clutch','0605032004E2')
        New-InputCase @('map','1','mouse','12','0','profile','0704')
        New-InputCase @('map','3','mouse','14','1','slot5','070305')
        New-InputCase @('map','4','mouse','4','0','turbo-button','0E03014D')
        New-InputCase @('map','1','mouse','5','1','turbo-key','0D001A008E')
        New-InputCase @('map','4','mouse','3','1','off','00')
        New-InputCase @('map','1','keyboard','112','0','hs','0C01')
        New-InputCase @('map','1','keyboard','119','1','F8','020041')
        New-InputCase @('map','3','keyboard','17','1','Z','02001A')
        New-InputCase @('map','3','keyboard','18','0','A','020014')
        New-InputCase @('map','5','keyboard','200','1','mute','0A00E2')
        New-InputCase @('map','2','keyboard','205','0','play','0A00CD')
        New-InputCase @('map','5','keyboard','40','1','shift-a','020214')
        New-InputCase @('map','3','keyboard','2','0','copy','020106')
        New-InputCase @('map','4','keyboard','48','0','back','0104')
        New-InputCase @('map','2','keyboard','103','1','next','0105')
        New-InputCase @('map','4','keyboard','119','0','off','00')
        $max = [Convert]::ToHexString([byte[]](0..79))
        foreach ($raw in '00000000','1F020780','3F020784','3F07048500','3F010085',
                 '3F030F840104','9F030F0401057F',"FF500F03$max",'00510000','FF0100050000',"3F500F03${max}01") {
            New-InputCase @('report',$raw)
        }
    ) | Set-Content -Encoding ascii inputs.jsonl

    npx.cmd -y rust-anything@6.4.0 app record . --no-traps --inputs inputs.jsonl -- dotnet Reference.dll
    if ($LASTEXITCODE) { throw 'Reference recording failed.' }
    $cases = Get-ChildItem rust\app-cases -Filter '*.stdout'
    if ($cases.Count -ne (Get-Content inputs.jsonl).Count) { throw 'Incomplete reference recording.' }
    foreach ($case in $cases) {
        $result = (Get-Content -Raw -LiteralPath $case.FullName).Trim()
        if ($result -cnotmatch '^(REJECT|[0-9A-F]{182}|[0-9A-F]{512})$') {
            throw "Unexpected reference output for $($case.Name)"
        }
    }
    if ($RecordOnly) { return }
    Set-Location -LiteralPath $root
    cargo build --locked --release --bin compare
    if ($LASTEXITCODE) { throw 'Rust build failed.' }
    Copy-Item -LiteralPath target\release\compare.exe -Destination "$work\run"
    Set-Location -LiteralPath "$work\run"
    npx.cmd -y rust-anything@6.4.0 app replay . --build './compare.exe'
    if ($LASTEXITCODE) { throw 'Rust replay failed.' }
} finally {
    Pop-Location
    Write-Output "Local comparison files: $work"
}
