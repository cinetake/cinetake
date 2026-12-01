# Draft acceptance of an existing local portable ZIP. Does not build or capture.
param(
    [Parameter(Mandatory=$true)][string]$ArchivePath,
    [Parameter(Mandatory=$true)][string]$FfmpegPath,
    [Parameter(Mandatory=$true)][string]$FfprobePath,
    [string]$WorkParent = [IO.Path]::GetTempPath(),
    [switch]$AudioLevelBars,
    [switch]$AudioWaveform,
    [switch]$AudioSpectrum,
    [switch]$AudioTrackSources,
    [switch]$CaptionFade,
    [ValidateRange(10,180)][int]$TimeoutSeconds = 90
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'helpers.ps1')
. (Join-Path $PSScriptRoot 'audio-level-bars.ps1')
. (Join-Path $PSScriptRoot 'audio-waveform.ps1')
. (Join-Path $PSScriptRoot 'audio-spectrum.ps1')
. (Join-Path $PSScriptRoot 'audio-track-sources.ps1')
. (Join-Path $PSScriptRoot 'caption-fade.ps1')

$archive = (Get-Item -LiteralPath $ArchivePath).FullName
$ffmpeg = (Get-Item -LiteralPath $FfmpegPath).FullName
$ffprobe = (Get-Item -LiteralPath $FfprobePath).FullName
$parent = (Get-Item -LiteralPath $WorkParent).FullName
Assert-Condition ([IO.Directory]::Exists($parent)) 'WorkParent must be an existing directory'
foreach ($file in @($archive, $ffmpeg, $ffprobe)) { Assert-Condition ([IO.File]::Exists($file)) "Expected a file: $file" }
Assert-Condition ((Get-Item -LiteralPath $archive).Length -le 2GB) 'ZIP input exceeds 2 GiB'
$archiveHash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash
$owned = Join-Path $parent ('ct-portable-' + [guid]::NewGuid().ToString('N'))
# CreateNew ownership: this invocation must not adopt an existing directory.
Assert-Condition (-not (Test-Path -LiteralPath $owned)) 'Private acceptance directory already exists'
$null = New-Item -ItemType Directory -Path $owned -ErrorAction Stop
try {
    $extract = Join-Path $owned 'Portable 世界'
    $inputs = Join-Path $owned 'Generated été русский'
    $state = Join-Path $owned 'Child state'
    foreach ($directory in @($extract,$inputs,$state)) { [void][IO.Directory]::CreateDirectory($directory) }
    Expand-CheckedZip $archive $extract
    $executables = @(Get-ChildItem -LiteralPath $extract -Recurse -File -Filter 'cinetake-cli.exe')
    Assert-Condition ($executables.Count -eq 1) 'ZIP must contain exactly one console executable'
    $cli = $executables[0].FullName
    $package = $executables[0].DirectoryName
    foreach ($name in @('cinetake.exe','LICENSE.txt','NOTICE.txt','README.md','FFmpeg-LICENSE.txt','FFmpeg-SOURCE.txt')) {
        Assert-Condition ([IO.File]::Exists((Join-Path $package $name))) "Missing package member: $name"
    }
    Assert-Amd64Pe $cli
    Assert-Amd64Pe (Join-Path $package 'cinetake.exe')
    foreach ($library in @('avcodec','avformat','avutil','avfilter','avdevice','swresample','swscale')) {
        $dllFiles = @(Get-ChildItem -LiteralPath $package -File -Filter ($library + '-*.dll'))
        Assert-Condition ($dllFiles.Count -eq 1) "Expected one packaged $library DLL"
        Assert-Amd64Pe $dllFiles[0].FullName
    }
    Write-Host "Archive SHA256: $archiveHash"
    Write-Host ("CLI SHA256: " + (Get-FileHash -LiteralPath $cli -Algorithm SHA256).Hash)
    Write-Host ("Host: PowerShell {0}; {1}" -f $PSVersionTable.PSVersion, [Environment]::OSVersion.VersionString)
    $fixture = New-GeneratedProject $inputs
    $call = @{WorkingDirectory=$inputs; StateDirectory=$state; TimeoutSeconds=$TimeoutSeconds}
    $help = Invoke-CheckedProcess $cli @('--help') @call -Label 'packaged help'
    Assert-Condition ($help.Stdout -match 'Usage:' -and $help.Stdout -match 'export PROJECT OUTPUT') 'Packaged console usage is missing'
    foreach ($validator in @($ffmpeg,$ffprobe)) {
        $version = Invoke-CheckedProcess $validator @('-version') @call -Label 'validator version'
        Write-Host (($version.Stdout -split "`r?`n")[0])
    }
    $movie = Join-Path $inputs 'Export 世界.mp4'
    $wave = Join-Path $inputs 'Export русский.wav'
    $null = Invoke-CheckedProcess $cli @('export',$fixture.Project,$movie,'--software','--resolution','64x48','--fps','30','--captions','off','--no-chapters') @call -Label 'packaged MP4 export'
    $null = Invoke-CheckedProcess $cli @('export',$fixture.Project,$wave,'--format','wav','--software','--captions','off','--no-chapters') @call -Label 'packaged WAV export'
    foreach ($output in @($movie,$wave)) {
        Assert-Condition ((Get-Item -LiteralPath $output).Length -le 32MB) 'Half-second output exceeded its explicit byte budget'
    }

    # These explicitly selected external validators are independent of the package;
    # their directories never enter the packaged CLI's PATH or environment.
    $probe = Invoke-CheckedProcess $ffprobe @('-v','error','-count_frames','-show_streams','-show_format','-of','json',$movie) @call -Label 'independent MP4 inspection'
    $metadata = $probe.Stdout | ConvertFrom-Json
    $video = @($metadata.streams | Where-Object { $_.codec_type -eq 'video' })
    $audio = @($metadata.streams | Where-Object { $_.codec_type -eq 'audio' })
    Assert-Condition ($video.Count -eq 1 -and $audio.Count -eq 1) 'Expected one video and one audio stream'
    Assert-Condition ($video[0].codec_name -eq 'h264' -and $video[0].width -eq 64 -and $video[0].height -eq 48 -and $video[0].nb_read_frames -eq '15') 'Incorrect MP4 geometry/codec/frame count'
    Assert-Condition ($audio[0].codec_name -eq 'aac' -and $audio[0].sample_rate -eq '48000' -and $audio[0].channels -eq 2) 'Incorrect MP4 audio format'
    $duration = [double]::Parse([string]$metadata.format.duration, [Globalization.CultureInfo]::InvariantCulture)
    Assert-Condition ([Math]::Abs($duration - 0.5) -le 0.05) 'Incorrect MP4 duration'
    $rgba = Join-Path $inputs 'decoded.rgba'
    $pcm = Join-Path $inputs 'decoded.s16le'
    $aacPcm = Join-Path $inputs 'decoded-aac.s16le'
    $null = Invoke-CheckedProcess $ffmpeg @('-nostdin','-v','error','-n','-i',$movie,'-map','0:v:0','-frames:v','16','-fps_mode','passthrough','-pix_fmt','rgba','-f','rawvideo',$rgba) @call -Label 'independent picture decode'
    $null = Invoke-CheckedProcess $ffmpeg @('-nostdin','-v','error','-n','-i',$wave,'-map','0:a:0','-t','1','-ac','2','-ar','48000','-c:a','pcm_s16le','-f','s16le',$pcm) @call -Label 'independent PCM decode'
    $null = Invoke-CheckedProcess $ffmpeg @('-nostdin','-v','error','-n','-i',$movie,'-map','0:a:0','-t','1','-ac','2','-ar','48000','-c:a','pcm_s16le','-f','s16le',$aacPcm) @call -Label 'independent AAC decode'
    $pixels = [IO.File]::ReadAllBytes($rgba)
    Assert-Condition ($pixels.Length -eq 15 * 64 * 48 * 4) 'Decoded picture count differs'
    for ($frame=0; $frame -lt 15; $frame++) {
        $top = ($frame * 64 * 48 + 12 * 64 + 32) * 4
        $bottom = ($frame * 64 * 48 + 36 * 64 + 32) * 4
        Assert-Condition ($pixels[$top] -gt 180 -and $pixels[$top+2] -lt 60 -and $pixels[$top+3] -eq 255) "Top red picture missing in frame $frame"
        Assert-Condition ($pixels[$bottom+2] -gt 180 -and $pixels[$bottom] -lt 60 -and $pixels[$bottom+3] -eq 255) "Bottom blue picture missing in frame $frame"
    }
    $samples = [IO.File]::ReadAllBytes($pcm)
    Assert-Condition ($samples.Length -eq 24000 * 4) 'Decoded PCM sample count differs'
    for ($sample=0; $sample -lt 24000; $sample++) {
        # Independent integer periods: 48 samples per cycle; phase reverses halfway.
        $positive = ($sample % 48) -lt 24
        if ($sample -ge 12000) { $positive = -not $positive }
        $left = if ($positive) { 8192 } else { -8192 }
        $right = if ($positive) { -4096 } else { 4096 }
        Assert-Condition ([BitConverter]::ToInt16($samples, $sample*4) -eq $left -and [BitConverter]::ToInt16($samples, $sample*4+2) -eq $right) "PCM differs at sample $sample"
    }
    $lossy = [IO.File]::ReadAllBytes($aacPcm)
    Assert-Condition ($lossy.Length % 4 -eq 0 -and $lossy.Length -ge 24000*4 -and $lossy.Length -le 25024*4) 'AAC duration/padding is outside one codec frame'
    $leftEnergy = 0.0; $rightEnergy = 0.0
    for ($sample=1024; $sample -lt 23000; $sample++) {
        $leftEnergy += [Math]::Abs([int][BitConverter]::ToInt16($lossy,$sample*4))
        $rightEnergy += [Math]::Abs([int][BitConverter]::ToInt16($lossy,$sample*4+2))
    }
    Assert-Condition ($leftEnergy / 21976 -gt 4096 -and $rightEnergy / 21976 -gt 2048) 'AAC channels unexpectedly became silent or too quiet'
    foreach ($protected in @($movie,$fixture.Sound,$fixture.Project)) {
        $before = (Get-FileHash -LiteralPath $protected -Algorithm SHA256).Hash
        $null = Invoke-CheckedProcess $cli @('export',$fixture.Project,$protected,'--format','wav','--software','--captions','off') @call -Label 'protected destination' -ExpectedExit 2
        Assert-Condition ((Get-FileHash -LiteralPath $protected -Algorithm SHA256).Hash -eq $before) 'Protected destination bytes changed'
    }
    if ($AudioLevelBars) {
        Assert-PortableLevelBars -Cli $cli -Ffmpeg $ffmpeg -Ffprobe $ffprobe -Directory $inputs -Call $call
    }
    if ($AudioWaveform) {
        Assert-PortableWaveform -Cli $cli -Ffmpeg $ffmpeg -Ffprobe $ffprobe -Directory $inputs -Call $call
    }
    if ($AudioSpectrum) {
        Assert-PortableSpectrum -Cli $cli -Ffmpeg $ffmpeg -Ffprobe $ffprobe -Directory $inputs -Call $call
    }
    if ($AudioTrackSources) {
        Assert-PortableTrackSources -Cli $cli -Ffmpeg $ffmpeg -Ffprobe $ffprobe -Directory $inputs -Call $call
    }
    if ($CaptionFade) {
        Assert-PortableCaptionFade -Cli $cli -Ffmpeg $ffmpeg -Ffprobe $ffprobe -Directory $inputs -Call $call
    }
    Assert-NoExportStaging $inputs
    Assert-Condition ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -eq $archiveHash) 'Input ZIP changed'
} finally { Remove-OwnedDirectory $owned $parent }
Write-Host 'PASS: packaged help, Unicode media/project paths, MP4/WAV export, decoded pictures/exact PCM, protected destinations, cleanup.'
