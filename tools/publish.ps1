#Requires -Version 7.2
# Publishes an allowlisted snapshot of the committed tree to the public repository.
#
#   pwsh tools/publish.ps1 -Version 0.1.0-beta.1                  # build and check only
#   pwsh tools/publish.ps1 -Version 0.1.0-beta.1 -Push -AppId <id> # commit, tag and push
#   First release only: add -FfmpegZip <ffmpeg-8.1-gpl-shared.zip> -HelperDir <folder with
#   the verified ct-speech*.exe> to create the "build-inputs" release before the tag.
#
# The snapshot holds only the paths in tools/publication/allowlist.txt, taken from
# HEAD (never from uncommitted files). Before anything is committed it is scanned for
# forbidden terms and broken relative Markdown links. The terms live in a local,
# untracked file (-Forbidden): one case-insensitive regular expression per line;
# a line "path<TAB>regex" exempts one file from one term.
#
# Pushes use an installation token of the organization's GitHub App, created here
# from its private key, so the public repository shows the app as the actor. The
# commit and tag carry the app's bot identity and a UTC timestamp. Git credential
# helpers are disabled for the push, and nothing is ever force-pushed.
param(
    [Parameter(Mandatory)][string]$Version,
    [string]$Clone = (Join-Path $PSScriptRoot '../target/publication/public'),
    [string]$Forbidden = (Join-Path $HOME '.cinetake-publish/forbidden.txt'),
    [string]$Owner = 'cinetake',
    [string]$Repository = 'cinetake',
    [switch]$Push,
    [string]$AppId,
    [string]$KeyPath = (Join-Path $HOME '.cinetake-publish/publisher.pem'),
    # Fixed build inputs, uploaded once to the "build-inputs" release before the first
    # version tag; their SHA-256 must match the pins in .github/workflows/release.yml.
    [string]$FfmpegZip,
    [string]$HelperDir,
    # Maintenance push of main only (for example a CI fix): no tag, no release.
    [switch]$NoTag,
    # Replace a public main that holds a commit that must not stay (for example one
    # pushed with a personal identity): the push overwrites main only while it still
    # points at exactly this full commit id (force-with-lease).
    [string]$ReplaceRemoteHead
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if ($Version -notmatch '^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$') { throw "Not a semantic version: $Version" }
if (git -C $root status --porcelain) { throw 'Commit or discard local changes first; only committed bytes are published.' }
$head = git -C $root rev-parse HEAD
if (-not (Test-Path -LiteralPath $Forbidden)) { throw "Forbidden-terms file missing: $Forbidden" }

function Get-Relative([string]$Base, [string]$Path) { [IO.Path]::GetRelativePath($Base, $Path).Replace('\', '/') }

# 1. Allowlisted snapshot of HEAD. git archive applies the repository's attributes,
# so byte-protected files (for example the SCORM schemas) stay unchanged.
$specs = @(Get-Content -LiteralPath (Join-Path $PSScriptRoot 'publication/allowlist.txt') |
    Where-Object { $_ -and -not $_.StartsWith('#') } |
    ForEach-Object { if ($_.StartsWith('!')) { ":(exclude)$($_.Substring(1))" } else { $_ } })
$keep = [Collections.Generic.HashSet[string]]::new([string[]]@(git -C $root -c core.quotepath=off ls-files -- @specs), [StringComparer]::Ordinal)
$work = Join-Path $root 'target/publication'
$stage = Join-Path $work 'snapshot'
New-Item -ItemType Directory -Force -Path $work | Out-Null
if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
New-Item -ItemType Directory -Path $stage | Out-Null
$tar = Join-Path $work 'snapshot.tar'
git -C $root archive --format=tar -o $tar $head
# Windows' own tar: a GNU tar from Git for Windows reads "D:" as a remote host.
& (Join-Path $env:SystemRoot 'System32/tar.exe') -xf $tar -C $stage
if ($LASTEXITCODE -ne 0) { throw 'Could not unpack the snapshot.' }
Remove-Item -LiteralPath $tar
foreach ($file in Get-ChildItem -LiteralPath $stage -Recurse -File -Force) {
    if (-not $keep.Contains((Get-Relative $stage $file.FullName))) { Remove-Item -LiteralPath $file.FullName -Force }
}
Get-ChildItem -LiteralPath $stage -Recurse -Directory -Force | Sort-Object { $_.FullName.Length } -Descending |
    Where-Object { -not (Get-ChildItem -LiteralPath $_.FullName -Force) } | Remove-Item -Force
$files = @(Get-ChildItem -LiteralPath $stage -Recurse -File -Force)
if ($files.Count -ne $keep.Count) { throw "Snapshot has $($files.Count) files, the allowlist selects $($keep.Count)." }

# 2. Forbidden terms in names and contents.
$terms = [Collections.Generic.List[string]]::new()
$exempt = [Collections.Generic.HashSet[string]]::new()
foreach ($line in Get-Content -LiteralPath $Forbidden) {
    if (-not $line -or $line.StartsWith('#')) { continue }
    if ($line.Contains("`t")) { [void]$exempt.Add($line) } else { $terms.Add($line) }
}
$hits = foreach ($file in $files) {
    $relative = Get-Relative $stage $file.FullName
    $text = $relative + "`n" + [IO.File]::ReadAllText($file.FullName, [Text.Encoding]::Latin1)
    foreach ($term in $terms) {
        if ($text -match "(?i)$term" -and -not $exempt.Contains("$relative`t$term")) { "$relative  [$term]" }
    }
}
if ($hits) { $hits | ForEach-Object { Write-Host "FORBIDDEN $_" }; throw "$(@($hits).Count) forbidden-term hit(s)." }

# 3. Relative Markdown links must stay inside the snapshot (GitHub pages excepted).
$broken = foreach ($file in $files | Where-Object Extension -eq '.md') {
    foreach ($match in [regex]::Matches([IO.File]::ReadAllText($file.FullName), '\]\(([^)\s#]+)')) {
        $target = $match.Groups[1].Value
        if ($target -match '^(https?:|mailto:)' -or $target -match '^\.\./\.\./(releases|issues|security)') { continue }
        if (-not (Test-Path -LiteralPath (Join-Path $file.DirectoryName $target))) { "$(Get-Relative $stage $file.FullName) -> $target" }
    }
}
if ($broken) { $broken | ForEach-Object { Write-Host "BROKEN LINK $_" }; throw "$(@($broken).Count) broken link(s)." }
"Snapshot of $head checked: $($files.Count) files, $($terms.Count) forbidden terms, no hits, no broken links."
if (-not $Push) { "Dry run: $stage"; return }

# 4. App token and bot identity.
if (-not $AppId) { throw 'Pass -AppId of the GitHub App.' }
function ConvertTo-Base64Url([byte[]]$Bytes) { [Convert]::ToBase64String($Bytes).TrimEnd('=').Replace('+', '-').Replace('/', '_') }
$now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
$unsigned = (ConvertTo-Base64Url ([Text.Encoding]::UTF8.GetBytes('{"alg":"RS256","typ":"JWT"}'))) + '.' +
    (ConvertTo-Base64Url ([Text.Encoding]::UTF8.GetBytes("{`"iat`":$($now - 60),`"exp`":$($now + 540),`"iss`":`"$AppId`"}")))
$rsa = [Security.Cryptography.RSA]::Create()
$rsa.ImportFromPem((Get-Content -Raw -LiteralPath $KeyPath))
$jwt = "$unsigned." + (ConvertTo-Base64Url $rsa.SignData([Text.Encoding]::ASCII.GetBytes($unsigned),
    [Security.Cryptography.HashAlgorithmName]::SHA256, [Security.Cryptography.RSASignaturePadding]::Pkcs1))
$api = @{ Accept = 'application/vnd.github+json'; 'X-GitHub-Api-Version' = '2022-11-28' }
$appHeaders = $api + @{ Authorization = "Bearer $jwt" }
$app = Invoke-RestMethod -Uri 'https://api.github.com/app' -Headers $appHeaders
$installation = Invoke-RestMethod -Uri "https://api.github.com/repos/$Owner/$Repository/installation" -Headers $appHeaders
$token = (Invoke-RestMethod -Method Post -Uri "https://api.github.com/app/installations/$($installation.id)/access_tokens" -Headers $appHeaders).token
$bot = Invoke-RestMethod -Uri "https://api.github.com/users/$($app.slug)%5Bbot%5D" -Headers $api
$name = "$($app.slug)[bot]"
$email = "$($bot.id)+$($app.slug)[bot]@users.noreply.github.com"

# 5. One commit and an annotated tag per release in the public clone.
if (-not (Test-Path -LiteralPath (Join-Path $Clone '.git'))) { git init -q -b main $Clone }
if ((git -C $Clone config --get commit.gpgsign) -eq 'true' -or (git -C $Clone config --get tag.gpgsign) -eq 'true') {
    throw 'Commit or tag signing is configured; it would add a personal key. Disable it for the public clone.'
}
Get-ChildItem -LiteralPath $Clone -Force | Where-Object Name -ne '.git' | Remove-Item -Recurse -Force
Get-ChildItem -LiteralPath $stage -Force | Copy-Item -Destination $Clone -Recurse -Force
$date = [DateTimeOffset]::UtcNow.ToString("yyyy-MM-dd'T'HH:mm:ss'+0000'")
$env:GIT_AUTHOR_NAME = $name; $env:GIT_COMMITTER_NAME = $name
$env:GIT_AUTHOR_EMAIL = $email; $env:GIT_COMMITTER_EMAIL = $email
$env:GIT_AUTHOR_DATE = $date; $env:GIT_COMMITTER_DATE = $date
try {
    git -C $Clone -c core.autocrlf=false add -A
    $message = if ($NoTag) { "Cinetake $Version (maintenance)" } else { "Cinetake $Version" }
    if (git -C $Clone status --porcelain) { git -C $Clone commit -q -m $message }
    if (-not $NoTag) { git -C $Clone tag -a "v$Version" -m "Cinetake $Version" }
    $basic = [Convert]::ToBase64String([Text.Encoding]::ASCII.GetBytes("x-access-token:$token"))
    $remote = "https://github.com/$Owner/$Repository.git"
    function Invoke-PublicPush([string[]]$Refs) {
        $arguments = @('-C', $Clone, '-c', 'credential.helper=', '-c', "http.https://github.com/.extraheader=AUTHORIZATION: basic $basic", 'push')
        if ($ReplaceRemoteHead -and $Refs -contains 'main') { $arguments += "--force-with-lease=main:$ReplaceRemoteHead" }
        $arguments += @($remote) + $Refs
        & git @arguments
        if ($LASTEXITCODE -ne 0) { throw "Push of $($Refs -join ', ') failed." }
    }
    Invoke-PublicPush @('main')
    if ($NoTag) { "Pushed main as $name (no tag)."; return }

    # The release workflow needs the build inputs before the tag arrives.
    $repoApi = "https://api.github.com/repos/$Owner/$Repository"
    $tokenHeaders = $api + @{ Authorization = "Bearer $token" }
    $inputs = $null
    try { $inputs = Invoke-RestMethod -Uri "$repoApi/releases/tags/build-inputs" -Headers $tokenHeaders } catch {
        if ($_.Exception.Response.StatusCode.value__ -ne 404) { throw }
    }
    if ($null -eq $inputs) {
        if (-not $FfmpegZip -or -not $HelperDir) { throw 'The build-inputs release is missing; pass -FfmpegZip and -HelperDir.' }
        $workflow = Get-Content -Raw -LiteralPath (Join-Path $stage '.github/workflows/release.yml')
        $pins = @{
            (Split-Path $FfmpegZip -Leaf) = 'FFMPEG_ZIP_SHA256'
            'ct-speech.exe' = 'SPEECH_SHA256'; 'ct-speech-turbo.exe' = 'SPEECH_TURBO_SHA256'; 'ct-speech-words.exe' = 'SPEECH_WORDS_SHA256'
        }
        $uploads = foreach ($inputName in $pins.Keys) {
            $path = if ($inputName -like 'ct-speech*') { Join-Path $HelperDir $inputName } else { $FfmpegZip }
            $pin = [regex]::Match($workflow, "(?m)^\s*$($pins[$inputName]):\s*([0-9a-f]{64})\s*$").Groups[1].Value
            if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() -ne $pin) { throw "$inputName does not match its pin in release.yml." }
            $path
        }
        $body = 'Fixed inputs of the release workflow: the unmodified BtbN FFmpeg 8.1 GPL shared SDK and the verified speech helpers whose identities the application pins. Not an application release.'
        $inputs = Invoke-RestMethod -Method Post -Uri "$repoApi/releases" -Headers $tokenHeaders -ContentType 'application/json' -Body (
            @{ tag_name = 'build-inputs'; target_commitish = 'main'; name = 'Build inputs'; body = $body; prerelease = $true; make_latest = 'false' } | ConvertTo-Json)
        foreach ($path in $uploads) {
            $leaf = Split-Path $path -Leaf
            Invoke-RestMethod -Method Post -Uri "https://uploads.github.com/repos/$Owner/$Repository/releases/$($inputs.id)/assets?name=$leaf" `
                -Headers $tokenHeaders -ContentType 'application/octet-stream' -InFile $path | Out-Null
            "Uploaded build input $leaf"
        }
    }
    Invoke-PublicPush @("v$Version")
} finally {
    'GIT_AUTHOR_NAME', 'GIT_COMMITTER_NAME', 'GIT_AUTHOR_EMAIL', 'GIT_COMMITTER_EMAIL', 'GIT_AUTHOR_DATE', 'GIT_COMMITTER_DATE' |
        ForEach-Object { Remove-Item "Env:$_" -ErrorAction SilentlyContinue }
}
"Pushed v$Version as $name; the release workflow builds the draft release."
