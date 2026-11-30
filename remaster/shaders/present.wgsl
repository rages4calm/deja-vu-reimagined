// Pass 2: the composed frame onto the window, in the viewport the scaling chose (square pixels,
// whole multiples with IntegerScale). The built-in filters live here; a RetroArch preset
// (librashader) replaces this pass, and this one then only copies its result 1:1.
//
//   0 nearest  every NES pixel a crisp block (the original look)
//   1 sharp    crisp blocks at any scale: only the one screen pixel on a block's edge is blended,
//              so a non-integer scale has no uneven rows
//   2 crt      scanlines and a slot mask, written for this game's 240 lines
//   3 lcd      a fine grid between pixels, like a handheld screen

@group(0) @binding(0) var composed: texture_2d<f32>;
@group(0) @binding(1) var nearest: sampler;
@group(0) @binding(2) var<uniform> look: Look;
@group(0) @binding(3) var linear: sampler;

struct Look {
    used: vec2<f32>,    // how much of the texture this frame covers (0..1)
    source: vec2<f32>,  // the frame's size in NES pixels
    output: vec2<f32>,  // the viewport's size in screen pixels
    mode: u32,
    _pad: u32,
};

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) corner: u32) -> Out {
    // One triangle that covers the viewport.
    let uv = vec2<f32>(f32((corner << 1u) & 2u), f32(corner & 2u));
    var out: Out;
    out.position = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.uv = uv;
    return out;
}

fn sharp_uv(uv: vec2<f32>) -> vec2<f32> {
    let texel = uv * look.source;
    let width = max(fwidth(texel), vec2<f32>(1e-5));
    let f = fract(texel);
    let edge = clamp(f / width, vec2<f32>(0.0), vec2<f32>(0.5))
             + clamp((f - 1.0) / width + 0.5, vec2<f32>(0.0), vec2<f32>(0.5));
    return (floor(texel) + edge) / look.source;
}

fn fetch(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(composed, linear, uv * look.used, 0.0).rgb;
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    let suv = sharp_uv(in.uv);
    let crisp = textureSample(composed, nearest, in.uv * look.used).rgb;
    let smooth_edges = fetch(suv);
    switch look.mode {
        case 1u: {
            return vec4<f32>(smooth_edges, 1.0);
        }
        case 2u: {
            // Light in linear space, so the dark lines don't eat the midtones.
            let texel = in.uv * look.source;
            // A little horizontal spread, as a CRT's beam has.
            let dx = vec2<f32>(0.5 / look.source.x, 0.0);
            var color = pow(fetch(sharp_uv(in.uv - dx)) * 0.25 + smooth_edges * 0.5 + fetch(sharp_uv(in.uv + dx)) * 0.25,
                            vec3<f32>(2.2));
            // Scanlines: brightest through a line's middle, falling off at its edges, wider for
            // bright colors (bloom), as a beam's spot is.
            let y = fract(texel.y) - 0.5;
            let lum = dot(color, vec3<f32>(0.3, 0.6, 0.1));
            let beam = mix(5.5, 3.0, sqrt(lum));
            let scan = exp(-y * y * beam * beam);
            // A slot mask across screen pixels: red, green, blue thirds.
            let column = u32(in.position.x) % 3u;
            var mask = vec3<f32>(0.78);
            mask[column] = 1.12;
            // Only where there are enough screen pixels for it to read as a mask, not as moiré.
            let lines = look.output.y / look.source.y;
            let mask_amount = clamp((lines - 2.0) / 2.0, 0.0, 1.0);
            color = color * scan * mix(vec3<f32>(1.0), mask, mask_amount) * 1.35;
            return vec4<f32>(pow(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2)), 1.0);
        }
        case 3u: {
            let texel = in.uv * look.source;
            let f = abs(fract(texel) - 0.5) * 2.0;           // 0 in a pixel's middle, 1 at its edge
            let width = fwidth(texel) * 1.5;                 // about one screen pixel of line
            let edge = smoothstep(vec2<f32>(1.0) - width * 2.0, vec2<f32>(1.0), f);
            let grid = 1.0 - 0.35 * max(edge.x, edge.y);
            return vec4<f32>(crisp * grid * 1.08, 1.0);
        }
        default: {
            return vec4<f32>(crisp, 1.0);
        }
    }
}
