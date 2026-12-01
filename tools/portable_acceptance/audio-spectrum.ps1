# Optional schema-14 spectrum acceptance with owned generated stereo tones only.
Set-StrictMode -Version Latest

function New-GeneratedSpectrumProject([string]$Directory) {
    $sound = Join-Path $Directory 'Spectrum generated stereo.wav'
    $project = Join-Path $Directory 'Spectrum schema14.ctproj'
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
            # Coherent FFT bins stay well inside bands 16/20, then 24/31. Their
            # magnitudes stay constant while their frequency positions change.
            $leftBin = if ($sample -lt 48000) { 36 } else { 211 }
            $rightBin = if ($sample -lt 48000) { 84 } else { 900 }
            $phase = 2.0 * [Math]::PI * $sample / 2048.0
            $writer.Write([int16][Math]::Round(8192.0 * [Math]::Sin($leftBin * $phase)))
            $writer.Write([int16][Math]::Round(4096.0 * [Math]::Sin($rightBin * $phase)))
        }
        Write-NewBytes $sound $memory.ToArray()
    } finally { $writer.Dispose(); $memory.Dispose() }
    $soundInfo = @{duration=$duration; container='wav'; video=@(); audio=@(
        @{index=0; sample_rate=48000; channels=2; codec='pcm_s16le'; bit_rate=1536000; title=$null}
    ); file_size=(Get-Item -LiteralPath $sound).Length; is_still_image=$false}
    $spectrum = @{kind='AudioSpectrum'; size=@(320,200); text=$null;
        style=@{fill=@(20,220,40,255); stroke=$null; corner_radius=0; shadow=$null}}
    $data = @{version=14; settings=@{canvas=@(360,240); frame_rate=@{num=30;den=1};
        sample_rate=48000; background=@(0,0,0,255)}; media=@(
        @{id=1; path=[IO.Path]::GetFileName($sound); name='Generated frequency changes'; info=$soundInfo}
    ); timeline=@{tracks=@(
        @{id=1; clips=@(@{id=3;start=0;duration=$duration;source=@{Media=@{media=1;video_stream=$null;audio_stream=0}};source_in=0;source_len=$duration})},
        @{id=2; clips=@(@{id=4;start=0;duration=$duration;source=@{Annotation=$spectrum};source_in=0;source_len=$null})}
    )}}
    Write-NewBytes $project ([Text.UTF8Encoding]::new($false).GetBytes(($data | ConvertTo-Json -Depth 20)))
    [pscustomobject]@{Project=$project; Sound=$sound}
}

function Get-SpectrumBandPixels([byte[]]$Pixels, [int]$Frame, [int]$Lane, [int]$Band) {
    # The centered 320x200 annotation has 32 equally spaced columns. Sample
    # interiors, away from antialiased bar edges and H.264 chroma boundaries.
    $x = 20 + 10 * $Band + 5
    $startY = 20 + 100 * $Lane
    $count = 0
    for ($y=$startY; $y -lt $startY+100; $y++) {
        $offset = (($Frame * 360 * 240) + $y * 360 + $x) * 4
        if ($Pixels[$offset] -lt 80 -and $Pixels[$offset+1] -gt 160 -and $Pixels[$offset+2] -lt 100) { $count++ }
    }
    $count
}

