# Synthetic ownership child: no GUI, UIA, application profile or media APIs.
param(
    [ValidateSet('Owned', 'Outside', 'Missing', 'Leaf')][string]$Mode,
    [string]$Settings, [string]$Token, [uint32]$OutsideId
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'support.ps1')
. (Join-Path $PSScriptRoot 'ownership.ps1')
$stage = [IO.Path]::GetDirectoryName([IO.Path]::GetFullPath($Settings))
if ([IO.Path]::GetFileName($Settings) -cne 'fixture-settings.json' -or
    [IO.File]::ReadAllText((Join-Path $stage '.owner')) -cne $Token) { throw 'Not an owned ownership-control fixture' }
if ($Mode -eq 'Leaf') {
    Write-Exclusive (Join-Path $stage 'child.ready') ([Text.Encoding]::ASCII.GetBytes('owned descendant'))
    $wait = [Diagnostics.Stopwatch]::StartNew()
    while (-not [IO.File]::Exists((Join-Path $stage 'child.release'))) {
        if ($wait.Elapsed.TotalSeconds -ge 20) { throw 'Synthetic child release missing' }
        Start-Sleep -Milliseconds 20
    }
    exit 0
}
[IO.File]::WriteAllBytes($Settings, [Text.Encoding]::ASCII.GetBytes('worker changed fixture'))
Write-Output ('CONTROL ownership=' + $Mode)
$shellName = if ($PSVersionTable.PSEdition -eq 'Core') { 'pwsh.exe' } else { 'powershell.exe' }
$arguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File ' + (Quote-Argument $PSCommandPath) +
    ' -Mode Leaf -Settings ' + (Quote-Argument $Settings) + ' -Token ' + (Quote-Argument $Token)
$child = Start-Process -FilePath (Join-Path $PSHOME $shellName) -ArgumentList $arguments -WorkingDirectory $stage -WindowStyle Hidden -PassThru
$handle = $child.Handle
if ($handle -eq [IntPtr]::Zero) { throw 'Synthetic descendant handle missing' }
$wait = [Diagnostics.Stopwatch]::StartNew()
while (-not [IO.File]::Exists((Join-Path $stage 'child.ready'))) {
    if ($child.HasExited -or $wait.Elapsed.TotalSeconds -ge 5) { throw 'Synthetic descendant did not become ready' }
    Start-Sleep -Milliseconds 20
}
if ($Mode -eq 'Missing') { while ($true) { Start-Sleep -Milliseconds 100 } }
$reportedChild = if ($Mode -eq 'Outside') { $OutsideId } else { [uint32]$child.Id }
$ack = Publish-E8Ownership $stage $Token $reportedChild
Wait-E8OwnershipAck $stage $ack
if ($Mode -ne 'Owned') { throw 'An outsider incorrectly received an ownership ACK' }
Write-Exclusive (Join-Path $stage 'child.release') ([Text.Encoding]::ASCII.GetBytes($Token))
if (-not $child.WaitForExit(3000) -or $child.ExitCode -ne 0) { throw 'Synthetic descendant did not exit normally' }
Write-Output 'PASS: exact private-Job ownership handshake'
exit 0
