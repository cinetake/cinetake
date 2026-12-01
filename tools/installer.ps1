# Builds the Windows x64 installer from a finished portable package (tools/package.ps1).
#
#   powershell -ExecutionPolicy Bypass -File tools/installer.ps1 -Version 0.1.0-rc.9
#       [-IsccPath <ISCC.exe>]
#       [-SignCertificateThumbprint <sha1> -SignTimestampUrl <RFC 3161 URL> [-SignToolPath <signtool.exe>]]
#       [-SignTestCertificate]
#
# Product name, publisher, executable and project extension come from crates/ct-brand,
# so a rename still touches only the places listed there. The installer is written next
# to the portable package as dist/<package>-setup.exe. Signing signs both the setup and
# the uninstaller it writes.

param(
    [Parameter(Mandatory)][string]$Version,
    [string]$IsccPath = "",
    [string]$SignCertificateThumbprint = "",
    [string]$SignTimestampUrl = "",
    [string]$SignToolPath = "",
    [switch]$SignTestCertificate
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'package_helpers.ps1')
Assert-PackageVersion $Version
$root = [IO.Path]::GetFullPath((Split-Path -Parent $PSScriptRoot))

function Read-BrandConstant([string]$Source, [string]$Name) {
    $match = [regex]::Match($Source, "pub const $Name`: &str = `"([^`"]+)`";")
    if (-not $match.Success) { throw "crates/ct-brand does not define $Name." }
    return $match.Groups[1].Value
}

function Resolve-Iscc([string]$Path) {
    if (-not [string]::IsNullOrWhiteSpace($Path)) {
        return (Get-Item -LiteralPath $Path -ErrorAction Stop).FullName
    }
    $candidates = @(
        (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6/ISCC.exe'),
        (Join-Path $env:ProgramFiles 'Inno Setup 6/ISCC.exe'),
        (Join-Path $env:LOCALAPPDATA 'Programs/Inno Setup 6/ISCC.exe')
    ) | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf }
    if (@($candidates).Count -eq 0) {
        throw 'ISCC.exe (Inno Setup 6) was not found. Install Inno Setup 6 or pass -IsccPath.'
    }
    return @($candidates)[0]
}

# Four numbers for the file version resource: 0.1.0-rc.9 -> 0.1.0.0.
function Get-NumericVersion([string]$Version) {
    $core = ($Version -split '[-+]', 2)[0]
    return "$core.0"
}

$brand = Get-Content -LiteralPath (Join-Path $root 'crates/ct-brand/src/lib.rs') -Raw
$appName = Read-BrandConstant $brand 'APP_NAME'
$appId = Read-BrandConstant $brand 'APP_ID'
$publisher = Read-BrandConstant $brand 'APP_ORGANIZATION'
$projectExt = Read-BrandConstant $brand 'PROJECT_EXT'
$appExe = "$appId.exe"

$name = "$appName-$Version-windows-x64"
$dist = Join-Path $root 'dist'
$package = Join-Path $dist $name
Assert-PackagePlainPath $package
if (-not (Test-Path -LiteralPath (Join-Path $package $appExe) -PathType Leaf)) {
    throw "No finished package at $package (build it with tools/package.ps1 -Version $Version first)."
}
$outputBase = "$name-setup"
$setup = Join-Path $dist "$outputBase.exe"

$iscc = Resolve-Iscc $IsccPath
$arguments = @(
    '/Qp',
    "/DAppName=$appName",
    "/DAppVersion=$Version",
    "/DNumericVersion=$(Get-NumericVersion $Version)",
    "/DAppPublisher=$publisher",
    "/DAppExe=$appExe",
    "/DProjectExt=$projectExt",
    "/DSourceDir=$package",
    "/DOutputDir=$dist",
    "/DOutputBase=$outputBase",
    "/DSetupIcon=$(Join-Path $root 'crates/ct-app/assets/icon/cinetake.ico')"
)

$signing = $null
if (-not [string]::IsNullOrWhiteSpace($SignCertificateThumbprint)) {
    . (Join-Path $PSScriptRoot 'package_signing.ps1')
    $signing = Open-PackageSigning -Thumbprint $SignCertificateThumbprint -TimestampUrl $SignTimestampUrl -SignToolPath $SignToolPath -Description $appName -TestCertificate:$SignTestCertificate
    # Inno Setup runs this command for the setup and for the uninstaller it embeds.
    # $q is a quote and $f the file to sign.
    $command = '$q' + $signing.SignTool + '$q sign /sha1 ' + $signing.Thumbprint + ' /fd sha256'
    if (-not [string]::IsNullOrWhiteSpace($signing.TimestampUrl)) {
        $command += ' /tr ' + $signing.TimestampUrl + ' /td sha256'
    }
    $command += ' /d $q' + $appName + '$q $f'
    $arguments += @("/Srelease=$command", '/DSignTool=release')
} elseif ($SignTestCertificate -or -not [string]::IsNullOrWhiteSpace($SignTimestampUrl) -or -not [string]::IsNullOrWhiteSpace($SignToolPath)) {
    throw 'Signing options need -SignCertificateThumbprint.'
}

if (Test-Path -LiteralPath $setup) { Remove-Item -LiteralPath $setup }
$arguments += (Join-Path $PSScriptRoot 'installer/installer.iss')
& $iscc @arguments
if ($LASTEXITCODE -ne 0) { throw "ISCC failed with exit code $LASTEXITCODE." }
if (-not (Test-Path -LiteralPath $setup -PathType Leaf)) { throw "ISCC wrote no $setup." }
if ($null -ne $signing) { Assert-PackageSignature $signing $setup }
$hash = (Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash.ToLowerInvariant()
$size = (Get-Item -LiteralPath $setup).Length
Write-Host "Installer: $setup ($size bytes, SHA-256 $hash)"
