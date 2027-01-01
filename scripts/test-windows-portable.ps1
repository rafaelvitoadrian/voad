# Run only after hash, signature and antivirus checks on an isolated Windows VM.
param([Parameter(Mandatory)][string]$Zip, [Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = 'Stop'
$root = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
New-Item -Type Directory $root | Out-Null
try {
    Expand-Archive -LiteralPath $Zip -DestinationPath "$root\zip"
    $inner = "$root\zip\voad-portable.exe"
    if ((Get-FileHash $Exe).Hash -ne (Get-FileHash $inner).Hash) { throw 'ZIP mismatch' }
    if (!(Test-Path "$root\zip\voad.portable")) { throw 'Missing marker' }
    if (!(Test-Path "$root\zip\DEPENDENCIES.txt")) { throw 'Missing dependency notices' }
    Copy-Item -LiteralPath $Exe -Destination "$root\voad-portable.exe"
    foreach ($binary in @($inner, "$root\voad-portable.exe")) {
        $folder = Split-Path $binary
        $proc = Start-Process -FilePath $binary -ArgumentList 'doctor' -Wait -PassThru -WorkingDirectory $folder -RedirectStandardOutput "$folder\out.txt" -RedirectStandardError "$folder\err.txt"
        if ($proc.ExitCode -ne 0 -or !(Test-Path "$folder\voad-data\voad_user.db")) {
            Get-Content "$folder\out.txt","$folder\err.txt"
            Get-ChildItem $folder | Select-Object Name,Length | Out-Host
            if ($env:RUNNER_ENVIRONMENT -eq 'github-hosted') {
                $version = Start-Process -FilePath $binary -ArgumentList '--version' -Wait -PassThru
                Write-Host "Version exit $($version.ExitCode)"
                Get-WinEvent -FilterHashtable @{LogName='Application'; Id=1000} -ErrorAction SilentlyContinue |
                    Where-Object { $_.Message -match 'voad-portable' } | Select-Object -First 1 -ExpandProperty Message
                $gdb = 'C:\msys64\mingw64\bin\gdb.exe'
                if (!(Test-Path $gdb)) {
                    & C:\msys64\usr\bin\bash.exe -lc 'pacman -S --needed --noconfirm mingw-w64-x86_64-gdb'
                }
                if (Test-Path $gdb) {
                    & $gdb -batch -ex run -ex 'bt 20' -ex 'x/i $pc' -ex 'info registers rax rcx rdx rsp' --args $binary doctor
                }
            }
            throw ("Portable doctor failed, exit={0} (0x{0:X8})" -f $proc.ExitCode)
        }
        "Portable doctor passed $([IO.Path]::GetFileName($binary))"
    }
} finally {
    Remove-Item -LiteralPath $root -Recurse -Force
}
