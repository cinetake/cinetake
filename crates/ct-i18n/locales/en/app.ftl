## General application strings (English, reference language)

## Menus

# Cursor replacement and recorded path editing.
cursor-image = Cursor image
cursor-image-original = Recorded shape
cursor-image-arrow = Geometric arrow
cursor-image-ring = Ring pointer
cursor-image-crosshair = Crosshair
cursor-image-custom = Custom image
cursor-image-choose = Choose cursor image…
cursor-image-files = Cursor images
cursor-hotspot-x = Hotspot X
cursor-hotspot-y = Hotspot Y
cursor-image-fallback = Cursor image unavailable. The recorded shape is used.
cursor-edit-path = Edit cursor path
cursor-edit-done = Done editing cursor path
cursor-edit-hint = Select or drag a point. Times refer to the original recording. Choose two points to straighten a segment.
cursor-edit-unavailable = No readable cursor movement data is available for this clip.
cursor-edit-limit = This cursor edit exceeds the supported coordinate, time or point limits.
cursor-point-row = Point at { $time } s
cursor-point-handle = Cursor handle at { $time } s
cursor-point-x = Cursor point X
cursor-point-y = Cursor point Y
cursor-delete-point = Delete cursor point
cursor-segment-start = Start segment here
cursor-straighten = Straighten to selected point
cursor-reset-path = Reset cursor path

# Media replacement and missing-file relinking.
replace-title = Replace media…
replace-media-files = Media files
replace-missing = Missing: { $name }
replace-relink = Locate file…
replace-explanation = All uses of this media will keep their edits, effects and timing. Shorter files or missing required streams are rejected.
replace-probing = Analyzing replacement…
replace-cursor-title = Cursor recording data — choose explicitly:
replace-cursor-keep = Keep the current cursor data
replace-cursor-remove = Remove cursor data
replace-cursor-adjacent = Use matching cursor data beside the replacement
replace-apply = Apply replacement
replace-probe-error = The replacement could not be read. Choose a supported media file.
replace-stale = This media changed while the replacement was being prepared. Start again.
replace-incompatible = Choose the same kind of media: video, audio or still image.
replace-stream-missing = The replacement is missing a video or audio stream used by an edit.
replace-too-short = The replacement is too short for the existing edits, frozen frames or masks.
replace-complete = Media replaced. All edits were preserved.

## Captions export and matte sources
preset-mkv-h264 = MKV (H.264)
export-captions = Captions
export-captions-mode = Caption export mode
export-captions-off = Do not export captions
export-captions-burn = Burn into picture
export-captions-soft = Soft subtitles (MP4 text / MKV SRT)
export-captions-ass = Soft subtitles (MKV ASS)
matte-title = Track / media matte
matte-source = Matte source
matte-mode = Matte mode
matte-none = No matte
matte-track = Track
matte-media = Media
matte-missing = Missing matte source
matte-alpha = Alpha
matte-alpha-inverted = Inverted alpha
matte-luma = Luminance
matte-luma-inverted = Inverted luminance
matte-hint = Track sources also work when hidden. Media uses this clip's source time. Cycles and missing sources are transparent.

menu-file = File
menu-edit = Edit
menu-view = View
menu-clip = Clip
menu-export = Export
menu-help = Help
menu-language = Language
menu-recent-projects = Recent Projects
menu-no-recent = No recent projects
language-system = System default ({ $language })

## Actions (menus, command palette, shortcuts)

action-new-project = New Project
action-open-project = Open Project…
action-save-project = Save Project
action-save-project-as = Save Project As…
action-import-media = Import Media…
action-export = Export…
action-record = Record
action-undo = Undo
action-redo = Redo
action-cut = Cut
action-copy = Copy
action-paste = Paste
action-delete = Delete
action-ripple-delete = Ripple Delete
action-split = Split at Playhead
action-select-all = Select All
action-command-palette = Command Palette…
action-preferences = Preferences…
action-toggle-properties = Properties Panel
action-toggle-tools = Tools Panel
action-toggle-theme = Toggle Light/Dark Theme
action-timeline-zoom-in = Zoom In Timeline
action-timeline-zoom-out = Zoom Out Timeline
action-timeline-zoom-fit = Zoom Timeline to Fit
action-play-pause = Play / Pause
action-about = About { $app }
action-quit = Exit
action-add-marker = Add Marker
action-add-track = Add Track
action-goto-start = Go to Start
action-goto-end = Go to End
action-prev-frame = Previous Frame
action-next-frame = Next Frame
# Transport navigation, range marks, gaps and chapter lists
action-prev-edit-point = Previous Edit Point
action-next-edit-point = Next Edit Point
action-prev-marker = Previous Marker
action-next-marker = Next Marker
action-goto-time = Go to Time…
action-mark-in = Mark In
action-mark-out = Mark Out
action-loop-playback = Loop Playback
action-nudge-left = Nudge Clips Left
action-nudge-right = Nudge Clips Right
goto-time-title = Go to time
goto-time-hint = Enter a time such as 1:23;15 (frames), 1:23.500 or 83 (seconds).
goto-time-invalid = This is not a valid time.
goto-time-go = Go
timeline-close-gap = Close Gap
marker-copy-chapters = Copy chapter list
marker-copy-chapters-hint = Copies one line per export chapter, such as "0:00 Intro", for video descriptions.
marker-chapters-copied = Chapter list copied.
marker-chapters-short = Chapter list copied. Many video platforms show chapters only when there are at least 3, each at least 10 seconds long.
marker-chapters-intro = Intro
action-shortcuts = Keyboard Shortcuts

## Left tool tabs

tool-media = Media
tool-library = Library
tool-annotations = Annotations
tool-transitions = Transitions
tool-behaviors = Behaviors
tool-animations = Animations
tool-cursor = Cursor Effects
tool-narration = Voice Narration
tool-audio-fx = Audio Effects
tool-visual-fx = Visual Effects
tool-captions = Captions

## Panels

panel-properties = Properties
panel-properties-empty = Select an item on the canvas or in the timeline to edit its properties.
panel-coming-soon = This tool arrives in a later build.
panel-media-empty = No media yet. Import files, drop them here, or start a recording.
media-items-count = { $count ->
    [one] { $count } item
   *[other] { $count } items
}

## Media bin

media-drop-hint = Drop files to import them
media-preview = Preview
media-remove = Remove from Media Bin
media-close-preview = Close Preview
media-analyzing = Analyzing…
media-failed = This file cannot be imported
media-copy-refused = This file is not the editing copy the import made, so it is not opened. An editing copy holds FFV1 pictures or 32-bit float PCM sound in Matroska and nothing else.
media-provenance-badge = AI
media-provenance-synthetic = AI-generated: { $reasons }
media-provenance-declared = Declared as not AI-generated
media-provenance-unknown = Origin not stated
media-provenance-by-generator = Stated by the program { $name }
media-provenance-by-user = Stated by { $name }
media-provenance-segments = The statement is about { $count } parts of the file.
media-path-unstorable = The file name or a folder name contains characters that the project cannot store. Rename it and try again.
dialog-filter-media = Media files
dialog-filter-all = All files
canvas-preview-title = Preview: { $name }

## Toolbar

toolbar-record = Record
toolbar-export = Export
toolbar-untitled = Untitled Project
toolbar-unsaved = Unsaved changes

## Canvas

canvas-zoom-fit = Fit
canvas-empty-hint = Drag media onto the timeline to start editing.
canvas-mode-select = Select
canvas-mode-pan = Pan
canvas-mode-crop = Crop
canvas-zoom = Zoom

## Timeline

timeline-track = Track { $index }
timeline-empty-hint = Drop media here to start editing.
timeline-lock-track = Lock track
timeline-hide-track = Hide track
timeline-mute-track = Mute track
timeline-magnetic = Magnetic track
timeline-snapping = Snapping
timeline-zoom = Timeline zoom
timeline-range-start = Range start
timeline-range-end = Range end

## Command palette

palette-placeholder = Type a command…
palette-no-results = No matching commands

## Preferences

prefs-title = Preferences
prefs-cache-namespace-invalid = The cache subfolder must be a writable directory, not a file or link: { $path }
prefs-region-outside = The saved region extends beyond this display. Choose a fitting preset or edit the region before recording.
prefs-general = General
prefs-language = Language
prefs-theme = Theme
theme-dark = Dark
theme-light = Light
theme-system = Follow system
prefs-close = Close

# Paths, recording defaults and performance preferences
prefs-recording = Recording defaults
prefs-performance = Performance
prefs-apply = Apply
prefs-saving = Checking folders and saving…
prefs-invalid = The recording defaults or cache limit are outside the supported range.
prefs-worker-error = The preferences worker stopped before saving.
prefs-save-error = Preferences were not applied: { $error }
settings-unreadable = The saved preferences could not be read, so the defaults are used. The previous file was kept as { $path }.
prefs-absolute-folder = Choose an absolute folder path: { $path }
prefs-recordings-folder = Recordings folder
prefs-cache-folder = Media cache folder
prefs-browse = Browse…
prefs-browse-folder = Browse { $folder }
prefs-folder-default = Leave a folder empty to use its default location.
prefs-preview-quality = Preview resolution
prefs-quality-full = Full
prefs-quality-half = Half
prefs-quality-quarter = Quarter
prefs-preview-help = Changes preview rendering and decoding. Export keeps its selected resolution.
prefs-filmstrips = Show timeline filmstrips
prefs-cache-limit = Disk cache limit (MiB)
prefs-cache-help = Stores thumbnails and waveforms. Zero disables disk caching; existing files remain until caching resumes.
prefs-auto-proxies = Create preview proxies for heavy videos after import
prefs-auto-proxies-help = Newly imported videos above Full HD, above 60 fps at Full HD, or in HEVC, AV1 or ProRes get a 720p preview proxy in the background. Needs the disk cache. Recordings are not converted automatically; exports always use the originals.
prefs-recording-help = Used for new recordings. You can change these choices in the recorder before starting.
prefs-source = Default recording source
prefs-monitor = Default display
prefs-window-fresh = Window recording always requires choosing a current window.
prefs-region-x = Region left
prefs-region-y = Region top
prefs-region-width = Region width
prefs-region-height = Region height
prefs-microphone-device = Default microphone
prefs-camera-device = Default camera
prefs-custom-size = Custom size
prefs-camera-width = Camera width
prefs-camera-height = Camera height
prefs-device-missing = Unavailable: { $device }
prefs-device-unavailable = Saved device unavailable: { $device }. Choose a device before using this source.


## About

about-title = About { $app }
about-version = Version { $version }
about-license = Free software under the GNU General Public License v3.0 or later.
about-ffmpeg = Uses libraries from the FFmpeg project (ffmpeg.org) under the GNU GPL v3.
about-disclaimer = { $app } is an independent open-source project. It is not affiliated with or endorsed by any manufacturer of commercial screen recording software.
about-notice = Third-party licenses are listed in the NOTICE file.
about-companion = Companion app: { $name }, the AI video studio whose scene packages { $app } imports.

## Dialogs and status

dialog-ok = OK
dialog-cancel = Cancel
dialog-yes = Yes
dialog-no = No
status-ready = Ready

## Projects and editing

dialog-unsaved-title = Unsaved changes
dialog-unsaved-body = Do you want to save the changes to “{ $name }”?
dialog-save = Save
dialog-dont-save = Don’t Save
close-stopping-work = Stopping the running export or speech recognition before closing… Close again to quit at once; its unfinished files may then remain.
dialog-filter-project = { $app } project
error-open-project = The project could not be opened: { $error }
error-save-project = The project could not be saved: { $error }
error-autosave = Autosave failed, so a crash could lose your unsaved changes. Save the project to keep them. ({ $error })
recover-title = Recover unsaved work
recover-body = { $app } found unsaved work from a previous session.
recover-open = Recover
recover-discard = Discard
edit-error-overlap = There is not enough room at this position.
edit-error-locked = The track is locked.
edit-error-source = The media is not long enough.
edit-error-generic = This change is not possible.
edit-error-clipboard-media = A copied clip refers to a missing or ambiguous media entry.
edit-error-clipboard-matte = Copy the mask track together with the clip, or paste in its original timeline.
media-in-use = This media is used on the timeline.
media-missing = { $count ->
    [one] { $count } media file is missing.
   *[other] { $count } media files are missing.
}
cursor-data-missing = { $count ->
    [one] { $count } cursor data file is missing, so its recording shows no mouse pointer.
   *[other] { $count } cursor data files are missing, so their recordings show no mouse pointer.
}
media-add-to-timeline = Add to Timeline at Playhead
timeline-insert-track-above = Insert Track Above
timeline-insert-track-below = Insert Track Below
timeline-remove-track = Remove Track
clip-detach-audio = Separate Video and Audio
marker-remove = Remove Marker
prop-clip = Clip
prop-name = Name
prop-source = Source
prop-start = Start
prop-duration = Duration
prop-media-in = Media in point
prop-track = Track
prop-selected-clips = { $count ->
    [one] { $count } clip selected
   *[other] { $count } clips selected
}

## Clip properties and canvas

prop-transform = Transform
prop-scale = Scale
prop-rotation = Rotation
prop-opacity = Opacity
prop-crop = Crop
prop-crop-left = Left
prop-crop-top = Top
prop-crop-right = Right
prop-crop-bottom = Bottom
prop-audio = Audio
prop-volume = Volume
prop-keyframe-add = Add keyframe at the playhead
prop-keyframe-remove = Remove keyframe at the playhead
prop-reset = Reset properties
canvas-no-gpu = GPU preview is not available

## Export

action-export-frame = Export Frame as Image…
export-title = Export
export-format = Format
export-file = File
export-browse = Browse…
export-size = Size
export-size-project = Project size
export-fps = Frame rate
export-fps-project = Project
export-quality = Quality
quality-best = Best
quality-high = High
quality-medium = Medium
quality-small = Small file
export-hardware = Hardware encoding
export-hardware-none = Software
export-range = Range
export-range-all = Entire timeline
export-range-selection = Selection
export-chapters = Markers as chapters
export-start = Export
export-running = Exporting…
export-progress = Frame { $done } of { $total } · about { $remaining } remaining
export-done = Export finished
export-open-folder = Show in Folder
export-failed = Export failed
export-failed-detail = Export failed: { $error }
export-frame-done = Frame saved: { $path }
preset-mp4-h264 = MP4 – H.264 (most compatible)
preset-mp4-hevc = MP4 – H.265/HEVC (smaller files)
preset-mp4-av1 = MP4 – AV1 (smallest files)
preset-webm = WebM – VP9 + Opus (web)
preset-prores = MOV – ProRes 422 HQ (editing)
preset-gif = Animated GIF
preset-m4a = Audio only – M4A (AAC)
preset-mp3 = Audio only – MP3
preset-wav = Audio only – WAV (uncompressed)

## Recorder

recorder-title = New recording
recorder-source = Record
source-display = Display
source-window = Window
source-region = Region
recorder-pick-window = Choose a window…
recorder-source-title = Choose a recording source
recorder-full-screen = Entire screen
recorder-on-desktop = Select on desktop
recorder-source-refresh = Refresh previews
recorder-source-empty = No sources available. Open a window and refresh the previews.
recorder-window-hint = Click to select or cycle with Tab and press Enter · Esc to cancel
recorder-window-display = This desktop layout cannot be displayed. Check your display settings.
recorder-window-error = Could not select a window: { $error }
recorder-pick-display = Choose a display…
recorder-choose-device = Choose a device…
recorder-saved-device-unavailable = Saved device unavailable
recorder-region-size = Size
recorder-region-custom = Custom
recorder-audio = Audio
recorder-mic = Microphone
recorder-default-device = Default device
recorder-no-mic = No microphone found
recorder-system-audio = System audio
recorder-options = Options
recorder-fps = Frame rate
recorder-fps-output-help = Output frame rate. The screen may deliver fewer distinct frames.
recorder-fps-requested = { $fps } fps output · screen interval requested
recorder-fps-output-only = { $fps } fps output · system screen interval
recorder-countdown = Countdown (3 s)
recorder-remote-visible = Show recording bar during remote access
recorder-remote-visible-help = Countdown and controls stay visible in screen sharing. They may also appear in the recording.
recorder-keystrokes = Record keystrokes
recorder-keystrokes-privacy = Logs the keys you press (for keystroke callouts). Typed passwords are logged too.
recorder-hotkeys = F9 pauses or resumes, F10 stops. The recording bar is not visible in the recording.
recorder-start = Start recording
recorder-starting-in = Recording starts in { $seconds }…
recorder-pause = Pause
recorder-resume = Resume
recorder-stop = Stop
recorder-discard = Discard recording
recorder-failed = Recording failed: { $error }
recorder-failed-partial = Recording stopped: { $error }. What was recorded until then is in { $path }.
recorder-discard-confirm = Discard?
recorder-hotkey-unavailable = Hotkey { $key } is unavailable (probably used by another application).

