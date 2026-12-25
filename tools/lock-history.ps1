# Correlate current-user Winlogon hints with health rows, never infer UX success.
param([datetime]$Since=(Get-Date).Date,
      [string]$Path="$env:LOCALAPPDATA\Lattide\health.csv")
$ErrorActionPreference='Stop'
$me=[System.Security.Principal.WindowsIdentity]::GetCurrent().User
try {
    $events=Get-WinEvent -Oldest -FilterHashtable @{
        LogName='Microsoft-Windows-Winlogon/Operational';Id=811;StartTime=$Since
    } | Where-Object {
        $_.UserId -eq $me -and $_.Properties[1].Value -eq 'Sens' -and
        $_.Properties[0].Value -in 4,5
    }
}catch{
    if($_.FullyQualifiedErrorId -like 'NoMatchingEventsFound,*'){return}
    throw
}
# Keep the order across rotation, including any intervening exit or restart.
$previous=[IO.Path]::ChangeExtension($Path,'previous.csv')
$rows=@(foreach($file in @($previous,$Path)){
    if(Test-Path -LiteralPath $file){
        Import-Csv -LiteralPath $file | Where-Object {
            $_.unix -match '^\d+$' -and $_.cpu_ms -match '^\d+$'
        }
    }
})
if(!$rows.Count){throw 'No health samples available'}
$lock=$null
foreach($e in $events){
    if($e.Properties[0].Value -eq 4){$lock=$e.TimeCreated;continue}
    $unlock=$e.TimeCreated
    $ts=([DateTimeOffset]$unlock).ToUnixTimeSeconds()
    $before=$after=$null
    if($lock){
        $start=([DateTimeOffset]$lock).ToUnixTimeSeconds()
        $before=$rows|Where-Object {[long]$_.unix -lt $start}|Select-Object -Last 1
    }
    $after=$rows|Where-Object {[long]$_.unix -ge $ts -and [long]$_.unix -le $ts+10 -and $_.event -eq 'resume'}|Select-Object -First 1
    $same=$null
    if($before -and $after -and $before.event -ne 'stop' -and $start-[long]$before.unix -le 330){
        $same=$before.pid -eq $after.pid -and [long]$after.uptime_s -ge [long]$before.uptime_s -and
            [Math]::Abs(([long]$after.unix-[long]$before.unix)-([long]$after.uptime_s-[long]$before.uptime_s)) -le 2
    }
    [pscustomobject]@{
        LockHint=$lock
        UnlockHint=$unlock
        ResumePid=$after.pid
        ResumeTime=$(if($after){[DateTimeOffset]::FromUnixTimeSeconds([long]$after.unix).LocalDateTime})
        ConsistentLifetime=$same
        BeforeWindows=$(if($null -ne $same){$before.windows})
        ResumeWindows=$after.windows
    }
    $lock=$null
}
# The last lock can be ongoing or its unlock notification may be missing.
if($lock){
    [pscustomobject]@{
        LockHint=$lock
        UnlockHint=$null
        ResumePid=$null
        ResumeTime=$null
        ConsistentLifetime=$null
        BeforeWindows=$null
        ResumeWindows=$null
    }
}
