@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var matte: texture_2d<f32>;
@group(0) @binding(2) var<uniform> mode: vec4<u32>;
@group(0) @binding(3) var backdrop: texture_2d<f32>;

@vertex fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let p = array<vec2<f32>, 4>(vec2(-1.0, 1.0), vec2(1.0, 1.0), vec2(-1.0, -1.0), vec2(1.0, -1.0));
    return vec4(p[index], 0.0, 1.0);
}

@fragment fn fs_main(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(p.xy);
    let m = textureLoad(matte, pixel, 0);
    // The matte is premultiplied: luminance already includes its alpha.
    var amount = select(m.a, dot(m.rgb, vec3(0.2126, 0.7152, 0.0722)), mode.x >= 2u);
    if (mode.x % 2u == 1u) { amount = 1.0 - amount; }
    let picture_pixel=textureLoad(picture,pixel,0);
    if (mode.y != 0u) {return mix(textureLoad(backdrop,pixel,0),picture_pixel,clamp(amount,0.0,1.0));}
    return picture_pixel * clamp(amount, 0.0, 1.0);
}