## Annotations

annotations-callouts = Callouts
annotations-visualizers = Audio visualizers
annotation-audio-level-bars = Stereo level bars
audio-waveform-source = Shows both channels of the composition audio for the selected time before the current position.
audio-waveform-window = Waveform window
audio-waveform-window-value = { $duration } ms
palette-waveform-window = Set waveform window to { $duration } ms
annotation-audio-waveform = Stereo waveform
audio-levels-source = Stereo peaks of the displayed composition (−60 to 0 dBFS).
audio-levels-pending = Preparing audio visualization…
audio-levels-failed = Audio visualization is unavailable.
audio-source-unavailable = Audio source unavailable.
audio-source-select = Audio source
audio-source-composition = Composition
audio-source-unbound = Not assigned
audio-source-track-hint = Uses track effects and volume, before final output limiting. Generated click sounds are excluded.
audio-source-export-unavailable = Video and image export require an available, valid source for every audio visualizer.
export-source-unreadable = A clip's source file cannot be decoded, so the export would be missing that clip: { $path }
export-background-mask-unavailable = A clip removes its background, but its mask has not been computed or cannot be read, so the export would show the background: { $path }
audio-source-analysis-limit = Audio visualization exceeds the supported number of sources or duration.
audio-levels-limit = Audio visualization exceeds the supported timeline range.
audio-levels-retry = Retry audio analysis
audio-levels-refresh = Refresh audio visualization
audio-levels-stale = This preview has changed. Refresh its audio visualization.
audio-levels-layout-refresh = Refresh layout preview
annotations-shapes = Shapes
annotations-arrows = Arrows & lines
annotations-effects = Blur & highlight
annotations-favorites = Favorites
annotations-hint = Click to add at the playhead, or drag onto the timeline.
annotations-no-favorites = No favorites yet. Select an annotation and choose “Add to favorites” in its properties.
annotations-remove-favorite = Remove from favorites
annotations-add-favorite = Add to favorites
annotations-favorite-added = Added to favorites.
annotation-sample-text = Your text here
annotation-sample-title = Title
annotation-text = Text
annotation-arrow = Arrow
annotation-line = Line
shape-rectangle = Rectangle
shape-rounded = Rounded rectangle
shape-ellipse = Ellipse
shape-triangle = Triangle
shape-bubble = Speech bubble
effect-blur = Blur
effect-pixelate = Pixelate
effect-highlight = Highlight
effect-spotlight = Spotlight
line-end-none = None
line-end-arrow = Arrow
line-end-dot = Dot
font-default = Default (sans serif)
prop-text = Text
prop-add-text = Add text
prop-font = Font
prop-font-size = Size
prop-bold = Bold
prop-italic = Italic
prop-align = Alignment
prop-outline = Outline
prop-dashed = Dashed
prop-style = Style
prop-fill = Fill
prop-border = Border
prop-line = Line
prop-line-start = Start
prop-line-end = End
prop-corner-radius = Corner radius
prop-shadow = Shadow
prop-shadow-blur = Shadow blur
prop-shadow-distance = Shadow distance
prop-effect = Effect
prop-effect-type = Type
prop-blur-radius = Radius
prop-block-size = Block size
prop-strength = Strength
prop-dimming = Dimming
prop-feather = Soft edge
prop-effect-shape = Shape
prop-color = Color
prop-size = Size
prop-width = Width
prop-height = Height

## Transitions

transitions-hint = Click to add to both ends of the selected clips, or drag onto a clip edge. Touching clips get one transition between them.
transitions-direction = Direction
transitions-duration = Length
transitions-start = Start
transitions-end = End
transitions-select-clips = Select one or more clips first.
transition-none = None
transition-fade = Fade
transition-fade-black = Through black
transition-fade-white = Through white
transition-slide = Slide
transition-push = Push
transition-wipe = Wipe
transition-zoom = Zoom
direction-left = Left
direction-right = Right
direction-up = Up
direction-down = Down
prop-transitions = Transitions

## Cursor effects

cursor-hint = Effects for the recorded cursor of the selected recording clips.
cursor-select-recording = Select a recording clip with cursor data first.
cursor-highlight = Highlight
cursor-spotlight = Spotlight
cursor-magnify = Magnifier
cursor-clicks = Click rings
cursor-smooth = Smooth movement
cursor-larger = Larger cursor
cursor-hide = Hide cursor
cursor-show = Show cursor
cursor-size = Cursor size
cursor-smoothing = Smoothing
cursor-left-click = Left click
cursor-right-click = Right click
prop-cursor = Cursor

## Zoom and pan

zoom-hint = Move or resize the frame to choose what the selected clip shows. The change is animated from the playhead.
zoom-select-clip = Select a clip on the timeline to zoom into it.
zoom-duration = Animation
zoom-fit = Zoom to fit
zoom-remove = Remove zoom and pan
zoom-auto = Zoom on clicks
zoom-auto-hint = Zooms in where you clicked during the recording and back out afterwards. Replaces this clip's zoom and pan.
zoom-level = Zoom level
zoom-auto-apply = Create zooms from clicks
zoom-auto-none = The recording has no clicks in this clip.
zoom-auto-done = { $count ->
    [one] Created one zoom.
   *[other] Created { $count } zooms.
}

## Phase 8: fx

visual-fx-hint = Click to add an effect to the selected clips, or drag it onto a clip in the timeline.
visual-fx-select-clips = Select one or more video, image or color clips first.
visual-fx-effects = Effects
visual-fx-looks = Color looks
visual-fx-chroma-key = Chroma key
visual-fx-chroma-key-hint = Removes a green or blue screen
visual-fx-color = Color adjustment
visual-fx-color-hint = Brightness, contrast, saturation, temperature
visual-fx-lut = LUT filter
visual-fx-lut-hint = Color grading from a .cube file
visual-fx-mask = Mask
visual-fx-mask-hint = Shows only part of the clip
visual-fx-corners = Rounded corners
visual-fx-corners-hint = Rounds the corners of the clip
visual-fx-border = Border
visual-fx-border-hint = A line along the edge of the clip
visual-fx-shadow = Drop shadow
visual-fx-shadow-hint = A soft shadow behind the clip
visual-fx-glow = Glow
visual-fx-glow-hint = A colored halo around the clip
visual-fx-device-frame = Device frame
visual-fx-device-frame-hint = Shows the clip on a laptop, phone or in a browser
color-preset-vivid = Vivid
color-preset-warm = Warm
color-preset-cool = Cool
color-preset-mono = Black and white
color-preset-faded = Faded
color-preset-dramatic = Dramatic
prop-visual-fx = Visual effects
visual-fx-add = Add
visual-fx-none = No visual effects. Add one here or from the Visual Effects tool.
visual-fx-remove = Remove effect
visual-fx-reset = Reset to defaults
fx-look = Look
fx-look-custom = Custom
fx-brightness = Brightness
fx-contrast = Contrast
fx-saturation = Saturation
fx-temperature = Temperature
fx-gamma = Gamma
fx-lut-file = File
fx-lut-choose = Choose…
fx-lut-dialog = Choose a LUT file
fx-lut-filter = Cube LUT
fx-lut-info = 3D LUT, { $size }×{ $size }×{ $size }
fx-lut-error-missing = The LUT file is missing.
fx-lut-error-read = The LUT file cannot be read.
fx-lut-error-1d = 1D LUTs are not supported. Choose a 3D LUT.
fx-lut-error-no-size = Not a 3D LUT: LUT_3D_SIZE is missing.
fx-lut-error-too-large = The LUT has { $size } points per side; at most 65 are supported.
fx-lut-error-too-small = The LUT size { $size } is too small.
fx-lut-error-syntax = Line { $line } of the LUT file cannot be read.
fx-lut-error-count = { $found ->
    [one] The LUT has one entry instead of { $expected }.
   *[other] The LUT has { $found } entries instead of { $expected }.
}
fx-lut-error-domain = The LUT's DOMAIN_MIN is not below its DOMAIN_MAX.
fx-key-color = Key color
fx-key-green = Green
fx-key-blue = Blue
fx-tolerance = Tolerance
fx-softness = Softness
fx-despill = Remove tint
fx-mask-shape = Shape
fx-mask-position = Position
fx-invert = Invert
fx-offset = Offset
fx-blur = Blur
fx-radius = Radius
fx-intensity = Intensity
fx-device = Device
fx-device-laptop = Laptop
fx-device-monitor = Monitor
fx-device-phone = Phone
fx-device-tablet = Tablet
fx-device-browser = Browser window
fx-finish = Finish
fx-finish-dark = Dark
fx-finish-light = Light

## Phase 8: scene

backgrounds-title = Backgrounds
backgrounds-hint = Click to add a background at the playhead, behind all other clips.
background-gradient = Gradient
background-radial = Radial
background-flow = Flow
background-waves = Waves
background-stripes = Stripes
background-bokeh = Bokeh
prop-background = Background
prop-pattern = Pattern
prop-colors = Colors
prop-speed = Speed
prop-pattern-size = Pattern size
prop-angle = Angle
prop-project = Project
prop-canvas = Canvas
prop-frame-rate = Frame rate
prop-canvas-color = Background color
prop-watermark = Watermark
watermark-add = Add watermark…
watermark-show = Show
watermark-image = Image
watermark-choose = Choose…
watermark-position = Position
watermark-margin = Margin
watermark-missing = The image file cannot be found, so no watermark is shown.
watermark-remove = Remove watermark
anchor-top-left = Top left
anchor-top-right = Top right
anchor-bottom-left = Bottom left
anchor-bottom-right = Bottom right
anchor-center = Center
dialog-filter-images = Images

## Phase 8: audio

audio-fx-hint = Click to apply to the selected clips with audio. Their settings are in the properties panel.
audio-select-clips = Select one or more clips with audio first.
audio-noise-removal = Noise removal
audio-leveling = Leveling
audio-normalize = Normalize
audio-compressor = Compressor
audio-limiter = Limiter
audio-fade-in = Fade in
audio-fade-out = Fade out
audio-ducking = Lower under speech
audio-remove-effect = Remove effect
audio-no-effects = No audio effects yet. Add them from the Audio Effects tab.
audio-amount = Amount
audio-target = Target
audio-peak = Peak
audio-threshold = Threshold
audio-ratio = Ratio
audio-knee = Knee
audio-attack = Attack
audio-release = Release
audio-makeup = Makeup gain
audio-ceiling = Ceiling
audio-equalizer = Voice EQ
audio-eq-high-pass = Rumble filter
audio-eq-high-pass-hint = Removes low rumble such as handling noise, wind or traffic below the cutoff frequency.
audio-eq-cutoff = Cutoff
audio-eq-low = Low (200 Hz)
audio-eq-mid = Mid
audio-eq-mid-frequency = Mid frequency
audio-eq-high = High (8 kHz)
audio-channels = Channels
audio-channels-hint = Which input channels the clip plays on the left and right, for example a microphone recorded on one channel only.
audio-channels-stereo = Stereo
audio-channels-left = Left to both
audio-channels-right = Right to both
audio-channels-mono = Mono mix
audio-measuring = Measuring…
audio-measured = Measured { $value }, gain { $gain }
audio-unmeasurable = Too quiet or too short to measure.
audio-envelope-hint = Volume: drag to change, double-click to add a point.
audio-remove-point = Remove volume point
timeline-track-volume = Track volume
timeline-ducking = Lower this track while other tracks play speech (right-click for settings)
ducking-depth = Reduction

## Phase 8: capture

recorder-camera = Camera
recorder-webcam = Webcam
recorder-no-camera = No camera found
recorder-webcam-resolution = Resolution
recorder-webcam-default = Camera default
recorder-webcam-starting = Starting the camera…
recorder-webcam-error = Camera unavailable: { $error }
recorder-webcam-failed = The webcam recording stopped: { $error }. The screen recording is complete.
narration-hint = Plays the timeline from the playhead while your microphone is recorded. The narration is placed on a free track where it began. Pausing playback ends it.
narration-microphone = Microphone
narration-no-mic = No microphone found. Connect one, then refresh the list.
narration-refresh = Refresh devices
narration-level = Input level
narration-mute = Mute the timeline while recording
narration-start = Record narration
narration-stop = Stop narration
narration-recording = Recording { $time }
narration-failed = The narration could not be recorded: { $error }
narration-empty = Nothing was recorded.

## Phase 8 fixes: capture

recorder-webcam-automatic = Automatic (up to Full HD)
recorder-webcam-stopped-live = The webcam stopped: { $error }. The screen recording continues.
webcam-error-not-found = the camera was not found
webcam-error-disconnected = the camera was disconnected
webcam-error-no-picture = the camera did not deliver a picture
webcam-error-stopped = the camera stopped sending pictures
webcam-error-unsupported = the camera offers no picture format that can be recorded
webcam-error-faulty = the camera reported an error
webcam-error-unavailable = the media components of the system that cameras need are not installed
webcam-error-encoder-stopped = the webcam encoder stopped unexpectedly
effect-files-missing = { $count ->
    [one] { $count } effect file (a color lookup table or the watermark) is missing, so its effect is left out.
   *[other] { $count } effect files (color lookup tables or the watermark) are missing, so their effects are left out.
}

## Phase 8 fixes: audio

prop-reset-hint = Resets position, scale, rotation, opacity, crop and volume. Effects, fades and transitions stay.

## Phase 8 fixes: scene

watermark-unreadable = The image file cannot be read, so no watermark is shown.

## Clip speed and freeze frames

action-freeze-frame = Freeze Frame at Playhead
action-speed-up = Faster
action-slow-down = Slower
action-normal-speed = Normal Speed
action-hold-first-frame = Hold First Frame
action-hold-last-frame = Hold Last Frame
key-ctrl = Ctrl
speed-normal = Normal
speed-custom = Custom…
speed-fit = Fit to
speed-fit-hint = Changes the speed so that the clip lasts this long. The media range stays the same.
speed-plays = Plays { $media } of media in { $length }
speed-linked = Linked clips on other tracks change with it.
speed-extreme-hint = Speech is hard to follow at this speed.
speed-silence-audio = Silence audio
speed-badge-hint = Speed { $speed } · click to change
speed-drag = { $speed } · { $length }
speed-of-range = Speed of Range
speed-range-faster = { $factor }× faster
speed-range-slower = { $factor }× slower
audio-keep-pitch = Keep pitch
audio-keep-pitch-hint = Voices keep their natural pitch when the clip plays faster or slower. Off: the pitch follows the speed.
audio-pitch = Pitch
audio-pitch-hint = Shifts the pitch in semitones without changing the speed
audio-semitones = { $value } st
timeline-edge-hint = Drag to trim. { $key }+drag to change the speed.
timeline-extend-hint = Keep dragging to hold the frame
timeline-media-end = Media end
timeline-still-edge-hint = Drag to change how long the frame stays still. Later clips move along.
timeline-freeze = Freeze frame
prop-freeze = Freeze frame
prop-freeze-frame = Shows the media at { $time }
freeze-no-video = There is no video under the playhead to freeze.
edit-error-speed = Clips can play at 0.1× to 10× their normal speed.

## Freeze region

visual-fx-freeze = Freeze region
visual-fx-freeze-hint = Keeps part of the picture still, e.g. to hide notifications
fx-freeze-frame = Frozen frame
fx-freeze-use-playhead = Use frame at playhead
fx-freeze-edit = Edit on canvas
fx-freeze-edit-hint = Drag the area or its handles on the canvas; Shift keeps the proportions, Esc ends editing
fx-freeze-video-only = A freeze region needs a video clip.

# Keystroke and sketch annotations
keystroke-category = Keystrokes
keystroke-hint = Generate editable text callouts from the selected recording's keystroke log.
keystroke-window = Combine keys within
keystroke-duration = Display duration
keystroke-generate = Generate keystroke callouts
keystroke-select-recording = Select a recording clip with an input log.
keystroke-read-error = The recording's input log could not be read.
keystroke-empty = No recorded keys occur in the selected clip interval.
keystroke-track = Keystrokes
sketch-category = Sketches
sketch-circle = Sketch circle
sketch-arrow = Sketch arrow
sketch-line = Sketch line
sketch-animate = Animate drawing
sketch-duration = Drawing duration

# Captions
cap-add = Add caption
cap-import = Import captions…
cap-files = Subtitle files
cap-export-srt = Export SRT…
cap-export-vtt = Export WebVTT…
cap-import-error = Could not import captions
cap-export-error = Could not export captions
cap-sample = Your caption
cap-timeline-hint = Double-click the caption lane to add a cue. Drag cues or their edges to move or trim.
cap-empty = Add a caption or import an SRT or WebVTT file.
cap-text = Caption text
cap-start = Start (seconds)
cap-end = End (seconds)
cap-font = Font
cap-size = Text size
cap-margin = Bottom margin
cap-bold = Bold
cap-italic = Italic
cap-align-left = Align left
cap-align-center = Align center
cap-align-right = Align right
cap-color = Text color
cap-background = Background
cap-delete = Delete caption
cap-lane = Caption lane
cap-cue = Caption

