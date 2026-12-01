# Optional schema-13 caption fade acceptance using an owned generated project.
Set-StrictMode -Version Latest

function New-GeneratedCaptionFadeProject([string]$Directory) {
    $project = Join-Path $Directory 'Caption fade schema13.ctproj'
    $duration = [long]1411200000 # Two seconds at 705600000 ticks/second.
    $text = @{text=''; font='Sans Serif'; size=20; bold=$false; italic=$false;
        color=@(255,255,255,255); align='Center'; valign='Middle'; outline=$null;
        padding=8; line_height=1.2}
    $cue = @{id=1; start=[long]176400000; end=[long]1234800000; text='Fade portable';
        style=@{text=$text; background=@(160,160,160,255); margin=8};
        fade=@{opacity=@{value=1.0; keyframes=@(
            @{time=[long]0; value=0.0; easing='Linear'},
            @{time=[long]141120000; value=1.0; easing='Linear'},
            @{time=[long]917280000; value=1.0; easing='Linear'},
            @{time=[long]1058400000; value=0.0; easing='Linear'}
        )}}}
    $data = @{version=13; settings=@{canvas=@(200,120); frame_rate=@{num=20;den=1};
        sample_rate=48000; background=@(0,0,0,255)}; media=@(); timeline=@{
        tracks=@(@{id=1; clips=@(@{id=2; start=0; duration=$duration;
            source=@{Color=@(0,0,0,255)}; source_in=0; source_len=$null})});
        captions=@{cues=@($cue)}
    }}
    Write-NewBytes $project ([Text.UTF8Encoding]::new($false).GetBytes(($data | ConvertTo-Json -Depth 20)))
    $project
}

function Assert-CaptionFadeNotice($Result, [int]$Expected) {
    # This is the English cap-animation-static-output value, not an untranslated key.
    $notice = 'Animation appears in the preview and burned-in video, but not in subtitle files or soft subtitles.'
    $all = $Result.Stdout + "`n" + $Result.Stderr
    $count = [regex]::Matches($all, [regex]::Escape($notice)).Count
    $lines = @($Result.Stderr -split "`r?`n" | Where-Object { $_ -ceq $notice })
    Assert-Condition ($count -eq $Expected -and $lines.Count -eq $Expected) "Caption notice count/channel differs: expected=$Expected occurrences=$count exact-stderr-lines=$($lines.Count)"
}

function Read-PortableCaptionVideo {
    param([string]$Movie, [string]$Raw, [string]$SubtitleCodec,
        [string]$Ffmpeg, [string]$Ffprobe, [hashtable]$Call)
    Assert-Condition ((Get-Item -LiteralPath $Movie).Length -le 32MB) 'Two-second caption output exceeded its byte budget'
    $probe = Invoke-CheckedProcess $Ffprobe @('-v','error','-count_frames','-show_streams',
        '-show_format','-of','json',$Movie) @Call -Label 'independent caption stream inspection'
    $metadata = $probe.Stdout | ConvertFrom-Json
    $video = @($metadata.streams | Where-Object { $_.codec_type -eq 'video' })
    $audio = @($metadata.streams | Where-Object { $_.codec_type -eq 'audio' })
    $subtitles = @($metadata.streams | Where-Object { $_.codec_type -eq 'subtitle' })
    Assert-Condition ($video.Count -eq 1 -and $audio.Count -eq 0) 'Caption fixture must contain one silent video stream'
    Assert-Condition ($video[0].codec_name -eq 'h264' -and $video[0].width -eq 200 -and
        $video[0].height -eq 120 -and $video[0].nb_read_frames -eq '40') 'Incorrect caption codec/geometry/frame count'
    if ([string]::IsNullOrEmpty($SubtitleCodec)) {
        Assert-Condition ($subtitles.Count -eq 0) 'Burn-in unexpectedly contains a subtitle stream'
    } else {
        Assert-Condition ($subtitles.Count -eq 1 -and $subtitles[0].codec_name -eq $SubtitleCodec) "Expected one $SubtitleCodec stream"
    }
    $duration = [double]::Parse([string]$metadata.format.duration, [Globalization.CultureInfo]::InvariantCulture)
    Assert-Condition ([Math]::Abs($duration - 2.0) -le 0.05) 'Incorrect caption video duration'
    $null = Invoke-CheckedProcess $Ffmpeg @('-nostdin','-v','error','-n','-i',$Movie,
        '-map','0:v:0','-frames:v','41','-fps_mode','passthrough','-pix_fmt','rgba',
        '-f','rawvideo',$Raw) @Call -Label 'independent caption picture decode'
    Assert-Condition ((Get-Item -LiteralPath $Raw).Length -eq 40*200*120*4) 'Caption decoded frame count differs'
    # The exact-length guard bounds this read to 3.84 MB; do not enumerate bytes
    # through the PowerShell output pipeline.
    [pscustomobject]@{Pixels=[IO.File]::ReadAllBytes($Raw)}
}

