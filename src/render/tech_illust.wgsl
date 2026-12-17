// Two-pass technical illustration shader:
// Pass 1: Flat/cel-shaded color + world-space normals/part_id into G-buffer + Depth32Float.
// Pass 2: Full-screen screen-space edge detection (silhouettes + creases + part boundaries).

struct CameraUniform {
    view_proj: mat4x4<f32>,
    light_dir: vec4<f32>,
    active_part_id: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};

struct PaletteUniform {
    viewport_bg: vec4<f32>,
    part_lit: vec4<f32>,
    part_shaded: vec4<f32>,
    edge_line: vec4<f32>,
    part_highlight: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u_camera: CameraUniform;

@group(0) @binding(1)
var<uniform> u_palette: PaletteUniform;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) part_id: u32,
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_normal: vec3<f32>,
    @location(1) @interpolate(flat) part_id: u32,
};

@vertex
fn vs_geom(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip_pos = u_camera.view_proj * vec4<f32>(in.position, 1.0);
    out.world_normal = in.normal;
    out.part_id = in.part_id;
    return out;
}

struct GeomOut {
    @location(0) shade: vec4<f32>,
    @location(1) normal_id: vec4<f32>,
};

@fragment
fn fs_geom(in: VertexOut) -> GeomOut {
    let n = normalize(in.world_normal);
    let l = normalize(u_camera.light_dir.xyz);
    let ndotl = dot(n, l);

    // Two-tone technical cel-shading: lit faces vs cool-gray shaded faces
    let shade_t = smoothstep(-0.15, 0.35, ndotl);
    var base_col = mix(u_palette.part_shaded.rgb, u_palette.part_lit.rgb, shade_t);

    if (u_camera.active_part_id != 0u && in.part_id == u_camera.active_part_id) {
        let highlight_tint = u_palette.part_highlight.rgb;
        base_col = mix(highlight_tint * 0.78, highlight_tint, shade_t);
    }

    var out: GeomOut;
    out.shade = vec4<f32>(base_col, 1.0);
    out.normal_id = vec4<f32>(n, f32(in.part_id));
    return out;
}

// --- Pass 2: Full-screen Edge Detection ---

@group(1) @binding(0)
var t_shade: texture_2d<f32>;

@group(1) @binding(1)
var t_normal_id: texture_2d<f32>;

@group(1) @binding(2)
var t_depth: texture_depth_2d;

struct FullscreenOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_edge(@builtin(vertex_index) idx: u32) -> FullscreenOut {
    // Full-screen triangle covering [-1, 1] NDC and [0, 1] UV
    let x = f32((idx << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(idx & 2u) * 2.0 - 1.0;
    var out: FullscreenOut;
    out.pos = vec4<f32>(x, -y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, y * 0.5 + 0.5);
    return out;
}

@fragment
fn fs_edge(in: FullscreenOut) -> @location(0) vec4<f32> {
    let dims = vec2<i32>(textureDimensions(t_shade));
    let coord = clamp(vec2<i32>(in.uv * vec2<f32>(dims)), vec2<i32>(0), dims - vec2<i32>(1));

    let center_shade = textureLoad(t_shade, coord, 0);
    let center_ni = textureLoad(t_normal_id, coord, 0);
    let center_depth = textureLoad(t_depth, coord, 0);
    let is_fg = center_ni.a > 0.5;

    let offsets = array<vec2<i32>, 4>(
        vec2<i32>(1, 0),
        vec2<i32>(-1, 0),
        vec2<i32>(0, 1),
        vec2<i32>(0, -1),
    );

    var edge = 0.0;
    for (var i = 0; i < 4; i = i + 1) {
        let nc = clamp(coord + offsets[i], vec2<i32>(0), dims - vec2<i32>(1));
        let n_ni = textureLoad(t_normal_id, nc, 0);
        let n_depth = textureLoad(t_depth, nc, 0);
        let n_fg = n_ni.a > 0.5;

        // Outer silhouette (background pixel adjacent to foreground)
        if (!is_fg && n_fg) {
            edge = 1.0;
            break;
        }

        if (is_fg && n_fg) {
            // Sharp crease / chamfer edge via normal discontinuity
            let normal_dot = dot(normalize(center_ni.xyz), normalize(n_ni.xyz));
            if (normal_dot < 0.86) {
                edge = 1.0;
                break;
            }
            // Part-to-part boundary
            if (abs(center_ni.a - n_ni.a) > 0.5) {
                edge = 1.0;
                break;
            }
            // Depth silhouette between overlapping parts
            let depth_diff = abs(center_depth - n_depth);
            if (depth_diff > 0.004) {
                edge = 1.0;
                break;
            }
        }
    }

    let surface_col = select(u_palette.viewport_bg.rgb, center_shade.rgb, is_fg);
    let final_col = mix(surface_col, u_palette.edge_line.rgb, edge);
    return vec4<f32>(final_col, 1.0);
}