# Behaviors, motion paths and corner pinning
behavior-hint = Apply a preset to the selected clip, or drag it onto the canvas.
behavior-select = Select a visual clip or annotation.
behavior-fade = Fade
behavior-pop = Pop
behavior-slide = Slide
behavior-typewriter = Typewriter
behavior-pulse = Pulse
behavior-shake = Shake
behavior-entry = Entry
behavior-during = During
behavior-exit = Exit
behavior-start = Start (s)
behavior-duration = Duration (s)
behavior-amount = Amount
behavior-cycles = Cycles
behavior-remove = Remove behavior
behavior-easing = Behavior easing
behavior-linear = Linear
behavior-ease-in = Ease in
behavior-ease-out = Ease out
behavior-ease-in-out = Ease in and out
behavior-hold = Hold
path-title = Motion path
path-draw = Draw motion path
path-edit = Edit path points
path-done = Finish canvas editing
path-draw-hint = Drag to draw a curve. Drag its points to reshape it; double-click to add a point.
path-easing = Path easing
path-duration = Path duration (s)
path-remove = Remove motion path
path-remove-point = Remove point
path-point = Path point
path-x = X
path-y = Y
corner-title = Corner pin
corner-edit = Edit perspective corners
corner-keyframe = Add corner keyframes
corner-remove-keyframe = Remove corner keyframes
corner-remove = Remove corner pin
corner-top-left = Top left
corner-top-right = Top right
corner-bottom-right = Bottom right
corner-bottom-left = Bottom left
corner-invalid = Corners must form a convex quadrilateral. This frame uses the original rectangle.
corner-handle = Perspective handle

# Nested timeline groups
group-selection = Group clips
group-open = Open group
group-ungroup = Ungroup
group-default-name = Group
group-main-timeline = Main timeline
group-name = Group name
group-close-tab = Close { $name } tab
group-local-time = Local time { $time }
group-export-root = Export uses the complete project. Select a range in the main timeline to export part of it.
group-unsupported = This operation would change the picture or sound. Group linked clips and matte sources together. Group effects, timing or overlapping layers may prevent ungrouping.
group-tab = Timeline tab: { $name }
group-depth-limit = This group has reached the maximum nesting depth.
library-name = Library asset name
library-search = Search the library
library-save-selection = Save selection
library-save-effects = Save effect preset
library-saving = Copying asset files…
library-cancel = Cancel saving
library-cancelled = Saving the library asset was cancelled.
library-saved = Asset saved to the library.
library-refresh = Refresh library
library-composition = Composition
library-effects = Effect preset
library-insert = Insert at playhead
library-apply = Apply to selected clips
library-rename = Rename asset
library-remove = Remove from library
library-remove-hint = Referenced files are retained so existing projects keep working.
library-empty = Save selected clips or an effect preset to reuse them in other projects. Drag an asset to the timeline or canvas to insert it.
library-unavailable = The application data folder is unavailable.
library-invalid-entries = Some library entries could not be read. Their files have been retained.
library-error-name = Enter a name of 1–120 characters without control characters.
library-error-duplicate = An asset with this name already exists. Choose another name.
library-error-invalid = This library asset is damaged or contains invalid file references.
library-error-newer = This library asset requires a newer application version.
library-error-missing = A file required by this asset is missing. Restore its media or save the asset again.
library-error-selection = Select clips together with their linked and matte sources. Effect presets require one clip without a track matte.
library-error-io = The library could not read or write its files. Check disk space and folder access.

# Project annotation themes
project-theme-title = Project theme
project-theme-description = Apply colors and a font to every annotation, including groups. New annotations use this theme too.
project-theme-count = { $count } annotations in the project
project-theme-presets = Palettes
project-theme-preset-studio = Studio
project-theme-preset-paper = Paper
project-theme-preset-ember = Ember
project-theme-fill = Fill color
project-theme-text = Text color
project-theme-stroke = Stroke and outline color
project-theme-shadow = Shadow color
project-theme-font = Font family
project-theme-installed-fonts = Installed fonts
project-theme-choose-font = Choose a font
project-theme-font-hint = Fonts are not bundled. Unavailable fonts use the renderer's fallback font.
project-theme-invalid-font = Enter a font family with 1–256 characters and no control characters.
project-theme-apply = Apply theme
project-theme-stop = Stop using theme
project-theme-stop-hint = Keep existing annotation styles. New annotations use their preset styles.
project-theme-cancel = Cancel
project-theme-applied = Theme applied to { $count } annotations.
project-theme-sample = Your story, clearly told
project-theme-preview = Annotation style preview

# Project templates and portable archives.
library-save-template = Save project template
library-template = Project template
library-new-from-template = New project from template
package-pack = Pack project…
package-unpack = Open project package…
package-filter = Project package
package-destination = Choose the parent folder for the extracted project
package-packing = Packing project
package-unpacking = Unpacking project
package-progress-hint = A complete copy is published when the operation finishes.
package-saved = Project package saved.
package-cancelled = Project package operation cancelled.
package-error = Could not process the project package. Check the files, destination, available space and archive format. Existing files are not overwritten.
package-missing = A required file is missing: { $path }. Relink it before packing.
package-exists = The destination already exists: { $path }. Choose a new file or folder.

# Batch project export
batch-title = Batch export
batch-hint = Exports saved project files; unsaved editor changes are not included. Missing files stop that project. Existing outputs are never replaced.
batch-project-filter = Project files
batch-add = Add projects…
batch-folder = Output folder…
batch-up = Move up
batch-down = Move down
batch-remove = Remove
batch-start = Start queue
batch-cancel = Cancel queue
batch-close = Close
batch-edit = Edit queue
batch-output-name = Output file name
batch-pending = Waiting
batch-running = Exporting
batch-completed = Completed
batch-failed = Failed
batch-cancelled = Cancelled
batch-eta = Remaining: { $time }
batch-count = { $done } of { $total } projects processed
batch-summary = { $done } of { $total } projects exported
batch-missing-file = Missing file: { $path }
batch-output-exists = The output already exists: { $path }
batch-output-duplicate = Two queue items use the same output: { $path }
batch-output-invalid = The output extension must match the format: { $path }
batch-project-error = Cannot open project: { $error }
batch-error-detail = Export error: { $error }
batch-worker-ended = The export worker stopped unexpectedly.
batch-short-side = { $size } pixels on the shorter side

# Post-recording layout.
quick-layout-title = Recording layout
quick-layout-description = Try a layout before editing. Your recording stays intact until you apply it.
quick-layout-aspect = Aspect ratio
quick-layout-current = Keep current
quick-layout-landscape = Landscape 16:9
quick-layout-portrait = Portrait 9:16
quick-layout-square = Square 1:1
quick-layout-background = Background color
quick-layout-padding = Screen padding
quick-layout-frame = Screen frame
quick-layout-frame-none = No frame
quick-layout-frame-border = Border
quick-layout-frame-soft = Soft frame
quick-layout-camera = Camera
quick-layout-camera-rectangle = Rectangle
quick-layout-camera-circle = Circle
quick-layout-camera-hidden = Hidden
quick-layout-camera-size = Camera size
quick-layout-camera-position = Camera position
quick-layout-top-left = Top left
quick-layout-top-right = Top right
quick-layout-bottom-left = Bottom left
quick-layout-bottom-right = Bottom right
quick-layout-apply = Apply layout
quick-layout-skip = Keep recording layout
quick-layout-preview = Recording layout preview
quick-layout-error = The layout could not be applied. Check that the recorded clips are available and unlocked.
quick-layout-source-stale = The preview source or time changed. Refresh the layout before applying it.

# Keyboard shortcut preferences
shortcut-title = Keyboard shortcuts
shortcut-help = Select Change, then press a key combination. Esc cancels. Recording shortcuts work globally during recording; changes apply to the next recording.
shortcut-search = Find a command
shortcut-unassigned = Unassigned
shortcut-change = Change
shortcut-clear = Clear
shortcut-reset = Reset
shortcut-change-action = Change shortcut for { $action }
shortcut-clear-action = Clear shortcut for { $action }
shortcut-reset-action = Reset shortcut for { $action }
shortcut-reset-all = Reset all shortcuts
shortcut-back = Back to preferences
shortcut-capturing = Press a combination for { $action } (Esc to cancel).
shortcut-conflict = This combination is assigned to { $action }. Clear that assignment first.
shortcut-invalid = This key cannot be assigned. Esc without modifiers is reserved for closing tools.
shortcut-global-unsupported = Recording shortcuts support letters, numbers, function keys and navigation keys. Choose another key.
shortcut-recorder-pause = Recording: Pause or resume
shortcut-recorder-stop = Recording: Stop
shortcut-recording-hint = Pause or resume: { $pause } · Stop: { $stop } · Marker: { $marker }. Change these in Preferences → Keyboard shortcuts.
shortcut-recorder-marker = Recording: Add marker
recorder-marker-add = Add recording marker
recorder-marker-paused = Resume recording to add a marker.
recorder-marker-count = Markers: { $count }
recorder-marker-label = Marker { $number }
recorder-marker-not-saved = Marker not saved
recorder-marker-failed = The recording marker could not be saved: { $error }
recorder-marker-recovery-failed = Recording markers could not be recovered: { $error }
# Track names of a placed recording; they must fit into the track header.
recording-part-screen = Screen
recording-part-microphone = Microphone
recording-part-system-audio = System audio
recording-part-camera = Camera
recording-part-audio = Audio
recording-length-unknown = The length of { $files } could not be read, so the recording was placed with an assumed length. Drag its end to where it really ends.
recording-length-unknown-part = The length of { $files } could not be read, so the parts of that file were placed as long as the rest of the recording. If the file ends earlier, lock the tracks of the other parts and drag the end of its parts to where it really ends.

# Searchable editor commands.
palette-named-command = { $category }: { $name }
palette-numbered-preset = { $name } { $index }
palette-open-tool = Open tool
palette-unavailable = This command needs a compatible selection or an available device.

# Context commands in the command palette
palette-detach-audio = Separate audio from selected clips
palette-replace-media = Replace or relink selected media…
palette-project-properties = Show project properties
palette-track-matte = Choose track matte…
palette-media-matte = Choose media matte…
palette-matte-alpha = Matte: Alpha
palette-matte-alpha-inverted = Matte: Inverted alpha
palette-matte-luma = Matte: Luminance
palette-matte-luma-inverted = Matte: Inverted luminance
palette-clear-matte = Remove matte
library-enter-name = Enter a name in the Library drawer, then save the asset.

## Project format
project-format-title = Project format
clip-link = Link clips
clip-unlink = Unlink clips
project-format-description = Set the canvas and frame rate for the whole project. Groups with their own canvas keep their dimensions.
project-format-use-monitor = Use screen resolution
project-format-monitor-hint = Use the physical pixel resolution of the display containing this editor window: { $width } × { $height }.
project-format-monitor-unavailable = The resolution of this editor window’s display is unavailable.
project-format-preset = Canvas preset
project-format-custom = Custom dimensions
project-format-width = Canvas width
project-format-height = Canvas height
project-format-frame-rate = Frame rate
project-format-rate-numerator = FPS numerator
project-format-rate-denominator = FPS denominator
project-format-timing-hint = Clip positions and durations stay unchanged. The frame rate sets the preview, frame stepping and default export timing.
project-format-apply = Apply project format
project-format-cancel = Cancel
project-format-invalid-canvas = Use 2–8192 pixels per side, up to 33.5 million pixels in total.
project-format-invalid-rate = Use 1–240 fps, with numerator and denominator between 1 and 1,000,000.
project-format-landscape-720 = Landscape 16:9 · 1280 × 720
project-format-landscape-1080 = Landscape 16:9 · 1920 × 1080
project-format-landscape-2160 = Landscape 16:9 · 4K · 3840 × 2160
project-format-portrait-720 = Portrait 9:16 · 720 × 1280
project-format-portrait-1080 = Portrait 9:16 · 1080 × 1920
project-format-portrait-2160 = Portrait 9:16 · 2160 × 3840
project-format-square-720 = Square 1:1 · 720 × 720
project-format-square-1080 = Square 1:1 · 1080 × 1080
project-format-square-2160 = Square 1:1 · 2160 × 2160
project-format-classic-720 = Classic 4:3 · 960 × 720
project-format-classic-1080 = Classic 4:3 · 1440 × 1080
project-format-classic-2160 = Classic 4:3 · 2880 × 2160
project-format-landscape-1440 = Landscape 16:9 · 2560 × 1440
project-format-wide-1200 = Wide 16:10 · 1920 × 1200
project-format-wide-1600 = Wide 16:10 · 2560 × 1600
project-format-ultrawide-1080 = Ultrawide · 2560 × 1080
project-format-ultrawide-1440 = Ultrawide · 3440 × 1440
project-format-ultrawide-1600 = Ultrawide · 3840 × 1600
project-format-superwide-1440 = Super ultrawide 32:9 · 5120 × 1440
project-format-ultrawide-2160 = Ultrawide · 5120 × 2160


action-duplicate = Duplicate Clips

media-search = Search media
media-filter = Filter media
media-sort = Sort media
media-filter-all = All media
media-filter-video = Video
media-filter-audio = Audio
media-filter-images = Images
media-filter-used = Used
media-filter-unused = Unused
media-sort-imported = Import order
media-sort-name = Name
media-sort-duration = Duration
media-sort-kind = Media type
media-reverse = Reverse order
media-remove-unused = Remove unused media
media-remove-unused-hint = Remove unused items from this project. Source files stay on disk. Undo restores the items.
media-no-results = No media matches this search and filter.

# Advanced export
export-flac = FLAC audio
export-custom = Custom
export-preset = Preset
export-preset-project = Project size
export-preset-1080 = 1080p · MP4 H.264
export-preset-4k = 4K · MP4 H.264
export-preset-720 = 720p · MP4 H.264
export-preset-vertical = Vertical 9:16
export-preset-web = Web · MP4 fast start
export-preset-archive = Archive · ProRes HQ
export-container = Container
export-video-codec = Video codec
export-audio-codec = Audio codec
export-codec-none = None
export-width = Width (pixels)
export-height = Height (pixels)
export-fps-numerator = FPS numerator
export-fps-denominator = FPS denominator
export-fit = Canvas fitting
export-fit-contain = Fit whole canvas
export-fit-cover = Fill and crop
export-fit-stretch = Stretch to size
export-fast-start = Web fast start
export-marking = Mark AI content
export-marking-found = This export contains AI-generated content ({ $reasons }), and the file says so in its metadata.
export-marking-off = Without the marking, the file does not say that it contains AI-generated content. Nothing else about the export changes.
export-marking-impossible = This format cannot carry the marking: the file will not say that it contains AI-generated content ({ $reasons }).
export-marking-comment-only = This format keeps the marking as a comment only, not as fields of their own.
export-frame-unmarked = AI-generated content ({ $reasons }): a PNG file cannot carry the marking.
export-rate-mode = Rate control
export-rate-auto = Quality preset
export-rate-quality = Constant quality (CRF/CQ)
export-rate-cbr = Constant bitrate (CBR)
export-rate-vbr = Variable bitrate (VBR)
export-quality-value = Quality value
export-bitrate = Bitrate (bit/s)
export-max-bitrate = Maximum bitrate (bit/s)
export-buffer-size = Rate buffer (bits)
export-audio-bitrate = Audio bitrate (bit/s)
export-two-pass = Two-pass encoding
export-invalid-dimensions = Use even dimensions from 2 to 16384 pixels.
export-invalid-fps = Choose a frame rate from 1 to 240 fps.
export-invalid-range = Choose a non-empty export range.
export-gif-too-long = This GIF is too long or too large to encode in memory. Shorten the range, lower the frame rate or reduce the output size.
export-invalid-codecs = This container cannot use the selected codecs. Choose another combination.
export-invalid-rate = The selected bitrate or quality value is unsupported.
export-invalid-passes = Two-pass requires software H.264, HEVC or VP9 with VBR. Disable hardware encoding.
export-invalid-captions = Soft subtitles require MP4/MOV or MKV; ASS requires MKV.
export-invalid-fast-start = Web fast start requires MP4 or MOV.
export-protected-path = Choose a new output file. Project and source files are protected.
export-output-exists = The output already exists. Choose a new filename.
export-invalid-path = Choose a valid output file path.
export-output-access = The output location cannot be accessed.
export-container-mp4 = MP4
export-container-mkv = MKV
export-container-mov = MOV
export-container-webm = WebM
export-container-avi = AVI
export-container-gif = GIF
export-container-wav = WAV
export-container-mp3 = MP3
export-container-flac = FLAC
export-container-ogg = Ogg
export-video-h264 = H.264
export-video-hevc = HEVC
export-video-av1 = AV1
export-video-vp9 = VP9
export-video-prores = ProRes
export-video-dnxhr = DNxHR
export-audio-aac = AAC
export-audio-opus = Opus
export-audio-mp3 = MP3
export-audio-flac = FLAC
export-audio-pcm = PCM