function Get-CaptionFadeEnergy([byte[]]$Pixels, [int]$Frame) {
    [long]$energy = 0
    $begin = $Frame * 200 * 120 * 4
    $end = $begin + 200 * 120 * 4
    for ($offset=$begin; $offset -lt $end; $offset+=4) {
        $energy += [int]$Pixels[$offset] + [int]$Pixels[$offset+1] + [int]$Pixels[$offset+2]
    }
    $energy
}

function Assert-CaptionFadePictures([byte[]]$Pixels) {
    $energy = @{}
    foreach ($frame in @(4,5,6,7,8,9,20,31,32,33,34,35,39)) {
        $energy[$frame] = Get-CaptionFadeEnergy $Pixels $frame
    }
    [double]$full = $energy[20]
    Assert-Condition ($full -gt 500000) 'Caption plateau has no substantial visible text/background'
    foreach ($frame in @(4,5,35,39)) {
        Assert-Condition ($energy[$frame] -le 0.01*$full) "Caption visible outside cue or at zero-alpha start: frame=$frame"
    }
    # 20 fps: cue starts at frame 5; entry .25/.5/.75/full occupies 6..9.
    # Broad monotone margins tolerate codec/color-space differences without
    # accepting a static fully visible cue or a reset/reversed fade clock.
    Assert-Condition ($energy[6] -gt 0.1*$full -and $energy[6] -lt 0.85*$full) 'Quarter-entry picture is not partially visible'
    foreach ($frame in @(7,8,9)) {
        Assert-Condition ($energy[$frame] -gt $energy[$frame-1]+0.05*$full) "Entry failed to increase: frame=$frame"
    }
    foreach ($frame in @(9,31)) {
        Assert-Condition ([Math]::Abs($energy[$frame]-$full) -lt 0.06*$full) "Caption plateau changed: frame=$frame"
    }
    foreach ($frame in @(32,33,34)) {
        Assert-Condition ($energy[$frame] -lt $energy[$frame-1]-0.05*$full) "Exit failed to decrease: frame=$frame"
    }
    foreach ($pair in @(@(6,34),@(7,33),@(8,32))) {
        Assert-Condition ([Math]::Abs($energy[$pair[0]]-$energy[$pair[1]]) -lt 0.05*$full) "Entry/exit phases differ: frames=$pair"
    }
    Write-Host ('Caption RGB sums: ' + ((@(4,5,6,7,8,9,20,31,32,33,34,35,39) | ForEach-Object { "$_=$($energy[$_])" }) -join '; '))
    $full
}

