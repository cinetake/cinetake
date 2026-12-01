# Synthetic helper controls only: no package, build, capture, or media executable.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'helpers.ps1')
$parent = [IO.Path]::GetFullPath($PSScriptRoot)
$owned = Join-Path $parent ('ct-portable-controls-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $owned -ErrorAction Stop
try {
    Assert-NoExportStaging $owned
    foreach ($kind in @('Directory','File')) {
        $staging = Join-Path $owned '.ct-export-counterprobe'
        $null = New-Item -ItemType $kind -Path $staging -ErrorAction Stop
        $rejected = $false
        try { Assert-NoExportStaging $owned } catch {
            if ($_.Exception.Message -ne 'Export left staging files or directories behind') { throw }
            $rejected = $true
        }
        Assert-Condition $rejected "Staging $kind was not rejected"
        Remove-Item -LiteralPath $staging -ErrorAction Stop
    }
    Assert-NoExportStaging $owned
    # pwsh prepends its own runtime directory after startup (observed in the PS7
    # diagnostic). Use the Windows PowerShell child to inspect the exact native
    # launch environment under either host, without changing the expected PATH.
    $windows = [Environment]::GetFolderPath('Windows')
    $shell = Join-Path $windows 'System32/WindowsPowerShell/v1.0/powershell.exe'
    Assert-Condition (Test-Path -LiteralPath $shell -PathType Leaf) 'Windows PowerShell child is missing'
    $child = Join-Path $owned 'short-child.ps1'
    $resultPath = Join-Path $owned 'arguments.json'
    $childText = @'
param([string]$First,[string]$Second,[string]$Third,[string]$Result)
$ErrorActionPreference='Stop'
@{First=$First;Second=$Second;Third=$Third;Path=$env:PATH;Sdk=$env:FFMPEG_DIR}|ConvertTo-Json|Set-Content -LiteralPath $Result -Encoding UTF8
[Console]::Write('stdout-control')
[Console]::Error.Write('stderr-control')
exit 7
'@
    [IO.File]::WriteAllText($child,$childText,[Text.UTF8Encoding]::new($true))
    # Arguments cover spaces, embedded quotes, trailing backslashes and Unicode.
    $unicode = 'Path ' + [char]0x00E9 + ' ' + [char]0x4E16 + [char]0x754C + '\'
    $result = Invoke-CheckedProcess -Executable $shell -Arguments @('-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-File',$child,
        '-First','value with spaces','-Second','value"quote','-Third',$unicode,'-Result',$resultPath) -WorkingDirectory $owned -StateDirectory $owned -Label 'synthetic argument and exit control' -ExpectedExit 7 -TimeoutSeconds 10
    Assert-Condition ($result.Stdout -ceq 'stdout-control' -and $result.Stderr -ceq 'stderr-control') 'Output or error capture differed'
    $arguments = Get-Content -LiteralPath $resultPath -Raw | ConvertFrom-Json
    Assert-Condition ($arguments.First -ceq 'value with spaces' -and $arguments.Second -ceq 'value"quote' -and $arguments.Third -ceq $unicode) 'Native argument forwarding differed'
    $windows = [Environment]::GetFolderPath('Windows')
    Write-Host ('Expected PATH: ' + ((Join-Path $windows 'System32') + ';' + $windows))
    Write-Host ('Observed environment: ' + (@{Path=$arguments.Path;Sdk=$arguments.Sdk} | ConvertTo-Json -Compress))
    Assert-Condition ($arguments.Path -ceq ((Join-Path $windows 'System32') + ';' + $windows) -and [string]::IsNullOrEmpty($arguments.Sdk)) 'Child environment leaked developer paths'
    Assert-Condition (@(Get-ChildItem -LiteralPath $owned -Filter 'process-*').Count -eq 0) 'Owned process captures were not removed'

    # A writer sharing only reads models a still-open inherited output handle.
    $locked = Join-Path $owned 'locked-capture.txt'
    $writer = [IO.File]::Open($locked, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::Read)
    try {
        $bytes = [Text.Encoding]::UTF8.GetBytes('original diagnostic')
        $writer.Write($bytes, 0, $bytes.Length)
        $writer.Flush()
        Assert-Condition ((Read-ProcessCapture $locked 128) -ceq 'original diagnostic') 'Diagnostics could not be read alongside an inherited output handle'
    } finally { $writer.Dispose() }

    $failure = ''
    try {
        $null = Invoke-CheckedProcess $shell @('-NoProfile','-NonInteractive','-Command',
            "[Console]::WriteLine('before-delay'); Start-Sleep -Seconds 30") -WorkingDirectory $owned -StateDirectory $owned -Label 'synthetic stalled worker' -TimeoutSeconds 4 -KeepCaptures
    } catch { $failure = $_.Exception.Message }
    Assert-Condition ($failure.Contains('synthetic stalled worker exceeded its 4 second budget') -and
        $failure.Contains('before-delay')) 'Timeout did not retain the primary failure and worker output'
    Assert-Condition (@(Get-ChildItem -LiteralPath $owned -Filter 'process-*').Count -eq 2) 'Requested diagnostic streams were not retained'

    $parentScript = Join-Path $owned 'failed-worker.ps1'
    [IO.File]::WriteAllText($parentScript, @'
param([string]$Shell)
$ErrorActionPreference = 'Stop'
$child = Start-Process -FilePath $Shell -ArgumentList '-NoProfile','-Command','Start-Sleep -Seconds 30' -WindowStyle Hidden -PassThru
if ($child.HasExited) { throw 'Expected a held descendant' }
[Console]::Error.WriteLine('picker control unavailable')
exit 13
'@)
    $failure = ''
    try {
        $null = Invoke-CheckedProcess $shell @('-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-File',$parentScript,$shell) `
            -WorkingDirectory $owned -StateDirectory $owned -Label 'failed worker with open child' -TimeoutSeconds 15 -KeepCaptures
    } catch { $failure = $_.Exception.Message }
    Assert-Condition ($failure.Contains('exited 13; expected 0. Retiring its owned descendants.') -and
        $failure.Contains('picker control unavailable')) 'An already failed worker did not report its exit and retire the held child'
} finally { Remove-OwnedDirectory $owned $parent }
Write-Host 'PASS: staging, argument forwarding, output, timeout and failed-worker retirement controls.'
