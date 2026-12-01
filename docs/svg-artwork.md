# SVG artwork

Choose **File → Import SVG artwork** or search for that command in the action
palette. Select an SVG file to insert a five-second artwork clip at the playhead.
The editor selects the new clip and opens Properties. Trim, move, crop and animate
its placement using the usual clip controls.

Under **SVG colors**, each shape's solid fill and stroke has a separate color
control. **Reset** restores that paint's imported color and keeps its opacity.
Import and color edits support Undo. The project contains the artwork, so it
still opens if the original SVG is moved or removed. Edits do not rewrite it.
Solid SVG uses format21, dash state uses29, and retained object/group opacity uses30.

This importer accepts a static subset: paths with straight, quadratic, cubic or
elliptical arc (`A`/`a`) segments, rectangles (including rounded corners), circles,
ellipses, lines, polylines and polygons. It supports groups, affine transforms,
solid fills and strokes, fill rules, fill/stroke opacity and supported inline presentation
styles. Use whole-pixel width and height or a viewBox. Root width/height also
accept lowercase `in`, `cm`, `mm`, `pt` and `pc`, with fixed96px/in under
[CSS absolute-unit ratios](https://www.w3.org/TR/css-values-4/#absolute-lengths).
Conversion is exact:2.54cm becomes96px, while1mm and merely near-integer results
refuse. Converted edges must remain whole pixels in1..8192, with the existing
raw component bound. There is no rounding, tolerance or monitor-DPI input.
Unitless/px parsing, missing-dimension viewBox fallback and aspect mapping retain
their prior behavior. Other geometry/stroke/nested/symbol/use lengths retain
their existing unitless/px-only profile. Percent/relative/Q/uppercase/separated
units remain outside this bounded root profile. Only normalized pixel sizes
persist; no new project format is needed. Actual import/paint/Reset/Undo/reopen
and canvas/frame checks pass; no encoded/native-picker claim is introduced.
Root `preserveAspectRatio`
supports all nine `xMin`/`xMid`/`xMax` and `YMin`/`YMid`/`YMax` alignments.
`meet` fits the entire viewBox inside the viewport; `slice` fills the viewport
and clips overflow at its raster edges. The default remains `xMidYMid meet`.
`none` stretches each axis independently and ignores an optional `meet` or
`slice` suffix. Without a viewBox, the aspect policy does not change geometry.
These mappings follow [SVG 2 viewport coordinates](https://www.w3.org/TR/SVG2/coords.html#PreserveAspectRatioAttribute).

Elliptical arcs are converted to bounded cubic Bézier segments on import, with
their authored endpoints, rotation and sweep preserved. Negative radii use
their absolute values, undersized radii enlarge to reach the endpoints, a zero
radius produces a straight line, and coincident endpoints omit the segment.
The imported paths retain their ordinary editable paints and affine transforms.

Local `defs` and `use` can reuse supported basic geometry and groups in the same
file. Each instance becomes ordinary embedded shapes with independently editable
paints. Definitions do not paint directly; an ordinary referenced shape still
paints in its original document position. Forward references and groups containing
further `use` instances are supported. Instance content inherits the `use` paints,
while its own presentation attributes and inline styles keep precedence. The
definition's original ancestors do not supply styles or transforms to an instance.
The instance transform applies `use`'s transform list, then its `x`/`y` translation,
then the referenced element's transform, as specified by
[SVG 2 local reuse and layout](https://www.w3.org/TR/SVG2/struct.html#UseElement).

References must be literal `href="#id"`, or namespace-qualified XLink `href`
with the `http://www.w3.org/1999/xlink` namespace. If both are present, they must
agree. URI escapes, external paths, missing or duplicate IDs and reference cycles
are refused, including in unused definitions. Targets are basic geometry, `g`,
or the explicit visible-overflow `symbol` subset below. Direct `svg` targets and
targets that are themselves `use` remain unsupported. Groups/definitions may
contain the admitted nested viewports below. Positions use unitless or `px`
lengths. Unused definitions validate under the same strict rules.

A `symbol` must declare `overflow="visible"`. Each instance needs positive width
and height on `use` or `symbol`, at most8192, with use overriding each dimension.
Unitless/px values, fractional sizes and the usual viewBox/preserveAspectRatio
policies are supported. Without a viewBox, symbol content keeps its native scale.
Each instance becomes separately editable embedded shapes; definitions do not
paint on their own. See [SVG2 symbols](https://www.w3.org/TR/SVG2/struct.html#SymbolElement).
Default/hidden overflow, per-symbol clipping, x/y/refX/refY, auto/percentage sizes,
inline overflow styles refuse rather than silently losing their semantics.
Width/height on ordinary geometry/group use targets still refuse.

Nested `svg` elements must explicitly declare `overflow="visible"`, positive
unitless/px width and height at most8192, and optional unitless/px x/y (default0).
Fractional dimensions are accepted. Existing viewBox/aspect rules apply after
x/y translation; without a viewBox children retain native scale. The element's
authored transform applies outside that mapping. With visible overflow, even
`slice` creates no nested clip; the outer artwork raster still bounds output.
Inherited paints and admitted object/group opacity retain their existing meanings.
Default/hidden overflow, implicit/auto/percentage sizes, inline geometry/overflow
styles and unresolvable transforms refuse. No extra project state is introduced.
See [SVG2 viewport transforms](https://www.w3.org/TR/SVG/coords.html) and
[overflow](https://www.w3.org/TR/SVG/render.html#OverflowAndClipProperties).

## Local linear gradients

Import supports local `url(#id)` fills/strokes referring to explicit root-level
`defs/linearGradient` definitions. Use `gradientUnits="userSpaceOnUse"`, explicit
unitless/px `x1/y1/x2/y2`, and absent/`pad`, `repeat` or `reflect` spread. Each painted fill, stroke and
expanded use instance receives independent stop data. Uniform paint and admitted
object/group opacity keep their existing behavior.

Linear definitions also accept a bounded `gradientTransform` affine list using
the same transform grammar and limits as geometry. Import bakes an equivalent
linear axis into the existing embedded paint: the scalar ramp follows the
inverse-transpose under shear or nonuniform scale, rather than merely mapping
both endpoints. Ordinary shape/viewBox transforms apply afterward. Absent or
exact identity transforms retain the original axis. Singular, nonfinite or
unrepresentable results refuse, with the existing shader-conditioning guards.
Only the baked axis persists, so no new project format is needed. This does not
add radial `gradientTransform`, objectBoundingBox or inherited resources. See the
[SVG2 linear gradient coordinate contract](https://www.w3.org/TR/SVG2/pservers.html#LinearGradients).

Exact discontinuous `repeat` seams retain the existing f32 raster phase: the
boundary pixel can sample either adjoining color. The transformed import matches
the independent literal old-axis raster; no exact zero-side pixel guarantee is added.

Each definition needs2..8 direct stops: explicit strictly increasing offsets
(fraction or adjacent literal percent), first0 and last1, and explicit opaque
named or #RGB/#RRGGBB stop colors. `stop-opacity` is absent or numeric0..1. Definition
style, unsupported stop declarations, functional/alpha colors, currentColor and gradient href,
objectBoundingBox and unsupported radial forms refuse. Definitions are
validated even when unused. Existing geometry/use inline fill/stroke styles stay.

Properties exposes opaque RGB and Reset independently for each stop. One gesture
is one Undo; Reset removes only that override. Positions/geometry/uniform opacity
and each authored stop opacity are retained. Hidden/closed/stale Properties popups retire their captured owner;
they cannot write back an old complete clip or finish another control's live edit.
There is no gradient-geometry or stop-alpha editor in this profile.

Embedded linear Pad gradient state uses project format36 only when present; non-Pad
linear spread requires format37. Pad omits its default spread field, preserving earlier
artwork bytes and used-only versions. At most1024 independent gradients and8 stops
per gradient are admitted. Finite bounded axes and conservative gradient-only
f32 transform conditioning refuse numerically unstable shaders before rendering;
old solid geometry admission stays unchanged. This adds no Lottie gradients.

Focused model/parser/raster and actual import/RGB/Reset/Undo/Redo/save/reopen/
canvas/frame checks pass on Windows. Normal generated-project CLI H264 controls
pass10 whole and3 trimmed2x frames with exact packet clocks, no-clobber and four
fixed pad/interpolation probes per frame under the existing RGB4 bound. This is
not raw SVG CLI import, every-pixel/encoded-alpha or native-picker acceptance.

### Concentric radial gradients

Local root-level `defs/radialGradient` supports explicit
`gradientUnits="userSpaceOnUse"`, finite unitless/px `cx`, `cy` and positive `r`.
The concentric form omits `fx`/`fy` or uses matching coordinates;
omit `fr` or use zero. The same Pad/Repeat/Reflect and opaque-RGB2..8-stop rules above
apply. Each fill, stroke and local-use instance keeps independently editable
stops. RGB and Reset retain the circle, mode, offsets, affine placement and paint
opacity. Save/reopen works with the original file removed; sources are unchanged.

Actual radial use requires project format39. Legacy linear rows retain their
exact prior serialization and used-only format36/37 behavior. Gradient decoding
retains bounded streaming lists; ill-conditioned effective circles/transforms
refuse before drawing. No solid-color fallback is substituted. This profile does
not add objectBoundingBox, percentage geometry or nonzero focal
radius, gradient transforms, inheritance, external resources or Lottie gradients.
See the [SVG radial paint definition](https://www.w3.org/TR/SVG2/pservers.html#RadialGradients).

Focused model/parser/raster and actual import/stop-RGB/Reset/Undo/Redo/embedded
reopen/canvas/frame checks pass on Windows. There is no new encoded-video,
native-picker, broad precision/performance or other-platform acceptance.

### Bounded off-center radial focus

The same explicit user-space circle may use finite unitless/px `fx` and `fy`.
Each omitted coordinate independently defaults to its corresponding `cx` or `cy`.
A nonconcentric focus must stay within 0.75 times the circle radius, inclusive.
Farther, edge or outside points refuse; the importer never moves them inward.
This is a conservative source subset of the SVG radial model, not full SVG
conformance. `fr` still must be absent or zero; the earlier unit, stop, spread,
resource, inheritance and transform exclusions remain.

The actual normalized f32 focus and effective transform are checked before drawing.
A parsed nonzero offset with normalized f32 length at most 1/4096, including a
nonzero offset that rounds to zero, refuses rather than silently becoming centered
inside the rasterizer. Genuine concentric input keeps its earlier representation
and format39. The focal subset retains the existing color, gamma, interpolation and linear-gradient
rendering policies; authored stop opacity is described below.

Only imported off-center focal state requires project format40. A saved embedded
`focal` field also needs format40 when explicitly equal to the center; the parser omits
that field for concentric SVG input. Older declared versions refuse focal state
rather than dropping it. Each fill, stroke and use instance retains independent
RGB stops and Reset/Undo behavior. Those controls preserve the focal point and
circle; no focal/geometry editor is added. Embedded save/reopen retains the paint
without the original source. No new encoded, native-picker, broad precision or
platform acceptance follows from this bounded expansion.

Convert text to outlines before import.
Unsupported radial forms, filters, masks, SVG animation and external references are outside
the subset. Files containing unsupported elements or styling are refused with a
reason. There is no loading of external artwork, fonts, styles or scripts.

Input is UTF-8, at most 2 MiB, 512 painted shapes and 10,000 path commands, both
before and after arc expansion. Path components and corrected arc radii are
bounded to 1,000,000 artwork units. Numerically unresolvable arcs are refused.
Source geometry and expanded instances each have a 10,000-command budget.
Local references also have at most 32 expanded nesting levels, 16,384 element
visits and 16 MiB of cumulatively processed attribute values. These work limits
apply even to empty groups or shapes without paint. The XML limits remain 4,096
elements, 32 nesting levels and 48 attributes per element.
Viewport edges are at most 8192 pixels. The preview and export renderer redraws
paths at the requested display scale within its texture and raster limits.

## Static dashed SVG strokes

SVG import supports inherited or inline `stroke-dasharray` and
`stroke-dashoffset` in unitless/px user coordinates. Odd lists repeat once;
signed offsets are reduced modulo the resulting period. Dash distances follow
the source path before shape/viewBox/raster scaling and restart per subpath.
Existing stroke color overrides and Reset preserve the pattern.

Use at most 32 authored entries (at most 64 after repetition), each finite and
nonnegative. Total period and absolute authored offset are at most 1,000,000.
All-zero lists, percentages, other units, pathLength, CSS variables and animated
dash state refuse. Zero-length on-dashes with square caps also refuse: the
rasterizer cannot retain their source tangent. Round dots and zero gaps remain
supported. A conservative 65,536 total dash-work budget also refuses tiny
or excessively repeated patterns before rasterization. These limits deliberately
cover less than the complete SVG dash grammar.

Dash state uses project format 29 only when present, including embedded Lottie
shapes. Lottie file import itself still refuses authored dash objects. Solid
default fields remain omitted, preserving earlier SVG21/Lottie22/24/27 state.

Primary contract: [SVG2 dashing](https://www.w3.org/TR/SVG2/painting.html#StrokeDashing).

Focused model/parser/raster and actual import/paint/Reset, Undo/Redo, embedded
reopen and shared frame pixels pass on Windows. Native picker, encoded dashes
and wider platform acceptance remain separate.

## Static object and group opacity

Static numeric and qualified literal-percentage SVG object opacity is supported for individual geometry and disjoint groups/root/local use instances. Each element first composites its fill+stroke, or all group children, then applies opacity once. Opacity is not inherited; explicit `inherit` uses the immediate parent own value. Inline declarations override presentation attributes. Finite bounded numeric or percentage values normalize to0..1 under SVG/CSS rules; the prior fill/stroke-opacity contract remains unchanged.

A literal percentage uses a complete signed decimal/exponent token immediately
followed by `%`, for example `50%` or `2.5e1%`. The pre-conversion component keeps
the existing absolute1,000,000 bound, must be finite and is divided by100 before
the existing clamp and positive-zero normalization. Gaps, missing digits,
trailing decimal dot, additional units/percent signs, calc/vars and nonfinite
values refuse. This is a bounded static subset of
[CSS opacity](https://www.w3.org/TR/css-color-4/#transparency) and its
[numeric token rule](https://www.w3.org/TR/css-syntax-3/#consume-numeric-token).
Equivalent numeric/percentage inputs produce the same embedded fields/format30;
no percentage string or additional source resource is persisted. Focused parser,
raster and actual import/paint/Reset/Undo/reopen/canvas/frame checks pass. This
adds no encoded-percentage, native-picker or broad CSS-conformance claim.

Nested nonopaque scopes refuse, including zero ancestors and empty/unused nested structures. Local references retain strict definition/instance validation. This does not add masks, filters, nested viewports or animated opacity. Paint colors remain independently editable and Reset retains authored object opacity. Embedded SVG with actual opacity ranges uses project format30 (also with dash29); omitted ranges preserve prior used-only versions. Shared rasterization adds at most one reused bounded SVG scratch; Lottie rendering is unchanged. Focused model/parser/raster and actual import/paint/Reset, Undo/Redo, embedded reopen and canvas/frame pixel checks pass. Native picker, encoded alpha, nested nonopaque groups and broader platform/performance acceptance remain separate.

Generated private-packaged normal CLI controls now pass20 frames each
for dash29 and once-composited SVG opacity30 over black, exact2s/10fps packet
clocks, a fixed4-byte RGB bound and no-clobber/input preservation. These are
CRF0 YUV420 RGB/compositing controls, not encoded alpha-channel or broad codec
coverage. The app/raster overlap and paint/history checks remain separate.

### Repeating and reflected linear gradients

The authored `repeat` mode cycles the color ramp along the same axis; `reflect`
mirrors alternate periods on both sides of that axis. RGB edits and Reset keep
the authored mode, baked axis and stop offsets. There is no spread-mode editor or
Lottie/alpha extension; radial gradient transforms remain refused. The bounded shader basis
and numeric refusals stay. See the [SVG2 spreadMethod contract](https://www.w3.org/TR/SVG2/pservers.html#LinearGradientElementSpreadMethodAttribute).

Focused import, actual Properties RGB/Reset/Undo/reopen and fixed positive/negative
period canvas/frame controls pass for both modes. The earlier CLI H264 probes
above cover Pad/format36; no new encoded Repeat/Reflect or broad extreme-period
precision/platform acceptance is claimed by this slice.

### Authored gradient-stop opacity

Linear and radial stops accept a numeric `stop-opacity` from0 to1. Missing or
numeric1 imports as the old opaque state; values outside that range, nonfinite
numbers, percentages and alpha-bearing color syntaxes refuse. Inline stop
style is limited to the two properties below.
The admitted named/#RGB/#RRGGBB color stays opaque RGB. The stop's opacity is a
separate authored value retained by color edits and Reset; there is no stop-alpha
editor. Source SVG files remain unchanged.

The renderer interpolates the supplied sRGB component numbers and alpha separately,
then premultiplies and composites, following [SVG2 gradient-stop semantics](https://www.w3.org/TR/SVG2/pservers.html#StopOpacityProperty).
Stop alpha goes to the existing rasterizer as f32, without u8 alpha quantization;
existing paint and object/group opacity remain separate and apply once. This is
the existing component interpolation policy, without a new gamma conversion.

An embedded stop `opacity` field requires format41, including explicit1 in a
hand-authored project. Old omitted fields keep their earlier bytes and used-only
versions; declared older formats refuse the new state instead of losing it.
Bounded parser/model/raster and actual import/RGB/Reset/Undo/Redo/embedded reopen/
canvas/frame checks pass. No encoded-alpha precision, native picker or broader
SVG/platform acceptance is added.

### Inline stop declarations

Stops may express `stop-color` and `stop-opacity` in an inline `style` declaration
list, with those same attribute grammars. Attributes validate first; inline
values then apply left to right, so the last recognized declaration wins and
overrides a valid presentation attribute. See [SVG2 presentation attributes](https://www.w3.org/TR/SVG2/styling.html#PresentationAttributes).
The strict importer validates every supplied value, including overridden ones;
it does not recover from invalid CSS. Up to16 nonempty declarations are admitted
per stop. Whitespace, empty separators and trailing semicolons are accepted.

Only exact lowercase `stop-color` and `stop-opacity` names are supported. A color
must be explicit in an attribute or declaration; opacity defaults1. Unsupported
properties, offsets in style, comments/escapes/variables/!important, inherited
values, style sheets/classes, definition styles, functional/alpha colors and
percentage opacity remain outside this profile. Unused definitions validate too.
The project stores only the resolved existing RGB/opacity fields, without a new
schema or retained stylesheet. RGB/Reset/Undo and embedded reopen stay the same.

## Local rectangular clipping

A root-level `defs/clipPath` can contain exactly one direct ordinary `rect`.
Give the clipPath a unique ID and omit `clipPathUnits` or use `userSpaceOnUse`.
The rectangle has optional x/y (default0), explicit positive width/height and
unitless/px lengths. The clipPath itself may have a bounded transform list whose
combined matrix is exactly axis-preserving: diagonal with nonzero scales, or
antidiagonal with both cross-axis coefficients nonzero and both diagonal entries
exactly zero. Translation, nonuniform scale, reflection and exact quarter-turn
matrices bake all four corners into the existing local rectangle. Corners are
ordered to retain positive width/height; identity keeps old rectangle bytes.
Other rotation/shear matrices, rounded corners,
paints/styles, extra children, objectBoundingBox and
percentage coordinates remain unsupported. Original and resulting rectangles
must both pass the existing finite/f32 endpoint bounds, without tolerance or
clamping. Every definition validates even if unused; clip definitions never paint
or become use targets. This adds no schema beyond existing used-only format42.

Painted basic geometry can use an exact local `clip-path="url(#id)"` reference
or explicit `none`. A clipped basic leaf can also be expanded through local use.
The clip is not inherited; group/svg/use/symbol clipping and inline clip styles
remain outside this first profile. The rectangle lives in the referencing leaf's
local coordinates and follows its existing accumulated transform/viewBox/use
placement, as in the [SVG clipPath coordinate contract](https://www.w3.org/TR/css-masking-1/#the-clippath-element).
It clips both fill and stroke before existing object/group opacity compositing.

The project embeds sorted unique shape-indexed rectangle records, at most one
per painted leaf and512 total. Nonempty clip state needs format42; older declared
formats refuse it, while empty/omitted state preserves prior bytes/used versions.
Local/end coordinates retain existing component bounds and must remain finite,
positive and noncollapsed in f32 with a supported effective transform. There is
no widening or clamp. An outside rectangle can produce transparent content.
The shared renderer reuses at most one bounded mask; no per-shape image cache is
retained. RGB/Reset/Undo and embedded reopen preserve clip geometry; there is no
clip editor or exact clipping-edge/encoded-alpha/platform guarantee.

The single clip rectangle also accepts its own bounded transform list. The
effective matrix is clipPath-transform times rectangle-transform. Only
an exactly diagonal or antidiagonal final matrix with nonzero active axes is
admitted; no tolerance, widening or intermediate clipping is used. Explicit
forms such as `matrix(0 1 -1 0 40 8)` can represent a quarter-turn. Trigonometric
`rotate(90)`/`rotate(270)` syntax can retain nonzero floating cosine residues;
a final matrix with such residues is refused. There is no global angle
normalization or approximate-zero rule.
Exactly cancelling matrix shears can still produce an admitted final matrix.
Original and resulting rectangle bounds, identity bytes and all other
clip-resource restrictions remain. No schema or renderer change is added.
