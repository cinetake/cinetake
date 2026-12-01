# Native entry. Synthetic controls call session.ps1, never this real-profile entry.
param(
    [Parameter(Mandatory=$true)][string]$RepositoryRoot,
    [Parameter(Mandatory=$true)][string]$BinaryPath,
    [Parameter(Mandatory=$true)][string]$SettingsPath
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path -LiteralPath $RepositoryRoot).Path
. (Join-Path $repo 'tools/owned_window_acceptance/filesystem.ps1')
. (Join-Path $PSScriptRoot 'support.ps1')
. (Join-Path $PSScriptRoot 'session.ps1')
. (Join-Path $PSScriptRoot 'ownership.ps1')
. (Join-Path $PSScriptRoot 'resources.ps1')
$brand = Get-E8Brand $repo
$binary = Get-CheckedWindowPath $BinaryPath $false
$settings = Get-CheckedWindowPath $SettingsPath $false
$parent = Get-CheckedWindowPath (Join-Path $repo 'target') $true
$configParts = Join-Path $brand.Organization (Join-Path $brand.Name 'config/settings.json')
$expectedSettings = [IO.Path]::GetFullPath((Join-Path ([Environment]::GetFolderPath('ApplicationData')) $configParts))
Assert-WindowCondition ($settings.Equals($expectedSettings, [StringComparison]::OrdinalIgnoreCase)) 'SettingsPath must be the actual current Windows app configuration'
Assert-WindowCondition ([IO.Path]::GetFileName($binary) -ieq ($brand.Id + '.exe')) 'Supply the trusted already-built GUI, not the CLI'
Assert-NoEditor $brand.Id
$helper = Get-CheckedWindowPath (Join-Path $repo 'tools/portable_acceptance/owned_process.cs') $false
if ($null -eq ('CtTools.PackageAcceptance.OwnedProcess' -as [type])) { Add-Type -Path $helper }
$shellName = if ($PSVersionTable.PSEdition -eq 'Core') { 'pwsh.exe' } else { 'powershell.exe' }
$shell = Get-CheckedWindowPath (Join-Path $PSHOME $shellName) $false
$worker = Get-CheckedWindowPath (Join-Path $PSScriptRoot 'worker.ps1') $false
$token = [guid]::NewGuid().ToString('N')
$stage = Join-Path $parent ('ct-owned-window-stage-' + $token)
$log = Join-Path $parent ('phase11-e8-native-' + $token + '.log')
$original = [IO.File]::ReadAllBytes($settings)
$restored = $true
$cleanupReady = $true
$marked = $false
$logCreated = $false
$ownership = $null
function Write-Evidence([string]$Message) {
    if ($logCreated) { [IO.File]::AppendAllText($log, ('{0:o} {1}' -f [DateTime]::UtcNow, $Message) + [Environment]::NewLine) }
    Write-Host $Message
}
New-ExclusiveWindowDirectory $stage
try {
    Write-WindowOwner (Join-Path $stage '.owner') $token
    $marked = $true
    Write-Exclusive $log ([byte[]]@())
    $logCreated = $true
    $project = Join-Path $stage ('E8-owned-' + $token + '.' + $brand.ProjectExtension)
    $json = '{"version":1,"settings":{"canvas":[640,360],"frame_rate":{"num":30,"den":1},"sample_rate":48000,"background":[0,0,0,255]},"media":[],"timeline":{"tracks":[{"id":1,"clips":[]},{"id":2,"clips":[]}],"markers":[]}}'
    Write-Exclusive $project ([Text.Encoding]::UTF8.GetBytes($json))
    $temporary = [Text.Encoding]::UTF8.GetString($original) | ConvertFrom-Json
    $temporary | Add-Member -NotePropertyName language -NotePropertyValue 'English' -Force
    $temporary | Add-Member -NotePropertyName show_tools -NotePropertyValue $true -Force
    $temporaryBytes = [Text.Encoding]::UTF8.GetBytes(($temporary | ConvertTo-Json -Depth 100))
    Write-Evidence ('GUI SHA256=' + (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash)
    Write-Evidence ('Original settings SHA256=' + (Hash-Bytes $original))
    $environment = [Environment]::GetEnvironmentVariables()
    $environment['CT_E8_WORKER_TOKEN'] = $token
    $arguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File ' + (Quote-Argument $worker) +
        ' -RepositoryRoot ' + (Quote-Argument $repo) + ' -BinaryPath ' + (Quote-Argument $binary) +
        ' -ProjectPath ' + (Quote-Argument $project) + ' -Token ' + (Quote-Argument $token)
    $ownership = [pscustomobject]@{ Confirmed=$false; Process=$null; Failure='No ownership handshake completed' }
    # Fixed native deadlines and real-profile guards are not user options.
    $proof = Invoke-E8Session -Settings $settings -ExpectedOriginal $original -Temporary $temporaryBytes -Stage $stage -Executable $shell -Arguments $arguments -Environment $environment -ExpectedMarker 'PASS: native E8 titles/files/savepoints and normal GUI Exit0' -RestorationConfirmed ([ref]$restored) -CleanupReady ([ref]$cleanupReady) -DeadlineSeconds 60 -DrainSeconds 5 -BeforeMutation { Assert-NoEditor $brand.Id } -PollOwned { param($Owned) Update-E8Ownership $Owned $stage $token $ownership } -AdditionalDrained { Test-E8OwnedChildExited $ownership } -ReleaseAdditionalHandles { Close-E8Ownership $ownership } -BeforeRestore { Assert-E8Ownership $ownership; Assert-NoEditor $brand.Id } -ProbeResources {
        param($RemainingSeconds)
        Confirm-E8Resources $stage $RemainingSeconds {
            param($Name,$BudgetSeconds)
            $diagnostic = Invoke-E8LockDiagnostic $stage $token $Name $BudgetSeconds
            Write-Evidence ("Resource diagnostic $Name; " + $diagnostic.Text)
            $diagnostic
        }
    }
    Write-Evidence $proof.Output
    Write-Evidence ('Settings restored byte-identical; SHA256=' + $proof.OriginalHash)
} catch {
    $cause = $_.Exception
    while ($null -ne $cause.InnerException) { $cause = $cause.InnerException }
    if ($cause -is [IO.IOException] -and ($cause.HResult -band 0xFFFF) -in @(32,33)) { $cleanupReady = $false }
    Write-Evidence ('FAIL: ' + $_.Exception.Message)
    throw
}
finally {
    Close-E8Ownership $ownership
    if ($cleanupReady) {
        $cleanupReady = Confirm-E8Resources $stage 0 {
            param($Name,$BudgetSeconds)
            [pscustomobject]@{ Drained=$true; Text='Final pre-cleanup observation is locked; retaining stage without deletion' }
        }
    }
    Complete-E8Stage $stage $parent $token $marked $restored $cleanupReady
}
Write-Evidence 'COMPLETE: parent-confirmed process drain, byte-identical settings and private fixture cleanup'
