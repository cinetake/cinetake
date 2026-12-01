# Lottie animation

## Current sibling animation profile

A shape layer can contain up to two independent direct animated sibling groups.
Each range can animate transform, opacity or both on the authored source clock.
The renderer preserves their shape order and clips use the same sampled artwork
for preview and frame output. Two independent ranges use project format 45.
Nested or overlapping animated ranges and a third direct animated range are
refused. Earlier profiles below describe the original single-range limits.

Choose **File → Import Lottie animation** or search for that command in the
action palette. Select Lottie JSON or a supported single-animation `.lottie`
package as described below. The editor inserts an animation
clip at the playhead with its authored duration and selects it in Properties.
Under **Lottie colors**, edit a solid fill or stroke independently or use
**Reset** to restore that paint. Import and paint changes support Undo. The
project embeds the validated artwork and can reopen without the source JSON.
Basic Lottie clips use project format 22. Authored layer opacity below100%,
or an opacity keyframe track, requires format24. Authored solid RGB paint
animation requires format27; static nonopaque shape groups require format28.
Static stroke-dash state uses the existing format29. Animated fill/stroke
opacity uses format32; static paint opacity keeps its prior state.
Authored direct-group position/scale/rotation uses format33 as qualified below.
Animated direct-group opacity alone uses format34; combining it with motion
on the same group uses format35. Static-opacity combinations retain format33.
Existing projects keep their earlier format unless they use the new state.

The animation plays once. Trim and speed changes use the normal clip source
clock. The preview and export sample the same authored source-frame grid; an
output frame between two source frames keeps the earlier sample. The Lottie
in point is inclusive and the out point is exclusive. Transitions extending
beyond the source hold the first or last frame. Use ordinary clip placement and
crop to compose the animation on the timeline.

