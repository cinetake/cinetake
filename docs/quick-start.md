# Quick start

This guide takes you from a first recording to a finished video in a few minutes.
It uses the English interface; menus follow your system language, and
**View → Language** switches it. On macOS, read Cmd for Ctrl.

## 1. Install and open

- **Installer:** run `…-setup.exe`. It installs for your user account without
  administrator rights and can open project files (`.ctproj`) and Scene
  Packages (`.scenepkg`) by double-click. Uninstalling keeps your settings,
  recordings and projects.
- **Portable ZIP:** unpack the folder anywhere and start `cinetake.exe`. Keep
  all files of the folder together.
- **SmartScreen:** releases are not code-signed yet, so Windows may show
  "Windows protected your PC". Compare the file's SHA-256 checksum with
  `SHA256SUMS.txt` from the release page (PowerShell: `Get-FileHash <file>`),
  then choose **More info** and **Run anyway**.

To look around before recording, open **File → Open Project…** (Ctrl+O) and choose
`sample/getting-started.ctproj` in the application folder. It contains a cut recording,
background music, a title, three captions and two chapter markers, all made from
generated test signals.

## 2. Record

1. Click **Record** in the header or press **Ctrl+R**.
2. Under **Record**, choose **Display**, **Window** or **Region**. For a region,
   use a size preset, type the values or draw it with **Select region on screen**.
3. Under **Audio**, pick your **Microphone** and switch **System audio** on to
   record what the computer plays. Under **Camera**, add a **Webcam** if you want one.
4. Choose a **Frame rate** (30 fps suits most tutorials) and click
   **Start recording**. A three-second countdown runs first.
5. While recording, the editor shrinks to a small bar that does not appear in
   the video. **F9** pauses and resumes, **F10** stops, **Ctrl+F8** sets a
   marker. Use the pencil on the bar to draw arrows, highlights or pixelation live.

After **Stop**, the recording opens in the editor. Screen, camera, microphone and
system audio land on separate tracks that stay in sync. Choose a **Recording
layout** (aspect ratio, background, camera bubble) or keep the original.

If the computer or the app stops during a recording, the next start offers to
recover it. You can also open **File → Recover recordings…** at any time.

## 3. Edit

- **Play / pause:** Space. Click the time ruler to move the playhead.
- **Cut:** move the playhead and press **S** (Split at Playhead). Select the
  unwanted part and press **Ctrl+Delete** (Ripple Delete) to remove it and
  close the gap, or **Delete** to leave the gap.
- **Trim:** drag the start or end of a clip.
- **Add media:** **File → Import Media…** (Ctrl+I) or drag files onto the window,
  then drag them from the media bin to the timeline.
- **Annotations, cursor effects, animations and transitions:** choose a tool on
  the left (**Annotations**, **Cursor Effects**, **Animations**, **Transitions** …),
  then adjust the selected clip in the properties panel on the right.
- **Captions:** open the **Captions** tool to type captions, use **Import
  captions…** for subtitle files or **Generate captions** from speech on this
  computer. Generation needs speech
  model files, which the tool offers to download or lets you choose. The Small
  profile covers up to ten minutes of a source; Large v3 Turbo Q8 covers up to
  two hours and recognizes longer sources in parts.
- **Undo / redo:** Ctrl+Z / Ctrl+Y. Every edit can be undone.
- **Find any command:** Ctrl+K opens the command palette.

Save with **Ctrl+S**. Projects also save automatically in the background, and
unsaved work is offered again after a crash.

## 4. Export

1. Press **Ctrl+E** or click **Export**.
2. Pick a **Format** (MP4 with H.264 suits most uses) and a **Quality**.
   **Range** exports the entire timeline or only the selection.
3. Choose **Captions**: burned into the picture, as soft subtitles or off.
   **Markers as chapters** writes your markers as chapters.
4. Click **Export**. **Show in Folder** opens the result.

Under **Delivery**, the export window also creates an **HTML5 package (ZIP)** for
web pages and a SCORM 1.2 package (preview) for learning platforms. For scripts, `cinetake-cli.exe export PROJECT OUTPUT`
exports without opening the window; `cinetake-cli.exe --help` lists the options.

## 5. Open a Scene Package

A Scene Package (`.scenepkg`) is a finished video handed over for cutting, for
example from Cineplot. Double-click it (installer), drag it onto the window or use
**File → Import Scene Package as project…**. The import window shows what the
package contains, and **Open project** creates a new project with editing copies
of its media. Exports state AI-generated media in the file metadata where the
package declares them.

## Getting help

- Hover over a control to see its name and shortcut. In the command palette
  (Ctrl+K), **Keyboard Shortcuts** lists them all.
- Further guides are in the `docs` folder: local automation, transcripts,
  captions and quiet-part review.
