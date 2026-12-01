# Optional schema-12 waveform acceptance using owned generated stereo DC only.
Set-StrictMode -Version Latest

function New-GeneratedWaveformProject([string]$Directory) {
    $sound = Join-Path $Directory 'Waveform generated stereo.wav'
    $project = Join-Path $Directory 'Waveform schema12.ctproj'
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
            # Opposite one-sided signals have identical absolute peaks. Their
            # signs swap at one second, which must move both envelope traces.
            $left = if ($sample -lt 48000) { 16384 } else { -16384 }
            $writer.Write([int16]$left); $writer.Write([int16](-$left))
        }
        Write-NewBytes $sound $memory.ToArray()
    } finally { $writer.Dispose(); $memory.Dispose() }
    $soundInfo = @{duration=$duration; container='wav'; video=@(); audio=@(
        @{index=0; sample_rate=48000; channels=2; codec='pcm_s16le'; bit_rate=1536000; title=$null}
    ); file_size=(Get-Item -LiteralPath $sound).Length; is_still_image=$false}
    $waveform = @{kind='AudioWaveform'; size=@(200,100); text=$null;
        style=@{fill=@(20,220,40,255); stroke=$null; corner_radius=0; shadow=$null}}
    $data = @{version=12; settings=@{canvas=@(240,140); frame_rate=@{num=30;den=1};
        sample_rate=48000; background=@(0,0,0,255)}; media=@(
        @{id=1; path=[IO.Path]::GetFileName($sound); name='Generated signed signal'; info=$soundInfo}
    ); timeline=@{tracks=@(
        @{id=1; clips=@(@{id=3;start=0;duration=$duration;source=@{Media=@{media=1;video_stream=$null;audio_stream=0}};source_in=0;source_len=$duration})},
        @{id=2; clips=@(@{id=4;start=0;duration=$duration;source=@{Annotation=$waveform};source_in=0;source_len=$null})}
    )}}
    Write-NewBytes $project ([Text.UTF8Encoding]::new($false).GetBytes(($data | ConvertTo-Json -Depth 20)))
    [pscustomobject]@{Project=$project; Sound=$sound}
}

function Get-WaveformTraceRows([byte[]]$Pixels, [int]$Frame, [int]$FromX, [int]$ToX) {
    $counts = @(0,0); $rows = @(0.0,0.0)
    for ($y=0; $y -lt 140; $y++) {
        for ($x=$FromX; $x -lt $ToX; $x++) {
            $offset = (($Frame * 240 * 140) + $y * 240 + $x) * 4
            # Tolerate antialiasing and H.264 chroma edges of a thin trace.
            $red=[int]$Pixels[$offset]; $green=[int]$Pixels[$offset+1]; $blue=[int]$Pixels[$offset+2]
            if ($green -gt 40 -and $green -gt $red+30 -and $green -gt $blue+25) {
                $lane = if ($y -lt 70) { 0 } else { 1 }
                $counts[$lane]++; $rows[$lane]+=$y
            }
        }
    }
    Assert-Condition ($counts[0] -ge 8 -and $counts[1] -ge 8) "Both signed traces must exist: frame=$Frame, counts=$counts"
    @(($rows[0]/$counts[0]), ($rows[1]/$counts[1]))
}

