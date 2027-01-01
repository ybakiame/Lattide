param(
    [Parameter(Mandatory)][string]$Installer,
    [Parameter(Mandatory)][string]$Version
)
$ErrorActionPreference = 'Stop'
if ($env:LATTIDE_TEST_RUNNER -ne 'github-hosted' -or !$env:RUNNER_TEMP) {
    throw 'This test changes the user installation. Run on a disposable GitHub-hosted runner only.'
}
$Installer = (Resolve-Path -LiteralPath $Installer).ProviderPath
$hash = (Get-FileHash $Installer).Hash
if ((Get-Content -Raw "$Installer.sha256").Trim() -ne "$hash  Lattide-$Version-windows-x64-setup.exe") {
    throw 'Installer checksum mismatch'
}
$profileDir = Join-Path $env:APPDATA Lattide
$menu = Join-Path ([Environment]::GetFolderPath('Programs')) Lattide
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\org.lattide.desktop_is1'
foreach ($path in $profileDir,$menu,$key) {
    if (Test-Path $path) { throw "Expected an unused test profile: $path" }
}
$bin = Join-Path $env:RUNNER_TEMP 'Lattide install test'
$flags = '/SP- /VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
function Install-LattideTest([string]$language) {
    $params = "$flags /LANG=$language /DIR=`"$bin`""
    $p = Start-Process $Installer -ArgumentList $params -Wait -PassThru
    if ($p.ExitCode) { throw "Installation failed ($($p.ExitCode))" }
    if ((Get-ItemProperty $key).DisplayVersion -cne $Version) { throw 'Incorrect uninstall registration' }
    if (!(Test-Path "$menu\Lattide.lnk")) { throw 'Missing Start menu shortcut' }
    $ver = & "$bin\lattidectl.exe" --version
    if ($LASTEXITCODE -or $ver -cne "lattidectl $Version") { throw 'Installed version mismatch' }
}

Install-LattideTest en
$env:LATTIDE_CONFIG = Join-Path $profileDir 'lattide.toml'
$p = Start-Process "$bin\lattide.exe" -ArgumentList check -Wait -PassThru -NoNewWindow
if ($p.ExitCode) { throw 'Installed config check failed' }
Add-Content $env:LATTIDE_CONFIG '# preserve user settings'
$before = (Get-FileHash $env:LATTIDE_CONFIG).Hash
$original = (Get-FileHash "$bin\README.txt").Hash
Set-Content "$bin\README.txt" 'old package'
Install-LattideTest zh
if ((Get-FileHash "$bin\README.txt").Hash -ne $original -or (Get-FileHash $env:LATTIDE_CONFIG).Hash -ne $before) {
    throw 'In-place reinstall did not restore package files and preserve settings'
}
$p = Start-Process "$bin\unins000.exe" -ArgumentList $flags -Wait -PassThru
if ($p.ExitCode -or (Test-Path "$bin\lattide.exe") -or (Test-Path "$menu\Lattide.lnk") -or (Test-Path $key)) {
    throw 'Uninstall left an executable, shortcut or registration'
}
if ((Get-FileHash $env:LATTIDE_CONFIG).Hash -ne $before) { throw 'Uninstall modified settings' }
Write-Output 'PASS current-user setup, in-place reinstall, uninstall and user configuration retention'
