# Runtime identity distinguishes newly opened menu actions from persistent toolbars.
function Get-UIARuntimeKey($Element) {
    $id = @($Element.GetRuntimeId())
    if ($id.Count -eq 0) { throw 'LIMITATION: accessible control has no runtime identity' }
    $id -join ','
}

function Get-NewMenuCandidates([object[]]$Candidates, [Collections.Generic.HashSet[string]]$Before) {
    foreach ($candidate in $Candidates) {
        if (-not $Before.Contains((Get-UIARuntimeKey $candidate))) { $candidate }
    }
}

function Format-UIAScalar([string]$Text) {
    $text = [regex]::Replace($Text, '[\p{Cc}\p{Cf}]', ' ')
    if ($text.Length -gt 200) { $text = $text.Substring(0, 200) + '...' }
    $text
}

function Format-UIACandidates([object[]]$Candidates) {
    $details = @()
    foreach ($candidate in ($Candidates | Select-Object -First 6)) {
        try {
            $description = "name='{0}' type={1} runtimeId={2}" -f
                (Format-UIAScalar $candidate.Current.Name),
                $candidate.Current.ControlType.ProgrammaticName, (Get-UIARuntimeKey $candidate)
            $ancestors = @()
            $parent = $candidate
            for ($depth = 0; $depth -lt 4; $depth++) {
                $parent = [System.Windows.Automation.TreeWalker]::RawViewWalker.GetParent($parent)
                if ($null -eq $parent -or $parent.Current.ProcessId -ne $script:gui.Id) { break }
                $ancestors += ("'{0}'/{1}/{2}" -f (Format-UIAScalar $parent.Current.Name),
                    $parent.Current.ControlType.ProgrammaticName, (Get-UIARuntimeKey $parent))
            }
            $details += $description + ' ancestors=[' + ($ancestors -join ' <- ') + ']'
        } catch { $details += 'candidate unavailable: ' + (Format-UIAScalar $_.Exception.Message) }
    }
    $details -join '; '
}
