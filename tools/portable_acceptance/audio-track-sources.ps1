# Optional schema-15 source-routing acceptance using only owned generated media.
Set-StrictMode -Version Latest

function New-GeneratedTrackSourcesProject([string]$Directory) {
    $sound = Join-Path $Directory 'Track sources generated stereo.wav'
    $project = Join-Path $Directory 'Track sources schema15.ctproj'
    $missing = Join-Path $Directory 'Track sources missing.ctproj'
    $unbound = Join-Path $Directory 'Track sources unbound.ctproj'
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
            # Exact binary magnitudes 1/2 and 1/8 swap after one second. Both
            # audio tracks use this source with aligned clocks, so their sum is
            # independently known without invoking a mixer or peak detector.
            $left = if ($sample -lt 48000) { 16384 } else { 4096 }
            $right = if ($sample -lt 48000) { 4096 } else { 16384 }
            if (($sample % 48) -ge 24) { $left = -$left }
            if (($sample % 64) -ge 32) { $right = -$right }
            $writer.Write([int16]$left); $writer.Write([int16]$right)
        }
        Write-NewBytes $sound $memory.ToArray()
    } finally { $writer.Dispose(); $memory.Dispose() }
    $info = @{duration=$duration; container='wav'; video=@(); audio=@(
        @{index=0; sample_rate=48000; channels=2; codec='pcm_s16le'; bit_rate=1536000; title=$null}
    ); file_size=(Get-Item -LiteralPath $sound).Length; is_still_image=$false}
    $tracks = @()
    for ($track=0; $track -lt 2; $track++) {
        $gain = if ($track -eq 0) { 0.5 } else { 0.25 }
        $tracks += @{id=($track+1); volume=$gain; clips=@(
            @{id=($track+1); start=0; duration=$duration;
                source=@{Media=@{media=1;video_stream=$null;audio_stream=0}};
                source_in=0;source_len=$duration}
        )}
    }
    for ($region=0; $region -lt 3; $region++) {
        $bars = @{kind='AudioLevelBars'; size=@(140,120); text=$null;
            style=@{fill=@(20,220,40,255);stroke=$null;corner_radius=0;shadow=$null}}
        # Region zero keeps the omitted/default Composition binding.
        if ($region -gt 0) { $bars.audio_source = @{TrackPreMaster=$region} }
        $tracks += @{id=($region+3); clips=@(
            @{id=($region+3);start=0;duration=$duration;source=@{Annotation=$bars};
                source_in=0;source_len=$null;
                transform=@{position=@{value=@(($region*170-170),0)}}}
        )}
    }
    $data = @{version=15; settings=@{canvas=@(520,160);frame_rate=@{num=30;den=1};
        sample_rate=48000;background=@(0,0,0,255)}; media=@(
        @{id=1;path=[IO.Path]::GetFileName($sound);name='Generated track source';info=$info}
    );timeline=@{tracks=$tracks}}
    $utf8 = [Text.UTF8Encoding]::new($false)
    Write-NewBytes $project ($utf8.GetBytes(($data | ConvertTo-Json -Depth 20)))
    $bound = $data.timeline.tracks[3].clips[0].source.Annotation
    $bound.audio_source = @{TrackPreMaster=999}
    Write-NewBytes $missing ($utf8.GetBytes(($data | ConvertTo-Json -Depth 20)))
    $bound.audio_source = 'Unbound'
    Write-NewBytes $unbound ($utf8.GetBytes(($data | ConvertTo-Json -Depth 20)))
    [pscustomobject]@{Project=$project;Sound=$sound;Missing=$missing;Unbound=$unbound}
}

function Get-TrackSourceBarHeight([byte[]]$Pixels, [int]$Frame, [int]$Region, [int]$Channel) {
    # Each 140x120 annotation is placed at (20+170*region,20). Stereo bars
    # occupy 63 columns each with a 14-column gap; sample three interior columns.
    $center = 20 + 170*$Region + 31 + 77*$Channel
    $green = 0
    for ($y=20; $y -lt 140; $y++) {
        for ($x=$center-1; $x -le $center+1; $x++) {
            $offset = (($Frame * 520 * 160) + $y * 520 + $x) * 4
            if ($Pixels[$offset] -lt 80 -and $Pixels[$offset+1] -gt 160 -and $Pixels[$offset+2] -lt 100) {
                $green++
            }
        }
    }
    $green / 3.0
}