function Assert-PortableWaveform {
    param([string]$Cli, [string]$Ffmpeg, [string]$Ffprobe, [string]$Directory, [hashtable]$Call)
    $fixture = New-GeneratedWaveformProject $Directory
    $movie = Join-Path $Directory 'Waveform silent video.mp4'
    $raw = Join-Path $Directory 'Waveform decoded.rgba'
    $sourceHash = (Get-FileHash -LiteralPath $fixture.Sound -Algorithm SHA256).Hash
    $projectHash = (Get-FileHash -LiteralPath $fixture.Project -Algorithm SHA256).Hash
    $null = Invoke-CheckedProcess $Cli @('export',$fixture.Project,$movie,'--software',
        '--video','h264','--audio','none','--quality','best','--resolution','240x140',
        '--fps','30','--captions','off','--no-chapters') @Call -Label 'packaged schema-12 silent waveform export'
    Assert-Condition ((Get-Item -LiteralPath $movie).Length -le 32MB) 'Two-second waveform output exceeded its byte budget'
    $probe = Invoke-CheckedProcess $Ffprobe @('-v','error','-count_frames','-show_streams',
        '-show_format','-of','json',$movie) @Call -Label 'independent silent waveform inspection'
    $metadata = $probe.Stdout | ConvertFrom-Json
    $video = @($metadata.streams | Where-Object { $_.codec_type -eq 'video' })
    $audio = @($metadata.streams | Where-Object { $_.codec_type -eq 'audio' })
    Assert-Condition ($video.Count -eq 1 -and $audio.Count -eq 0) 'Waveform export must have one video stream and no audio stream'
    Assert-Condition ($video[0].codec_name -eq 'h264' -and $video[0].width -eq 240 -and
        $video[0].height -eq 140 -and $video[0].nb_read_frames -eq '60') 'Incorrect waveform codec/geometry/frame count'
    $null = Invoke-CheckedProcess $Ffmpeg @('-nostdin','-v','error','-n','-i',$movie,
        '-map','0:v:0','-frames:v','61','-fps_mode','passthrough','-pix_fmt','rgba',
        '-f','rawvideo',$raw) @Call -Label 'independent silent waveform picture decode'
    Assert-Condition ((Get-Item -LiteralPath $raw).Length -eq 60*240*140*4) 'Waveform decoded frame count differs'
    $pixels = [IO.File]::ReadAllBytes($raw)
    $zero = Get-WaveformTraceRows $pixels 0 200 216
    $early = Get-WaveformTraceRows $pixels 6 200 216
    $late = Get-WaveformTraceRows $pixels 36 200 216
    $padding = Get-WaveformTraceRows $pixels 6 30 46
    $history = Get-WaveformTraceRows $pixels 36 30 46
    Assert-Condition ($early[0] -lt $zero[0]-5 -and $early[1] -gt $zero[1]+5) 'Signed DC did not move opposite stereo traces away from zero'
    Assert-Condition ($late[0] -gt $zero[0]+5 -and $late[1] -lt $zero[1]-5) 'Trace signs did not swap with the generated signal'
    Assert-Condition ([Math]::Abs($padding[0]-$zero[0]) -lt 2 -and [Math]::Abs($padding[1]-$zero[1]) -lt 2) 'Pre-origin window padding is not zero'
    Assert-Condition ([Math]::Abs($history[0]-$early[0]) -lt 2 -and [Math]::Abs($history[1]-$early[1]) -lt 2) 'Older completed waveform history was lost'
    Write-Host "Waveform trace rows: zero=$zero early=$early late=$late padding=$padding history=$history"
    foreach ($protected in @($movie,$fixture.Sound,$fixture.Project)) {
        $before = (Get-FileHash -LiteralPath $protected -Algorithm SHA256).Hash
        $null = Invoke-CheckedProcess $Cli @('export',$fixture.Project,$protected,'--format','wav',
            '--software','--captions','off') @Call -Label 'waveform protected destination' -ExpectedExit 2
        Assert-Condition ((Get-FileHash -LiteralPath $protected -Algorithm SHA256).Hash -eq $before) 'Waveform protected destination changed'
    }
    Assert-Condition ((Get-FileHash -LiteralPath $fixture.Sound -Algorithm SHA256).Hash -eq $sourceHash) 'Generated waveform source changed'
    Assert-Condition ((Get-FileHash -LiteralPath $fixture.Project -Algorithm SHA256).Hash -eq $projectHash) 'Generated schema-12 project changed'
    Assert-NoExportStaging $Directory
    Write-Host 'PASS: packaged schema-12 waveform, silent video, signed stereo traces, padding/history and protected destinations.'
}