# Track display settings
track-settings-title = Track settings
track-settings-hint = Rename this track or adjust its height in the timeline. Clips and their timing stay unchanged.
track-settings-name = Track name
track-settings-default-name = Automatic track name
track-settings-height = Height (points)
track-settings-reset-height = Default height
track-settings-apply = Apply track settings
sequence-title = Import image sequence
sequence-description = Create a losslessly encoded 8-bit video copy with transparency. Original images stay unchanged. The copy needs additional disk space; later image changes do not update it.
sequence-choose-first = Choose first image…
sequence-image-files = Image files
sequence-summary = { $count } frames · { $first } through { $last }
sequence-name = Media name
sequence-rate = Sequence frame rate
sequence-rate-num = Frame-rate numerator
sequence-rate-den = Frame-rate denominator
sequence-storage = Video copy location
sequence-choose-folder = Choose folder…
sequence-scanning = Checking numbered images…
sequence-progress = Creating video copy: { $done } / { $total }
sequence-import = Create and import video
sequence-cancel = Cancel
sequence-complete = Image sequence imported. Add it from Media to the timeline.
sequence-error-numbered = Choose an image with a frame number in its name.
sequence-error-duplicate = Frame number { $number } occurs more than once. Remove the duplicate from this folder.
sequence-error-gap = Frame number { $number } is missing. Use a consecutive sequence.
sequence-error-count = Choose a sequence with 1 to 100,000 frames.
sequence-error-rate = Enter a valid frame rate between 1 and 240 fps.
sequence-error-image = { $file } must contain exactly one image and no audio.
sequence-error-size = { $file } has different dimensions. All images must have the same size; nothing was imported.
sequence-error-io = The sequence could not be read or the video copy could not be saved. Check the files, destination and available space.
sequence-cancelled = Image-sequence import cancelled.

marker-add-clip = Add clip marker
marker-manage = Manage markers
marker-edit-title = Edit markers
marker-clip-list = Clip markers
marker-untitled = Untitled marker
marker-label = Marker label
marker-source-time = Source time
marker-seconds-suffix = { " s" }
marker-timeline-time = Timeline time
marker-clock-hint = Clip markers follow their source frame. Timeline markers use the current timeline clock. Nested markers are included in export chapters.
marker-scope-clip = Clip marker
marker-scope-timeline = Timeline marker
marker-empty = No visible markers. Add one at the playhead.
marker-frozen-hint = A marker on a frozen sample appears once at the beginning of the still.

canvas-safe-areas = Safe areas (5% / 10%)
canvas-snap-guides = Snap to canvas and clips (Alt bypasses)
canvas-crop-reset = Reset crop
canvas-crop-hint = Drag an edge or corner to crop the picture.
canvas-crop-annotation = Annotations use size controls. Select a picture or group to crop.
canvas-crop-select = Select one visible picture or group on an unlocked track to crop.
canvas-crop-top-left = Crop top left
canvas-crop-top = Crop top
canvas-crop-top-right = Crop top right
canvas-crop-right = Crop right
canvas-crop-bottom-right = Crop bottom right
canvas-crop-bottom = Crop bottom
canvas-crop-bottom-left = Crop bottom left
canvas-crop-left = Crop left

action-fullscreen-preview = Full-screen preview
fullscreen-preview-title = Preview · { $name }
fullscreen-preview-exit = Exit preview (Esc)
fullscreen-preview-seek = Review position
crop-keyframes-previous = Previous crop keyframe
crop-keyframes-toggle = Toggle crop keyframe
crop-keyframes-next = Next crop keyframe
crop-keyframes-add = Add crop keyframe
crop-keyframes-remove = Remove crop keyframe
crop-keyframes-easing = Crop easing

transition-iris = Iris
transition-blur = Blur dissolve
transition-cube = Cube
transition-page-flip = Page flip
transition-easing = Transition easing
transition-easing-default = Classic smooth
transition-seconds = { " " }s
cursor-click-style = Click appearance
cursor-click-style-rings = Rings
cursor-click-target = Click target
cursor-click-sound = Click sound
cursor-click-sound-off = Disable click sound
cursor-click-sound-volume = Click sound volume

# Interrupted recording recovery
recording-recovery-title = Recover recordings
recording-recovery-dismiss = Don't recover
recording-recovery-dismiss-all = Dismiss all
recording-recovery-dismiss-hint = Dismissed recordings will not be offered again. Their original files are kept.
recording-recovery-dismiss-error = Could not save dismissal: { $error }
recording-recovery-dismissing = Saving dismissal…
recording-recovery-explanation = These recordings were interrupted or have not yet been saved in an editor project. Recovery keeps the original files.
recording-recovery-interrupted = Interrupted recording
recording-recovery-ready = Ready to open in the editor
recording-recovery-unavailable = Cannot read this session: { $error }
recording-recovery-recover = Recover and open
recording-recovery-later = Later
recording-recovery-cancel = Cancel
recording-recovery-discovering = Looking for interrupted recordings…
recording-recovery-working = Recovering recording…
recording-recovery-cancelling = Cancelling; keeping the recording files…
recording-recovery-error = Recovery failed: { $error }
recording-recovery-worker-error = The recovery worker stopped unexpectedly.
recording-recovery-sidecar-truncated = The input log ended early. Complete cursor, key and marker records were recovered.
recording-recovery-sidecar-missing = The input log is missing. The recovered recording has no recorded cursor or input events.
recording-recovery-sidecar-invalid = The input log could not be read. The original log was kept.
recording-recovery-media-interrupted = Damaged media data was found at the end. Complete earlier packets were recovered.
recording-handoff-not-placed = The recording could not be placed. Its files are preserved and recovery will be offered at the next start.
recording-handoff-checkpoint-failed = The recording is available, but its automatic project handoff could not be completed. Save the project. { $error }
recording-audio-dropped = The audio input was overloaded: { $count } sample frames were replaced with silence. Please check the recording.
recording-managed-failed = Recording stopped with an error. The original files are preserved for recovery. { $error }
recording-discard-failed = The recording could not be completely discarded. Its remaining files are preserved for recovery. { $error }
recording-recovery-action = Recover recordings…

# Recording region selection
recorder-region-action = Choose recording region…
recorder-region-selection = On-screen selection
recorder-region-select = Select region on screen
recorder-region-title = Choose a recording region
recorder-region-hint = Drag a corner or edge to resize. Drag inside the region to move it. Hold Shift and drag anywhere to draw a new region. Press Esc to cancel.
recorder-region-surface = Recording region
recorder-region-values = X: { $x } · Y: { $y } · { $width } × { $height } pixels
recorder-region-use = Use this region
recorder-region-positioning = Preparing this display…
recorder-region-display-changed = The display layout changed. Cancel and select the display again.
recorder-region-error = The recording region could not be selected: { $error }

recorder-region-invalid = Choose a region inside this display with even width and height of at least 2 pixels.
recorder-region-invalid-display = This display cannot be used for region selection. Cancel and choose another display.
recorder-region-invalid-scale = The display scale could not be read. Cancel and select the display again.
recorder-region-missing-display = This display is no longer available or cannot be identified uniquely. Cancel and select the display again.

# Independent composition camera.
camera-title = Composition camera
camera-clip-zoom = Clip zoom
camera-open = Open composition camera
camera-enable = Enable composition camera
camera-remove = Remove composition camera
camera-reset = Reset camera frame
camera-hint = Frame this timeline independently of its clips. Add keys to animate; drag the overview frame to pan or its corner to zoom. Fixed tracks keep their layer order.
camera-overview = Camera viewport
camera-center-x = Camera center X
camera-center-y = Camera center Y
camera-zoom = Camera zoom
camera-percent-suffix = { " %" }
camera-add-key = Add camera keyframe
camera-remove-key = Remove camera keyframe
camera-previous-key = Previous camera keyframe
camera-next-key = Next camera keyframe
camera-easing = Camera easing
camera-tracks = Tracks following this camera
camera-track-follow = { $name }: follow camera
camera-follow = Follow composition camera
camera-selected-track-follow = Make the selected track follow the camera
camera-selected-track-fixed = Keep the selected track fixed on screen
camera-captions-follow = Captions follow the camera
camera-captions-follow-hint = Applies to the preview and burned-in captions. Soft subtitles are positioned by the video player.
camera-captions-fixed = Keep captions fixed on screen
camera-error-mixed-tracks = These tracks follow the camera differently. Give them the same camera setting before grouping, or save the selection to the library.
camera-error-caption-ownership = Grouping would change which camera moves the captions. Keep the captions outside this group or change their camera-follow setting.
camera-error-active-child = This group has its own moving camera. Remove that camera before ungrouping.
camera-error-precision = This change would exceed the camera animation limit. Simplify the camera animation first.
camera-error-view = The camera frame must stay inside the canvas at 100–2000% zoom.
camera-error-keys = Camera keyframes need distinct, increasing times at or after zero.
camera-error-time = The camera animation cannot be moved outside the timeline's supported time range.

# Additional command palette operations.
palette-motion-point-remove = Remove motion path point { $index }
palette-open-category = Open annotation category: { $name }
palette-remove-favorite = Remove favorite { $index }: { $name }
palette-insert-favorite = Insert favorite { $index }: { $name }
palette-marker-edit = Edit selected marker
palette-marker-close = Close marker editor
palette-language = Language: { $name }
palette-clear-selection = Clear clip and range selection
palette-recent-project = Open recent project: { $name }
palette-group-parent = Open parent timeline
palette-group-close-current = Close current group tab
palette-property-position = Position
palette-property-key-add = Add { $property } keyframe
palette-property-key-remove = Remove { $property } keyframe
palette-property-axis-key = { $command } ({ $axis })
palette-visual-reset = Reset { $effect }
palette-visual-remove = Remove { $effect }
palette-visual-choose-lut = Choose LUT file…
palette-visual-edit-freeze = Edit freeze region on canvas
palette-visual-finish-freeze = Finish editing freeze region
palette-visual-normal = Normal coverage
palette-audio-remove = Remove { $effect }
palette-audio-reset-pitch = Reset pitch
palette-audio-allow-pitch = Allow pitch to change with speed
palette-audio-channels = Audio channels: { $mode }
palette-behavior-remove = Remove behavior: { $kind } · { $phase } · { $index }
palette-watermark-choose = Choose watermark image…
palette-watermark-hide = Hide watermark
palette-watermark-show = Show watermark
palette-track-ducking-settings = Track ducking settings
palette-cursor-apply-preset = Apply cursor preset: { $name }
palette-cursor-remove-highlight = Disable cursor highlight
palette-cursor-remove-spotlight = Disable cursor spotlight
palette-cursor-remove-magnify = Disable cursor magnifier
palette-cursor-remove-clicks = Disable click effects
recorder-palette-title = Recording commands
recorder-palette-local-hint = Search applies to this recording. Escape closes the command list.
palette-transition-start = Start transition: { $name }
palette-transition-end = End transition: { $name }
palette-transition-remove-start = Remove start transition
palette-transition-remove-end = Remove end transition
palette-transition-start-title = Start transition
palette-clip-zoom-fit = Fit clip to canvas
palette-group-target = { $name } · Tab { $index }
palette-transition-end-title = End transition
narration-not-placed = The narration could not be placed in its original timeline. It remains available as media; add it where needed. File: { $path }

# Recording finalization
recorder-finishing = Finalizing recording…
recorder-discarding = Discarding recording…
recorder-finalizer-start-failed = Cannot start finalization. Recording files remain protected. { $error }
recorder-finalizer-retry = Retry finalization
recorder-finalizer-worker-failed = Finalization stopped unexpectedly. Check Recording recovery for any remaining files.

recorder-window-missing = The selected window is no longer available. Choose another window.
recorder-window-minimized = The selected window is minimized. Restore it, then try again.

# Recording startup
recorder-starting = Starting recording…
recorder-start-canceling = Cancelling recording startup…
recorder-start-retry = Try again
recorder-start-background-failed = The operation could not continue. Try again. { $error }
recorder-start-worker-failed = Recording startup stopped unexpectedly. Check Recording recovery for any remaining files.

# Native input logging startup diagnostics.
recorder-hook-mouse-failed = Could not start mouse input logging (Windows error { $code }).
recorder-hook-keyboard-failed = Could not start keystroke logging (Windows error { $code }).
recorder-hook-worker-stopped = Input logging stopped before it was ready.

export-worker-failed = Export stopped unexpectedly. Please try again.

# Caption animation
cap-animation = Animation
cap-animation-none = None
cap-animation-fade = Fade
cap-fade-durations-edit = Set fade durations…
cap-fade-duration-entry = Fade in (ms)
cap-fade-duration-exit = Fade out (ms)
cap-fade-durations-apply = Apply fade
cap-fade-durations-cancel = Cancel
cap-fade-durations-custom = This fade was edited. Applying replaces it with new edge durations.
cap-animation-static-output = Animation appears in the preview and burned-in video, but not in subtitle files or soft subtitles.

# Source-audio quiet-section review
silence-title = Quiet sections
silence-source-hint = Analyze source audio before effects; other tracks are not included. Select a result to review it on the timeline.
silence-threshold = Threshold (dBFS)
silence-minimum = Minimum quiet time (ms)
silence-padding = Keep at each end (ms)
silence-analyze = Analyze source audio
silence-cancel = Cancel analysis
silence-retry = Analyze again
silence-pending = Analyzing source audio…
silence-selection = Select one clip with mono or stereo audio. Freeze frames are not supported.
silence-cancelled = Analysis cancelled.
silence-failed = Audio analysis could not complete. Try again or select another source.
silence-limit = The analysis limit was reached. Use a shorter source.
silence-layout = This source is not consistently mono or stereo. Select another source.
silence-stale = The selection, source or settings changed. Analyze again.
silence-empty = No quiet sections match these settings in this clip.
silence-quantized = Recording timestamps may limit the precision of these suggestions.
silence-select-range = Select { $start } – { $end }

# Stereo spectrum visualizer
annotation-audio-spectrum = Stereo spectrum
audio-spectrum-source = Stereo audio of the displayed composition. Low frequencies on the left, high frequencies on the right.

# Quiet-result review navigation
silence-previous = Previous quiet section
silence-next = Next quiet section
silence-position = Result { $current } of { $total }
silence-count = Results: { $total }

# Editable drawings made during recording.
recorder-drawing-tools = Drawing tools
recorder-draw-pointer = Mouse
recorder-draw-width = Stroke
recorder-draw-block = Pixel size
recorder-draw-undo = Undo last drawing
recorder-draw-clear = Hide all
recorder-draw-hint = Drag to draw. Esc/right-click: mouse. Edit later inside the recording group; the original stays unpixelated.
recorder-draw-paused = Resume recording to draw.
recorder-draw-failed = The drawing could not be shown or saved. Hover for details.
recorder-draw-red = Red
recorder-draw-yellow = Yellow
recorder-draw-green = Green
recorder-draw-blue = Blue
recorder-draw-white = White
recording-part-drawings = Live drawings
recorder-metadata-recovery-failed = Recording markers or drawings could not be recovered: { $error }

# Reviewed quiet-range editing
silence-cut-title = Reviewed cut
silence-cut-start = Start (seconds)
silence-cut-end = End (seconds)
silence-cut-apply = Apply reviewed cut
silence-cut-scope = Removes this range from all unlocked tracks in the displayed composition and closes the gap. Other tracks were not analyzed; locked clips stay in place.
silence-batch-title = Reviewed cuts
silence-batch-mark = Include this cut
silence-batch-update = Update included cut
silence-batch-mark-command = Include or update reviewed cut
silence-batch-remove = Remove this cut
silence-batch-clear = Clear included cuts
silence-batch-apply = Apply reviewed cuts
silence-batch-included = Included
silence-batch-count = Included cuts: { $count }
silence-batch-included-range = Included cut: { $start } – { $end }
silence-batch-empty = Include at least one reviewed cut.
silence-batch-limit = This reviewed batch exceeds the processing limit. Include fewer cuts or simplify the timeline.
silence-batch-overlap = Included cuts must not overlap.
silence-batch-scope = Only the selected source was analyzed. These cuts remove time from every unlocked track in this composition. Other tracks or effects may be audible.
silence-cut-stale = Analyze this source and select a current suggestion before applying a cut.
silence-cut-range = Select a nonempty range inside one current suggestion.
silence-cut-locked = The analyzed clip or its containing group is locked.
silence-cut-fragment = Adjust the bounds so no remaining clip piece is shorter than 1 ms.