function Assert-PortableCaptionFade {
    param([string]$Cli, [string]$Ffmpeg, [string]$Ffprobe, [string]$Directory, [hashtable]$Call)
    $project = New-GeneratedCaptionFadeProject $Directory
    $projectHash = (Get-FileHash -LiteralPath $project -Algorithm SHA256).Hash
    $full = 0.0
    foreach ($mode in @('burn','soft','ass')) {
        $extension = if ($mode -eq 'ass') { 'mkv' } else { 'mp4' }
        $movie = Join-Path $Directory ("Caption $mode.$extension")
        $raw = Join-Path $Directory ("Caption $mode decoded.rgba")
        $result = Invoke-CheckedProcess $Cli @('export',$project,$movie,'--software',
            '--video','h264','--audio','none','--quality','best','--resolution','200x120',
            '--fps','20','--captions',$mode,'--no-chapters') @Call -Label "packaged schema-13 caption $mode export"
        $expectedNotice = if ($mode -eq 'burn') { 0 } else { 1 }
        Assert-CaptionFadeNotice $result $expectedNotice
        $codec = switch ($mode) { 'soft' {'mov_text'} 'ass' {'ass'} default {''} }
        $decoded = Read-PortableCaptionVideo -Movie $movie -Raw $raw -SubtitleCodec $codec -Ffmpeg $Ffmpeg -Ffprobe $Ffprobe -Call $Call
        if ($mode -eq 'burn') {
            $full = Assert-CaptionFadePictures $decoded.Pixels
        } else {
            foreach ($frame in @(6,20,34)) {
                Assert-Condition ((Get-CaptionFadeEnergy $decoded.Pixels $frame) -le 0.01*$full) "Soft $mode export also burned its caption into frame $frame"
            }
            $format = if ($mode -eq 'ass') { 'ass' } else { 'srt' }
            $codecOption = if ($mode -eq 'ass') { 'copy' } else { 'srt' }
            $subtitle = Invoke-CheckedProcess $Ffmpeg @('-nostdin','-v','error','-i',$movie,
                '-map','0:s:0','-c:s',$codecOption,'-f',$format,'-') @Call -Label "independent $mode subtitle extraction"
            if ($mode -eq 'soft') {
                $text = ($subtitle.Stdout -replace "`r",'' -replace '^\uFEFF','').Trim()
                Assert-Condition ($text -ceq "1`n00:00:00,250 --> 00:00:01,750`nFade portable") 'mov_text lost the static cue text or timing'
            } else {
                $events = @($subtitle.Stdout -split "`r?`n" | Where-Object { $_ -match '^Dialogue:' })
                Assert-Condition ($events.Count -eq 1) 'ASS must contain one static dialogue'
                $fields = $events[0] -split ',',10
                Assert-Condition ($fields.Count -eq 10 -and $fields[1] -eq '0:00:00.25' -and
                    $fields[2] -eq '0:00:01.75' -and $fields[9].EndsWith('Fade portable')) 'ASS lost the static cue text or timing'
                Assert-Condition ($fields[9] -notmatch '\\(?:fad|fade|t|move)\s*\(') 'ASS unexpectedly contains animated overrides'
            }
        }
        $before = (Get-FileHash -LiteralPath $movie -Algorithm SHA256).Hash
        $null = Invoke-CheckedProcess $Cli @('export',$project,$movie,'--software','--captions','off') @Call -Label 'caption protected output' -ExpectedExit 2
        Assert-Condition ((Get-FileHash -LiteralPath $movie -Algorithm SHA256).Hash -eq $before) 'Caption output changed after refused overwrite'
    }
    $null = Invoke-CheckedProcess $Cli @('export',$project,$project,'--format','wav',
        '--software','--captions','off') @Call -Label 'caption protected project' -ExpectedExit 2
    Assert-Condition ((Get-FileHash -LiteralPath $project -Algorithm SHA256).Hash -eq $projectHash) 'Generated schema-13 project changed'
    Assert-NoExportStaging $Directory
    Write-Host 'PASS: packaged schema-13 caption fade, burned entry/plateau/exit, static mov_text/ASS, one notice per soft export and protected files.'
}
