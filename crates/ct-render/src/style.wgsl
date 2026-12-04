
// Styled layers, appended to shader.wgsl (whose layer uniforms, texture and sampler
// they use): chroma key and alpha mask change the coverage; color adjustment and LUT
// change the colors; mask and rounded
// corners cut the shape; the border is drawn along the inside of what remains; a
// spotlight darkens the picture outside an ellipse. Shapes are signed distances in the
// layer's own pixels (negative inside).

struct StyleUniforms {
    // straight color of the content (solid layers; white for images)
    tint: vec4<f32>,
    // x: opacity, y: corner radius, z: border width (pixels), w: spotlight dim
    params: vec4<f32>,
    // layer width and height in pixels, LUT size, LUT strength (0 = no LUT)
    size: vec4<f32>,
    // rectangle (unit square) whose edge gets the corners and the border
    shape: vec4<f32>,
    border_color: vec4<f32>,
    // mask rectangle (unit square)
    mask_rect: vec4<f32>,
    // x: mask on, y: ellipse, z: invert, w: corner radius (pixels)
    mask: vec4<f32>,
    // soft edge widths (pixels), x: mask, y: spotlight; zw: custom recorded cursor xy
    soft_edges: vec4<f32>,
    // key color (rgb), w: chroma key on
    key_color: vec4<f32>,
    // tolerance, softness, despill; w: alpha mask on
    key: vec4<f32>,
    // brightness, contrast, saturation, temperature
    color: vec4<f32>,
    // x: gamma, y: color adjustment on, z: custom progress, w: custom cursor availability
    color2: vec4<f32>,
    // LUT input domain: minimum and 1 / (maximum - minimum); w: the alpha mask's low
    // value and 1 / (high - low)
    lut_min: vec4<f32>,
    lut_scale: vec4<f32>,
    // rectangle (unit square) of the spotlight's lit ellipse
    spotlight: vec4<f32>,
    // Custom expression parameters; the ordinary shader does not read them.
    custom_parameters: vec4<f32>,
};

@group(1) @binding(0) var<uniform> style: StyleUniforms;
@group(2) @binding(0) var lut_texture: texture_3d<f32>;
@group(2) @binding(1) var lut_sampler: sampler;
// One coverage value per pixel of the layer's picture (white when there is no mask).
@group(3) @binding(0) var alpha_mask_texture: texture_2d<f32>;
@group(3) @binding(1) var alpha_mask_sampler: sampler;

struct StyledOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    // position in the unit square of the layer
    @location(1) unit: vec2<f32>,
};

@vertex
fn vs_styled(@builtin(vertex_index) index: u32) -> StyledOut {
    let unit = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let px = vec2<f32>(
        layer.m.x * unit.x + layer.m.z * unit.y + layer.t.x,
        layer.m.y * unit.x + layer.m.w * unit.y + layer.t.y,
    );
    var out: StyledOut;
    let w = dot(layer.perspective.xyz, vec3<f32>(unit, 1.0));
    out.position = vec4<f32>(px.x / layer.t.z * 2.0 - w, w - px.y / layer.t.w * 2.0, 0.0, w);
    out.uv = mix(layer.uv.xy, layer.uv.zw, unit);
    out.unit = unit;
    return out;
}

fn luma601(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.299, 0.587, 0.114));
}

// Cb and Cr (BT.601, full range).
fn chroma(c: vec3<f32>) -> vec2<f32> {
    return vec2<f32>(
        dot(c, vec3<f32>(-0.168736, -0.331264, 0.5)),
        dot(c, vec3<f32>(0.5, -0.418688, -0.081312)),
    );
}

fn from_ycc(y: f32, cc: vec2<f32>) -> vec3<f32> {
    return vec3<f32>(
        y + 1.402 * cc.y,
        y - 0.344136 * cc.x - 0.714136 * cc.y,
        y + 1.772 * cc.x,
    );
}

// The color with the key's tint taken out (rgb) and the alpha the key leaves (a).
fn chroma_key(c: vec3<f32>) -> vec4<f32> {
    let key = style.key_color.rgb;
    let key_cc = chroma(key);
    let key_len = length(key_cc);
    let y = luma601(c);
    let cc = chroma(c);
    // Compared at the key's brightness, so that shaded parts of the screen match too.
    let scaled = cc * clamp(luma601(key) / max(y, 1e-3), 0.5, 2.0);
    // 0 at the key color, 1 for grey.
    let d = length(scaled - key_cc) / max(key_len, 0.05);
    let alpha = clamp((d - style.key.x) / max(style.key.y, 1e-3), 0.0, 1.0);
    let direction = key_cc / max(key_len, 1e-4);
    let spill = max(dot(cc, direction), 0.0);
    let cleaned = from_ycc(y, cc - direction * spill * style.key.z);
    return vec4<f32>(clamp(cleaned, vec3<f32>(0.0), vec3<f32>(1.0)), alpha);
}