# Runtime preview proxies
proxy-title = Preview proxy
proxy-generate = Generate preview proxy (720p)
proxy-use = Use preview proxy
proxy-original = Use original video
proxy-cancel = Cancel proxy generation
proxy-remove = Remove preview proxy
proxy-hint = Lower-resolution video for editing. Audio and exports use the originals.
proxy-none = No preview proxy
proxy-working = Creating preview proxy…
proxy-ready = Preview proxy ready
proxy-active = Using preview proxy
proxy-error = Preview proxy unavailable: { $error }
proxy-cache-required = Enable the media cache in Preferences to create preview proxies.
proxy-cancelling = Finishing proxy cancellation…
proxy-frames = Processed frames: { $frames }
proxy-partial = Some video streams use the original: { $count }
proxy-error-budget = Not enough cache space for this proxy. Increase the cache limit or remove other proxies.
proxy-error-busy = Another proxy job is still finishing.
proxy-error-stale = The media source changed. Generate the proxy again.
proxy-error-cancelled = Proxy generation was cancelled.
proxy-error-worker = The proxy worker failed. Try again.

# Offline HTML5 export and player
export-delivery = Delivery
export-delivery-file = Video or audio file
export-delivery-html = HTML5 package (ZIP)
export-html-profile = MP4 · H.264 · AAC (optional)
export-html-toc = Include table of contents
export-html-packaging = Packaging HTML5 export…
export-html-publishing = Finalizing HTML5 package…
export-html-invalid-profile = HTML5 packages require MP4 with H.264 video and optional AAC audio. Captions may be off, burned in or switchable; ASS is not supported.
export-html-metadata-limit = The project title, chapter metadata or caption text is too large for an HTML5 package.
export-html-file-limit = The rendered video is too large for an HTML5 package.
export-html-zip-required = Choose a .zip filename for the HTML5 package.
html-player-video = Video
html-player-contents = Table of contents
html-player-chapter = Chapter { $number }
html-player-usage = Extract the ZIP, then open index.html in a browser.
html-player-unsupported = This browser cannot play the exported video.

# Explicit switchable browser captions in HTML5 delivery.
html-player-captions = Captions
html-player-captions-unsupported = This browser cannot show switchable captions.
export-html-caption-hint = Browser captions can be switched on or off. Their font, position and styling may differ from the canvas. Burn captions into the picture to preserve styling and animation.
export-html-caption-time = A caption time cannot be represented safely in an HTML5 package.
export-html-captions-soft = Switchable browser captions

# Timeline editing relationships
timeline-linked-clip = Linked clip
timeline-linked-partner = Linked editing partner
timeline-linked-locked = Locked linked clip
timeline-linked-scope = The outline shows editing relationships, not every affected clip. Moving or deleting can include partners; properties edit the selected clip. Range edits and magnetic tracks follow their own rules.
timeline-linked-locked-hint = This linked clip is locked. Some linked edits are unavailable.
timeline-clip-name = Timeline clip: { $name }
recorder-draw-pen = Felt-tip pen
recorder-draw-too-long = This stroke is too long. Release the mouse and start a new stroke.

# Transform motion blur (editor-applied motion only).
visual-fx-motion-blur = Transform motion blur
visual-fx-motion-blur-hint = Blur animated position, scale and rotation.
fx-motion-exposure = Exposure (ms)
fx-motion-blur-scope = Uses the picture at the playhead. Motion inside video is unchanged; other effects and parent cameras keep their current appearance.

# Spectrum display geometry
audio-spectrum-bands = Spectrum bands
audio-spectrum-bands-hint = Bands per channel. Each bar shows the strongest level in its frequency range.
palette-spectrum-bands = Spectrum: { $count } bands per channel

# Spectrum styles (radial, line)
audio-spectrum-style = Spectrum style
audio-spectrum-style-hint = Every style shows the same bands from the same audio source; only the drawing changes.
audio-spectrum-style-bars = Bars
audio-spectrum-style-radial = Radial
audio-spectrum-style-line = Line
audio-spectrum-inner-radius = Inner radius
audio-spectrum-inner-radius-none = None
audio-spectrum-inner-radius-value = { $percent }%
audio-spectrum-line-fill = Fill below line
audio-spectrum-radial-source = Stereo audio of the displayed composition. Left channel on the left half, right channel on the right half, low frequencies at the top.
palette-spectrum-style = Spectrum style: { $style }
palette-spectrum-inner-radius = Radial spectrum: inner radius { $percent }%
annotation-audio-spectrum-radial = Radial spectrum
annotation-audio-spectrum-line = Line spectrum

# Explicit preview representation sizes
proxy-generate-360 = Generate preview proxy (360p)
proxy-generate-1080 = Generate preview proxy (1080p)
proxy-profile-current = Current profile: { $height }p

# Explicit preview proxy batch selection and progress.
proxy-batch-open = Generate proxy batch…
proxy-batch-cancel = Cancel proxy batch
proxy-batch-title = Generate preview proxies
proxy-batch-alias-hint = Items with the same source share a preview proxy.
proxy-batch-include = Include { $name }
proxy-batch-include-path = Include { $name } — { $path }
proxy-batch-include-id = Include { $name } — { $path } — #{ $id }
proxy-batch-empty = No analyzed videos are available.
proxy-batch-source-changed = Source changed
proxy-batch-limit = Select at most { $count } media items.
proxy-batch-count = Selected items: { $items } · Sources: { $sources }
proxy-batch-stale-hint = Clear changed items and select them again before starting.
proxy-batch-start = Start proxy batch
proxy-batch-start-changed = The selection or cache changed. Review the batch before starting.
proxy-batch-draft-changed = The document or cache changed. Open a new proxy batch.
proxy-batch-show = Show proxy batch
proxy-batch-progress = Preview proxy batch
proxy-batch-waiting = Waiting
proxy-batch-working = Stream { $stream } · Processed frames: { $frames }
proxy-batch-ready = Ready · Video streams: { $count }
proxy-batch-partial = Partial · Proxy streams: { $ready } · Original streams: { $original }
proxy-batch-skipped = Skipped · source changed
proxy-batch-not-started = Not started · batch stopped
proxy-batch-running = Proxy batch is running.
proxy-batch-finished = Proxy batch finished.
proxy-batch-dismiss = Dismiss batch report
proxy-batch-hide = Hide proxy batch

# Reviewed offline caption generation
cap-generate = Generate captions
cap-generate-title = Automatic captions
cap-generate-setup = Choose existing small-q8 and Silero VAD model files, or explicitly download the supported pair below.

# Explicit optional model setup; opening the window never starts a download.
cap-model-download-open = Download supported models…
cap-model-download-title = Optional model setup
cap-model-download-review = Two pinned files, about 253.1 MiB, from the publishers below. Their model cards declare MIT licensing. Download starts the transfer; recognition stays local. No models are bundled.
cap-model-download-file = { $name } · { $bytes } bytes
cap-model-download-hash = SHA-256: { $hash }
cap-model-download-destination-note = Choose a local parent folder. A new caption-models-small-q8 folder will be created; existing files or folders are never replaced.
cap-model-download-choose = Choose destination folder…
cap-model-download-destination = Destination: { $path }
cap-model-download-windows = Model download currently requires Windows. Existing model files can still be selected.
cap-model-download-start = Download and select for this session
cap-model-download-cancel = Cancel download
cap-model-download-close = Close model setup
cap-model-download-progress = { $done } / { $total } bytes received
cap-model-download-cancelling = Cancelling… A new download waits for the current connection and worker to retire.
cap-model-download-cancelled = Download cancelled. No models were selected.
cap-model-download-saved = Models verified and saved, but not selected because setup was closed, cancelled or the model choice changed. You can choose the saved files above.
cap-model-download-selected = Models verified and selected for this session. Recognition starts only when you choose Start recognition.
cap-model-download-failed = Model download failed. Existing files and the current model choice were preserved.
cap-model-download-network-error = The publisher response or redirect was refused. Only the supported HTTPS sources are accepted.
cap-model-download-timeout = The model transfer time limit was reached. You can start a fresh download.
cap-model-download-folder-error = Choose an available local disk folder without links or redirected ancestors.
cap-model-download-stage-error = The temporary download folder changed unexpectedly. Unknown files were preserved.
cap-model-download-collision = The destination already exists. Choose another parent folder or select existing model files.
cap-model-download-integrity-error = The received file does not match the exact supported size or SHA-256. No model pair was published.
bgr-model-title = Background removal model
bgr-model-review = Background removal uses the Robust Video Matting model (MobileNetV3): one pinned file of about 14.3 MiB from its publisher on GitHub, licensed under GPL-3.0. It runs locally; nothing is uploaded. The model is not bundled: download it here or select an existing copy.
bgr-model-license = Licence (GPL-3.0)
bgr-model-file = { $name } · { $bytes } bytes
bgr-model-hash = SHA-256: { $hash }
bgr-model-none = No model is set up yet.
bgr-model-checking = Checking { $path }…
bgr-model-ready = Ready: { $path }
bgr-model-invalid = The model file set up can no longer be used ({ $reason }): { $path }
bgr-model-forget = Stop using this file
bgr-model-select-existing = Select existing model file…
bgr-model-destination-note = Or download it: choose a local parent folder. A new background-removal-rvm-mobilenetv3 folder will be created; existing files or folders are never replaced.
bgr-model-choose-folder = Choose destination folder…
bgr-model-destination = Destination: { $path }
bgr-model-windows = Model download currently requires Windows. An existing model file can still be selected.
bgr-model-start = Download and use
bgr-model-cancel = Cancel download
bgr-model-progress = { $done } / { $total } bytes received
bgr-model-cancelling = Cancelling… A new download waits until the current connection has closed.
bgr-model-cancelled = Download cancelled. The model setting was not changed.
bgr-model-saved = The model was verified and saved but not set up, because the download was cancelled or the setup closed: { $path }
bgr-model-selected = Model verified and set up: { $path }
bgr-model-select-failed = This file is not the supported model: { $reason }
bgr-model-missing = the file does not exist or is not a regular file
bgr-model-wrong-size = the file has { $bytes } bytes instead of { $expected }
bgr-model-wrong-content = its content does not match the supported model's SHA-256
bgr-model-unreadable = the file cannot be read: { $error }
bgr-model-network-error = The publisher response or redirect was refused. Only the supported HTTPS sources are accepted.
bgr-model-timeout = The model transfer time limit was reached. You can start a fresh download.
bgr-model-folder-error = Choose an available local disk folder without links or redirected ancestors.
bgr-model-stage-error = The temporary download folder changed unexpectedly. Unknown files were preserved.
bgr-model-collision = The destination already exists. Choose another parent folder or select an existing model file.
bgr-model-integrity-error = The received file does not match the exact supported size or SHA-256. Nothing was saved.
bgr-model-failed = Model download failed. Existing files and the model setting were preserved.
visual-fx-background-removal = Remove background
visual-fx-background-removal-hint = Keeps the people and removes what is behind them, without a green screen.
fx-bgr-mask = Mask
fx-bgr-edge = Edge
fx-bgr-status-no-model = No background removal model is set up.
fx-bgr-status-no-cache = Background removal needs the disk cache. Set a disk cache limit in Preferences > Performance.
fx-bgr-status-unavailable = The clip's video is not ready yet.
fx-bgr-status-waiting = The mask will be computed shortly.
fx-bgr-status-running = Computing the mask…
fx-bgr-status-ready = Mask ready.
fx-bgr-status-failed = The mask could not be computed: { $reason }
fx-bgr-cancel = Cancel mask computation
fx-bgr-retry = Compute mask again
fx-bgr-failure-budget = The disk cache limit is too small for this mask.
fx-bgr-failure-cancelled = Cancelled.
fx-bgr-failure-busy = The media or the cache changed meanwhile; try again.
fx-bgr-failure-worker = The analysis stopped unexpectedly.
bgr-preview-analysing = Background removal: computing masks ({ $percent } %). Until then the clip shows its background.
bgr-preview-missing = Background removal: a mask is missing, so the clip shows its background.
cap-generate-choose-model = Choose speech model…
cap-generate-choose-vad = Choose VAD model…
cap-generate-model = Speech model
cap-generate-vad = VAD model
cap-generate-not-configured = Not selected
cap-generate-source-limit = Select one unlocked clip with a bound mono or stereo audio stream. The complete source may be up to 10 minutes; the selected source portion must fit the chosen model profile limit.
cap-generate-complete-limit = The complete decoded source exceeds 10 minutes.
cap-generate-request-limit = The selected audio portion exceeds 60 seconds.
cap-generate-audio-stream = Audio stream (file index)
cap-generate-language = Recognition language
cap-generate-en = English
cap-generate-de = German
cap-generate-cancel = Cancel generation
cap-generate-apply = Apply reviewed captions
cap-generate-review = Review captions
cap-generate-include = Include caption
cap-generate-edit-text = Draft caption text
cap-generate-empty = No speech cues were returned.
cap-generate-preparing = Preparing original audio…
cap-generate-starting = Loading speech models…
cap-generate-recognizing = Recognizing speech…
cap-generate-cancelling = Cancelling and waiting for the recognizer to exit…
cap-generate-cancelled = Generation cancelled.
cap-generate-stale = The source or editing context changed. Generate a new draft.
cap-generate-failed = Caption generation failed.
cap-generate-applied = Reviewed captions added. Existing captions were preserved.
cap-generate-invalid-cues = Each included cue must be inside the selected clip, last at least 1 ms and have nonempty text. Limit: 4096 cues, 64 KiB per cue and 1 MiB total text.

cap-generate-start = Start recognition
cap-generate-original-source = Analyzes the original source before volume, mute and audio effects.
cap-generate-runtime-missing = The verified speech helper is unavailable. Use the complete application package.
cap-generate-model-mismatch = The selected model files do not match the supported small-q8 and Silero VAD models.

# Explicit clip-bound audio stream selection.
prop-audio-stream = Audio stream
prop-audio-stream-option = Stream { $index } · { $channels } ch · { $rate } Hz
prop-audio-stream-missing = Unavailable stream { $index }
prop-audio-stream-help = Changes playback, export, and future caption generation. Existing captions stay unchanged.
prop-audio-stream-unsupported = Only mono or stereo streams with a valid sample rate can be selected.
prop-audio-stream-unavailable = Stream selection is unavailable for this source or locked clip.
prop-audio-stream-stale = The source changed. Open the audio stream menu again.

## Reviewed audio alignment
align-audio = Align audio
align-audio-help = Choose two normal-speed clips with mono or stereo audio and 3–60 seconds selected in each source. Each complete source must be at most 600 seconds. Confirm the audio streams before analysis.
align-audio-batch-help = Choose one reference and up to { $max } clips to move. Use normal-speed mono or stereo clips with 3–60 seconds selected from sources no longer than 600 seconds. Confirm the displayed streams. All chosen targets must be valid; otherwise none is applied.
align-audio-audition-target = Preview window { $index }: { $name }
align-audio-batch-audition-help = Select a target's preview window, then compare the complete original or aligned mix. Selecting another target stops the current preview.
align-audio-reference = Reference
align-audio-target = Clip to move
align-audio-confirm-streams = I confirm the displayed audio streams and file indices
align-audio-analyze = Analyze
align-audio-cancel = Cancel
align-audio-original = Listen to original
align-audio-aligned = Listen to aligned
align-audio-stop = Stop preview
align-audio-apply = Apply alignment
align-audio-idle = Choose reference and target, then confirm their audio streams.
align-audio-analyzing = Analyzing the original audio…
align-audio-cancelling = Stopping analysis and audio preview…
align-audio-cancelled = Cancelled. New work waits until the worker has stopped.
align-audio-stale = The source or editor state changed. Analyze again.
align-audio-failed = Operation could not be completed.
align-audio-ready = Alignment ready for review.
align-audio-applied = Alignment applied.
align-audio-offset = Proposed movement
align-audio-similarity = Similarity
align-audio-margin = Margin over other offsets
align-audio-overlap = Matching overlap
align-audio-audition-help = Audio-only comparison, up to 10 seconds. The original canvas and saved playhead stay unchanged. Similarity and margin are not probabilities.
align-audio-details = Technical details

# Timed screen/camera layouts
timed-layout-title = Timed layouts
timed-layout-help = Choose screen and camera roles, then review their editable layout sequence. Hidden pictures keep their audio.
timed-layout-screen = Screen
timed-layout-camera = Camera
timed-layout-camera-missing = The camera file is missing. Relink it or review a screen-only layout.
timed-layout-review-screen-only = Review screen-only fallback
timed-layout-screen-only-help = This draft uses the screen for the entire layout interval. Applying changes the layout only. Relink the camera to recover its picture and any audio stored in the file.
timed-layout-review = Review selected pair
timed-layout-add = Add layout change at playhead
timed-layout-segments = Layout changes
timed-layout-start = Sequence start
timed-layout-end = Sequence end
timed-layout-boundary = Change at
timed-layout-preset = Layout preset
timed-layout-transition = Transition duration
timed-layout-limited = Transition is limited by the next change or sequence end.
timed-layout-aspect = Layout aspect
timed-layout-aspect-canvas = Project canvas
timed-layout-preserve = Keep existing shape
timed-layout-rounded = Rounded rectangle
timed-layout-shape-whole = Camera shape applies to the whole camera clip, including outside the layout sequence.
timed-layout-overrides = Overrides
timed-layout-position = Position offset (canvas)
timed-layout-stale = This draft is stale. Review the selected pair again.
timed-layout-source = Choose two available video sources.
timed-layout-locked = Unlock both tracks and the containing group.
timed-layout-detach = Detach layout recipe
timed-layout-detach-help = Detach removes only layout metadata. Rendered keys stay available for manual editing.
timed-layout-preview = Preview draft
timed-layout-preview-time = Preview time
timed-layout-pip = Picture in picture
timed-layout-side-by-side = Side by side
timed-layout-top-bottom = Top and bottom
timed-layout-screen-only = Screen only
timed-layout-camera-only = Camera only

