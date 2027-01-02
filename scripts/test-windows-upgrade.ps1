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
$setup = (Get-Item "$Directory/*setup.exe").FullName
function Assert-Installed {
    if ((Get-FileHash $exe).Hash -ne (Get-FileHash "$Directory/*portable.exe").Hash) { throw 'Wrong installed EXE' }
    foreach ($file in @('DEPENDENCIES.txt','THIRD_PARTY_NOTICES.md','assets\fonts\Inter-LICENSE.txt','assets\fonts\DejaVu-LICENSE.txt','vendor\oracle-rs\LICENSE-MIT','vendor\oracle-rs\LICENSE-APACHE')) {
        if (!(Test-Path "$install\$file")) { throw "Missing installed notice $file" }
    }
    foreach ($shortcut in @($desktop, "$menu\Voad.lnk")) {
        $link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
        if ($link.TargetPath -ne $exe) { throw 'Wrong shortcut target' }
    }
}
function Uninstall-TestCopy {
    Invoke-Checked "$install\Uninstall.exe" '/S'
    for ($attempt = 0; $attempt -lt 60; $attempt++) {
        if (!(Test-Path $install) -and !(Test-Path $desktop) -and !(Test-Path $menu)) { return }
        Start-Sleep -Milliseconds 250
    }
    throw 'Uninstall incomplete'
}
Invoke-Checked $setup "/S /D=$install"
Assert-Installed
Uninstall-TestCopy
'PASS clean install, notices, shortcuts and uninstall'
Invoke-Checked $Previous "/S /D=$install"
if ((Get-FileHash $exe).Hash -ne '71c1dcb4443ec53bb65300b4aac6c9b2787f23c52362192da17f4ba9c349c312') {
    throw 'Unexpected installed v1.4.56 executable'
}
# v1.4.56 itself can fail during Rust startup on Server 2022. Seed the
# previous SQLite schema with a sanitized record from that release instead.
New-Item -Type Directory -Force -Path $data | Out-Null
$fixture = Join-Path $PSScriptRoot '..\tests\fixtures\login-1.4.56.json'
@'
import json, sqlite3, sys
record = json.load(open(sys.argv[2], encoding='utf-8'))
with sqlite3.connect(sys.argv[1]) as db:
    db.execute("CREATE TABLE saved_connections (id TEXT PRIMARY KEY, payload TEXT NOT NULL, relative_position INTEGER NOT NULL DEFAULT 0)")
    db.execute("INSERT INTO saved_connections VALUES (?,?,?)", (record['id'], json.dumps(record), record['relative_position']))
'@ | python - $db $fixture
if ($LASTEXITCODE -ne 0) { throw 'Cannot seed legacy profile' }
'select 7 from dual;' | Set-Content -LiteralPath $sheet
Copy-Item -LiteralPath $data -Destination $backup -Recurse
$prior = (Get-FileHash $db).Hash
$editor = (Get-FileHash $sheet).Hash
Invoke-Checked $setup "/S /D=$install"
Assert-Installed
if ((Get-FileHash $db).Hash -ne $prior) { throw 'Upgrade changed profile database' }
Invoke-Checked $exe 'doctor'
function Assert-Profile([string]$Path) {
    @'
import sqlite3, sys, json
db = sqlite3.connect(sys.argv[1])
row = db.execute("SELECT payload FROM saved_connections WHERE id='qa-upgrade'").fetchone()
if not row or json.loads(row[0]) != json.load(open(sys.argv[2], encoding='utf-8')):
    raise SystemExit('Profile contents differ')
if db.execute("PRAGMA integrity_check").fetchone()[0] != "ok":
    raise SystemExit('SQLite integrity check failed')
db.close()
'@ | python - $Path $fixture
    if ($LASTEXITCODE -ne 0) { throw 'Profile verification failed' }
}
Assert-Profile $db
$updated = (Get-FileHash $db).Hash
Uninstall-TestCopy
if ((Get-FileHash $db).Hash -ne $updated -or (Get-FileHash $sheet).Hash -ne $editor) { throw 'Data lost' }
$restore = Join-Path $env:RUNNER_TEMP 'restore'
New-Item -Type Directory $restore | Out-Null
Copy-Item -LiteralPath $backup -Destination "$restore\voad-data" -Recurse
Copy-Item "$Directory/*portable.exe" -Destination "$restore\voad-portable.exe"
if ((Get-FileHash "$restore\voad-data\voad_user.db").Hash -ne $prior) { throw 'Restore mismatch' }
Invoke-Checked "$restore\voad-portable.exe" 'doctor'
Assert-Profile "$restore\voad-data\voad_user.db"
if ((Get-FileHash "$restore\voad-data\example.sql").Hash -ne $editor) { throw 'Worksheet mismatch' }
'PASS upgrade from v1.4.56, shortcuts, doctor, uninstall, data retention and portable restore'
