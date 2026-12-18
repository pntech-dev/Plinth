// Two-pass technical illustration shader with per-part offsets and selection/hover flags.

struct CameraUniform {
    view_proj: mat4x4<f32>,
    light_dir: vec4<f32>,
    section_plane: vec4<f32>,
};

struct PaletteUniform {
    viewport_bg: vec4<f32>,
    part_lit: vec4<f32>,
    part_shaded: vec4<f32>,
    edge_line: vec4<f32>,
    part_highlight: vec4<f32>,
};

struct PartGpuData {
    offset: vec3<f32>,
    flags: u32,
};

@group(0) @binding(0)
var<uniform> u_camera: CameraUniform;

@group(0) @binding(1)
var<uniform> u_palette: PaletteUniform;

@group(0) @binding(2)
var<storage, read> u_parts: array<PartGpuData>;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) _part_id: u32,
    @location(3) inst_origin: vec3<f32>,
    @location(4) inst_part_id: u32,
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_normal: vec3<f32>,
    @location(1) @interpolate(flat) part_id: u32,
    @location(2) @interpolate(flat) flags: u32,
    @location(3) world_pos: vec3<f32>,
};

@vertex
fn vs_geom(in: VertexIn) -> VertexOut {
    let part = u_parts[in.inst_part_id];
    var out: VertexOut;

    let is_ghost_pass = u_camera.light_dir.w > 0.5 && u_camera.light_dir.w < 1.5;
    let is_hidden_selected_ghost = is_ghost_pass && ((part.flags & 4u) != 0u) && ((part.flags & 1u) != 0u);

    // Bit 2 = hidden: move outside clip volume (unless selected hidden ghost)
    if ((part.flags & 4u) != 0u && !is_hidden_selected_ghost) {
        out.clip_pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        out.world_pos = vec3<f32>(0.0);
    } else {
        // Origin ghosts sit at 0.0; hidden-selected ghosts sit at part.offset
        let use_offset = select(part.offset, vec3<f32>(0.0), is_ghost_pass && !is_hidden_selected_ghost);
        let world_pos = in.position + in.inst_origin + use_offset;
        out.clip_pos = u_camera.view_proj * vec4<f32>(world_pos, 1.0);
        out.world_pos = world_pos;
    }

    out.world_normal = in.normal;
    out.part_id = in.inst_part_id;
    out.flags = part.flags;
    return out;
}

struct GeomOut {
    @location(0) shade: vec4<f32>,
    @location(1) normal_id: vec4<f32>,
};

@fragment
fn fs_geom(in: VertexOut, @builtin(front_facing) is_front: bool) -> GeomOut {
    let mode_flag = u_camera.light_dir.w;
    let is_ghost_pass = mode_flag > 0.5 && mode_flag < 1.5;
    let sp = u_camera.section_plane;
    if (!is_ghost_pass && dot(sp.xyz, sp.xyz) > 0.5 && dot(in.world_pos, sp.xyz) - sp.w > 0.0) {
        discard;
    }

    let raw_n = normalize(in.world_normal);
    let n = select(-raw_n, raw_n, is_front);
    if (is_ghost_pass) {
        let is_selected_ghost = (in.flags & 1u) != 0u && (in.flags & 4u) != 0u;
        let mid_tone = mix(u_palette.part_shaded.rgb, u_palette.part_lit.rgb, 0.55);
        let ghost_target = select(mid_tone, u_palette.part_highlight.rgb, is_selected_ghost);
        var ghost: GeomOut;
        ghost.shade = vec4<f32>(mix(u_palette.viewport_bg.rgb, ghost_target, 0.35), 1.0);
        ghost.normal_id = vec4<f32>(n, 0.75);
        return ghost;
    }

    let is_shaded = mode_flag > 1.5;

    let l = normalize(u_camera.light_dir.xyz);
    let ndotl = dot(n, l);

    let shade_t = select(
        smoothstep(-0.15, 0.35, ndotl),
        clamp(ndotl * 0.55 + 0.45, 0.0, 1.0),
        is_shaded,
    );
    var base_col = mix(u_palette.part_shaded.rgb, u_palette.part_lit.rgb, shade_t);
    if (is_shaded) {
        let rim = pow(1.0 - abs(ndotl), 2.5) * 0.08;
        let spec = pow(max(ndotl, 0.0), 28.0) * 0.20;
        base_col = min(base_col + vec3<f32>(spec + rim), vec3<f32>(1.0));
    }

    // Bit 0 = selected/active part
    if ((in.flags & 1u) != 0u) {
        let highlight_tint = u_palette.part_highlight.rgb;
        base_col = mix(highlight_tint * 0.78, highlight_tint, shade_t);
    } else if ((in.flags & 2u) != 0u) {
        // Bit 1 = hovered part subtle warm/bright tint
        base_col = mix(base_col, u_palette.part_highlight.rgb, 0.22);
    }

    var out: GeomOut;
    out.shade = vec4<f32>(base_col, 1.0);
    out.normal_id = vec4<f32>(n, f32(in.part_id));
    return out;
}

