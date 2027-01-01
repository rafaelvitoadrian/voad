# Run on a clean, English-language Windows machine against the complete release directory.
param([Parameter(Mandatory)][string]$Directory, [switch]$RequireTrusted)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $Directory).Path
$manifest = Join-Path $root 'SHA256SUMS.txt'
$files = @{}
foreach ($line in Get-Content -LiteralPath $manifest) {
    if ($line -notmatch '^([0-9a-f]{64})  (voad-v\d+\.\d+\.\d+(?:-rc\.[1-9]\d*)?-(windows-x64-(portable\.(exe|zip)|setup\.exe)|linux-x64\.tar\.gz)|voad-codesign-public\.cer)$') {
        throw 'Invalid release manifest'
    }
    $files.Add($Matches[2], $Matches[1])
}
$versions = @($files.Keys | Where-Object { $_ -like 'voad-v*' } | ForEach-Object { $_ -replace '^voad-(v[^-]+(?:-rc\.[0-9]+)?)-(?:windows|linux)-.*$', '$1' } | Sort-Object -Unique)
if ($versions.Count -ne 1) { throw 'Missing version or mixed packages' }
foreach ($suffix in 'windows-x64-portable.exe','windows-x64-setup.exe','windows-x64-portable.zip','linux-x64.tar.gz') {
    if (!$files.ContainsKey("voad-$($versions[0])-$suffix")) { throw "Missing $suffix" }
}
$files.Add('SHA256SUMS.txt', (Get-FileHash $manifest).Hash)
Update-MpSignature
$mp = Get-MpComputerStatus
if (!$mp.AntivirusEnabled -or !$mp.AMServiceEnabled -or $mp.AntivirusSignatureAge -gt 1) {
    throw 'Active Microsoft Defender with current signatures required'
}
$scanner = Join-Path $env:ProgramFiles 'Windows Defender\MpCmdRun.exe'
"UTC $([DateTime]::UtcNow.ToString('o')) Defender engine $($mp.AMEngineVersion) definitions $($mp.AntivirusSignatureVersion) updated $($mp.AntivirusSignatureLastUpdated)"
$executables = 0
foreach ($name in ($files.Keys | Sort-Object)) {
    $path = Join-Path $root $name
    if ((Get-FileHash -LiteralPath $path).Hash -ne $files[$name]) { throw "Hash mismatch $name" }
    $output = & $scanner -Scan -ScanType 3 -File $path -DisableRemediation 2>&1
    if ($LASTEXITCODE -ne 0 -or ($output -join ' ') -notmatch 'found no threats' -or
        ($output -join ' ') -match 'skipped|excluded|failed') { throw "Failed or inconclusive Defender scan $name" }
    if ((Get-FileHash -LiteralPath $path).Hash -ne $files[$name]) { throw "File changed $name" }
    "Defender OK $name SHA256 $($files[$name])"
    if ($name -like '*.exe') {
        $executables++
        $sig = Get-AuthenticodeSignature -LiteralPath $path
        $chain = [Security.Cryptography.X509Certificates.X509Chain]::new()
        if (!$sig.SignerCertificate) { throw "Unsigned $name" }
        $trusted = $chain.Build($sig.SignerCertificate)
        "Authenticode $name status=$($sig.Status) chain=$trusted signer=$($sig.SignerCertificate.Subject) timestampAuthority=$($sig.TimeStamperCertificate.Subject)"
        $chain.Dispose()
        if ($RequireTrusted -and (!$trusted -or $sig.Status -ne 'Valid' -or !$sig.TimeStamperCertificate)) {
            throw "Trusted timestamped publisher required for $name"
        }
    }
}
if ($executables -ne 2 -or $files.Count -lt 5) { throw 'Incomplete release' }
