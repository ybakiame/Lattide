param(
    [Parameter(Mandatory)][string]$Archive,
    [Parameter(Mandatory)][string]$Version,
    [Parameter(Mandatory)][string]$Compiler,
    [Parameter(Mandatory)][string]$Translation
)
$ErrorActionPreference = 'Stop'
if ($Version -cnotmatch '^\d+\.\d+\.\d+(-rc\.[1-9]\d*)?$') { throw 'Invalid version' }
$Archive = (Resolve-Path -LiteralPath $Archive).ProviderPath
$output = Split-Path $Archive
$base = "Lattide-$Version-windows-x64"
$hash = (Get-FileHash -LiteralPath $Archive -Algorithm SHA256).Hash
if ((Get-Content -Raw -LiteralPath "$Archive.sha256").Trim() -ne "$hash  $base.zip") {
    throw 'Release archive mismatch'
}
if ((Get-FileHash $Translation).Hash -ne '7d544b9bb1d142cfa11f2e5d3cc8abe2e55f8e066c5124e3772675aa236e1278') {
    throw 'Unexpected Inno Setup translation'
}
$work = Join-Path $env:TEMP ("lattide-setup-" + [guid]::NewGuid())
try {
    Expand-Archive -LiteralPath $Archive -DestinationPath "$work\app"
    Copy-Item $Translation "$work\ChineseSimplified.isl"
    Copy-Item "$PSScriptRoot\..\assets\brand\lattide.ico" $work
    Copy-Item "$PSScriptRoot\lattide.iss" $work
    $numeric = ($Version -split '-')[0] + '.0'
    & $Compiler /Qp "/DVersion=$Version" "/DNumericVersion=$numeric" "/O$work" "$work\lattide.iss"
    if ($LASTEXITCODE) { throw "ISCC failed ($LASTEXITCODE)" }
    $name = "$base-setup.exe"
    Copy-Item "$work\$name" $output
    $digest = (Get-FileHash "$output\$name" -Algorithm SHA256).Hash.ToLowerInvariant()
    "$digest  $name" | Set-Content "$output\$name.sha256" -Encoding ascii
    Write-Output "$name $digest"
} finally {
    if (Test-Path -LiteralPath $work) { Remove-Item -LiteralPath $work -Recurse -Force }
}
