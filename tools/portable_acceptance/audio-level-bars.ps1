# Optional schema-11 stereo bars acceptance using only owned generated media.
Set-StrictMode -Version Latest

function New-GeneratedLevelBarsProject([string]$Directory) {
    $sound = Join-Path $Directory 'Levels generated stereo.wav'
    $project = Join-Path $Directory 'Levels schema11.ctproj'
    $frames = 96000
    $duration = [long]1411200000
    $memory = New-Object IO.MemoryStream
    $writer = New-Object IO.BinaryWriter $memory
    try {
        $writer.Write([Text.Encoding]::ASCII.GetBytes('RIFF')); $writer.Write([int](36 + $frames * 4))
        $writer.Write([Text.Encoding]::ASCII.GetBytes('WAVEfmt ')); $writer.Write([int]16)
        $writer.Write([int16]1); $writer.Write([int16]2); $writer.Write([int]48000)
        $writer.Write([int]192000); $writer.Write([int16]4); $writer.Write([int16]16)
        $writer.Write([Text.Encoding]::ASCII.GetBytes('data')); $writer.Write([int]($frames * 4))
        for ($sample=0; $sample -lt $frames; $sample++) {
            # Exact binary peaks: left/right are 1/8 and 1/32 before one second;
            # their amplitudes swap afterward. Distinct periods preserve stereo.
            $left = if ($sample -lt 48000) { 4096 } else { 1024 }
            $right = if ($sample -lt 48000) { 1024 } else { 4096 }
            if (($sample % 48) -ge 24) { $left = -$left }
            if (($sample % 64) -ge 32) { $right = -$right }
            $writer.Write([int16]$left); $writer.Write([int16]$right)
        }
        Write-NewBytes $sound $memory.ToArray()
    } finally { $writer.Dispose(); $memory.Dispose() }
    $soundInfo = @{duration=$duration; container='wav'; video=@(); audio=@(
        @{index=0; sample_rate=48000; channels=2; codec='pcm_s16le'; bit_rate=1536000; title=$null}
    ); file_size=(Get-Item -LiteralPath $sound).Length; is_still_image=$false}
    $bars = @{kind='AudioLevelBars'; size=@(120,100); text=$null;
        style=@{fill=@(20,220,40,255); stroke=$null; corner_radius=0; shadow=$null}}
    $data = @{version=11; settings=@{canvas=@(160,120); frame_rate=@{num=30;den=1};
        sample_rate=48000; background=@(0,0,0,255)}; media=@(
        @{id=1; path=[IO.Path]::GetFileName($sound); name='Generated level signal'; info=$soundInfo}
    ); timeline=@{tracks=@(
        @{id=1; clips=@(@{id=3;start=0;duration=$duration;source=@{Media=@{media=1;video_stream=$null;audio_stream=0}};source_in=0;source_len=$duration})},
        @{id=2; clips=@(@{id=4;start=0;duration=$duration;source=@{Annotation=$bars};source_in=0;source_len=$null})}
    )}}
    Write-NewBytes $project ([Text.UTF8Encoding]::new($false).GetBytes(($data | ConvertTo-Json -Depth 20)))
    [pscustomobject]@{Project=$project; Sound=$sound}
}

function Get-LevelBarPixelCounts([byte[]]$Pixels, [int]$Frame) {
    $left = 0; $right = 0
    for ($y=0; $y -lt 120; $y++) {
        for ($x=0; $x -lt 160; $x++) {
            $offset = (($Frame * 160 * 120) + $y * 160 + $x) * 4
            # Wide thresholds tolerate H.264 chroma edges; black is excluded.
            if ($Pixels[$offset] -lt 80 -and $Pixels[$offset+1] -gt 160 -and $Pixels[$offset+2] -lt 100) {
                if ($x -lt 80) { $left++ } else { $right++ }
            }
        }
    }
    [pscustomobject]@{Left=$left; Right=$right}
}

