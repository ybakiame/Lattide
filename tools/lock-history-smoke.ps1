# Only fake event objects and temporary health records. No Windows session changes.
$ErrorActionPreference='Stop'
$script:day=[datetime]::Today.AddDays(-1)
function Get-WinEvent($FilterHashtable,[switch]$Oldest){
    $user=[System.Security.Principal.WindowsIdentity]::GetCurrent().User
    foreach($pair in @(@(1,5),@(100,4),@(105,5),@(200,4),@(210,5),@(400,4),@(405,5),@(600,4))){
        foreach($name in 'Sens','TermSrv'){
            [pscustomobject]@{
                UserId=$user; TimeCreated=$FilterHashtable.StartTime.AddSeconds($pair[0])
                Properties=@(@{Value=$pair[1]},@{Value=$name})
            }
        }
    }
}
$dir=New-Item -ItemType Directory -Path (Join-Path $env:TEMP ([guid]::NewGuid()))
try{
    $file=Join-Path $dir 'health.csv'
    $t=([DateTimeOffset]$script:day).ToUnixTimeSeconds()
    $header='unix,pid,uptime_s,event,windows,working_set_bytes,handles,gdi,user,cpu_ms'
    $header,"$($t+90),12,90,sample,5,0,0,0,0,100" | Set-Content (Join-Path $dir 'health.previous.csv') -Encoding ASCII
    $header,"$($t+101),12,101,resume,5,0,0,0,0,110","$($t+105),12,105,resume,5,0,0,0,0,120",
        "$($t+210),12,4,resume,3,0,0,0,0,5","$($t+416),12,210,resume,3,0,0,0,0,12" | Set-Content $file -Encoding ASCII
    $r=@(& "$PSScriptRoot/lock-history.ps1" -Path $file -Since $script:day)
    if($r.Count -ne 5 -or $r[0].LockHint -or $r[0].ResumePid){throw 'unpaired unlock'}
    if(!$r[1].ConsistentLifetime -or $r[1].ResumeTime -ne $script:day.AddSeconds(105)){throw 'rotation or early resume'}
    if($r[2].ConsistentLifetime -ne $false){throw 'PID reuse'}
    if($r[3].ResumeTime -or $null -ne $r[3].ConsistentLifetime){throw 'late sample'}
    if($r[4].LockHint -ne $script:day.AddSeconds(600) -or $r[4].UnlockHint -or $r[4].ResumePid){throw "unpaired lock"}
    'PASS unpaired unlock, duplicate subscriber, early resume, rotation, PID reuse and late sample'
}finally{Remove-Item -LiteralPath $dir.FullName -Recurse -Force}