timed-layout-error-same = Screen and camera must be different clips.
timed-layout-error-order = Place the camera on a track above the screen, or swap their roles.
timed-layout-error-overlap = The selected clips have no common visible interval.
timed-layout-error-range = Layout boundaries must fit inside both clips.
timed-layout-error-options = The layout area, crop or offset is invalid.
timed-layout-error-animation = Manual animation, rotation or another geometry owner conflicts with this layout.
timed-layout-error-recipe = The saved recipe no longer matches the clips. Detach its metadata to keep the rendered keys; a missing partner is not replaced automatically.

# Explicit local automation session and output grants.
automation-title = Local automation
automation-off = Automation is off
automation-help = Share the current project with one trusted local client for inspection and allowlisted edits, including caption text. Additional files and one-shot region recording require explicit approval.
automation-share = Share current project
automation-disable = Disable automation
automation-waiting = Waiting for an authenticated client
automation-connected = Client connected
automation-retiring = Stopping and retiring active work…
automation-connection = Connection
automation-copy-connection = Copy connection
automation-secret = Session secret
automation-reveal = Reveal secret
automation-hide = Hide secret
automation-copy-secret = Copy secret
automation-secret-hidden = Secret hidden
automation-secret-help = Keep this secret private. Disabling automation invalidates it. Closing this window keeps the session enabled.
automation-targets = Approved destinations
automation-grant-help = Choose a new file. Approval applies only to this exact destination; existing files are not overwritten.
automation-save-target = Project copy
automation-export-target = MP4 export
automation-grant-save = Choose project destination…
automation-grant-export = Choose export destination…
automation-no-target = No destination approved
automation-export-profile = Export: entire root project, current canvas and frame rate, H.264/AAC MP4.
automation-last-command = Last command
automation-error = Details
automation-close = Close window
automation-edit = Automation edit
automation-job = Latest job
automation-cancel-job = Cancel job
automation-enable-failed = Local automation could not start.

# Explicit approval of exact automation inputs.
automation-inputs = Approved input files
automation-input-help = Choose a project or media, then review and approve every listed file. Choosing files alone does not open or import them.
automation-project-dirty-help = Before opening an approved project, save or discard current changes using the normal project controls. Automation cannot discard them.
automation-project-input = Project to open
automation-media-input = Media to import
automation-no-input = No input approved
automation-choose-project = Choose project to open…
automation-choose-media = Choose media to import…
automation-pending-input = Review file access
automation-pending-help = Approval gives this session read access to all files below. The client still needs to request Open or Import.
automation-approve-input = Approve all listed files
automation-cancel-input = Cancel file approval
automation-input-lifetime = Approved resource files stay locked against changes and deletion until the app closes, even after automation is disabled. Companion files are not loaded automatically.
automation-input-resource = Project resource
automation-input-cursor-data = Recorded pointer data

# Root-time HTML training authoring and player.
training-title = HTML training
training-add-question = Add question at playhead
training-add-hotspot = Add hotspot at playhead
training-questions = Questions
training-hotspots = Navigation hotspots
training-new-question = New question
training-new-hotspot = New hotspot
training-prompt = Question text
training-choice = Choice
training-correct-choice = Correct choice
training-correct = Correct
training-add-choice = Add choice
training-remove-choice = Remove choice
training-feedback-correct = Feedback for correct answer
training-feedback-incorrect = Feedback for incorrect answer
training-label = Hotspot label
training-time = Question time
training-start = Start
training-end = End
training-target = Seek target
training-rectangle = Rectangle within video (0–1)
training-x = X
training-y = Y
training-width = Width
training-height = Height
training-threshold = Passing threshold
training-preview = Layout sketch (no video)
training-preview-time = Preview time
training-up = Move up
training-down = Move down
training-delete = Delete item
training-apply = Apply training
training-cancel = Cancel training
training-help = Questions and navigation are for HTML export only. Times stay fixed in the root composition; clip edits do not move them. All root tracks must be unlocked.
training-stale = The project, selection or editing state changed. Cancel and reopen this editor.
training-invalid = Correct the invalid fields before applying.
training-outside = Some times are outside the current project. You may apply this metadata, but correct the times before exporting HTML.
training-question-type = Question type
training-type-single = Single choice
training-type-multiple = Multiple answers
training-type-true-false = True/False
training-weight = Points
training-true = True
training-false = False
training-multiple-help = Correct answers: mark every correct choice. Learners score only when their selection matches exactly.
training-needs-correct = Mark at least one correct answer.
html-player-training = Training
html-player-questions = Questions
html-player-navigation = Navigation
html-player-submit-answer = Submit answer
html-player-continue-video = Continue video
html-player-restart-attempt = Restart attempt
html-player-correct = Correct
html-player-incorrect = Incorrect
html-player-unanswered = Not answered
html-player-answered = Answered
html-player-completed = Completed
html-player-incomplete = Not completed
html-player-passed = Passed
html-player-failed = Not passed
html-player-score = Score
html-player-answer-progress = Answers
html-player-select-answer = Choose an answer before submitting.
html-player-no-hotspots = No navigation hotspots at this time.
html-player-training-unavailable = Interactive training requires JavaScript in this browser.
html-player-training-usage = Answers stay in this browser tab. Restart clears the attempt. Navigation buttons preserve playback. Use the page view for questions and hotspots; native video fullscreen may hide them.
html-player-true = True
html-player-false = False
html-player-select-all = Select all correct answers.
export-html-training-invalid = Correct the training questions or hotspot times before exporting HTML.
export-html-training-range = A visible navigation hotspot targets a time outside the export range.
export-html-training-time = Training times cannot be represented safely in the HTML player.

# Explicit SCORM 1.2 delivery and LMS session messages.
export-delivery-scorm12 = SCORM 1.2 (Preview)
export-scorm-profile = One-SCO SCORM 1.2 preview for LMS upload. Without an LMS, the page offers untracked practice. No SCORM 2004 support or certification claim.
html-scorm-title = LMS tracking
html-scorm-help = Development preview: supporting XML control-file conformance and compatibility with actual LMS products remain unverified. Replace saved progress explicitly overwrites the previous saved learner progress with this local attempt.
html-scorm-retry = Retry save
html-scorm-exit = Save and finish
html-scorm-practice = Continue untracked
html-scorm-replace = Overwrite saved progress with this attempt
html-scorm-restart = Restart practice
export-scorm-title = The title contains characters that XML 1.0 cannot represent.
export-scorm-size = SCORM 1.2 requires a ZIP32 package smaller than 4 GiB, including all files and archive metadata.
html-scorm-saved = Progress saved.
html-scorm-save-failed = Progress could not be saved. Retry explicitly.
html-scorm-finished = LMS session finished.
html-scorm-finish-unsaved = LMS session finished with unsaved progress.
html-scorm-finish-failed = The LMS session could not be finished.
html-scorm-practice-unsaved = Untracked practice; previous progress was not saved.
html-scorm-untracked-practice = Untracked practice.
html-scorm-relaunch-required = Relaunch from the LMS to start a tracked session.
html-scorm-resume-conflict = Saved progress is invalid or belongs to another export. Choose untracked practice or explicitly overwrite the saved progress with this local attempt.
html-scorm-api-unavailable = No LMS API found. This is untracked practice.
html-scorm-initialize-failed = The LMS session could not start. This is untracked practice.
html-scorm-read-only-mode = LMS browse or review mode: untracked practice.
html-scorm-video-metadata = Waiting for video metadata.
html-scorm-read-failed = LMS progress could not be read. This is untracked practice.

html-scorm-training-help = Check the learning-platform status below for saved progress. Restart practice finishes tracking before clearing the local attempt. Use page view for questions and hotspots; native video fullscreen may hide them.

# Embedded static SVG artwork.
svg-import-title = Import SVG artwork
svg-artwork = SVG artwork
svg-import-unavailable = SVG artwork cannot be inserted in the current editing state. Finish the active operation and use an unlocked composition.
svg-import-size-limit = Choose a regular SVG file no larger than 2 MiB.
svg-import-read-error = The SVG file could not be read: { $details }
svg-import-invalid = This SVG is outside the supported static subset or is invalid: { $details }
svg-import-time-limit = There is not enough representable timeline time for the SVG still clip.
svg-colors = SVG colors
svg-colors-help = Each shape's solid fill and stroke can be changed independently. Reset restores its imported color; paint opacity is retained.
svg-paint-fill = Shape { $number } fill
svg-paint-stroke = Shape { $number } stroke
svg-original-color = Imported color: { $color }
svg-reset-color = Reset

# Embedded Lottie shape animation.
lottie-import-title = Import Lottie animation
lottie-artwork = Lottie animation
lottie-import-unavailable = Lottie cannot be inserted in the current editing state. Finish the active operation and use an unlocked composition.
lottie-import-size-limit = Choose a regular Lottie JSON file no larger than 2 MiB; supported single-animation dotLottie v2 packages can be at most 8 MiB.
lottie-import-read-error = The Lottie JSON file could not be read: { $details }
lottie-import-invalid = This Lottie file is outside the supported shape-animation subset or is invalid: { $details }
lottie-import-time-limit = There is not enough representable timeline time for the Lottie animation.
lottie-colors = Lottie colors
lottie-import-help = Embedded shape animation uses its source duration without automatic looping. JSON and supported single-animation dotLottie v2 packages are accepted; external assets, themes and state machines are unsupported.
lottie-paint-fill = Layer { $layer }, shape { $number } fill
lottie-paint-stroke = Layer { $layer }, shape { $number } stroke


# Screenshot tutorial authoring
tutorial-title = Create screenshot tutorial
tutorial-help = Arrange up to 32 screenshots as editable clips. Labels, focus areas and click marks are optional. Source image files remain external. Times are edited in milliseconds.
tutorial-add = Add screenshots…
tutorial-steps = Steps
tutorial-duration = Step duration
tutorial-label = Label
tutorial-focus = Highlight a focus area
tutorial-x = X
tutorial-y = Y
tutorial-width = Width
tutorial-height = Height
tutorial-click = Show a click mark
tutorial-click-time = Click time in step
tutorial-transition = Next step transition
tutorial-cut = Cut
tutorial-dissolve = Dissolve
tutorial-dissolve-time = Dissolve duration
tutorial-effective-dissolve = Effective dissolve in preview
tutorial-last-cut = The last step has no outgoing transition.
tutorial-preview = Tutorial preview
tutorial-preview-time = Preview time
tutorial-total = Total duration
tutorial-placement = Insert on new tracks at
tutorial-up = Move earlier
tutorial-down = Move later
tutorial-remove = Remove step
tutorial-insert = Insert tutorial
tutorial-close = Close
tutorial-loading = Reading screenshots…
tutorial-empty = Add PNG, JPEG or BMP files, then review their order.
tutorial-stale = The document or editing context changed. Close this draft and open a new tutorial.
tutorial-error = The tutorial could not be created: { $details }
tutorial-cancelled = Screenshot loading was cancelled.
tutorial-unavailable = Screenshot tutorials are unavailable in the current editing context.

# Custom color effect review
custom-color-title = Custom color effect
custom-color-import = Import effect package…
custom-color-enabled = Effect enabled
custom-color-defaults = Reset parameters
custom-color-remove = Remove effect
custom-color-preview = Preview effect
custom-color-pause = Pause on a visible frame of the selected clip to preview.


# Explicit one-shot automation recording
automation-session-help = Share the current project and its open resources with one local client. Additional files require explicit approval. On Windows, recording requires a separate one-shot approval below.
automation-recording-title = One-shot screen recording
automation-recording-help = Choose a region and folder, then approve one recording. Only the authenticated client can start it after approval. Video only, 30 fps, 3-second countdown; no audio or webcam.
automation-recording-lifetime = Disconnecting or disabling automation safely stops its active take. Closing this window keeps the session enabled. Approval is not saved for later sessions.
automation-recording-region = Selected screen region
automation-recording-choose-region = Choose recording region…
automation-recording-directory = Managed capture folder
automation-recording-choose-directory = Choose recording folder…
automation-recording-none = Not selected
automation-recording-managed = Numbered managed captures are stored in this folder. Cursor movements and clicks are stored with the video.
automation-recording-approve = Approve once
automation-recording-approved = One recording approved; waiting for the client request.
automation-recording-cancel = Cancel recording approval
automation-recording-active = Automation recording
automation-recording-queued = Recording request queued
automation-recording-countdown = Recording countdown
automation-recording-starting = Starting recording…
automation-recording-recording = Recording active
automation-recording-paused = Recording paused
automation-recording-retiring = Stopping and finalizing recording…
automation-recording-importing = Importing recording…
automation-recording-completed = Recording completed
automation-recording-failed = Recording failed
automation-recording-recoverable = Recording needs recovery
automation-recording-cancelled = Recording cancelled

recorder-mic-test-start = Test microphone
recorder-mic-test-stop = Stop test
recorder-mic-test-opening = Opening microphone…
recorder-mic-test-stopping = Stopping microphone test…
recorder-mic-test-help = Shows the selected microphone’s live input level.
recorder-mic-test-level = Input level { $db } dB
recorder-mic-test-error = Microphone test failed — { $details }
recorder-mic-test-before-recording = Stop the microphone test before recording.

# Private recording Scene Package
scene-package-title = Recording Scene Package
scene-package-private = Private technical format: recording-basic-1. This exports the captured root composition, not a project or source package.
scene-package-prepare = Prepare recording
scene-package-publish = Confirm and create package
scene-package-idle = Choose a render store, then prepare the recording.
scene-package-preparing = Preparing the complete recording…
scene-package-publishing = Creating the package…
scene-package-cancelled = Cancelled. Wait for the worker to finish before restarting.
scene-package-stale = The source document or selection changed. Close this review and open it again.
scene-package-ready = Recording prepared. Review the outgoing picture, sound and declarations.
scene-package-reused = Verified stored recording reused without re-encoding.
scene-package-saved = Package created.
scene-package-failed = The operation failed. Existing files have been preserved.
scene-package-worker-failed = The recording worker stopped unexpectedly.
scene-package-render = Captured render
scene-package-store-note = Choose a durable folder you control. Unchanged captured content reuses its stored MP4, even after reopening the project. Missing or changed known recordings refuse; they are never silently replaced.
scene-package-store = Choose render store…
scene-package-initialize = Initialize the selected empty folder as a new render store
scene-package-marked = Use the marked root timeline range
scene-package-codec = Original media · current canvas and frame rate · H264/AAC 48 kHz stereo · burned captions · chapters in manifest
scene-package-outgoing = Outgoing recording and chapters
scene-package-inventory = Inventory: manifest.json, media/recording.mp4 and the license text only when attached. No originals, project file, transcript or input logs.
scene-package-preview = Review picture and sound
scene-package-play = Play review
scene-package-pause = Pause review
scene-package-position = Review position
scene-package-sound = Enable sound for this review
scene-package-silent = Review silently
scene-package-destination = New package destination — existing files are not overwritten
scene-package-choose-output = Choose package destination…
scene-package-name = Package title (optional)
scene-package-language = Spoken language code (optional, for example de or en)
scene-package-rights = Rights and license attachment
scene-package-rights-note = These are your declarations. Permission to redistribute the recording as a separate file is distinct from permission to edit, render or publish its sources.
scene-package-redistributable = I permit redistribution of the rendered recording as a separate file
scene-package-license = License identifier or undeclared
scene-package-source = Rights source
scene-package-attribution = Attribution (optional)
scene-package-license-attach = Attach the following UTF8 license text
scene-package-license-text = Exact outgoing license text (up to 1 MiB)
scene-package-declarations = Provenance and disclosure declarations
scene-package-provenance-note = Unknown and unreviewed are the defaults. Names, capture methods and file hashes do not establish provenance. Declarations below are attributed to you, not authenticated by the application.
scene-package-unknown = Provenance unknown
scene-package-nonsynthetic = I declare this recording non-synthetic
scene-package-synthetic = I declare synthetic content in this recording
scene-package-declarer = Declaring user’s name
scene-package-confirmer = Name of the person who confirms the AI information
scene-package-confirmer-required = The package names the AI-generated parts of the recording and who confirms them. Enter your name to create the package.
scene-package-reason = Synthetic reason code (lowercase letters and hyphens)
scene-package-deepfake = Deepfake disclosure decision
scene-package-genai = YouTube generative-AI disclosure decision
scene-package-unreviewed = Unreviewed
scene-package-yes = Yes
scene-package-no = No
scene-package-reviewer = Reviewing user’s name
scene-package-reviewed = I have reviewed this outgoing recording, its inventory and my declarations.

