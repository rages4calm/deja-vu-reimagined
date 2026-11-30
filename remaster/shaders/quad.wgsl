// The remastered layout: rectangles of textures placed in the window, in the window's pixels. Each
// draw is one texture (a painting, the NES frame, the sprites over the picture) and a list of
// rectangles from it; the sampler bound with it decides crisp (NES pixels) or smooth (paintings).

struct Window {
    size: vec2<f32>,
    _pad: vec2<f32>,
};

@group(0) @binding(0) var<uniform> window: Window;
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var pick: sampler;

struct Quad {
    @location(0) dst: vec4<f32>,  // x, y, width, height in the window
    @location(1) src: vec4<f32>,  // u, v, width, height in the texture, 0..1
    @location(2) tint: vec4<f32>, // multiplied in: alpha for fades
};

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) tint: vec4<f32>,
};

@vertex
fn vs(@builtin(vertex_index) corner: u32, quad: Quad) -> Out {
    let unit = vec2<f32>(f32(corner & 1u), f32((corner >> 1u) & 1u));
    let at = quad.dst.xy + unit * quad.dst.zw;
    var out: Out;
    out.position = vec4<f32>(at.x / window.size.x * 2.0 - 1.0, 1.0 - at.y / window.size.y * 2.0, 0.0, 1.0);
    out.uv = quad.src.xy + unit * quad.src.zw;
    out.tint = quad.tint;
    return out;
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    return textureSample(image, pick, in.uv) * in.tint;
}
