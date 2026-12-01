// Procedural layer content: gradients and slowly moving patterns through three colors.
//
// Positions are in the layer's own space: x from 0 to its aspect ratio, y from 0 to 1.
// Patterns therefore look the same at every output size, and they depend on time only
// through `phase` (seconds × speed), so speed 0 is a still image.

struct ProceduralUniforms {
    // a, b, c, d of the affine transform (unit square -> canvas pixels)
    m: vec4<f32>,
    // tx, ty, target width, height
    t: vec4<f32>,
    // visible part of the layer: u0, v0, u1, v1
    uv: vec4<f32>,
    // straight-alpha colors
    c0: vec4<f32>,
    c1: vec4<f32>,
    c2: vec4<f32>,
    // straight color to fade towards (rgb) and the amount (a)
    fade: vec4<f32>,
    // x: kind, y: phase, z: pattern scale, w: angle in radians
    params: vec4<f32>,
    // x: aspect ratio of the whole layer, y: opacity, z: one target pixel in layer units
    extra: vec4<f32>,
};

@group(0) @binding(0) var<uniform> pr: ProceduralUniforms;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOut {
    // Triangle strip over the unit square.
    let unit = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let px = vec2<f32>(
        pr.m.x * unit.x + pr.m.z * unit.y + pr.t.x,
        pr.m.y * unit.x + pr.m.w * unit.y + pr.t.y,
    );
    var out: VertexOut;
    out.position = vec4<f32>(px.x / pr.t.z * 2.0 - 1.0, 1.0 - px.y / pr.t.w * 2.0, 0.0, 1.0);
    out.uv = mix(pr.uv.xy, pr.uv.zw, unit);
    return out;
}