# Session-only shotlist metadata guide.
shotlist-title = Shotlist guide…
shotlist-session-note = Private metadata-only guide for this session. Project, media and Undo history are unchanged.
shotlist-choose = Choose package…
shotlist-analyze = Analyze package
shotlist-confirm = Confirm guide
shotlist-idle = Choose a package, then analyze it.
shotlist-analyzing = Checking metadata, archive and file hashes…
shotlist-verifying = Rechecking the retained package before confirmation…
shotlist-ready = Review the candidate and changes before confirming.
shotlist-cancelled = Cancelled. The previous guide is unchanged.
shotlist-stale = Editor or selection changed. Analyze again before confirming.
shotlist-no-change = No guide changes. The existing package and selection are retained.
shotlist-adopted = Guide confirmed for this session.
shotlist-refused = Package or update refused. The previous guide is unchanged.
shotlist-progress = Files { $files }/{ $total } · bytes { $bytes }/{ $all }
shotlist-candidate = Candidate guide
shotlist-separate = This project gets a separate guide. Existing guides are retained.
shotlist-update-summary = Added { $added } · removed { $removed } · revised { $revised } · presentation changes { $presentation }
shotlist-update-details = Review update details
shotlist-canvas-change = The target canvas changes; existing take bindings would remain unchanged.
shotlist-forget = Close this session guide
shotlist-report = Admission report
shotlist-accepted = Accepted by the metadata-only profile.
shotlist-unperformed = Not performed:
# Session-only shotlist guide. Foreign field values are displayed separately.
shotlist-guide-empty = No shots are available in this guide.
shotlist-guide-previous = Previous shot
shotlist-guide-next = Next shot
shotlist-guide-position = Shot { $position } of { $total }
shotlist-guide-canvas = Target canvas: { $width } × { $height } · { $num }/{ $den } fps · { $rate } Hz
shotlist-guide-media-ignored = Listed media were checked by hash only. No media is decoded or displayed in this guide.
shotlist-guide-scene = Scene
shotlist-guide-shot-title = Shot title
shotlist-guide-instruction = Recording instructions
shotlist-guide-narration = Teleprompter text
shotlist-guide-target = Target duration: { $seconds } s · { $ticks } flicks
shotlist-guide-reference-ignored = This shot has a reference still. It is not displayed under shotlist-meta-1.
# Guided take-session panel. Recording is always an explicit controller action.
take-session-title = Guided take session
take-session-note = Session metadata is stored in the chosen folder, separately from editor Undo. Discard keeps source recordings and never reuses take numbers.
take-session-create = Create session folder…
take-session-open = Open session folder…
take-session-update-guide = Update from current guide
take-session-prepare = Prepare kept takes
take-session-review = Review outgoing package
take-session-new-workspace = New take workspace
take-session-record-setup = Record setup…
take-session-record-note = Recording starts only from the recorder controls. Microphone, camera, system audio and keystrokes remain off until explicitly chosen there.
take-session-open-take = Open editable take project
take-session-discard = Discard take
take-session-restore = Restore take
take-session-preferred = Preferred for this shot
take-session-rerender = Render as new content in current canvas
take-session-folder = Session folder
take-session-identity = Session ID
take-session-no-session = Create or open an explicit session folder to keep take identities and history.
take-session-no-guide = Select an admitted shotlist guide first.
take-session-guide = Current admitted guide
take-session-package-id = Shotlist package ID
take-session-project-ref = Source project reference
take-session-guide-revision = Guide revision
take-session-select-shot = Select shot
take-session-shot-id = Shot ID
take-session-shot-revision = Shot revision
take-session-captured-revision = Captured shot revision
take-session-workspace = Guided take workspace
take-session-takes = Session takes
take-session-no-takes = No takes are available. A workspace alone is not a recording.
take-session-row = Take { $number } · shot { $shot } · { $id }
take-session-take-id = Immutable take ID
take-session-number = Take number: { $number }
take-session-kept = Kept
take-session-discarded = Discarded — excluded from export
take-session-finalizing = Finalizing recording
take-session-recovery = Recovery required
take-session-revised-binding = This take keeps an earlier shot revision. Updating the guide does not rebind it.
take-session-removed-binding = This shot is no longer in the guide. Its take and captured binding are retained.
take-session-recorded-at = Recording started at
take-session-no-recorded-at = Recording start timestamp is unavailable.
take-session-format = { $width } × { $height } · { $num }/{ $den } fps · { $rate } Hz
take-session-opening = Opening the session…
take-session-updating = Updating the guide snapshot…
take-session-preparing = Preparing kept take versions…
take-session-verifying = Verifying retained outgoing media…
take-session-publishing = Publishing the new package…
take-session-retiring = Waiting for owned work to finish…
take-session-progress = Completed { $done }/{ $total }
take-session-outgoing = Review outgoing takes
take-session-confirm = Confirm new package
take-session-inventory-note = Only kept rendered takes, manifest.json and declared license files leave. Source recordings, editable projects and logs are excluded. Existing destination files are never replaced.
take-session-mixed-formats = Reused versions keep their recorded format. Edited or deliberately rerendered content uses the current guide canvas; review every format below.
take-session-version = Content version: { $version }
take-session-reused = Reusing the exact stored media bytes
take-session-new-render = Newly rendered content version
take-session-media-size = Duration: { $ticks } flicks · { $bytes } bytes
take-session-media-hash = Rendered media SHA256
take-session-content-hash = Take content hash
take-session-preview = Review this outgoing take
take-session-files = Declared outgoing files
take-session-file-bytes = { $bytes } bytes
take-session-reviewed = I reviewed every outgoing take, assignment, version, format and my declarations.
take-session-rights-note = These declarations apply to every included rendered take. Permission to redistribute a separate file is distinct from permission to edit, render or publish its sources.
take-session-redistributable = I permit redistribution of the included rendered takes as separate files
take-session-license-limit = The attached UTF8 license must not exceed 1 MiB.
take-session-declarer-required = A provenance declaration needs the declaring user’s name.
take-session-declarations-invalid = Check rights and provenance: license and rights source must not be empty, the reason code uses only lowercase letters, digits and hyphens, and an attached license must not be empty.
take-session-provenance = Outgoing provenance declarations
take-session-unmarked-only = The declaration below applies only to takes without a marking in the rendered file.
take-session-provenance-note = Unknown is the default. Names, capture methods and file hashes do not establish provenance. Your explicit declarations are not authenticated by the application.
take-session-nonsynthetic = I declare the included takes non-synthetic
take-session-synthetic = I declare synthetic content in the included takes

take-session-recording-active = Guided take recording

take-session-pending-title = Unresolved earlier publication
take-session-pending-note = The previous attempt may have published before interruption. Missing files do not prove failure. Keep the proposed versions conservatively to avoid reusing their identities; this does not assert that an archive was published.
take-session-pending-ack = I understand that these versions will be retained as possibly published.
take-session-pending-keep = Keep possibly published versions

take-session-recover-take = Recover take
take-session-confirm-recovery = Confirm saved checkpoint
take-session-recovery-note = Recovery keeps this take's original number and start time. Review and save its assigned workspace before confirming the recovered recording.
take-session-recovery-unavailable = This take has no verifiable managed recording link. Keep its files and review its saved workspace or ordinary recovery offers; create a new take for another recording. This reservation cannot be completed by attaching another project.

# Explicit session-only speech model profiles.
cap-generate-profile = Speech model profile
cap-generate-profile-small = Small Q8
cap-generate-profile-turbo = Large v3 Turbo Q8
cap-generate-profile-limit = Select one unlocked clip with mono or stereo audio. Complete source: up to 10 minutes. Selected source portion: up to { $seconds } seconds.
cap-generate-profile-session = This choice is for this session only. Changing it clears the selected speech model and generated suggestions; choose the matching model file.
cap-generate-profile-setup = Choose existing files for the selected speech model and Silero VAD. Files are verified before recognition; there is no automatic download or fallback.
cap-generate-profile-small-download = This optional download provides Small Q8 and Silero VAD only. Select Small Q8 to use it.
cap-generate-profile-mismatch = The selected files do not match this speech model profile and the supported Silero VAD.
cap-generate-turbo-request-limit = Large v3 Turbo Q8 requires both the complete source and the selected source portion to be no longer than 10 minutes.
cap-generate-recognizing-part = Recognizing speech, part { $part } of { $total }…
cap-generate-profile-limit-long = Select one unlocked clip with mono or stereo audio. Large v3 Turbo Q8 accepts sources of up to two hours and recognizes anything longer than 10 minutes in parts.
cap-generate-long-limit = The complete decoded source exceeds two hours.

# Stored source transcripts (Stage A).
transcript-title = Source transcripts
transcript-open = Open source transcripts
transcript-save = Save reviewed source transcript
transcript-save-all = Saves every reviewed row, including rows unchecked for captions. Saving consumes this draft; Caption Apply is a separate choice.
transcript-replace-title = Replace the existing source transcript?
transcript-replace-note = This replaces the entire record for this source and audio stream. A shorter analysis replaces earlier coverage too. Existing captions and audio stay unchanged.
transcript-replace-confirm = Confirm transcript replacement
transcript-search = Search transcript text
transcript-empty = No source transcripts are stored in this project.
transcript-source = { $media } · audio stream { $stream }
transcript-coverage = Analyzed coverage: { $start } – { $end }
transcript-incoming-coverage = New analyzed coverage: { $start } – { $end }
transcript-gaps = Segment times are not word boundaries. Unanalyzed gaps remain unknown.
transcript-provenance = Analysis provenance
transcript-verify = Verify original source
transcript-cancel-verify = Cancel source verification
transcript-verifying = Verifying source…
transcript-verified = Original source verified
transcript-unverified = Source unverified · read only
transcript-unavailable = The source is missing, changed, or could not be verified. Stored text is unchanged.
transcript-seek = Seek selected clip to segment
transcript-correct = Commit reviewed text
transcript-reviewed = Reviewed text
transcript-original = Original recognized text
transcript-refused = The transcript change was refused. Review the source, text limits and current selection.
transcript-readonly = Stored text is readable without models. Verify the source and select one matching unlocked clip to navigate or correct text.
transcript-clock-exact = Source clock: exact decoded timing
transcript-clock-quantized = Source clock: consistent quantized timestamps
transcript-saved = Source transcript saved

# Source-segment range preview and bounded audition
transcript-span-start = Set range start
transcript-span-end = Set range end
transcript-span-preview = Preview range
transcript-span-audition = Audition timeline mix
transcript-span-stop = Stop audition
transcript-span-clear = Clear preview
transcript-span-help = Select the start and end segments in stored order. These are segment times, not word times. Select one verified clip in the root timeline.
transcript-span-marked-start = Range start: { $time }
transcript-span-marked-end = Range end: { $time }
transcript-span-source = Source range: { $start }–{ $end }
transcript-span-timeline = Timeline range: { $start }–{ $end }
transcript-span-gaps = This range includes gaps between segments. Their contents are unknown.
transcript-span-clipped = The range is clipped to the selected clip’s visible source interval.
transcript-span-incomplete = Set both endpoints in order within the verified selected clip.
transcript-span-audition-help = Audition plays the root timeline mix, including effects and other audible tracks. It adds 250 ms of context on each side, limited to the selected clip, and lasts at most 10 seconds including context. Longer ranges can still be previewed.
transcript-span-rendering = Preparing timeline mix…
transcript-span-playing = Playing timeline mix
transcript-span-cancelling = Stopping audition; waiting for the worker to finish…
transcript-span-stopped = Audition stopped.
transcript-span-finished = Audition finished.
transcript-span-stale = This range review is no longer current. Verify the selected source and set the range again.
transcript-span-failed = Audition is unavailable. Check the source and audio output.

# Explicit project-local source transcript removal
transcript-remove = Remove saved transcript
transcript-remove-confirm = Confirm transcript removal
transcript-remove-cancel = Cancel transcript removal
transcript-remove-title = Remove this saved source transcript?
transcript-remove-note = Only this saved analysis and its reviewed text will be removed from the project. Original files, clips, captions and other transcripts stay unchanged. You can undo this removal.
transcript-remove-record = Saved record: { $id } · revision { $revision }
transcript-remove-source = Source: { $media } · global audio stream { $stream }

# Estimated original-word navigation.
cap-generate-profile-words = Turbo · estimated word positions (20 s)
cap-generate-word-points-help = Estimate positions in the original words for a source portion of up to 20 seconds. These are navigation points, not word ends or cut boundaries.
cap-generate-word-request-limit = Estimated word positions support at most 20 seconds of retained source audio.
transcript-word-positions = Original words · estimated positions
transcript-word-warning = These estimated moments refer to the original words. Reviewed text corrections do not move them. They do not define word ends or cut boundaries.
transcript-filler-word = { $word } · Possible filler
transcript-filler-help = These hints use the original transcript. Listen to the audio and set both times in Review transcript cut.
transcript-word-seek-help = Click to seek to this estimated source moment. Shift+click selects original words; both cut times stay manual.
transcript-seek-word = Seek to selected estimated word position
transcript-cut-title = Review transcript cut
transcript-cut-help = Set both boundaries yourself. Estimated word positions do not identify word endings. Listen to both versions, then confirm the interval before applying.
transcript-cut-start = Start (ms)
transcript-cut-end = End (ms)
transcript-cut-start-playhead = Set start at playhead
transcript-cut-end-playhead = Set end at playhead
transcript-cut-unset = Not set
transcript-cut-context = Context on each side (ms)
transcript-cut-scope = This cut removes the interval from the entire main timeline and shifts later content earlier. It can affect other clips, captions, markers and camera movement. Source files and saved transcripts stay unchanged.
transcript-cut-affected = Affected clips: { $clips } · tracks: { $tracks }
transcript-cut-confirm = I have checked both boundaries and the affected timeline content.
transcript-cut-original = Audition original
transcript-cut-after = Audition after cut
transcript-cut-apply = Apply reviewed cut
transcript-cut-close = Close review
transcript-cut-source-refused = Verify the selected source before reviewing a cut.
transcript-cut-ordinary-root = Select one media clip in the main timeline.
transcript-cut-bounds-refused = Set a start before the end within both the selected clip and the analyzed source portion.
transcript-cut-locked = A track or linked clip affected by this cut is locked.
transcript-cut-window-limit = The cut and its context must fit within 10 seconds.
transcript-cut-linked-refused = This cut cannot preserve the linked clips or remaining clip fragments.
transcript-cut-audio-failed = The audition could not be prepared or played. Check the source and audio output.
transcript-cut-stale = This review is no longer current. Reopen it from the verified selected clip.
transcript-word-selection-title = Original word selection
transcript-word-selection-first = Mark current word as first
transcript-word-selection-last = Mark current word as last
transcript-word-selection-clear = Clear word selection
transcript-word-selection-first-label = First word: { $word }
transcript-word-selection-last-label = Last word: { $word }
transcript-word-selection-count = Selected original words: { $count }
transcript-word-selection-incomplete = Mark a first and last word in original order.
transcript-word-selection-help = This selects original text and navigates estimated word positions. Both cut times must still be set explicitly.
transcript-cut-preview-range = Show manual cut range
transcript-cut-clear-range = Clear cut range preview
transcript-cut-pictures = Preview cut pictures
transcript-cut-pictures-clear = Close picture comparison
transcript-cut-picture-before = Before cut
transcript-cut-picture-after = After planned cut
transcript-cut-pictures-waiting = Waiting for source pictures…
transcript-cut-pictures-retiring = Closing picture decoders…
transcript-cut-pictures-unavailable = Picture comparison unavailable. Check source files and effects.
transcript-cut-pictures-audio-reactive = This silent picture comparison does not support audio-reactive compositions.
transcript-cut-pictures-time = Both pictures at timeline { $time }
transcript-cut-pictures-help = Silent original/planned comparison at the exact manual cut start. Project frame aspect is preserved.

lottie-animated-paints-help = Changing an animated paint replaces its color for the whole clip. Reset restores its authored color animation.