// --- Section Stencil Mask & Solid Cap ---

@fragment
fn fs_section_mask(in: VertexOut) {
    let sp = u_camera.section_plane;
    if (dot(sp.xyz, sp.xyz) > 0.5 && dot(in.world_pos, sp.xyz) - sp.w > 0.0) {
        discard;
    }
}

struct CapOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
};

@vertex
fn vs_section_cap(@builtin(vertex_index) idx: u32) -> CapOut {
    var out: CapOut;
    let sp = u_camera.section_plane;
    if (dot(sp.xyz, sp.xyz) < 0.5) {
        out.clip_pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        out.world_pos = vec3<f32>(0.0);
        return out;
    }
    let n = normalize(sp.xyz);
    let up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.y) > 0.9);
    let t1 = normalize(cross(up, n));
    let t2 = cross(n, t1);
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let c = corners[idx];
    let world_pos = n * sp.w + (t1 * c.x + t2 * c.y) * 50000.0;
    out.clip_pos = u_camera.view_proj * vec4<f32>(world_pos, 1.0);
    out.world_pos = world_pos;
    return out;
}

@fragment
fn fs_section_cap(in: CapOut) -> GeomOut {
    let sp = u_camera.section_plane;
    let n = normalize(sp.xyz);
    let up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.y) > 0.9);
    let t1 = normalize(cross(up, n));
    let t2 = cross(n, t1);
    let u = dot(in.world_pos, t1);
    let v = dot(in.world_pos, t2);
    let diag = u + v;
    let fw = max(fwidth(diag), 0.001);
    let spacing = max(fw * 9.0, 0.5);
    let phase = fract(diag / spacing);
    let line_mask = 1.0 - smoothstep(0.08, 0.16, abs(phase - 0.5));

    let base_cap = mix(u_palette.part_shaded.rgb, u_palette.part_lit.rgb, 0.32);
    let hatch_col = mix(base_cap, u_palette.edge_line.rgb, 0.32);
    let col = mix(base_cap, hatch_col, line_mask);

    var out: GeomOut;
    out.shade = vec4<f32>(col, 1.0);
    out.normal_id = vec4<f32>(n, 65535.0);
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

    let is_shaded = u_camera.light_dir.w > 1.5;
    let is_supersampled = (dims.x > 2400) || (dims.x == dims.y && dims.x > 1400);
    let step_px = select(1, 2, is_supersampled);
    let offsets = array<vec2<i32>, 4>(
        vec2<i32>(step_px, 0),
        vec2<i32>(-step_px, 0),
        vec2<i32>(0, step_px),
        vec2<i32>(0, -step_px),
    );
    var soft_sum = 0.0;
    for (var i = 0; i < 4; i = i + 1) {
        let nc = clamp(coord + offsets[i], vec2<i32>(0), dims - vec2<i32>(1));
        let n_ni = textureLoad(t_normal_id, nc, 0);
        let n_depth = textureLoad(t_depth, nc, 0);
        let n_fg = n_ni.a > 0.5;

        if (!is_fg && n_fg) {
            soft_sum += 0.85;
        }

        if (is_fg && n_fg) {
            let normal_dot = dot(normalize(center_ni.xyz), normalize(n_ni.xyz));
            let id_diff = abs(center_ni.a - n_ni.a);
            let depth_diff = abs(center_depth - n_depth);
            if (id_diff > 0.5 || depth_diff > 0.004) {
                soft_sum += 0.85;
            } else if (normal_dot < 0.86) {
                soft_sum += 0.65;
            }
        }
    }

    let is_ghost = is_fg && center_ni.a < 0.9;
    let aa_edge = clamp(soft_sum, 0.0, 1.0);
    let base_edge = select(aa_edge, aa_edge * 0.48, is_shaded);
    let edge_strength = select(base_edge, aa_edge * 0.30, is_ghost);
    let surface_col = select(u_palette.viewport_bg.rgb, center_shade.rgb, is_fg);
    let final_col = mix(surface_col, u_palette.edge_line.rgb, edge_strength);
    return vec4<f32>(final_col, 1.0);
}
