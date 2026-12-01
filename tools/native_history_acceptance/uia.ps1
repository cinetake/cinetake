# UIA-only helpers adapted from the previously exercised block3d native script.
. (Join-Path $PSScriptRoot 'uia_identity.ps1')
function Get-TestWindow {
    if ($null -eq $script:gui -or $script:gui.HasExited) { return $null }
    $items = @([System.Windows.Automation.AutomationElement]::RootElement.FindAll(
        [System.Windows.Automation.TreeScope]::Children,
        [System.Windows.Automation.PropertyCondition]::new(
            [System.Windows.Automation.AutomationElement]::ProcessIdProperty, [int]$script:gui.Id)))
    $windows = @($items | Where-Object {
        $_.Current.Name -ceq $script:cleanTitle -or $_.Current.Name -ceq $script:dirtyTitle
    })
    if ($windows.Count -gt 1) { throw 'LIMITATION: multiple matching owned project windows' }
    if ($windows.Count -eq 1) { return $windows[0] }
    return $null
}

function Get-TestElements {
    $window = Get-TestWindow
    if ($null -ne $window) {
        return $window.FindAll([System.Windows.Automation.TreeScope]::Descendants,
            [System.Windows.Automation.Condition]::TrueCondition)
    }
}

function Wait-For([string]$Description, [scriptblock]$Condition, [int]$Seconds = 8) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while ($timer.Elapsed.TotalSeconds -lt $Seconds) {
        if ($script:clock.Elapsed.TotalSeconds -ge 55) { throw 'Native E8 sequence exceeded its worker polling budget' }
        if ($null -ne $script:gui -and $script:gui.HasExited) { throw 'Owned GUI exited before acceptance completed' }
        try { $value = & $Condition }
        catch [System.Windows.Automation.ElementNotAvailableException] { $value = $null }
        if ($value) { return $value }
        Start-Sleep -Milliseconds 80
    }
    throw "LIMITATION: no reliable UIA observation for $Description; no physical-input fallback"
}

function Normalize-Name([string]$Name) {
    return (([regex]::Replace($Name, '[\uE000-\uF8FF\u2066-\u2069]', '') -replace '\s+', ' ').Trim() -replace ' \u23F5$', '')
}

function Test-Name([string]$Actual, [string]$Expected, [switch]$Action) {
    $actual = Normalize-Name $Actual
    return ($actual -ceq $Expected) -or ($Action -and $actual -match (
        '^' + [regex]::Escape($Expected) + '(?:\s*\([^)]*\)|\s+(?:Ctrl|Alt|Shift|Win|Cmd)\+.*)$'))
}

function Get-ActivationPattern($Element, [switch]$Menu) {
    $patterns = if ($Menu) {
        @([System.Windows.Automation.ExpandCollapsePattern]::Pattern, [System.Windows.Automation.InvokePattern]::Pattern)
    } else {
        @([System.Windows.Automation.SelectionItemPattern]::Pattern,
          [System.Windows.Automation.InvokePattern]::Pattern, [System.Windows.Automation.TogglePattern]::Pattern)
    }
    foreach ($id in $patterns) {
        $pattern = $null
        if ($Element.TryGetCurrentPattern($id, [ref]$pattern)) { return $pattern }
    }
    return $null
}

function Invoke-Named([string]$Label, [switch]$Action, [switch]$Menu, [Collections.Generic.HashSet[string]]$BeforeMenu) {
    $items = @(Wait-For "one enabled '$Label' control" {
        $matching = @(Get-TestElements | Where-Object {
            $_.Current.IsEnabled -and -not $_.Current.IsOffscreen -and
            (Test-Name $_.Current.Name $Label -Action:$Action) -and
            $null -ne (Get-ActivationPattern $_ -Menu:$Menu)
        })
        if ($null -ne $BeforeMenu) { @(Get-NewMenuCandidates $matching $BeforeMenu) }
        else { $matching }
    })
    if ($items.Count -ne 1) { throw "LIMITATION: '$Label' has $($items.Count) accessible activations: $(Format-UIACandidates $items)" }
    $pattern = Get-ActivationPattern $items[0] -Menu:$Menu
    if ($pattern -is [System.Windows.Automation.ExpandCollapsePattern]) { $pattern.Expand() }
    elseif ($pattern -is [System.Windows.Automation.SelectionItemPattern]) { $pattern.Select() }
    elseif ($pattern -is [System.Windows.Automation.InvokePattern]) { $pattern.Invoke() }
    elseif ($pattern -is [System.Windows.Automation.TogglePattern]) { $pattern.Toggle() }
    else { throw "LIMITATION: unsupported activation pattern for '$Label'" }
}

function Assert-Title([bool]$Dirty) {
    $expected = if ($Dirty) { $script:dirtyTitle } else { $script:cleanTitle }
    $null = Wait-For "exact project title '$expected'" {
        $window = Get-TestWindow
        $null -ne $window -and $window.Current.Name -ceq $expected
    }
    Write-Evidence ("PASS title dirty={0}: {1}" -f $Dirty, $expected)
}

function Invoke-MenuAction([string]$Menu, [string]$Action) {
    # egui exposes menu entries as ordinary Buttons in generic containers. Role
    # alone cannot distinguish them from toolbar actions with the same label.
    $before = New-Object 'Collections.Generic.HashSet[string]'
    foreach ($element in (Get-TestElements)) { $null = $before.Add((Get-UIARuntimeKey $element)) }
    if ($before.Count -eq 0) { throw 'LIMITATION: no owned accessibility tree before menu activation' }
    Invoke-Named $Menu -Menu
    Invoke-Named $Action -Action -BeforeMenu $before
}

function Assert-CameraDisabled {
    $label = Message 'camera-enable'
    $null = Wait-For 'camera disabled after Undo, with its accessible Enable control' {
        @(Get-TestElements | Where-Object {
            $_.Current.IsEnabled -and -not $_.Current.IsOffscreen -and
            (Test-Name $_.Current.Name $label) -and $null -ne (Get-ActivationPattern $_)
        }).Count -eq 1
    }
    Write-Evidence 'PASS: Undo removed the composition camera and exposed Enable'
}
