# Templates, themes, replacement and project packages

These workflows use the shared model and renderer on every platform. Native macOS
and Linux editor, file-dialog and codec acceptance still require those hosts.

## Project templates and annotation themes

The Library drawer can save the complete root project as a template, including
unused media, nested timelines, captions, markers, effects, watermark and theme.
An empty timeline is valid. Dependencies are copied into the library, using its
existing independent asset storage. Opening a template uses the normal unsaved
changes prompt and creates an unsaved document with no initial undo command.
Editing that document does not change the stored template. Library archival keeps
dependency files needed by projects that already reference them.

The File menu's Project theme command edits the annotation color palette and font.
Studio, Paper and Ember are original presets. Apply updates annotation clips at
every group depth as one undo command and sets the default for future annotations,
including generated keyboard callouts. Geometry, text, font sizes, effect parameters
and animation clocks remain intact. Colors only replace styles already present;
the command does not add a missing fill, outline or shadow. Caption styling is
separate. Disabling the theme default retains existing annotation styles.

Themes store font family names, not font files. Rendering uses the shared installed
font fallback when a family is unavailable. Identical text appearance across hosts
requires the same licensed fonts. Project schema 5 is used only while a theme is
present. Other projects retain their existing required schema. Template library
manifests use version 2; existing compositions and effect presets retain version 1.

## Replace or relink media

Use a media-bin item's context menu to replace its file, or relink a missing file.
Probing runs in the background. The command retains the media identifier, timeline
positions, source in points, speed, effects, captions, markers and nested groups.
Stream matching prefers the recorded role/title and its ordinal among duplicate
roles. Ordinal fallback is allowed for unnamed streams; a missing named role is
rejected to avoid silently swapping microphone and system audio. A replacement
must provide compatible streams and cover every
used source interval, including frozen frames and media mattes. An incompatible or
short replacement fails before making changes.

Duration validation uses the existing probed container duration. The current media
model does not expose individual stream end times, so unusually uneven audio/video
durations still use the decoder's existing end-of-stream behavior. Such sources
need visual/listening acceptance after replacement.

Choose explicitly whether to keep the previous cursor/keyboard sidecar, remove it,
or use the replacement's detected sidecar. An Apply that changes the project is
one root undo step even when a group tab is active. Accepting new bytes at the same
path with identical metadata also refreshes playback, measurements, thumbnails,
waveforms and filmstrips; when the project itself stays equal, it adds no undo step.
Other media-bin entries with the same exact path refresh together. Fresh previews
arrive asynchronously; the completion notice acknowledges acceptance, not that
every decoder has finished. Late results from previous entry generations are ignored.

Persistent cache revisions keep a late writer from another instance from replacing
the newly cached assets. This does not refresh another running instance's visible
entries automatically or watch externally edited files. Cache data and revision
records share the configured byte limit; unavailable caches fall back to decoding.

## Portable project packages

File > Pack project writes a `.ctpack` ZIP archive containing the project, all media
(including unused items), cursor/keyboard sidecars, nested LUTs and watermark files.
Paths inside packages are relative with forward slashes and generated ASCII names.
Display names and file contents are retained. Stored ZIP entries avoid spending
CPU recompressing video; ZIP64 supports large files. No original media are modified.

File > Open project package selects an archive and a parent folder, then creates a
new numbered folder. After extraction and validation the normal document-opening
flow protects unsaved edits. Cancelling that prompt leaves the extracted copy on
disk. Pack and unpack run on workers with progress and cancellation; existing
destinations are never overwritten and failed/cancelled staging is removed.

The reader accepts the generated package layout with Stored entries. Encrypted,
compressed or arbitrary ZIP layouts are rejected. It validates entry names, file
types, duplicates, sizes, CRCs and project references before publishing the extracted
tree. Limits are 100,000 entries, 256 GiB per dependency, 1 TiB total data, and 32 MiB
for project JSON and ZIP directory metadata. These are format safety bounds, not
claims that projects at those sizes meet an interactive performance target.

Saving ordinary projects still uses the existing native path format. Packaging is
the portable transfer route; it does not silently reinterpret old Windows drive
paths when loading them on Unix.