// Integer hash (PCG): the same pseudo-random values on every GPU.
fn pcg(v: u32) -> u32 {
    let state = v * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn hash1(n: u32) -> f32 {
    return f32(pcg(n)) / 4294967295.0;
}

fn hash2(p: vec2<i32>) -> f32 {
    return f32(pcg(bitcast<u32>(p.x) ^ pcg(bitcast<u32>(p.y)))) / 4294967295.0;
}

// Smooth value noise in 0..1.
fn noise(p: vec2<f32>) -> f32 {
    let i = vec2<i32>(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash2(i);
    let b = hash2(i + vec2<i32>(1, 0));
    let c = hash2(i + vec2<i32>(0, 1));
    let d = hash2(i + vec2<i32>(1, 1));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// Four octaves of noise, each turned against the last so no grid shows.
fn fbm(p: vec2<f32>) -> f32 {
    let turn = mat2x2<f32>(0.8, 0.6, -0.6, 0.8);
    var q = p;
    var sum = 0.0;
    var amplitude = 0.5;
    for (var i = 0; i < 4; i = i + 1) {
        sum = sum + amplitude * noise(q);
        q = turn * q * 2.03 + vec2<f32>(17.0, 9.2);
        amplitude = amplitude * 0.5;
    }
    return sum / 0.9375;
}

// The three colors along x in 0..1, eased in and out of each color.
fn ramp(x: f32) -> vec4<f32> {
    let k = clamp(x, 0.0, 1.0) * 2.0;
    if (k < 1.0) {
        return mix(pr.c0, pr.c1, smoothstep(0.0, 1.0, k));
    }
    return mix(pr.c1, pr.c2, smoothstep(0.0, 1.0, k - 1.0));
}

fn color_at(i: i32) -> vec4<f32> {
    switch (((i % 3) + 3) % 3) {
        case 0: {
            return pr.c0;
        }
        case 1: {
            return pr.c1;
        }
        default: {
            return pr.c2;
        }
    }
}

fn direction(angle: f32) -> vec2<f32> {
    return vec2<f32>(cos(angle), sin(angle));
}

fn gradient(p: vec2<f32>, center: vec2<f32>, aspect: f32, phase: f32, scale: f32) -> vec4<f32> {
    // A full turn takes about a minute at normal speed.
    let d = direction(pr.params.w + phase * 0.1);
    // Half the layer's extent along d: the colors span the whole layer at any angle.
    let extent = abs(d.x) * aspect + abs(d.y);
    return ramp(dot(p - center, d) / (extent * scale) + 0.5);
}

fn radial(p: vec2<f32>, center: vec2<f32>, aspect: f32, phase: f32, scale: f32) -> vec4<f32> {
    let pulse = 1.0 + 0.12 * sin(phase * 0.9);
    let corner = 0.5 * length(vec2<f32>(aspect, 1.0));
    return ramp(length(p - center) / (corner * scale * pulse));
}

fn flow(p: vec2<f32>, center: vec2<f32>, phase: f32, scale: f32) -> vec4<f32> {
    let q = (p - center) * 1.5 / scale;
    let drift = vec2<f32>(phase * 0.045, -phase * 0.03);
    // Noise displaced by noise: soft, folded clouds.
    let warp = vec2<f32>(fbm(q + drift), fbm(q + vec2<f32>(5.2, 1.3) - drift));
    let n = fbm(q + 1.8 * warp + vec2<f32>(-phase * 0.02, phase * 0.025));
    return ramp(smoothstep(0.22, 0.78, n));
}

fn waves(p: vec2<f32>, center: vec2<f32>, phase: f32, scale: f32, pixel: f32) -> vec4<f32> {
    let d = direction(pr.params.w);
    let along = dot(p - center, d) / scale;
    let across = dot(p - center, vec2<f32>(-d.y, d.x)) / scale;
    let soft = max(pixel / scale, 0.003);
    var color = pr.c0;
    // Four layers in front of each other, each a little further down and moving at
    // its own pace.
    for (var i = 0; i < 4; i = i + 1) {
        let fi = f32(i);
        let amplitude = 0.045 + 0.02 * fi;
        let frequency = 3.0 + 1.3 * fi;
        let crest = -0.33 + 0.22 * fi
            + amplitude * sin(along * frequency + phase * (0.6 + 0.25 * fi) + fi * 1.7)
            + 0.5 * amplitude * sin(along * frequency * 1.9 - phase * 0.4 + fi);
        let inside = smoothstep(crest - soft, crest + soft, across);
        color = mix(color, ramp((fi + 1.0) / 4.0), inside);
    }
    return color;
}

fn stripes(p: vec2<f32>, center: vec2<f32>, phase: f32, scale: f32, pixel: f32) -> vec4<f32> {
    let d = direction(pr.params.w);
    let width = 0.16 * scale;
    let x = dot(p - center, vec2<f32>(-d.y, d.x)) / width + phase * 0.35;
    let cell = i32(floor(x));
    // Slightly soft edges, at least one pixel wide.
    let soft = max(pixel / width, 0.06);
    return mix(color_at(cell), color_at(cell + 1), smoothstep(1.0 - soft, 1.0, fract(x)));
}

fn bokeh(p: vec2<f32>, aspect: f32, phase: f32, scale: f32) -> vec4<f32> {
    var color = mix(pr.c0, pr.c1, smoothstep(0.0, 1.0, p.y));
    for (var i = 0u; i < 24u; i = i + 1u) {
        let h1 = hash1(i * 4u + 1u);
        let h2 = hash1(i * 4u + 2u);
        let h3 = hash1(i * 4u + 3u);
        let h4 = hash1(i * 4u + 4u);
        let radius = (0.04 + 0.11 * h3) * scale;
        // Rising, and starting again below the layer once out of sight above it.
        let rise = fract(h2 + phase * (0.015 + 0.03 * h4));
        let y = 1.0 + radius - rise * (1.0 + 2.0 * radius);
        let x = h1 * aspect + 0.04 * sin(phase * 0.5 + h3 * 6.2832);
        let disc = 1.0 - smoothstep(radius * 0.55, radius, length(p - vec2<f32>(x, y)));
        color = mix(color, mix(pr.c2, pr.c1, h4 * 0.6), disc * (0.25 + 0.25 * h1));
    }
    return color;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let aspect = pr.extra.x;
    let p = vec2<f32>(in.uv.x * aspect, in.uv.y);
    let center = vec2<f32>(aspect * 0.5, 0.5);
    let phase = pr.params.y;
    let scale = max(pr.params.z, 0.05);
    let pixel = pr.extra.z;
    var color: vec4<f32>;
    switch (i32(pr.params.x + 0.5)) {
        case 1: {
            color = radial(p, center, aspect, phase, scale);
        }
        case 2: {
            color = flow(p, center, phase, scale);
        }
        case 3: {
            color = waves(p, center, phase, scale, pixel);
        }
        case 4: {
            color = stripes(p, center, phase, scale, pixel);
        }
        case 5: {
            color = bokeh(p, aspect, phase, scale);
        }
        default: {
            color = gradient(p, center, aspect, phase, scale);
        }
    }
    color = vec4<f32>(mix(color.rgb, pr.fade.rgb, pr.fade.a), color.a);
    // Half a step of noise per pixel against banding in smooth 8-bit gradients.
    let dither = (hash2(vec2<i32>(in.position.xy)) - 0.5) / 255.0;
    let rgb = clamp(color.rgb + vec3<f32>(dither), vec3<f32>(0.0), vec3<f32>(1.0));
    let a = color.a * pr.extra.y;
    return vec4<f32>(rgb * a, a);
}