// Same maths as `ColorStyle::apply`.
fn adjust_color(c0: vec3<f32>) -> vec3<f32> {
    let p = style.color;
    let warm = vec3<f32>(1.0 + 0.3 * p.w, 1.0 + 0.05 * p.w, 1.0 - 0.3 * p.w);
    var c = (c0 * warm - 0.5) * (1.0 + p.y) + 0.5 + p.x;
    let luma = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    c = clamp(mix(vec3<f32>(luma), c, 1.0 + p.z), vec3<f32>(0.0), vec3<f32>(1.0));
    return pow(max(c, vec3<f32>(1e-6)), vec3<f32>(1.0 / style.color2.x));
}

fn apply_lut(c: vec3<f32>) -> vec3<f32> {
    let n = style.size.z;
    let x = clamp((c - style.lut_min.rgb) * style.lut_scale.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    // Entries sit at texel centres.
    let coord = x * ((n - 1.0) / n) + 0.5 / n;
    let graded = textureSampleLevel(lut_texture, lut_sampler, coord, 0.0).rgb;
    return mix(c, graded, style.size.w);
}

// Signed distance from `p` to the rectangle `lo`..`hi` with rounded corners.
fn rounded_box(p: vec2<f32>, lo: vec2<f32>, hi: vec2<f32>, radius: f32) -> f32 {
    let half = max((hi - lo) * 0.5, vec2<f32>(0.0));
    let r = clamp(radius, 0.0, min(half.x, half.y));
    let q = abs(p - (lo + hi) * 0.5) - half + r;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// Approximate signed distance from `p` to the ellipse inscribed in `lo`..`hi`: the
// implicit function divided by the length of its gradient, close to the true distance
// near the outline (where borders, soft edges and anti-aliasing are evaluated) all
// around the ellipse.
fn ellipse_distance(p: vec2<f32>, lo: vec2<f32>, hi: vec2<f32>) -> f32 {
    let r = max((hi - lo) * 0.5, vec2<f32>(1e-3));
    let q = p - (lo + hi) * 0.5;
    let k0 = length(q / r);
    let k1 = length(q / (r * r));
    if (k1 < 1e-6) {
        // The centre.
        return -min(r.x, r.y);
    }
    return k0 * (k0 - 1.0) / k1;
}

@fragment
fn fs_styled(in: StyledOut) -> @location(0) vec4<f32> {
    var texel = textureSample(layer_texture, layer_sampler, in.uv);
    if (layer.flags.x > 0.5) {
        texel = vec4<f32>(texel.rgb / max(texel.a, 1e-4), texel.a);
    }
    var rgb = texel.rgb * style.tint.rgb;
    var alpha = texel.a * style.tint.a;
    if (style.key_color.w > 0.5) {
        let keyed = chroma_key(rgb);
        rgb = keyed.rgb;
        alpha = alpha * keyed.a;
    }
    if (style.key.w > 0.5) {
        // The mask spans the same picture as the layer's texture.
        let m = textureSampleLevel(alpha_mask_texture, alpha_mask_sampler, in.uv, 0.0).r;
        alpha = alpha * clamp((m - style.lut_min.w) * style.lut_scale.w, 0.0, 1.0);
    }
    if (style.color2.y > 0.5) {
        rgb = adjust_color(rgb);
    }
    if (style.size.w > 0.0) {
        rgb = apply_lut(rgb);
    }
    // CT_CUSTOM_COLOR_STAGE

    let size = style.size.xy;
    let p = in.unit * size;
    let edge = rounded_box(p, style.shape.xy * size, style.shape.zw * size, style.params.y);
    var coverage = clamp(0.5 - edge, 0.0, 1.0);
    // Distance to the outline of the visible shape.
    var outline = edge;
    if (style.mask.x > 0.5) {
        let lo = style.mask_rect.xy * size;
        let hi = style.mask_rect.zw * size;
        var d: f32;
        if (style.mask.y > 0.5) {
            d = ellipse_distance(p, lo, hi);
        } else {
            d = rounded_box(p, lo, hi, style.mask.w);
        }
        if (style.mask.z > 0.5) {
            d = -d;
        }
        coverage = coverage * clamp(0.5 - d / max(style.soft_edges.x, 1.0), 0.0, 1.0);
        outline = max(outline, d);
    }

    // The border covers the picture (also where it is transparent).
    var b = 0.0;
    if (style.params.z > 0.0) {
        b = clamp(outline + style.params.z + 0.5, 0.0, 1.0) * style.border_color.a;
    }
    let a = b + alpha * (1.0 - b);
    rgb = (style.border_color.rgb * b + rgb * alpha * (1.0 - b)) / max(a, 1e-4);
    // The spotlight darkens the picture itself (before a fade through black or white),
    // so whatever the shape cuts away keeps showing what is below unchanged.
    if (style.params.w > 0.0) {
        let d = ellipse_distance(p, style.spotlight.xy * size, style.spotlight.zw * size);
        let lit = clamp((0.5 - d) / max(style.soft_edges.y, 1.0), 0.0, 1.0);
        rgb = rgb * (1.0 - style.params.w * (1.0 - lit));
    }
    rgb = mix(rgb, layer.fade.rgb, layer.fade.a);
    let out_a = a * coverage * style.params.x;
    return vec4<f32>(rgb * out_a, out_a);
}
