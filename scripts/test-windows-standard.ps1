# Disposable, Microsoft-hosted VM only. Check the portable path as an ordinary local user.
param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'Requires a disposable GitHub-hosted VM'
}
$username = 'VoadQA' + [guid]::NewGuid().ToString('N').Substring(0,8)
$root = Join-Path $env:PUBLIC $username
$password = ConvertTo-SecureString ('Tmp!9' + [guid]::NewGuid().ToString('N')) -AsPlainText -Force
$account = New-LocalUser -Name $username -Password $password -AccountExpires (Get-Date).AddHours(1)
try {
    $users = Get-LocalGroup -SID 'S-1-5-32-545'
    if ($account.SID.Value -notin (Get-LocalGroupMember $users.Name).SID.Value) {
        Add-LocalGroupMember -Group $users.Name -Member $account
    }
    $admins = Get-LocalGroup -SID 'S-1-5-32-544'
    if ($account.SID.Value -in (Get-LocalGroupMember $admins.Name).SID.Value) { throw 'Unexpected admin' }
    New-Item -Type Directory $root | Out-Null
    & icacls $root /grant "*$($account.SID.Value):(OI)(CI)M"
    if ($LASTEXITCODE) { throw 'Cannot prepare writable portable directory' }
    $binary = Join-Path $root 'voad-portable.exe'
    Copy-Item -LiteralPath $Exe -Destination $binary
    $credential = [pscredential]::new("$env:COMPUTERNAME\$username", $password)
    $process = Start-Process -FilePath $binary -Credential $credential -LoadUserProfile -WorkingDirectory $root -ArgumentList 'doctor' -Wait -PassThru
    if ($process.ExitCode -ne 0 -or !(Test-Path "$root\voad-data\voad_user.db")) {
        throw "Standard user launch failed with exit $($process.ExitCode)"
    }
    'PASS portable doctor created a profile as a non-administrator'
} finally {
    Remove-LocalUser -SID $account.SID
    if (Test-Path $root) { Remove-Item -LiteralPath $root -Recurse -Force }
}