function Assert-PortableTrackSources {
    param([string]$Cli, [string]$Ffmpeg, [string]$Ffprobe, [string]$Directory, [hashtable]$Call)
    $fixture = New-GeneratedTrackSourcesProject $Directory
    $inputs = @($fixture.Sound,$fixture.Project,$fixture.Missing,$fixture.Unbound)
    $hashes = @{}
    foreach ($inputFile in $inputs) { $hashes[$inputFile] = (Get-FileHash -LiteralPath $inputFile -Algorithm SHA256).Hash }
    $movie = Join-Path $Directory 'Track sources silent video.mp4'
    $raw = Join-Path $Directory 'Track sources decoded.rgba'
    $options = @('--software','--video','h264','--audio','none','--quality','best',
        '--resolution','520x160','--fps','30','--captions','off','--no-chapters')
    $null = Invoke-CheckedProcess $Cli (@('export',$fixture.Project,$movie) + $options) @Call -Label 'packaged schema-15 local-track export'
    Assert-Condition ((Get-Item -LiteralPath $movie).Length -le 32MB) 'Track-source output exceeded its byte budget'
    $probe = Invoke-CheckedProcess $Ffprobe @('-v','error','-count_frames','-show_streams',
        '-show_format','-of','json',$movie) @Call -Label 'independent track-source inspection'
    $metadata = $probe.Stdout | ConvertFrom-Json
    $video = @($metadata.streams | Where-Object { $_.codec_type -eq 'video' })
    $audio = @($metadata.streams | Where-Object { $_.codec_type -eq 'audio' })
    Assert-Condition ($video.Count -eq 1 -and $audio.Count -eq 0) 'Track-source export must contain one video stream and no audio stream'
    Assert-Condition ($video[0].codec_name -eq 'h264' -and $video[0].width -eq 520 -and
        $video[0].height -eq 160 -and $video[0].nb_read_frames -eq '60') 'Incorrect track-source codec/geometry/frame count'
    $duration = [double]::Parse([string]$metadata.format.duration, [Globalization.CultureInfo]::InvariantCulture)
    Assert-Condition ([Math]::Abs($duration - 2.0) -le 0.05) 'Incorrect track-source duration'
    $null = Invoke-CheckedProcess $Ffmpeg @('-nostdin','-v','error','-n','-i',$movie,
        '-map','0:v:0','-frames:v','61','-fps_mode','passthrough','-pix_fmt','rgba',
        '-f','rawvideo',$raw) @Call -Label 'independent track-source picture decode'
    Assert-Condition ((Get-Item -LiteralPath $raw).Length -eq 60*520*160*4) 'Track-source decoded frame count differs'
    # Exactly 19,968,000 bytes, checked before the only raw-picture read.
    $pixels = [IO.File]::ReadAllBytes($raw)
    for ($region=0; $region -lt 3; $region++) {
        for ($channel=0; $channel -lt 2; $channel++) {
            $height = Get-TrackSourceBarHeight $pixels 0 $region $channel
            Assert-Condition ($height -le 1) 'Track-source frame zero must precede the first analysis bucket'
        }
    }
    foreach ($frame in @(6,36)) {
        $observed = @()
        for ($region=0; $region -lt 3; $region++) {
            # The complete mix is 0.5+0.25 times the source; all peaks stay below
            # one, so no limiter changes these exact binary expectations.
            $gain = @(0.75,0.5,0.25)[$region]
            for ($channel=0; $channel -lt 2; $channel++) {
                $sourcePeak = if (($frame -eq 6 -and $channel -eq 0) -or
                    ($frame -eq 36 -and $channel -eq 1)) { 0.5 } else { 0.125 }
                $expected = 120.0 * (20.0*[Math]::Log10($sourcePeak*$gain)+60.0) / 60.0
                $height = Get-TrackSourceBarHeight $pixels $frame $region $channel
                Assert-Condition ([Math]::Abs($height-$expected) -le 2.5) (
                    'Track-source height differs: frame={0}, region={1}, channel={2}, actual={3:F2}, expected={4:F2}' -f
                    $frame,$region,$channel,$height,$expected)
                $observed += $height
            }
        }
        for ($channel=0; $channel -lt 2; $channel++) {
            Assert-Condition ($observed[$channel]-$observed[2+$channel] -gt 4.0 -and
                $observed[2+$channel]-$observed[4+$channel] -gt 8.0) 'Local-track bars collapsed to the composition or another track'
        }
        Write-Host ('Track-source heights frame {0}: composition={1:F2}/{2:F2}; track1={3:F2}/{4:F2}; track2={5:F2}/{6:F2}' -f
            $frame,$observed[0],$observed[1],$observed[2],$observed[3],$observed[4],$observed[5])
    }
    foreach ($invalid in @($fixture.Missing,$fixture.Unbound)) {
        $refused = [IO.Path]::ChangeExtension($invalid,'.mp4')
        Assert-Condition (-not (Test-Path -LiteralPath $refused)) 'Refusal control destination unexpectedly exists'
        $null = Invoke-CheckedProcess $Cli (@('export',$invalid,$refused) + $options) @Call -ExpectedExit 1 -Label 'unavailable track-source refusal'
        Assert-Condition (-not (Test-Path -LiteralPath $refused)) 'Unavailable track source created an output'
        Assert-NoExportStaging $Directory
    }
    foreach ($inputFile in $inputs) {
        Assert-Condition ((Get-FileHash -LiteralPath $inputFile -Algorithm SHA256).Hash -eq $hashes[$inputFile]) 'Generated track-source input changed'
    }
    Assert-NoExportStaging $Directory
    Write-Host 'PASS: packaged schema-15 composition/local-track heights, silent video, channel change, Missing/Unbound refusal and unchanged inputs.'
}
