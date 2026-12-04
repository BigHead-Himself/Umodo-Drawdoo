# Builds Drawdoo (release) and installs it where AutoHotkey starts it: %LOCALAPPDATA%\Umodo\Drawdoo\drawdoo.exe.
# A running Drawdoo is asked to quit first (command 9; it saves), and started again afterwards (through WMI, so it
# outlives the shell that ran this).
#   pwsh -File install.ps1 [-NoBuild] [-NoStart]   (in the Umodo-Drawdoo repository; until 2026-12-03 tools\drawdoo-install.ps1
#   in the Umodo repository)
param([switch]$NoBuild, [switch]$NoStart)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$dest = Join-Path $env:LOCALAPPDATA 'Umodo\Drawdoo'
if (-not $NoBuild) {
    Push-Location $root
    try { cargo build --release -p drawdoo; if ($LASTEXITCODE) { throw "cargo build failed ($LASTEXITCODE)" } } finally { Pop-Location }
}
Add-Type -Namespace DD -Name U -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, IntPtr t);
[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
'@
$h = [DD.U]::FindWindowW('Drawdoo', [IntPtr]::Zero)
$was = $h -ne [IntPtr]::Zero
if ($was) {
    [void][DD.U]::PostMessageW($h, 0x8541, [IntPtr]9, [IntPtr]::Zero)
    for ($i = 0; $i -lt 50 -and [DD.U]::FindWindowW('Drawdoo', [IntPtr]::Zero) -ne [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 100 }
}
New-Item -ItemType Directory -Force $dest | Out-Null
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
Copy-Item (Join-Path $target 'release\drawdoo.exe') (Join-Path $dest 'drawdoo.exe') -Force
Write-Host "Installed $(Join-Path $dest 'drawdoo.exe')"
if (-not $NoStart) { [void](Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = '"' + (Join-Path $dest 'drawdoo.exe') + '"' }) }
