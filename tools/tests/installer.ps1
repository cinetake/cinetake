# Silent install, association and uninstall control for a built installer (tools/installer.ps1).
# Installs per user into a private folder below target/, compares every installed file with
# the portable package, checks the file associations and the uninstall entry, runs the
# installed CLI, then uninstalls and checks that nothing of the installation is left.
# Refuses to run when an installation with the same identity already exists.
#
#   powershell -ExecutionPolicy Bypass -File tools/tests/installer.ps1 -Version 0.1.0-rc.9
param([Parameter(Mandatory)][string]$Version)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repository = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
. (Join-Path $repository 'tools/package_helpers.ps1')
$brand = Get-Content -LiteralPath (Join-Path $repository 'crates/ct-brand/src/lib.rs') -Raw
function Read-BrandConstant([string]$Name) {
    $match = [regex]::Match($brand, "pub const $Name`: &str = `"([^`"]+)`";")
    if (-not $match.Success) { throw "crates/ct-brand does not define $Name." }
    return $match.Groups[1].Value
}
$appName = Read-BrandConstant 'APP_NAME'
$appExe = (Read-BrandConstant 'APP_ID') + '.exe'
$cliExe = (Read-BrandConstant 'APP_ID') + '-cli.exe'
$projectExt = Read-BrandConstant 'PROJECT_EXT'
$name = "$appName-$Version-windows-x64"
$package = Join-Path $repository "dist/$name"
$setup = Join-Path $repository "dist/$name-setup.exe"
$uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{88B938E7-C347-4E29-8A3F-AD7924C41CCF}_is1'
$classes = 'HKCU:\Software\Classes'
$target = [IO.Path]::GetFullPath((Join-Path $repository 'target'))
$owned = Join-Path $target ('installer-test-' + [guid]::NewGuid().ToString('N'))
$app = Join-Path $owned 'app'
$installed = $false
$passed = 0

function Assert-Case([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw $Message }
    $script:passed++
}

function Get-DefaultValue([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    return (Get-Item -LiteralPath $Path).GetValue('')
}

function Invoke-Waited([string]$File, [string[]]$Arguments, [int]$TimeoutSeconds) {
    $process = Start-Process -FilePath $File -ArgumentList $Arguments -PassThru -WindowStyle Hidden
    if (-not $process.WaitForExit($TimeoutSeconds * 1000)) {
        $process.Kill()
        throw "$File did not finish within $TimeoutSeconds s."
    }
    return $process.ExitCode
}

try {
    Assert-Case (Test-Path -LiteralPath $setup -PathType Leaf) "No installer at $setup (build it with tools/installer.ps1)."
    Assert-Case (Test-Path -LiteralPath (Join-Path $package $appExe) -PathType Leaf) "No portable package at $package."
    Assert-Case (-not (Test-Path -LiteralPath $uninstallKey)) 'An installation with this identity exists; uninstall it before running this control.'
    [IO.Directory]::CreateDirectory($target) | Out-Null
    Assert-PackageChild $target $owned
    New-Item -ItemType Directory -Path $owned | Out-Null

    $log = Join-Path $owned 'install.log'
    $code = Invoke-Waited $setup @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CURRENTUSER',
        "/DIR=`"$app`"", '/TASKS="assocproject,assocscenepkg"', "/LOG=`"$log`"") 300
    $installed = $true
    Assert-Case ($code -eq 0) "Setup exited with $code (see $log)."

    # Every file of the portable package, byte for byte.
    $expected = @(Get-ChildItem -LiteralPath $package -Recurse -File)
    foreach ($file in $expected) {
        $relative = $file.FullName.Substring($package.Length).TrimStart('\', '/')
        $copy = Join-Path $app $relative
        if (-not (Test-Path -LiteralPath $copy -PathType Leaf)) { throw "Not installed: $relative" }
        if ((Get-FileHash -LiteralPath $copy).Hash -ne (Get-FileHash -LiteralPath $file.FullName).Hash) {
            throw "Installed bytes differ: $relative"
        }
    }
    Assert-Case ($expected.Count -gt 0) 'The package has no files.'
    Write-Host "Installed $($expected.Count) package files unchanged."

    # Associations: both types open the installed editor with the file as its argument.
    $command = "`"$app\$appExe`" `"%1`""
    foreach ($type in @(@{ Ext = ".$projectExt"; ProgId = "$appName.Project" }, @{ Ext = '.scenepkg'; ProgId = "$appName.ScenePackage" })) {
        $openWith = Get-Item -LiteralPath "$classes\$($type.Ext)\OpenWithProgids"
        Assert-Case ($openWith.GetValueNames() -contains $type.ProgId) "$($type.Ext) does not list $($type.ProgId)."
        Assert-Case ((Get-DefaultValue "$classes\$($type.ProgId)\shell\open\command") -eq $command) "$($type.ProgId) has the wrong open command."
        Assert-Case (-not [string]::IsNullOrWhiteSpace((Get-DefaultValue "$classes\$($type.ProgId)"))) "$($type.ProgId) has no type name."
    }
    $entry = Get-ItemProperty -LiteralPath $uninstallKey
    Assert-Case ($entry.DisplayName -eq $appName) "Unexpected uninstall name: $($entry.DisplayName)"
    Assert-Case ($entry.DisplayVersion -eq $Version) "Unexpected uninstall version: $($entry.DisplayVersion)"
    Assert-Case (Test-Path -LiteralPath (Join-Path $app 'unins000.exe') -PathType Leaf) 'No uninstaller was written.'

    # The installed CLI runs from its new place.
    $help = & (Join-Path $app $cliExe) --help 2>&1
    Assert-Case ($LASTEXITCODE -eq 0) "The installed CLI failed: $($help | Out-String)"
    Assert-Case (($help | Out-String) -like "*$appName*") 'The installed CLI did not name the product.'

    # Uninstall. The uninstaller hands over to a temporary copy, so wait for the result.
    $quiet = $entry.QuietUninstallString
    Assert-Case (-not [string]::IsNullOrWhiteSpace($quiet)) 'No quiet uninstall command.'
    $code = Invoke-Waited (Join-Path $app 'unins000.exe') @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART') 300
    Assert-Case ($code -eq 0) "Uninstall exited with $code."
    $deadline = (Get-Date).AddSeconds(60)
    while ((Test-Path -LiteralPath (Join-Path $app $appExe)) -or (Test-Path -LiteralPath $uninstallKey)) {
        if ((Get-Date) -gt $deadline) { throw 'The uninstaller left the installation behind.' }
        Start-Sleep -Milliseconds 250
    }
    $installed = $false
    Assert-Case (-not (Test-Path -LiteralPath "$classes\$appName.Project")) 'The project ProgID was left behind.'
    Assert-Case (-not (Test-Path -LiteralPath "$classes\$appName.ScenePackage")) 'The Scene Package ProgID was left behind.'
    $left = Get-Item -LiteralPath "$classes\.scenepkg\OpenWithProgids" -ErrorAction SilentlyContinue
    Assert-Case ($null -eq $left -or $left.GetValueNames() -notcontains "$appName.ScenePackage") '.scenepkg still lists the application.'
    Assert-Case (-not (Test-Path -LiteralPath "$classes\Applications\$appExe")) 'The Open with entry was left behind.'

    Write-Host "installer: $passed checks passed"
} finally {
    if ($installed -and (Test-Path -LiteralPath (Join-Path $app 'unins000.exe'))) {
        $null = Invoke-Waited (Join-Path $app 'unins000.exe') @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART') 300
        Start-Sleep -Seconds 3
    }
    if (Test-Path -LiteralPath $owned) { Remove-Item -LiteralPath $owned -Recurse -Force -ErrorAction SilentlyContinue }
}
