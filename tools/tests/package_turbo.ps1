# Generated package bytes only. No native executable/model/build is run.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repository = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
. (Join-Path $repository 'tools/package_helpers.ps1')
. (Join-Path $repository 'tools/package_speech.ps1')
. (Join-Path $repository 'tools/package_turbo.ps1')
$owned = Join-Path $repository ('target/package-turbo-' + [guid]::NewGuid().ToString('N'))
function Check([bool]$Value, [string]$Message) { if (-not $Value) { throw $Message } }
$turbo = $null
try {
    [IO.Directory]::CreateDirectory((Join-Path $owned 'crates/ct-app/src/transcription_review')) | Out-Null
    [IO.Directory]::CreateDirectory((Join-Path $owned 'tools/transcription-helper/turbo')) | Out-Null
    [IO.Directory]::CreateDirectory((Join-Path $owned 'docs')) | Out-Null
    $realSmall = Get-PackageSpeechIdentity $repository
    $realTurbo = Get-PackageSpeechIdentity $repository 'Turbo'
    Check ($realSmall.Hash -cne $realTurbo.Hash -and $realSmall.Bytes -ne $realTurbo.Bytes) 'Separate production identities required.'
    $helper = Join-Path $owned 'owned-generated.exe'
    [IO.File]::WriteAllText($helper, 'generated bounded package data; never executed')
    $hash = (Get-FileHash -LiteralPath $helper).Hash.ToLowerInvariant()
    $length = (Get-Item -LiteralPath $helper).Length
    $identity = @"
pub(super) const HELPER_SHA256: Option<&str> = Some("$($realSmall.Hash)");
pub(super) const HELPER_BYTES: Option<u64> = Some($($realSmall.Bytes));
pub(super) const BUILD_ID: &str = "$($realSmall.BuildId)";
pub(super) mod turbo {
pub(crate) const HELPER_SHA256: Option<&str> = Some("$hash");
pub(crate) const HELPER_BYTES: Option<u64> = Some($length);
pub(crate) const BUILD_ID: &str = "$('1' * 64)";
}
"@
    [IO.File]::WriteAllText((Join-Path $owned 'crates/ct-app/src/transcription_review/release_identity.rs'), $identity)
    $release = @{ product_adopted=$true; combined_product_compiled=$true; distribution_authorized=$false; build_id=('1'*64); executable=@{sha256=$hash;bytes=$length}; files=@() }
    $releasePath = Join-Path $owned 'tools/transcription-helper/turbo/release.json'
    [IO.File]::WriteAllText($releasePath, ($release | ConvertTo-Json -Depth 6))
    $refused = $false
    try { $unused = Open-PackageTurbo $owned (Join-Path $owned 'not-executed.exe') } catch { $refused = $_.Exception.Message -eq 'Turbo source has not been approved for this distribution milestone.' }
    Check $refused 'Unapproved distribution must refuse before opening an executable.'
    $release.distribution_authorized = $true
    [IO.File]::WriteAllText($releasePath, ($release | ConvertTo-Json -Depth 6))
    Copy-Item -LiteralPath (Join-Path $repository 'docs/long-caption-generation.md') -Destination (Join-Path $owned 'docs')
    $turbo = Open-PackageTurbo $owned $helper
    $blocked = $false
    try { [IO.File]::WriteAllText($helper, 'must refuse') } catch { $blocked = $true }
    Check $blocked 'Admitted helper must deny ordinary writes.'
    $stage = Join-Path $owned 'stage'
    [IO.Directory]::CreateDirectory($stage) | Out-Null
    Copy-PackageTurbo $turbo $stage
    Check ((Get-FileHash -LiteralPath (Join-Path $stage 'ct-speech-turbo.exe')).Hash.ToLowerInvariant() -ceq $hash) 'Exact staged bytes required.'
    Check ((Get-Content -LiteralPath (Join-Path $stage 'SpeechTurboHelper-SOURCE.txt') -Raw).Contains($hash)) 'Notice must name the exact helper.'
    Check (@(Get-ChildItem -LiteralPath $stage -Recurse -File).Count -eq 3) 'Only helper, source notice and guide are copied.'
    [IO.File]::WriteAllText((Join-Path $stage 'ct-speech-turbo.exe'), 'changed')
    $refused = $false
    try { Assert-StagedPackageTurbo $turbo $stage } catch { $refused = $true }
    Check $refused 'Changed staged bytes must refuse.'
    Write-Host 'PASS: separate identities, distribution refusal, held bytes, staged helper/notice/guide and mismatch refusal.'
} finally {
    if ($null -ne $turbo) { $turbo.Stream.Dispose() }
    if (Test-Path -LiteralPath $owned) { Remove-PackageTree (Join-Path $repository 'target') $owned }
}