function Assert-PortableSpectrum {
    param([string]$Cli, [string]$Ffmpeg, [string]$Ffprobe, [string]$Directory, [hashtable]$Call)
    $fixture = New-GeneratedSpectrumProject $Directory
    $movie = Join-Path $Directory 'Spectrum silent video.mp4'
    $raw = Join-Path $Directory 'Spectrum decoded.rgba'
    $sourceHash = (Get-FileHash -LiteralPath $fixture.Sound -Algorithm SHA256).Hash
    $projectHash = (Get-FileHash -LiteralPath $fixture.Project -Algorithm SHA256).Hash
    $null = Invoke-CheckedProcess $Cli @('export',$fixture.Project,$movie,'--software',
        '--video','h264','--audio','none','--quality','best','--resolution','360x240',
        '--fps','30','--captions','off','--no-chapters') @Call -Label 'packaged schema-14 silent spectrum export'
    Assert-Condition ((Get-Item -LiteralPath $movie).Length -le 32MB) 'Two-second spectrum output exceeded its byte budget'
    $probe = Invoke-CheckedProcess $Ffprobe @('-v','error','-count_frames','-show_streams',
        '-show_format','-of','json',$movie) @Call -Label 'independent silent spectrum inspection'
    $metadata = $probe.Stdout | ConvertFrom-Json
    $video = @($metadata.streams | Where-Object { $_.codec_type -eq 'video' })
    $audio = @($metadata.streams | Where-Object { $_.codec_type -eq 'audio' })
    Assert-Condition ($video.Count -eq 1 -and $audio.Count -eq 0) 'Spectrum export must have one video stream and no audio stream'
    Assert-Condition ($video[0].codec_name -eq 'h264' -and $video[0].width -eq 360 -and
        $video[0].height -eq 240 -and $video[0].nb_read_frames -eq '60') 'Incorrect spectrum codec/geometry/frame count'
    $null = Invoke-CheckedProcess $Ffmpeg @('-nostdin','-v','error','-n','-i',$movie,
        '-map','0:v:0','-frames:v','61','-fps_mode','passthrough','-pix_fmt','rgba',
        '-f','rawvideo',$raw) @Call -Label 'independent silent spectrum picture decode'
    Assert-Condition ((Get-Item -LiteralPath $raw).Length -eq 60*360*240*4) 'Spectrum decoded frame count differs'
    $pixels = [IO.File]::ReadAllBytes($raw)
    foreach ($frame in @(0,1)) {
        foreach ($lane in @(0,1)) {
            foreach ($band in @(16,20,24,31)) {
                Assert-Condition ((Get-SpectrumBandPixels $pixels $frame $lane $band) -le 2) 'Warm-up exposed an uncompleted spectrum'
            }
        }
    }
    foreach ($item in @(@(0,16,24), @(1,20,31))) {
        $lane=$item[0]; $firstBand=$item[1]; $lastBand=$item[2]
        $early = Get-SpectrumBandPixels $pixels 6 $lane $firstBand
        $future = Get-SpectrumBandPixels $pixels 6 $lane $lastBand
        $late = Get-SpectrumBandPixels $pixels 36 $lane $lastBand
        $past = Get-SpectrumBandPixels $pixels 36 $lane $firstBand
        Assert-Condition ($early -ge 35 -and $future -le 15) "Early spectrum has the wrong frequency: lane=$lane, active=$early, future=$future"
        Assert-Condition ($late -ge 35 -and $past -le 15) "Late spectrum did not move frequency: lane=$lane, active=$late, past=$past"
        $otherEarlyBand = if ($lane -eq 0) { 20 } else { 16 }
        $otherLateBand = if ($lane -eq 0) { 31 } else { 24 }
        Assert-Condition ((Get-SpectrumBandPixels $pixels 6 $lane $otherEarlyBand) -le 15) 'Early spectrum mixed the stereo channels'
        Assert-Condition ((Get-SpectrumBandPixels $pixels 36 $lane $otherLateBand) -le 15) 'Late spectrum mixed the stereo channels'
        Write-Host "Spectrum lane ${lane}: early=$early, future=$future, late=$late, past=$past"
    }
    foreach ($protected in @($movie,$fixture.Sound,$fixture.Project)) {
        $before = (Get-FileHash -LiteralPath $protected -Algorithm SHA256).Hash
        $null = Invoke-CheckedProcess $Cli @('export',$fixture.Project,$protected,'--format','wav',
            '--software','--captions','off') @Call -Label 'spectrum protected destination' -ExpectedExit 2
        Assert-Condition ((Get-FileHash -LiteralPath $protected -Algorithm SHA256).Hash -eq $before) 'Spectrum protected destination changed'
    }
    Assert-Condition ((Get-FileHash -LiteralPath $fixture.Sound -Algorithm SHA256).Hash -eq $sourceHash) 'Generated spectrum source changed'
    Assert-Condition ((Get-FileHash -LiteralPath $fixture.Project -Algorithm SHA256).Hash -eq $projectHash) 'Generated schema-14 project changed'
    Assert-NoExportStaging $Directory
    Write-Host 'PASS: packaged schema-14 spectrum, silent video, warm-up/stereo frequency changes and protected destinations.'
}
