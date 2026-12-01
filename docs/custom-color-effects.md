# Custom color effects on Windows

Select an unlocked video or image clip and pause on a visible frame. Open
**Custom color effect** in Properties and import a `.ctfx` file. The review
shows the package's author and license declaration. Adjust the parameters,
choose **Preview effect**, then **Apply**. Changes in the review stay temporary
until Apply. Undo restores the previous slot. Disable keeps the settings,
and Remove clears the slot. The project stores the package and values inline.
Track mattes continue to clip the reviewed picture in Preview and export.

A `.ctfx` file is UTF-8 JSON. This example fades from the original color to its
inverse as Strength increases.

```json
{
  "version": 1,
  "profile": "clip-color-v1",
  "name": "Invert mix",
  "author": "Example",
  "license": "CC0-1.0",
  "expression": "mix(rgb, vec3f(1.0) - rgb, vec3f(p.x))",
  "parameters": [
    {"id": "strength", "label": "Strength", "min": 0, "default": 1, "max": 1}
  ],
  "required_capabilities": ["clip-color"]
}
```

The profile evaluates a single WGSL RGB expression. The renderer supplies
`rgb` after chroma key, color adjustment and LUT, `uv` across the visible quad,
and `progress` from 0 to 1 over the clip's presentation interval. Transition
handles use the nearest endpoint. `p.x` through `p.w` correspond to declared
scalar parameters in order, with zero in spare slots. RGB is gamma-encoded.
The host clamps the result to 0–1, retains alpha, then applies the ordinary
shape and compositing stages. Preview and export share this path. Preview may
sample a different source representation or resolution.

The `clip-color-v1` profile accepts up to 16 KiB of package JSON, 2,048 ASCII
expression bytes, four parameters in −2–2 and an allowlisted finite arithmetic
expression. Its capabilities are `clip-color`, `visible-uv` and `clip-progress`.
It continues to refuse cursor identifiers. The host owns textures, alpha and
all resources; neighbouring pixels, scene textures and extra bindings are not
available to either profile.

For an effect that uses an existing recorded cursor sidecar, opt into
`clip-color-cursor-v1` and declare `recorded-cursor`. The following example
displays position as red/green and availability as blue.

```json
{
  "version": 1,
  "profile": "clip-color-cursor-v1",
  "name": "Recorded cursor signal",
  "author": "Example",
  "license": "CC0-1.0",
  "expression": "vec3f(cursor, cursor_available)",
  "parameters": [],
  "required_capabilities": ["recorded-cursor"]
}
```

This profile retains the expression and resource bounds above, adding only
`cursor: vec2f` and `cursor_available: f32`. Position is normalized to the
sidecar's original recorded width and height. `(0, 0)` is the top-left corner,
x increases rightward and y downward. This **source recording space** is
independent of `uv` across the visible quad. Crop, source/display rotation, clip transforms,
masks and group placement do not rebase it. The review shows the sampled
coordinates and the availability flag after Preview effect.

The input uses the same edited and smoothed recorded track and source clock
as the existing cursor overlays, including clip trim, speed and nested group
clocks. The track holds its first sample before that sample's time and its
last sample afterward; it does not expire automatically. Hiding the pointer
artwork does not disable this recorded signal. Recorded invisibility does.

`cursor_available` is exactly 1 for an available finite position in 0–1;
otherwise it is 0 and `cursor` is `(0, 0)`. Thus a valid top-left position is
distinct from unavailable data. Missing, unreadable or empty tracks, zero
recording dimensions and invalid/out-of-range positions are unavailable.
Existing sidecar loading and its tolerant parsing policy are unchanged.
The input comes from the existing screen-stream sidecar.
Images use their existing constant source clock.

Projects keep the inline package and existing used-only schema 23. Older
readers reject the new profile explicitly; existing `clip-color-v1` packages
keep their original behavior.

GPU preparation errors appear on the preview with the base picture available.
An export that encounters a failed enabled effect refuses publication. Disable
or remove that effect to export the base picture. The bounded pipeline cache
belongs to its renderer. GPU compilation may block inside a driver call.
Use packages whose authors and license declarations you trust.
