// Offscreen R32Uint GPU picking shader for O(1) part selection.

struct CameraUniform {
    view_proj: mat4x4<f32>,
    light_dir: vec4<f32>,
    section_plane: vec4<f32>,
};

struct PartGpuData {
    offset: vec3<f32>,
    flags: u32,
};

@group(0) @binding(0)
var<uniform> u_camera: CameraUniform;

@group(0) @binding(2)
var<storage, read> u_parts: array<PartGpuData>;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) _part_id: u32,
    @location(3) inst_origin: vec3<f32>,
    @location(4) inst_part_id: u32,
};

struct PickOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) @interpolate(flat) part_id: u32,
    @location(1) world_pos: vec3<f32>,
};

@vertex
fn vs_pick(in: VertexIn) -> PickOut {
    let part = u_parts[in.inst_part_id];
    var out: PickOut;

    if ((part.flags & 4u) != 0u) {
        out.clip_pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        out.world_pos = vec3<f32>(0.0);
    } else {
        let world_pos = in.position + in.inst_origin + part.offset;
        out.clip_pos = u_camera.view_proj * vec4<f32>(world_pos, 1.0);
        out.world_pos = world_pos;
    }
    out.part_id = in.inst_part_id;
    return out;
}

@fragment
fn fs_pick(in: PickOut) -> @location(0) u32 {
    let sp = u_camera.section_plane;
    if (dot(sp.xyz, sp.xyz) > 0.5 && dot(in.world_pos, sp.xyz) - sp.w > 0.0) {
        discard;
    }
    return in.part_id;
}
