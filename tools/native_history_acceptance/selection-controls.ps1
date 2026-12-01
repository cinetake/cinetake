# Pure controls: no process enumeration, UIA query, settings access or app launch.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'support.ps1')
. (Join-Path $PSScriptRoot 'uia_identity.ps1')

function Require-Rejected([scriptblock]$Operation, [string]$Description) {
    $rejected = $false
    try { & $Operation } catch { $rejected = $true }
    if (-not $rejected) { throw "Incorrectly accepted: $Description" }
}

Assert-EditorCandidatesExited @()
Assert-EditorCandidatesExited @([pscustomobject]@{ HasExited=$true })
Require-Rejected { Assert-EditorCandidatesExited @([pscustomobject]@{ HasExited=$false }) } 'live foreign editor'
Require-Rejected { Assert-EditorCandidatesExited @([pscustomobject]@{ HasExited=$null }) } 'unknown exit observation'
Require-Rejected { Assert-EditorCandidatesExited @([pscustomobject]@{ HasExited=$true }, [pscustomobject]@{ HasExited=$false }) } 'live editor beside an exited process'
$failedQuery = New-Object PSObject
$failedQuery | Add-Member ScriptProperty HasExited { throw 'injected query failure' }
Require-Rejected { Assert-EditorCandidatesExited @($failedQuery) } 'throwing exit query'

function Candidate([int]$Id) {
    $candidate = [pscustomobject]@{ Id=$Id }
    $candidate | Add-Member ScriptMethod GetRuntimeId { [int[]]@(42, $this.Id) }
    $candidate
}
$toolbar1 = Candidate 1
$toolbar2 = Candidate 2
$menu = Candidate 3
$before = New-Object 'Collections.Generic.HashSet[string]'
$null = $before.Add((Get-UIARuntimeKey $toolbar1))
$null = $before.Add((Get-UIARuntimeKey $toolbar2))
$chosen = @(Get-NewMenuCandidates @($toolbar1, $menu, $toolbar2) $before)
if ($chosen.Count -ne 1 -or $chosen[0].Id -ne 3) { throw 'New menu action was not isolated from both existing toolbar actions' }
if (@(Get-NewMenuCandidates @($toolbar1, $toolbar2) $before).Count -ne 0) { throw 'Existing toolbar was accepted when no menu appeared' }
if (@(Get-NewMenuCandidates @($toolbar1, $menu, (Candidate 4)) $before).Count -ne 2) { throw 'Multiple new actions were silently collapsed instead of remaining ambiguous' }
Write-Output 'PASS: conservative exit guard and runtime-identity menu selection controls; no native operations'
