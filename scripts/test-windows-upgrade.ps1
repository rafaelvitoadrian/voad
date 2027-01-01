# Disposable GitHub runner only. Never touch an existing installation or user profile.
param([Parameter(Mandatory)][string]$Directory, [Parameter(Mandatory)][string]$Previous)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'Requires a disposable GitHub-hosted VM'
}
$install = Join-Path $env:RUNNER_TEMP ('VoadTest-' + [guid]::NewGuid().ToString())
$data = Join-Path $env:APPDATA 'Voad'
$desktop = Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) 'Voad.lnk'
$menu = Join-Path ([Environment]::GetFolderPath('Programs')) 'Voad'
foreach ($item in @('HKLM:\Software\Voad', 'HKLM:\Software\WOW6432Node\Voad', $desktop, $data, $menu, $install)) {
    if (Test-Path -LiteralPath $item) { throw 'Refusing to modify existing VOAD installation' }
}
function Invoke-Checked([string]$Binary, [string]$Arguments) {
    $process = Start-Process -FilePath $Binary -ArgumentList $Arguments -Wait -PassThru -RedirectStandardOutput "$env:RUNNER_TEMP\check-out.txt" -RedirectStandardError "$env:RUNNER_TEMP\check-err.txt"
    if ($process.ExitCode -ne 0) { throw "Process exited with $($process.ExitCode)" }
}
if ((Get-FileHash -LiteralPath $Previous).Hash -ne '5b9d208c612575456d8f57d3ce1b32a1c57eb6e1e91e4a1f8919d5f0f9a71d98') {
    throw 'Unexpected v1.4.56 installer'
}
$exe = Join-Path $install 'voad.exe'
$db = Join-Path $data 'voad_user.db'
$sheet = Join-Path $data 'example.sql'
$backup = Join-Path $env:RUNNER_TEMP 'voad-backup'
Invoke-Checked $Previous "/S /D=$install"
Invoke-Checked $exe 'doctor'
'select 7 from dual;' | Set-Content -LiteralPath $sheet
Copy-Item -LiteralPath $data -Destination $backup -Recurse
$prior = (Get-FileHash $db).Hash
$editor = (Get-FileHash $sheet).Hash
$setup = (Get-Item "$Directory/*setup.exe").FullName
Invoke-Checked $setup "/S /D=$install"
if ((Get-FileHash $exe).Hash -ne (Get-FileHash "$Directory/*portable.exe").Hash) { throw 'Upgrade EXE mismatch' }
if ((Get-FileHash $db).Hash -ne $prior) { throw 'Upgrade changed profile database' }
foreach ($shortcut in @($desktop, "$menu\Voad.lnk")) {
    $link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
    if ($link.TargetPath -ne $exe) { throw 'Wrong shortcut target' }
}
Invoke-Checked $exe 'doctor'
$updated = (Get-FileHash $db).Hash
Invoke-Checked "$install\Uninstall.exe" '/S'
if ((Test-Path $exe) -or (Test-Path $desktop) -or (Test-Path "$menu\Voad.lnk")) { throw 'Uninstall incomplete' }
if ((Get-FileHash $db).Hash -ne $updated -or (Get-FileHash $sheet).Hash -ne $editor) { throw 'Data lost' }
$restore = Join-Path $env:RUNNER_TEMP 'restore'
New-Item -Type Directory $restore | Out-Null
Copy-Item -LiteralPath $backup -Destination "$restore\voad-data" -Recurse
Copy-Item "$Directory/*portable.exe" -Destination "$restore\voad-portable.exe"
if ((Get-FileHash "$restore\voad-data\voad_user.db").Hash -ne $prior) { throw 'Restore mismatch' }
Invoke-Checked "$restore\voad-portable.exe" 'doctor'
if ((Get-FileHash "$restore\voad-data\example.sql").Hash -ne $editor) { throw 'Worksheet mismatch' }
'PASS upgrade from v1.4.56, shortcuts, doctor, uninstall, data retention and portable restore'
