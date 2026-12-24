$ErrorActionPreference='Stop'
$manager=Get-Process -Id $PID
# Load only the comparison function, without accessing the desktop.
$ast=[System.Management.Automation.Language.Parser]::ParseFile(
    (Join-Path $PSScriptRoot 'watch-unlock.ps1'),[ref]$null,[ref]$null)
$fn=$ast.Find({param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq 'Write-Comparison'},$true)
. ([scriptblock]::Create($fn.Extent.Text))
$a=[pscustomobject]@{Bounds='-100,0,0,100';Mode='Onscreen';Foreground=$true;Alpha=240;Radius=24;Hung=$false}
$b=[pscustomobject]@{Bounds='0,0,100,100';Mode='Offscreen';Foreground=$false;Alpha=219;Radius=24;Hung=$true}
$pre=[pscustomobject]@{At=Get-Date;Workspace=1;Items=@{a=$a;b=$b};Quit=$true}
$post=[pscustomobject]@{At=Get-Date;Workspace=1;Items=@{a=$b;c=$a};Quit=$true}
$x=Write-Comparison Returned $pre $post
$y=Write-Comparison Returned $pre $pre
$z=Write-Comparison Returned $null $post
foreach($k in 'Missing','Added','BoundsChanged','ModeChanged','FocusChanged','EffectsChanged'){
 if($x.$k -ne 1 -or $y.$k -ne 0 -or $null -ne $z.$k){throw $k}
}
if($x.Moved -ne 1 -or $x.Resized -ne 0 -or $x.AlphaChanged -ne 1 -or $x.RadiusChanged -ne 0){throw 'move'}
$b.Bounds='-100,0,0,101'
$b.Radius=21
$b.Alpha=$a.Alpha
$r=Write-Comparison Returned $pre $post
if($r.Resized -ne 1 -or $r.Moved -ne 0 -or $r.AlphaChanged -ne 0 -or $r.RadiusChanged -ne 1){throw 'resize'}
if($x.Hung -ne 1){throw 'hung'}
'PASS comparison and incomplete snapshots'
