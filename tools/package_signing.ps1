# Optional Authenticode signing for Cinetake's own packaged executables and the installer.
# Dot-sourced only when a signing certificate is requested, so unsigned packaging and
# its tests need no Windows SDK.
#
# The speech helpers are never signed here: the editor admits them by their exact
# SHA-256 and size, and a signature would change both.

function Resolve-PackageSignTool([string]$Path) {
    if (-not [string]::IsNullOrWhiteSpace($Path)) {
        $item = Get-Item -LiteralPath $Path -ErrorAction Stop
        if ($item.PSIsContainer) { throw "signtool path is a directory: $Path" }
        return $item.FullName
    }
    $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits/10/bin'
    if (-not (Test-Path -LiteralPath $kits -PathType Container)) {
        throw 'signtool.exe was not found. Install the Windows SDK or pass -SignToolPath.'
    }
    # Newest SDK version first; version folders sort as versions, not strings.
    $candidates = @(Get-ChildItem -LiteralPath $kits -Directory |
        Where-Object { $_.Name -match '^\d+(\.\d+){3}$' } |
        Sort-Object { [version]$_.Name } -Descending |
        ForEach-Object { Join-Path $_.FullName 'x64/signtool.exe' } |
        Where-Object { Test-Path -LiteralPath $_ -PathType Leaf })
    if ($candidates.Count -eq 0) {
        throw 'signtool.exe was not found. Install the Windows SDK or pass -SignToolPath.'
    }
    return $candidates[0]
}

function Find-PackageSigningCertificate([string]$Thumbprint) {
    foreach ($store in @('Cert:\CurrentUser\My', 'Cert:\LocalMachine\My')) {
        $path = Join-Path $store $Thumbprint
        if (Test-Path -LiteralPath $path) { return Get-Item -LiteralPath $path }
    }
    return $null
}

# Validates the request before any build work starts.
#   -TestCertificate accepts an untrusted (self-signed) root and an empty timestamp URL.
#   It exists for local pipeline checks only; such packages must not be distributed.
function Open-PackageSigning {
    param(
        [Parameter(Mandatory)][string]$Thumbprint,
        [string]$TimestampUrl = '',
        [string]$SignToolPath = '',
        [string]$Description = '',
        [switch]$TestCertificate
    )
    $normalized = ($Thumbprint -replace '\s', '').ToUpperInvariant()
    if ($normalized -notmatch '^[0-9A-F]{40}$') {
        throw 'The signing certificate thumbprint must be 40 hexadecimal characters.'
    }
    $certificate = Find-PackageSigningCertificate $normalized
    if ($null -eq $certificate) {
        throw "No certificate with thumbprint $normalized is in the CurrentUser or LocalMachine personal store."
    }
    if (-not $certificate.HasPrivateKey) {
        # Hardware tokens expose the key through their provider; HasPrivateKey still reports true.
        throw "The certificate $normalized has no accessible private key."
    }
    $codeSigning = '1.3.6.1.5.5.7.3.3'
    $usages = @($certificate.EnhancedKeyUsageList | ForEach-Object { $_.ObjectId })
    if ($usages -notcontains $codeSigning) {
        throw "The certificate $normalized is not valid for code signing."
    }
    $now = Get-Date
    if ($certificate.NotBefore -gt $now -or $certificate.NotAfter -lt $now) {
        throw "The certificate $normalized is not currently valid."
    }
    if ([string]::IsNullOrWhiteSpace($TimestampUrl)) {
        if (-not $TestCertificate) {
            throw 'A release signature needs an RFC 3161 timestamp URL (-SignTimestampUrl) so it stays valid after the certificate expires.'
        }
    } else {
        $uri = $null
        if (-not [Uri]::TryCreate($TimestampUrl, [UriKind]::Absolute, [ref]$uri) -or
            ($uri.Scheme -ne 'http' -and $uri.Scheme -ne 'https')) {
            throw "The timestamp URL is not an absolute http(s) URL: $TimestampUrl"
        }
    }
    $signing = [pscustomobject]@{
        Thumbprint      = $normalized
        TimestampUrl    = $TimestampUrl
        SignTool        = Resolve-PackageSignTool $SignToolPath
        Description     = $Description
        TestCertificate = [bool]$TestCertificate
    }
    if ($TestCertificate) {
        Write-Warning 'Signing with -SignTestCertificate: the result is for local pipeline checks only and must not be distributed.'
    }
    return $signing
}

function Invoke-PackageSigning($Signing, [string[]]$Files) {
    if ($Files.Count -eq 0) { throw 'No files to sign.' }
    foreach ($file in $Files) {
        if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "File to sign not found: $file" }
    }
    $arguments = @('sign', '/sha1', $Signing.Thumbprint, '/fd', 'sha256')
    if (-not [string]::IsNullOrWhiteSpace($Signing.TimestampUrl)) {
        $arguments += @('/tr', $Signing.TimestampUrl, '/td', 'sha256')
    }
    if (-not [string]::IsNullOrWhiteSpace($Signing.Description)) {
        $arguments += @('/d', $Signing.Description)
    }
    $arguments += $Files
    $output = & $Signing.SignTool @arguments 2>&1
    if ($LASTEXITCODE -ne 0) {
        throw ("signtool failed with exit code $LASTEXITCODE`n" + (($output | Out-String).Trim()))
    }
    foreach ($file in $Files) { Assert-PackageSignature $Signing $file }
}

# Confirms the exact signer and, for release signatures, a trusted chain and timestamp.
function Assert-PackageSignature($Signing, [string]$File) {
    $signature = Get-AuthenticodeSignature -LiteralPath $File
    if ($null -eq $signature.SignerCertificate) { throw "No Authenticode signature on $File" }
    if ($signature.SignerCertificate.Thumbprint -ne $Signing.Thumbprint) {
        throw "Unexpected signer on $File`: $($signature.SignerCertificate.Thumbprint)"
    }
    if (-not $Signing.TestCertificate -and $signature.Status -ne 'Valid') {
        throw "The signature on $File is not valid: $($signature.Status) $($signature.StatusMessage)"
    }
    $timestamped = $null -ne $signature.TimeStamperCertificate
    if (-not [string]::IsNullOrWhiteSpace($Signing.TimestampUrl) -and -not $timestamped) {
        throw "The signature on $File has no timestamp."
    }
}
