# Authenticode signing controls for tools/package_signing.ps1.
# Creates two temporary self-signed certificates in the CurrentUser personal store and a
# private generated executable, then removes all of them. No network timestamp is used.
# Run from Windows PowerShell 5.1 or PowerShell 7 with the Windows SDK installed.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repository = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
. (Join-Path $repository 'tools/package_helpers.ps1')
. (Join-Path $repository 'tools/package_signing.ps1')
$target = [IO.Path]::GetFullPath((Join-Path $repository 'target'))
$owned = Join-Path $target ('package-signing-' + [guid]::NewGuid().ToString('N'))
$compiler = Join-Path ([Environment]::GetFolderPath('Windows')) 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
$certificates = New-Object 'System.Collections.Generic.List[object]'
$passed = 0

function Assert-Case([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw $Message }
}

function Assert-Refused([scriptblock]$Action, [string]$Expected, [string]$Label) {
    $refused = $false
    try { & $Action } catch {
        $refused = $true
        Assert-Case ($_.Exception.Message -like "*$Expected*") "$Label refused for the wrong reason: $($_.Exception.Message)"
    }
    Assert-Case $refused "$Label was not refused."
    $script:passed++
}

function New-ProbeExecutable([string]$Path) {
    $source = Join-Path (Split-Path -Parent $Path) 'probe.cs'
    [IO.File]::WriteAllText($source, 'class Probe { static int Main() { return 0; } }')
    $output = & $compiler /noconfig /nologo /target:exe /platform:anycpu ('/out:' + $Path) $source 2>&1
    Assert-Case ($LASTEXITCODE -eq 0) ("Could not compile the probe executable: " + ($output | Out-String))
}

try {
    Assert-Case (Test-Path -LiteralPath $compiler -PathType Leaf) 'The Windows .NET Framework C# compiler is required.'
    [IO.Directory]::CreateDirectory($target) | Out-Null
    Assert-PackageChild $target $owned
    New-Item -ItemType Directory -Path $owned | Out-Null

    $codeSigning = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=Package signing control' -CertStoreLocation 'Cert:\CurrentUser\My' -NotAfter (Get-Date).AddDays(1)
    $certificates.Add($codeSigning)
    $serverOnly = New-SelfSignedCertificate -Type SSLServerAuthentication -DnsName 'package-signing.invalid' -CertStoreLocation 'Cert:\CurrentUser\My' -NotAfter (Get-Date).AddDays(1)
    $certificates.Add($serverOnly)

    # Request validation happens before any build work.
    Assert-Refused { Open-PackageSigning -Thumbprint 'not-a-thumbprint' -TestCertificate } '40 hexadecimal' 'A malformed thumbprint'
    Assert-Refused { Open-PackageSigning -Thumbprint ('0' * 40) -TestCertificate } 'No certificate' 'An absent certificate'
    Assert-Refused { Open-PackageSigning -Thumbprint $serverOnly.Thumbprint -TestCertificate } 'not valid for code signing' 'A server-only certificate'
    Assert-Refused { Open-PackageSigning -Thumbprint $codeSigning.Thumbprint } 'timestamp URL' 'A release signature without timestamp'
    Assert-Refused { Open-PackageSigning -Thumbprint $codeSigning.Thumbprint -TimestampUrl 'ftp://example.invalid/' } 'not an absolute http(s) URL' 'A non-HTTP timestamp URL'
    Assert-Refused { Open-PackageSigning -Thumbprint $codeSigning.Thumbprint -TestCertificate -SignToolPath $owned } 'is a directory' 'A directory as signtool'

    # Lower-case and spaced thumbprints are normalized.
    $spaced = ($codeSigning.Thumbprint.ToLowerInvariant() -replace '(.{8})', '$1 ').Trim()
    $signing = Open-PackageSigning -Thumbprint $spaced -Description 'Package signing control' -TestCertificate -WarningAction SilentlyContinue
    Assert-Case ($signing.Thumbprint -eq $codeSigning.Thumbprint) 'The thumbprint was not normalized.'
    Assert-Case (Test-Path -LiteralPath $signing.SignTool -PathType Leaf) 'signtool.exe was not resolved.'
    $passed++

    $first = Join-Path $owned 'first.exe'
    $second = Join-Path $owned 'second.exe'
    New-ProbeExecutable $first
    Copy-Item -LiteralPath $first -Destination $second
    Assert-Refused { Assert-PackageSignature $signing $first } 'No Authenticode signature' 'An unsigned executable'
    Assert-Refused { Invoke-PackageSigning $signing @((Join-Path $owned 'missing.exe')) } 'not found' 'A missing file'

    $unsignedHash = (Get-FileHash -LiteralPath $first).Hash
    Invoke-PackageSigning $signing @($first, $second)
    foreach ($file in @($first, $second)) {
        $signature = Get-AuthenticodeSignature -LiteralPath $file
        Assert-Case ($signature.SignerCertificate.Thumbprint -eq $codeSigning.Thumbprint) "Wrong signer on $file"
        Assert-Case ($null -eq $signature.TimeStamperCertificate) 'A test signature must not contact a timestamp server.'
        # The self-signed root is untrusted, so the status must not read as a release signature.
        Assert-Case ($signature.Status -ne 'Valid') 'A self-signed test signature unexpectedly validated.'
    }
    Assert-Case ((Get-FileHash -LiteralPath $first).Hash -ne $unsignedHash) 'Signing did not change the executable.'
    $passed++

    # A release-mode check of the same untrusted signature must fail.
    $release = $signing.PSObject.Copy()
    $release.TestCertificate = $false
    Assert-Refused { Assert-PackageSignature $release $first } 'is not valid' 'An untrusted release signature'

    # A signature by another certificate is rejected.
    $other = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=Other signing control' -CertStoreLocation 'Cert:\CurrentUser\My' -NotAfter (Get-Date).AddDays(1)
    $certificates.Add($other)
    $otherSigning = Open-PackageSigning -Thumbprint $other.Thumbprint -TestCertificate -WarningAction SilentlyContinue
    Assert-Refused { Assert-PackageSignature $otherSigning $first } 'Unexpected signer' 'A foreign signer'

    Write-Host "package_signing: $passed checks passed"
} finally {
    foreach ($certificate in $certificates) {
        Remove-Item -LiteralPath (Join-Path 'Cert:\CurrentUser\My' $certificate.Thumbprint) -ErrorAction SilentlyContinue
    }
    if (Test-Path -LiteralPath $owned) { Remove-Item -LiteralPath $owned -Recurse -Force }
}