function Assert-PortableLevelBars {
    param([string]$Cli, [string]$Ffmpeg, [string]$Ffprobe, [string]$Directory, [hashtable]$Call)
    $fixture = New-GeneratedLevelBarsProject $Directory
    $movie = Join-Path $Directory 'Levels silent video.mp4'
    $raw = Join-Path $Directory 'Levels decoded.rgba'
    $sourceHash = (Get-FileHash -LiteralPath $fixture.Sound -Algorithm SHA256).Hash
    $projectHash = (Get-FileHash -LiteralPath $fixture.Project -Algorithm SHA256).Hash
    $null = Invoke-CheckedProcess $Cli @('export',$fixture.Project,$movie,'--software',
        '--video','h264','--audio','none','--quality','best','--resolution','160x120',
        '--fps','30','--captions','off','--no-chapters') @Call -Label 'packaged schema-11 silent bars export'
    Assert-Condition ((Get-Item -LiteralPath $movie).Length -le 32MB) 'Two-second bars output exceeded its byte budget'
    $probe = Invoke-CheckedProcess $Ffprobe @('-v','error','-count_frames','-show_streams',
        '-show_format','-of','json',$movie) @Call -Label 'independent silent bars inspection'
    $metadata = $probe.Stdout | ConvertFrom-Json
    $video = @($metadata.streams | Where-Object { $_.codec_type -eq 'video' })
    $audio = @($metadata.streams | Where-Object { $_.codec_type -eq 'audio' })
    Assert-Condition ($video.Count -eq 1 -and $audio.Count -eq 0) 'Bars export must contain one video stream and no audio stream'
    Assert-Condition ($video[0].codec_name -eq 'h264' -and $video[0].width -eq 160 -and
        $video[0].height -eq 120 -and $video[0].nb_read_frames -eq '60') 'Incorrect silent bars codec/geometry/frame count'
    $duration = [double]::Parse([string]$metadata.format.duration, [Globalization.CultureInfo]::InvariantCulture)
    Assert-Condition ([Math]::Abs($duration - 2.0) -le 0.05) 'Incorrect silent bars duration'
    $null = Invoke-CheckedProcess $Ffmpeg @('-nostdin','-v','error','-n','-i',$movie,
        '-map','0:v:0','-frames:v','61','-fps_mode','passthrough','-pix_fmt','rgba',
        '-f','rawvideo',$raw) @Call -Label 'independent silent bars picture decode'
    $expectedBytes = 60 * 160 * 120 * 4
    Assert-Condition ((Get-Item -LiteralPath $raw).Length -eq $expectedBytes) 'Silent bars decoded frame count differs'
    # The exact-length check bounds this one read to 4.4 MiB.
    $pixels = [IO.File]::ReadAllBytes($raw)
    $zero = Get-LevelBarPixelCounts $pixels 0
    $early = Get-LevelBarPixelCounts $pixels 6
    $late = Get-LevelBarPixelCounts $pixels 36
    Assert-Condition ($zero.Left + $zero.Right -le 4) 'Frame zero must precede the first complete analysis bucket'
    Assert-Condition ($early.Right -gt 200 -and $early.Left -gt 1.25 * $early.Right) 'Early silent-video bars do not follow the distinct stereo peaks'
    Assert-Condition ($late.Left -gt 200 -and $late.Right -gt 1.25 * $late.Left) 'Later silent-video bars did not swap with the generated stereo signal'
    Write-Host ("Bars decoded green pixels: zero={0}/{1}; early={2}/{3}; late={4}/{5}" -f
        $zero.Left,$zero.Right,$early.Left,$early.Right,$late.Left,$late.Right)
    foreach ($protected in @($movie,$fixture.Sound,$fixture.Project)) {
        $before = (Get-FileHash -LiteralPath $protected -Algorithm SHA256).Hash
        $null = Invoke-CheckedProcess $Cli @('export',$fixture.Project,$protected,'--format','wav',
            '--software','--captions','off') @Call -Label 'bars protected destination' -ExpectedExit 2
        Assert-Condition ((Get-FileHash -LiteralPath $protected -Algorithm SHA256).Hash -eq $before) 'Bars protected destination changed'
    }
    Assert-Condition ((Get-FileHash -LiteralPath $fixture.Sound -Algorithm SHA256).Hash -eq $sourceHash) 'Generated bars source changed during export'
    Assert-Condition ((Get-FileHash -LiteralPath $fixture.Project -Algorithm SHA256).Hash -eq $projectHash) 'Generated schema-11 project changed during export'
    Assert-NoExportStaging $Directory
    Write-Host 'PASS: packaged schema-11 bars, silent video, zero/early/late decoded pictures, protected destinations.'
}