The supported subset of [Lottie 1.0](https://lottie.github.io/lottie-spec/1.0/)
and Bodymovin 5.x is self-contained 2D shape layers with static paths, rectangles,
ellipses and the qualified unrounded polygon/star profile below. Each styled
scope has one geometry and solid paints. Descendant transforms remain static;
one direct opaque group may animate as qualified below. Layer position, scale,
rotation and opacity can use hold, linear and
bounded cubic temporal easing. Layer opacity (`ks.o`) is a percentage from 0 to
100, defaulting to 100, following the
[Lottie layer opacity contract](https://lottie-animation-community.github.io/docs/specs/layers/common/#opacity).
It applies once to all rendered shapes of that layer, preserving their internal
overlap before blending over earlier layers. It uses the same authored frame
grid as other animated properties. Spatial motion curves, path morphing and nested nonopaque groups remain outside
this subset. Direct-group opacity animation and static shape-group opacity use
the qualified profiles below. Use
the fill or stroke opacity for individual translucent paints. Static SVG has
a separate import command.

The importer refuses unsupported content with a reason. Image and font assets,
text, external references, scripts, effects, gradients, masks, 3D, parented
layers, precompositions and other package profiles are outside this subset.
Input is bounded to 2 MiB, 120 seconds, 32 layers, 256 shapes, 10,000 path commands
and 4,096 keyframes. It accepts rates from 1 to 120 frames per second with at most
six decimal places. Viewport edges are at most 8192 pixels, with the same raster
limits as [SVG artwork](svg-artwork.md).

## Single-vector dotLottie2 packages

The same import route admits a narrow [dotLottie2](https://www.dotlottie.io/spec/2.0/)
profile: `manifest.json` with version `"2"`, one `animations:[{id}]`, its
`a/{id}.json`, and optionally an empty `a/` entry. IDs use1..64 ASCII letters,
digits, underscores or hyphens. Optional `initial.animation` must name that only
animation. A bounded generator string is checked but not retained. The official
property table/example defines `initial`; no published-schema conformance is
claimed. Ordinary JSON import keeps its previous behavior and2MiB limit.

Archive input is at most8MiB, manifest16KiB, animation2MiB and inventory3 entries.
Only consistent, contiguous single-disk ZIP32 records are admitted. Files use
Deflate, the optional empty directory Stored. Inventory bounds are checked before
the ZIP reader is constructed; full reads check CRC, actual output/EOF and exact
raw-DEFLATE stream end/consumed bytes. One extra bounded inflate discards output;
no files are extracted or spooled. The existing vector parser remains the final
animation gate before atomic insertion and one Undo. Embedded save needs no source.

Multiple animations, assets/fonts/themes/state machines/backgrounds, unsafe or
duplicate names, extra files/unknown metadata, descriptors/comments/extras, ZIP64,
encryption and links/nonregular entries are outside this profile. Any animation
root `meta` (even empty/null) or duplicate root keys also refuses. Additional
licensing metadata is preserved in the original file and causes an explicit
unsupported-profile refusal; it is never stripped to make an archive import.
This normalized geometry-only import gives no general rights/provenance guarantee
and does not adopt playback settings. These restrictions are not a claim that
other licensed or otherwise valid dotLottie files are invalid.

## Animated direct group transforms

One direct shape group per layer may animate position, scale and rotation with
existing hold, linear or bounded common-cubic source-frame keys. Its anchor is
static. Its own opacity may be static or use the combined profile below. Static
descendants, independent outside siblings, paints, dashes and permitted child
opacity retain their meanings. Sampling
applies layer × group × shape-local matrices. Color Override/Reset preserves keys.
Only used transform-group state requires format33, including composition Groups;
empty/default state is omitted. Shared4096-key and existing geometry budgets stay.

Nested/below-static/multiple animated groups, any extra root-shapes transform
including identity, unrelated animated-opacity siblings, skew and spatial motion
curves refuse.
At each authored sample, new group/local combinations must satisfy the existing
SVG coefficient/point/stroke bounds before the unchanged layer outer transform.
An unavailable sample replaces the editor picture with a localized inert error;
frame/video export refuses before writing that frame and retains normal staging
cleanup. Valid/rewound/hidden/retired scene builds clear only current sample error.

Focused model/parser/raster and actual import/paint/Reset/history/embedded reopen,
trim2x canvas/frame and held-drag release checks pass. A generated nested export
submits two valid frames before a late refusal, preserving source and destination
bytes without staging publication. Other isolated previews use the same refusal
signal; individual failure/gesture matrices remain stabilization work. This is
not positive encoded-motion, native-fullscreen/picker or broad-format acceptance.

## Animated solid paints

Fill and stroke RGB colors (`fl.c` and `st.c`) can now use the same hold,
linear and bounded common cubic temporal easing as other admitted properties.
RGB values remain finite0..1 floats until the shared authored source-frame sample
is converted to byte color. Static paint opacity and layer opacity retain their
existing independent meanings. A fourth color component is accepted only when1;
this intentionally narrower policy avoids the differing alpha treatment noted
in the [Lottie Color definition](https://lottie.github.io/lottie-spec/1.0/specs/values/#color).

The color picker sets an override for that whole fill/stroke across the clip.
Reset removes only the override and restores the authored animation. It does
not edit or flatten the color keys. Paint tracks use existing layer/shape/fill-
stroke slots, validate actual slot presence and uniqueness, and share the global
4096key budget with transforms and opacity. Animated solid paint state alone
uses project format27; plain Lottie22 and layer-opacity24 bytes stay unchanged.
Per-paint opacity is supported as described below. Gradients, per-axis differing
easing, spatial curves, morphing, unsupported group-opacity nesting and external
resources remain outside the subset.

Primary contracts consulted: [properties/color keyframes](https://lottie.github.io/lottie-spec/1.0/specs/properties/#color),
[RGB values](https://lottie.github.io/lottie-spec/1.0/specs/values/#color) and
[solid fill/stroke styles](https://lottie.github.io/lottie-spec/1.0/specs/shapes/#style).

Model, parser, raster, shared preview/frame export, real paint override/Reset,
Undo/Redo and embedded save/reopen pass focused Windows checks. Native pickers,
wider format/platform coverage remain separate. A generated normal CLI H264
CRF0 YUV420 control passes20 whole and6 trimmed2x decoded fill-color frames,
literal clocks and no-clobber with a fixed4-byte RGB bound (observed maximum3).
This is not lossless RGB. The earlier High-profile trim control exceeded that
same bound (first error7) and remains recorded; no High-profile pixel claim.
Encoded stroke/alpha and packaged GUI remain separate from raster/app checks.

## Animated fill and stroke opacity

Solid `fl.o` and `st.o` accept the existing hold, linear and bounded common-cubic
scalar tracks, with finite percentages0..100 (100 opaque). They share the global
4096-key budget with transforms, RGB and layer opacity. Static paint opacity keeps
its old normalization and bytes. Only used animated per-paint state requires
format32, including inside Groups; declaring an older project version refuses it.

The normalized animated paint has a unit static opacity and one unique existing
fill/stroke slot track. Sampling replaces that unit factor at the normal authored
source frame. Authored or override RGBA alpha multiplies it, followed by normal
group/layer/clip composition once. Color Override/Reset changes its RGBA override
without deleting RGB or opacity keys. Missing/duplicate slots, nonunit bases and
invalid/out-of-range/over-budget tracks refuse. Fourth RGB alpha still must be1.
The one-geometry-per-styled-scope limit remains; shared multipath paints, gradients,
masks, animated geometry, unsupported group-opacity nesting and external resources
remain unsupported.

Model, parser/raster, actual import/color popup/Reset/Undo/Redo/embedded reopen,
canvas/frame export and trimmed2x clocks pass focused Windows checks. This adds
no encoded-alpha, native-picker, broad-format or other-platform claim. See the
official [style opacity](https://lottie.github.io/lottie-spec/latest/specs/shapes/#style)
and [scalar property](https://lottie.github.io/lottie-spec/latest/specs/properties/#scalar)
contracts; existing narrower easing/refusal rules still apply.

## Static unrounded polygons and stars

`sr` accepts explicit `sy=1` stars or `sy=2` polygons and explicit `d=1`/`d=3`.
The point count must be a JSON integer3..128, directly in static `pt.k` or as its
one-element array. Decimal/exponent forms such as4.0/4e0 and fractional or
animated counts refuse. Position, rotation and outer radius are supplied static
properties; stars also need a static inner radius. Roundness is omitted or static
zero. Radii are nonnegative and vertices retain existing million-unit bounds;
completely zero-radius geometry refuses. Present unused polygon inner fields
are still checked. Other finite scalars use the existing f64 contract.

This qualified Bodymovin profile starts at the top before rotation, rotates
positive angles clockwise in Y-down coordinates, and reverses traversal for d3
without moving the first point. Stars alternate outer/inner vertices using the
inner radius on both axes. Closed straight paths retain editable paints and
ordinary layer/group transforms, source-frame sampling, trim and speed. Plain
state stays format22; existing opacity/RGB/dash state keeps its used-only version.

The profile follows the clockwise field meaning and
[Bodymovin geometry](https://github.com/airbnb/lottie-web/blob/master/player/js/utils/shapes/ShapeProperty.js).
The [1.0](https://lottie.github.io/lottie-spec/1.0/specs/shapes/#polystar) and
[latest](https://lottie.github.io/lottie-spec/latest/specs/shapes/#polystar) published
pseudocode differ in signs/inner-Y; equivalence to every variant is not claimed.
Rounded or animated geometry remains outside this profile.

## Static stroke dashes

Solid strokes can contain a static `d` array:1..32 dash/gap entries alternating
`n="d"` and `n="g"`, beginning with a dash, plus at most one final `n="o"` offset.
Every entry has a supported static scalar `v` property. Absent `d` retains a solid
stroke; empty, offset-only, reordered, unknown and animated entries refuse.

Lengths stay in local path units before transforms. The shared SVG dash contract
keeps signed offsets modulo the period, odd-list repetition, finite nonnegative
lengths and a positive period, all bounded to one million units. The normalized
list has at most64 entries and shares the existing65536 conservative dash-work
budget. Square-cap zero-on patterns and excessive work refuse. Paint override
and Reset preserve the authored dash state, RGB keys, opacity and frame clocks.
Used-only29 needs no new field/version; older solid payloads stay unchanged.
See [Lottie stroke dashes](https://lottie.github.io/lottie-spec/latest/specs/shapes/#stroke-dashes).

## Animated direct-group opacity

One direct group per layer can animate its own `tr.o` with existing hold, linear
or bounded common-cubic source-frame keys. Values remain finite0..100 and share
the4096-key budget. The normalized group's base is100 with one optional authored
track; sampling replaces that factor once after its child range composites,
then normal layer alpha applies. Color Override/Reset leaves the opacity keys.
Static sibling groups, static descendant transforms and permitted paint RGB/
opacity tracks retain their existing behavior. No additional raster slots or
per-group allocation policy is introduced.

This profile requires a real disjoint nonempty range and admits at most one
animated group-opacity track per layer. Nested/below-static/multiple animated
opacity groups and nonopaque descendants refuse. A simultaneous motion range
must describe this exact same group as qualified below. Other layers retain
independent profiles. Without the combined profile, the group's own transform
stays static; layer animation remains. Animated group opacity alone uses34, including
composition Groups, and older declared formats refuse it. Omitted None and
previous static data retain byte-compatible fields and used-only versions.

Five focused new cases plus retained model/parser/raster/engine/app checks pass:
source-frame overlap/trim2x, independent alpha, real import/paint/Reset/Undo/Redo
and embedded reopen. Exact former held50->50 and100->100 inputs are now positive;
negative assertions retain explicit outside-domain values. This is an authorized
profile expansion, not an old product-defect proof. Native picker, encoded group
animation/overlap and broader platform acceptance remain separate. Primary rule:
[group rendering](https://lottie.github.io/lottie-spec/latest/specs/shapes/#shape-rendering-model).

## Combined group motion and opacity

A single direct animated group may also carry its own static or animated `tr.o`.
Animated opacity and motion must cover exactly the same nonempty shape range;
there are no disjoint animated-sibling or nested-nonopaque additions. Existing
static descendants and independent static groups keep their prior semantics.
When this group's own opacity is nonopaque or animated, nested nonopaque scopes
remain unsupported. Root-shapes transform/skew/spatial-motion restrictions stay.

Sampling still composes layer × group × shape-local matrices, then composites
children before group opacity and normal layer alpha. Existing source-frame,
paint, easing,4096-key and geometry bounds are unchanged. No persistence fields,
rasters or allocation policy are added. Only the same-group animated-opacity/
motion combination uses format35; static-opacity motion stays33 and separate
motion/opacity layers stay34. Lower declared formats refuse new used35 state.

A sampled-zero group follows the raster's existing transparent skip; invalid
matrix samples in that invisible range do not hide outside siblings or cause
a stale error. Positive-opacity invalid samples retain normal explicit refusal.
Model/parser/raster and actual import/paint/Reset/Undo/Redo/embedded reopen,
trim2x/canvas/frame and valid/invalid/zero/valid recovery checks pass. Exact newly
admitted former inputs remain positive controls; refusal assertions retain inputs
outside this profile. No encoded-combination, native-picker or broad Lottie/
platform acceptance is claimed. See the existing group-rendering contract above.

## Static shape-group opacity

An explicit Lottie shape group's static `tr.o` percentage now applies once to
the composited child range, before the existing layer opacity. Opaque groups
still flatten without new data. Zero is valid; source validation still examines
hidden zero-opacity content. Opaque subgroups may exist inside one nonopaque
group. Animated group opacity uses the qualified profile above. Nested nonopaque
groups refuse rather than being multiplied into individual paint alpha.

The normalized layer records ordered, nonempty, disjoint shape ranges and finite
percentages0..100. Unknown/outside/crossing/nested/overlapping ranges refuse before
rendering. Optional empty state is omitted, preserving previous22/24/27 payloads.
Nonempty static group state uses project format28, including groups that coexist with
authored RGB tracks. Paint overrides/Reset, alpha, source-frame sampling, trim
and speed retain their established meanings.

At most one additional reused group raster joins the existing layer scratch;
there are at most two extra bounded full-size rasters per rasterization call,
not one allocation per group. This is a source allocation bound, not RSS or
native/GPU latency acceptance. All existing pixel/shape/path/key/depth/input
limits remain. Group transforms and back-to-front shape/paint order are retained.

Primary rule: [Lottie1.0 shape rendering](https://lottie.github.io/lottie-spec/1.0/specs/shapes/#shape-rendering-model)
requires group opacity after child compositing. This is tested with overlapping
opaque children, where per-child alpha would leave a different visible color.
The former flat50 unsupported-feature input is archived and now has an explicit
positive parser/pixel/version28 case. Its old negative slot becomes nested
nonopaque content; invalid-layer/key and still-unsupported group assertions remain.
This is an authorized contract expansion, not an original product defect proof.

Focused model/parser/raster, retained engine clocks and actual import/paint/Reset,
Undo/Redo, embedded reopen and canvas/frame pixels pass. Native picker, encoded
multi-child group overlap and broader device/platform acceptance remain separate.

A generated private-packaged normal CLI control now passes20 source-clock
frames for RGB animation plus one-shape group28 opacity over black, exact2s/
10fps packet clocks, a fixed4-byte RGB bound and no-clobber/input preservation.
This CRF0 YUV420 control does not prove encoded multi-child overlap, alpha-channel
video or broad codec support; those remain separate from app/raster witnesses.
