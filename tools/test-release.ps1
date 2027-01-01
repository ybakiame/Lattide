param(
    [Parameter(Mandatory)][string]$Archive,
    [Parameter(Mandatory)][string]$Version
)
$ErrorActionPreference = 'Stop'
$Archive = (Resolve-Path -LiteralPath $Archive).ProviderPath
$name = "Lattide-$Version-windows-x64.zip"
$hash = (Get-FileHash -LiteralPath $Archive -Algorithm SHA256).Hash
if ([IO.Path]::GetFileName($Archive) -cne $name -or
    (Get-Content -Raw -LiteralPath "$Archive.sha256").Trim() -ne "$hash  $name") {
    throw "Invalid release filename or checksum"
}

$root = Join-Path $env:TEMP ("lattide-package-" + [guid]::NewGuid())
$bin = Join-Path $root 'Lattide'
$oldConfig = $env:LATTIDE_CONFIG
try {
    Expand-Archive -LiteralPath $Archive -DestinationPath $bin
    $env:LATTIDE_CONFIG = Join-Path $root 'profile\lattide.toml'
    foreach ($file in 'lattide.exe','lattidectl.exe','lattide-ext.exe','lattide-tsx.exe',
             'lattide-settings.exe','README.txt','LICENSE','licenses\third-party.txt',
             'licenses\nsh-ui-NOTICE','licenses\nsh-ui-LICENSE','licenses\QuickJS.md','examples\focus.toml') {
        if (!(Test-Path -LiteralPath (Join-Path $bin $file) -PathType Leaf)) { throw "Missing $file" }
    }
    foreach ($exe in Get-ChildItem $bin -Filter '*.exe') {
        $info = $exe.VersionInfo
        if ($info.ProductName -cne 'Lattide' -or $info.ProductVersion -cne $Version -or
            $info.FileVersion -cne $Version -or $info.OriginalFilename -cne $exe.Name -or
            $info.IsPreRelease -ne $Version.Contains('-rc.')) {
            throw "Unexpected Windows version resource in $($exe.Name)"
        }
    }
    foreach ($program in 'lattide','lattidectl') {
        $log = Join-Path $root "$program.log"
        $p = Start-Process "$bin\$program.exe" -ArgumentList '--version' -Wait -PassThru -NoNewWindow -RedirectStandardOutput $log
        if ($p.ExitCode -or (Get-Content -Raw $log).Trim() -cne "$program $Version") {
            throw "Unexpected $program version"
        }
    }
    $p = Start-Process "$bin\lattide.exe" -ArgumentList check -Wait -PassThru -NoNewWindow
    if ($p.ExitCode -or (Get-FileHash $env:LATTIDE_CONFIG).Hash -ne (Get-FileHash "$PSScriptRoot\..\lattide.toml").Hash) {
        throw "Fresh configuration check failed"
    }
    foreach ($sample in 'pulse','control-center','now-playing','system-monitor','device-panel') {
        & "$bin\lattide-ext.exe" render "$bin\examples\$sample" | Out-Null
        if ($LASTEXITCODE) { throw "Preview failed for $sample" }
    }
    & "$PSScriptRoot\build-protocol-smoke.ps1" -Bin $bin
    Write-Output "PASS $name ($hash)"
} finally {
    $env:LATTIDE_CONFIG = $oldConfig
    if (Test-Path -LiteralPath $root) { Remove-Item -LiteralPath $root -Recurse -Force }
}
