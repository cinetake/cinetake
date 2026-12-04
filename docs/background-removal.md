# Background removal

**Remove background** keeps the people in a video clip and removes what is behind
them, without a green screen. It is a visual effect for clips of video files (camera
recordings above all). It runs locally with an optional model that Cinetake does not
bundle; nothing is uploaded, and the network is used only when you download the model
yourself.

## Setting up the model

Open **File > Background removal model…** (also in the command palette). The window
names the model and its publisher, links its licence and lists the exact file:

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| `rvm_mobilenetv3_fp32.onnx` | 14,975,696 | `88d4531297118f595bf2fd60f6f566aec2e559393802d1f436c380f0cbbd2828` |

It is the MobileNetV3 model of Robust Video Matting, released by its authors on
GitHub under GPL-3.0. Opening the window contacts nothing. Then either:

- **Select existing model file…** and choose a copy you already have, or
- **Choose destination folder…** and **Download and use** (Windows). A new
  `background-removal-rvm-mobilenetv3` folder is created in the chosen folder; an
  existing one is never replaced. The download accepts only HTTPS from `github.com`
  and GitHub's release asset hosts, checks the exact size and SHA-256, and publishes
  the folder only when the file is complete.

Either way the file is checked before it is used, and its path is saved in your
settings. Opening the window checks it again; a missing or changed file is reported.
**Stop using this file** forgets the path; the file stays where it is. Cinetake never
moves, replaces or deletes the model file.

## Using the effect

1. Select a video clip and add **Remove background** from the visual effects (the
   drawer, **Add effect** in the properties or the command palette).
2. Cinetake computes the clip's mask in the background. The effect's group in the
   properties shows the progress; **Cancel mask computation** stops it, and
   **Compute mask again** starts it after a cancellation or failure.
3. **Edge** moves the edge of what is kept (positive values cut closer, negative
   values keep more) and **Softness** narrows the soft edge (100 % keeps the model's
   own soft edge, for example around hair).

Adding, removing, resetting and the sliders are ordinary edits with Undo. Computing
masks changes neither the project nor its history.

Only the part of the video the clip shows is analysed (including what its transitions
show beyond the cut), starting about one second earlier so the model settles on the
person. Trimming or moving the clip computes the new part; parts computed before come
from the disk cache, also after reopening the project. Clips inside groups work too.

Background removal needs the disk cache (**Preferences > Performance**, a disk cache
limit above zero): masks are stored there like preview proxies and count toward its
limit. After the cache folder or limit changes, Cinetake looks the masks up again
and computes those the cache no longer holds.

## Preview and export

The editor and fullscreen preview show each clip with its mask. While a mask is still
being computed, or is missing, the clip is shown with its background and a note at the
bottom of the preview says so.

**Export** and **Export frame** use the computed masks. If a visible clip that removes
its background has no mask (still computing, cancelled or failed), the export stops
with a message naming the source file, and no output file is written. Command-line,
batch, automation and HTML5/SCORM exports have no masks yet, so they refuse projects
in which such a clip is visible.

## Speed and limits

The model runs on the processor through a pure Rust inference engine (tract). On a
current desktop processor it computes a few 720p pictures per second, so a minute of
camera video takes several minutes; analysing only the used part keeps typical camera
clips short. Larger sources are analysed at most at 1280 × 720 and the mask is scaled
to the picture.

The model is trained on people. Objects people hold are sometimes kept only partly,
and other subjects (pets, products) are not recognised as foreground. Side previews
(camera overview, quick layout, colour-effect and review previews) show such clips
without the mask. Still images are not supported.