cap-typewriter = Typewriter
cap-typewriter-enable = Enable typewriter
cap-typewriter-clear = Clear typewriter
cap-typewriter-help = Visual character reveal only, without word or speech timing. Soft/ASS/SRT/VTT subtitles stay static.
cap-slide-in = Slide In
cap-slide-in-enable = Enable caption Slide In
cap-slide-in-clear = Disable caption Slide In
cap-motion = Entrance
cap-motion-pop = Pop
cap-motion-grow = Grow
cap-motion-bounce = Bounce
cap-motion-rise = Rise
cap-motion-duration = Entrance duration (s)
cap-motion-exit = Also on exit
cap-motion-exit-no-room = No room for an exit: the cue ends before its entrance settles.
cap-motion-custom = This motion keeps the timing of a split, trim or speed change. Changing the duration starts a new entrance at the cue's start.

composition-silence-title = Quiet composition mix
composition-silence-scope = Analyzes the whole displayed composition's local post-master mix from 0 to its content end. Unmuted bound sources, including trimmed-out group sources, must be ready. Pictures may remain active during quiet audio.
composition-silence-limits = Content and used sources ≤600s, ≤512 clips, ≤128 input files including cursor logs, ≤16 group levels. Media/group leveling, normalization and click sounds are included. Logs total ≤8MiB, ≤65,536 click-downs and ≤65,536 expanded occurrences. Invalid/missing configured logs and measurement/work limits refuse.
composition-silence-minimum = Mix minimum quiet (ms)
composition-silence-padding = Mix retained edges (ms)
composition-silence-threshold = Mix threshold (dB)
composition-silence-analyze = Analyze composition mix
composition-silence-cancel = Cancel mix analysis
composition-silence-close = Close mix review
composition-silence-pending = Analyzing the complete local mix…
composition-silence-cancelled = Mix analysis cancelled.
composition-silence-refused = Mix analysis refused a source, DSP or domain check; no quiet sections are adopted.
composition-silence-stale = This composition review changed or became unavailable. Analyze the mix again.
composition-silence-retiring = Waiting for the owned mix task to retire…
composition-silence-admission = Finish current edits, source analysis and pending takes. A supported, ready, unmuted audio binding is required; source/DSP errors are not quiet sections.
composition-silence-empty = No quiet sections match these settings in the local mix.
composition-silence-previous = Previous mix section
composition-silence-next = Next mix section
composition-silence-select = Review mix { $start }–{ $end }
composition-silence-start = Mix cut start (seconds)
composition-silence-end = Mix cut end (seconds)
composition-silence-cut-scope = One explicit ripple cut removes this local range, including pictures and captions. All occupied tracks and containing groups must be unlocked. Source files stay unchanged.
composition-silence-apply = Apply one composition cut
composition-silence-locked = Unlock all occupied mix tracks and containing groups before applying.

composition-silence-batch-title = Included composition cuts
composition-silence-batch-include = Include/update current mix cut
composition-silence-batch-remove = Remove current mix cut
composition-silence-batch-clear = Clear included mix cuts
composition-silence-batch-apply = Apply reviewed mix cuts
composition-silence-batch-count = { $count } of 64 mix cuts included
composition-silence-batch-row = Included mix #{ $index }: { $start }–{ $end }
composition-silence-batch-empty = Explicitly include at least one current mix range.
composition-silence-batch-limit = Review limit reached: at most 64 cuts and bounded metadata work. Include fewer cuts or reduce project data.
composition-silence-batch-overlap = Included mix ranges overlap. Review their bounds.
composition-silence-batch-source = Source metadata changed; analyze the mix again. Included cuts stay until the review is changed or closed.
composition-silence-batch-hint = Only explicitly included current ranges are applied, with one atomic ripple transaction and one Undo. Draft marks do not edit the project. Pictures/captions may be removed; all occupied tracks and groups must be unlocked.

# Explicit visual Typewriter duration draft.
cap-typewriter-duration-edit = Set reveal duration…
cap-typewriter-duration = Reveal duration (ms)
cap-typewriter-duration-apply = Apply reveal timing
cap-typewriter-duration-cancel = Cancel timing
cap-typewriter-duration-custom = This reveal was edited or trimmed. Apply replaces it with a new linear reveal.
cap-typewriter-duration-help = Zero shows the full text instantly. The reveal can last up to the cue duration.

transcript-draft-switch-title = Unapplied transcript correction
transcript-draft-switch-note = This correction text has not been applied. Keep editing, or explicitly discard this local draft and switch. The stored transcript stays unchanged.
transcript-draft-switch-keep = Keep editing
transcript-draft-switch-discard = Discard draft and switch
transcript-draft-switch-stale = The pending switch is no longer current. No draft was discarded.

transcript-previous-segment = Previous segment
transcript-next-segment = Next segment
tutorial-duplicate-step = Duplicate step

lottie-group-sample-unavailable = This Lottie group transform cannot be rendered at the current source frame.

svg-gradient-help = Edit each gradient stop as opaque RGB. Reset restores that stop only; stop positions, gradient geometry and paint opacity stay unchanged.
svg-gradient-stop = { $paint }: stop { $number }

# Stored transcript caption append review; no source linkage.
transcript-caption-prepare = Review as captions…
transcript-caption-append-title = Append reviewed captions
transcript-caption-append-help = Review the selected segment or an explicitly marked contiguous range of at most 64 segments. Source times are clipped to the selected clip trim and mapped to the local timeline. Included rows become independent manual captions; existing captions stay.
transcript-caption-append-apply = Append included captions
transcript-caption-append-close = Close caption review
transcript-caption-append-count = Included { $included } of { $total }
transcript-caption-append-include = Include caption { $number }
transcript-caption-append-text = Caption { $number } text
transcript-caption-append-time = Caption { $number }: { $start }–{ $end }
transcript-caption-append-clipped = This source interval was clipped to the selected clip trim.
transcript-caption-append-preview = Preview caption { $number }
transcript-caption-append-stop-preview = Stop caption preview
transcript-caption-append-preview-help = Silent preview shows the composition with the included draft captions at this row. It does not edit the project.
transcript-caption-append-empty = Include at least one reviewed row.
transcript-caption-append-stale = The source or editor changed. Verify the source and prepare the review again.
transcript-caption-append-limit = This selection exceeds the supported review limits (at most 64 contiguous segments).
transcript-caption-append-invalid-text = Included rows need nonempty literal text within the supported text limit.
transcript-caption-append-invalid-range = Some selected source times cannot be safely appended to this clip.
transcript-caption-append-preview-unavailable = Caption preview is unavailable.
transcript-captions-preview-image = Silent draft-caption composition preview
transcript-captions-preview-waiting = Preparing silent caption preview…
transcript-captions-preview-unavailable = Caption preview is unavailable.

# Owning-composition camera motion blur.
fx-motion-include-camera = Include composition camera
fx-motion-camera-scope = Includes the owning composition's camera motion. Moving-camera picture/3D transitions can refuse preview or export; video motion and ancestor cameras are unchanged.
fx-motion-camera-unavailable = Composition-camera motion blur cannot render this frame. Disable the camera option or adjust the camera or clip transform.
fx-motion-camera-transition-unavailable = This moving-camera picture/3D transition cannot render with composition-camera blur. Disable the camera option or change the transition.
fx-motion-exclude-camera = Exclude composition camera

fx-motion-camera-blur-note = Blur transitions support camera blur only when the clip's sampled position, scale and rotation stay constant.
fx-motion-include-content = Include animated content
fx-motion-exclude-content = Exclude animated content
fx-motion-content-scope = Renders the whole clip again at every exposure sample: opacity, crop, corner pin, simple transitions, cursor, text and Lottie animation and motion inside groups. Video frames stay the picture at the playhead, so motion inside video is unchanged. Rendering can take up to nine times longer.

# Explicit offline HTML automation grant.
automation-grant-html = Choose HTML destination…
automation-html-profile = HTML export: entire root project, current canvas and frame rate, H.264/AAC, offline ZIP with TOC, quizzes/hotspots and soft captions.

# Explicit existing SCORM 1.2 Preview automation grant.
automation-grant-scorm-preview = Choose SCORM Preview destination…
automation-scorm-preview-profile = SCORM 1.2 Preview: entire root project, current canvas and frame rate, H.264/AAC and soft captions. XML control files and real LMS acceptance remain pending.

# Explicit consent before leaving a source transcript correction.
transcript-leave-title = Unapplied transcript correction
transcript-leave-body = Keep editing this correction, or discard it before leaving the current project.
transcript-leave-discard = Discard correction and continue

# Explicitly reset only the owned unapplied transcript text.
transcript-discard-correction = Discard unapplied text
transcript-discard-body = Discard this local text correction and return to the saved reviewed text?

automation-grant-frame-png = Choose PNG frame destination…
automation-frame-png-profile = PNG frame: root composition at the current paused root playhead, with the current canvas size.


# Explicit one-file LUT approval and owned asynchronous preparation.
automation-choose-lut = Choose LUT…
automation-lut-input = Approved clip LUT
automation-lut-help = Review this exact local .cube file (up to 16 MiB). Approve starts preparation; a one-shot grant is ready only after validation finishes. Cancel or closing this panel revokes unused approval.
automation-lut-preparing = Preparing approved LUT… Cancel remains available.
automation-lut-ready = LUT ready. One-shot grant: { $grant }
automation-lut-failed = LUT preparation failed. Choose again or cancel.
automation-approve-lut = Approve LUT
automation-cancel-lut = Cancel LUT approval


# Explicit package metadata review before an opaque human-review grant.
automation-choose-color-effect = Choose color package…
automation-color-effect-input = Custom color package review
automation-color-effect-help = Choose reads only this local .ctfx declaration (up to 16 KiB). Review name, author and license, then approve a one-shot request to open human review. Metadata does not verify publication rights. Local Preview and Apply are still required.
automation-color-effect-preparing = Preparing package metadata… Cancel remains available.
automation-color-effect-ready = Package ready. One-shot review grant: { $grant }
automation-color-effect-failed = Package preparation failed. Choose again or cancel.
automation-approve-color-effect = Approve package review
automation-cancel-color-effect = Cancel package approval


automation-grant-audio-wav = Choose WAV audio destination…
automation-audio-wav-profile = Audio WAV: entire root timeline from original media; PCM16, 48 kHz, stereo. RIFF limit below 4 GiB, with 1 MiB reserved for headers and metadata.


# Explicit host-approved fixed FLAC export destination.
automation-grant-audio-flac = Approve new FLAC destination…
automation-audio-flac-profile = Whole root timeline · FLAC · 48 kHz stereo · checked 36-bit sample bound


# Fixed host-approved animated GIF export
automation-grant-animated-gif = Choose animated GIF destination…
automation-animated-gif-profile = GIF: whole root, current canvas/FPS (GIF maximum 25 fps), burned-in captions, no audio/chapters. Refuses planned RGBA frame inputs above 256 MiB; this is not a total memory bound.


automation-grant-audio-m4a = Choose M4A audio destination…
automation-audio-m4a-profile = Audio M4A: entire root timeline from original media; AAC, 256 kb/s, 48 kHz, stereo. Lossy; codec delay and padding apply. Fixed duration limits.
automation-grant-audio-mp3 = Choose MP3 audio destination…
automation-audio-mp3-profile = Audio MP3: entire root timeline from original media; 256 kb/s, 48 kHz, stereo. Lossy; codec delay and padding apply. Fixed duration and metadata limits.


# Fixed host-approved software WebM export
automation-grant-software-webm = Choose software WebM destination…
automation-software-webm-profile = Software WebM: whole root, current canvas/FPS, VP9 + Opus, burned-in captions; chapters off. Uses the ordinary lossy preset.


# Explicit host-approved ordinary software MKV export.
automation-grant-software-mkv = Approve new MKV destination…
automation-software-mkv-profile = Whole root timeline · software H.264/AAC · current canvas/FPS · marker chapters

# Fixed host-approved HEVC, AV1 and ProRes export presets.
automation-grant-fixed-video = Choose another video destination…
automation-fixed-video-profile = Software video: entire root project, current canvas and frame rate, { $format }.

# Import of a Scene Package project as a new project folder (behind a development switch).
project-import-title = Import Scene Package as project…
project-import-filter = Scene Package
project-import-note = Creates a new project folder from a Scene Package. Its media are checked and copied by a separate, confined process. The open document stays as it is until the new project is ready.
project-import-destination = Choose destination folder…
project-import-name = Project folder name
project-import-folder = The project is created in: { $folder }
project-import-start = Import
project-import-open = Open project
project-import-idle = Choose a package.
project-import-reading = Checking metadata, archive and file hashes…
project-import-ready = Read the report, choose where the project folder goes, then import.
project-import-refused = The package is not imported.
project-import-failed = Nothing was imported and nothing was created.
project-import-done = Project folder created: { $folder }
project-import-stage-staging = Unpacking the package…
project-import-stage-media = Checking the media and writing editing copies…
project-import-stage-copies = Verifying the editing copies…
project-import-stage-project = Building the project…
project-import-stage-publishing = Publishing the project folder…
project-import-accepted = Accepted by the profile for finished videos.
project-import-line-approximation = Approximated: { $subject }
project-import-line-discarded = Not imported: { $subject }
project-import-line-ignored = Ignored extension data: { $subject }
project-import-line-synthetic = Synthetic medium: { $subject }
project-import-line-unreviewed = Not reviewed: { $subject }
project-import-note-sound-fades = Sound fades are stored as straight volume keyframes.
project-import-note-muted-items = Muted items are clips at volume zero; their gain and fades are not kept.
project-import-note-caption-language = The caption language is not stored.
project-import-note-caption-placement = Captions the package places lower than the editor can place text stand at the lower edge of the picture.
project-import-media-report = Media check
project-import-left-behind = Could not be removed: { $path }
project-import-issue-json = The manifest is not valid strict JSON.
project-import-issue-sch-001 = A value of the manifest does not match the format.
project-import-issue-sch-002 = The manifest has a member this version of the format does not know.
project-import-issue-sch-003 = This is not the manifest of a Scene Package.
project-import-issue-ver-001 = This major version of the format is not supported.
project-import-issue-ver-002 = The package is of a newer minor version. What this editor does not know of it is ignored.
project-import-issue-sem = The manifest breaks a rule of the format.
project-import-issue-sem-note = The rules of the format have a remark on this.
project-import-issue-sem-016 = Cues without word timings remain static.
project-import-issue-sem-020 = The medium is declared as AI-generated.
project-import-issue-sem-022 = A feature is declared and not used, or used and not declared.
project-import-issue-sem-033 = The medium is not used anywhere in the package.
project-import-issue-rdr-001 = The package requires a feature this import does not support.
project-import-issue-rdr-002 = An optional feature is approximated.
project-import-issue-rdr-003 = An optional feature is unknown. What uses it falls back to its default.
project-import-issue-prf-001 = This import takes Scene Packages of the kind “project” only. A package of another kind is not checked further.
project-import-issue-prf-002 = The import cannot show this exactly, so the package is not imported.
project-import-issue-prf-011-font = The editor uses its default font in place of this package font.
project-import-issue-prf-011-words = Caption text and cue times are imported. Individual word timings are omitted.
project-import-issue-prf-011-scenes = Scene groupings are omitted. Their clips remain on the timeline.
project-import-issue-prf-011-shots = Shot groupings are omitted. Their clips remain on the timeline.
project-import-issue-prf-011-tail = The imported timeline ends with the last item. The empty tail is omitted.
project-import-issue-zip = The archive is damaged or does not follow the rules of the format.
project-import-issue-zip-07 = The files in the archive do not match the file list of the manifest.
project-import-issue-med = A media file does not match what the manifest declares or what the format allows.
project-import-issue-med-004 = The media file is not as long as the manifest declares.
project-import-issue-med-008 = The clip does not say which colours it uses. BT.709 is assumed.
project-import-issue-med-013 = The measured frame rate differs from the declared one.
project-import-issue-sbx-001 = The confined media check could not be run safely.
project-import-issue-sbx-002 = The media check exceeded its memory limit.
project-import-issue-sbx-003 = The media check exceeded its time limit.
project-import-issue-sbx-004 = The media check ended without a result.
project-import-issue-sbx-005 = An editing copy is not what was asked for.
project-import-issue-sbx-006 = There is not enough disk space for the editing copies: { $first } are needed, { $second } are free.
project-import-issue-sbx-007 = The media check wrote more data than the declared media allow.
project-import-issue-io-read = The package could not be read, or it changed while it was read.
project-import-issue-io-010 = A file of the package could not be copied to the working folder.
project-import-issue-io-011 = The destination cannot be used: it exists already, or it is not a folder name.
project-import-issue-io-012 = The project folder could not be created.
project-import-issue-limit = The package exceeds a limit of this import.
project-import-issue-cancelled = Cancelled.

# Windows application updates
action-check-for-updates = Check for Updates
action-background-model = Background removal model…
prefs-auto-check-updates = Automatically check for updates at startup
updates-checking = Checking for updates…
updates-available = Version { $version } is available.
updates-open-release = Open download page
updates-current = You’re up to date.
updates-unconfigured = This build has no update source configured.
updates-failed = Couldn’t check for updates. Try again later.
updates-available-notice = Version { $version } is available. Open Help → Check for Updates.
