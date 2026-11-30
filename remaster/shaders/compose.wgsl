// Pass 1: the game's frame, in its own pixels. Each instance is one rectangle of the frame: a piece
// of the NES picture (src/video_geometry.c moves pieces apart in a wide frame), or the settings
// panel. The picture arrives as the PPU's palette indices, so the palette is applied here, on the GPU:
// that's what palette swaps and colorblind modes will hook into.

struct Frame {
    size: vec2<f32>,   // the frame being composed, in NES pixels (frame_width x 240)
    _pad: vec2<f32>,
};

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var picture: texture_2d<u32>;     // 256 x 240, R16Uint palette indices
@group(0) @binding(2) var palette: texture_2d<f32>;     // 512 x 1, the PPU's colors
@group(0) @binding(3) var panel: texture_2d<f32>;       // the settings panel, RGBA

struct Piece {
    @location(0) dst: vec4<f32>,  // x, y, width, height in the frame
    @location(1) src: vec4<f32>,  // x, y in the source; z = which source (0 picture, 1 panel)
};

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) src: vec2<f32>,
    @location(1) @interpolate(flat) kind: u32,
};

@vertex
fn vs(@builtin(vertex_index) corner: u32, piece: Piece) -> Out {
    let unit = vec2<f32>(f32(corner & 1u), f32((corner >> 1u) & 1u));
    let at = piece.dst.xy + unit * piece.dst.zw;
    var out: Out;
    out.position = vec4<f32>(at.x / frame.size.x * 2.0 - 1.0, 1.0 - at.y / frame.size.y * 2.0, 0.0, 1.0);
    out.src = piece.src.xy + unit * piece.dst.zw;
    out.kind = u32(piece.src.z);
    return out;
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    let at = vec2<i32>(floor(in.src));
    if (in.kind == 1u) {
        return textureLoad(panel, at, 0);
    }
    let index = textureLoad(picture, at, 0).r & 511u;
    return textureLoad(palette, vec2<i32>(i32(index), 0), 0);
}
