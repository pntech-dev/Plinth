//! Typst A4 portrait assembly manual template generator (`AGENTS/DESIGN.md` Section 6).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::project::Project;
use crate::render::mesh::PartInfo;

/// Generates a complete Typst source document referencing `step_01.png`, `step_02.png`, etc.
#[must_use]
pub fn generate_typst_document(project: &Project, parts: &[PartInfo], export_date: &str) -> String {
    let mut out = String::with_capacity(4096);

    out.push_str("#set page(paper: \"a4\", margin: 15mm)\n");
    out.push_str("#set text(font: (\"Segoe UI\", \"Inter\"), size: 10.5pt)\n\n");

    let title = escape_typst(&project.metadata.title);
    let date = escape_typst(export_date);
    let step_count = project.steps.len();

    let _ = writeln!(out, "#text(size: 18pt, weight: \"bold\")[{title}]");
    let _ = writeln!(
        out,
        "#v(2mm)\n#text(size: 9.5pt, fill: rgb(\"#64748B\"))[Date: {date}  |  Total Steps: {step_count}]"
    );
    out.push_str("#line(length: 100%, stroke: 1pt + rgb(\"#CBD5E1\"))\n#v(6mm)\n\n");

    for (idx, step) in project.steps.iter().enumerate() {
        let (ar_w, ar_h) = step.camera_aspect.ratio_tuple();
        let aspect = step.camera_aspect.aspect_f32();
        let num = format!("{:02}", idx + 1);
        let step_title = escape_typst(&step.title);
        let img_name = format!("step_{num}.png");

        out.push_str("#block(breakable: false)[\n");
        let _ = writeln!(
            out,
            "  #box(fill: rgb(\"#111317\"), inset: (x: 6pt, y: 3pt), radius: 2pt)[#text(fill: white, weight: \"bold\", size: 11pt)[{num}]] #h(6pt) #text(size: 14pt, weight: \"bold\")[{step_title}]"
        );
        out.push_str("  #v(3mm)\n");
        out.push_str("  #layout(size => {\n");
        let _ = writeln!(out, "    let h = size.width * {ar_h} / {ar_w}");
        out.push_str(
            "    box(stroke: 1pt + rgb(\"#CBD5E1\"), width: 100%, height: h, clip: true)[\n",
        );
        let _ = writeln!(
            out,
            "      #place(top + left, image(\"{img_name}\", width: 100%, height: 100%))"
        );
        append_callout_overlays(&mut out, step, aspect);
        append_detail_view_overlays(&mut out, step, &num, aspect);
        out.push_str("    ]\n");
        out.push_str("  })\n");

        if !step.instructions.trim().is_empty() {
            let body = escape_typst(step.instructions.trim());
            out.push_str("  #v(3mm)\n");
            let _ = writeln!(out, "  #par(leading: 0.4em)[{body}]");
        }

        let bom = collect_step_bom(&step.highlighted_part_ids, parts);
        if !bom.is_empty() {
            out.push_str("  #v(3mm)\n");
            out.push_str("  #table(\n");
            out.push_str("    columns: (auto, 1fr, auto),\n");
            out.push_str("    stroke: 0.5pt + rgb(\"#CBD5E1\"),\n");
            out.push_str("    inset: 5pt,\n");
            out.push_str("    [*\\#*], [*Part Name*], [*Qty*],\n");
            for (row_idx, (name, qty)) in bom.into_iter().enumerate() {
                let escaped_name = escape_typst(&name);
                let _ = writeln!(out, "    [{}], [{escaped_name}], [{qty}],", row_idx + 1);
            }
            out.push_str("  )\n");
        }

        out.push_str("]\n#v(8mm)\n\n");
    }

    out
}

fn append_detail_view_overlays(
    out: &mut String,
    step: &crate::project::AssemblyStep,
    step_num: &str,
    aspect: f32,
) {
    if step.detail_views.is_empty() {
        return;
    }
    let mut cam = crate::render::camera::OrbitCamera::default();
    cam.set_from_eye_target(step.camera.eye, step.camera.target, step.camera.fov_deg);
    let view_proj = cam.view_proj_matrix(aspect);

    for (dv_idx, dv) in step.detail_views.iter().enumerate() {
        let dv_num = format!("{:02}", dv_idx + 1);
        let dv_img = format!("step_{step_num}_detail_{dv_num}.png");
        let title = escape_typst(&dv.title);
        let cx = dv.pos_norm[0].clamp(0.08, 0.92);
        let cy = dv.pos_norm[1].clamp(0.10, 0.90);
        let r_frac = dv.radius_norm.clamp(0.10, 0.28);

        if let Some(p0) = crate::render::gizmo::project_point(
            glam::Vec3::from(dv.anchor),
            view_proj,
            [0.0, 0.0],
            [1.0, 1.0],
        ) {
            let ax = p0[0].clamp(0.02, 0.98);
            let ay = p0[1].clamp(0.02, 0.98);
            let dx = cx - ax;
            let dy = cy - ay;
            let len = (dx * dx + dy * dy).sqrt().max(1e-4);
            let px = -dy / len * (len * 0.14).min(0.06);
            let py = dx / len * (len * 0.14).min(0.06);
            let mx = (ax + cx) * 0.5 + px;
            let my = (ay + cy) * 0.5 + py;
            let _ = writeln!(
                out,
                "      #place(top + left, curve(stroke: 1.25pt + rgb(\"#111317\"), curve.move((size.width * {ax:.4}, h * {ay:.4})), curve.quad((size.width * {mx:.4}, h * {my:.4}), (size.width * {cx:.4}, h * {cy:.4}))))"
            );
            let _ = writeln!(
                out,
                "      #place(top + left, dx: size.width * {ax:.4} - 2.5pt, dy: h * {ay:.4} - 2.5pt)[#circle(radius: 2.5pt, fill: rgb(\"#111317\"))]"
            );
        }

        let _ = writeln!(
            out,
            "      #place(top + left, dx: size.width * {cx:.4} - h * {r_frac:.4}, dy: h * {cy:.4} - h * {r_frac:.4})[#box(width: h * {d:.4}, height: h * {d:.4}, radius: 50%, clip: true, fill: white, stroke: 1.5pt + rgb(\"#111317\"))[#image(\"{dv_img}\", width: 100%, height: 100%)]]",
            d = r_frac * 2.0
        );
        if !title.is_empty() {
            let _ = writeln!(
                out,
                "      #place(top + left, dx: size.width * {cx:.4} - 70pt, dy: h * {cy:.4} + h * {r_frac:.4} - 6pt)[#box(width: 140pt)[#align(center)[#box(fill: white, stroke: 0.75pt + rgb(\"#111317\"), radius: 999pt, inset: (x: 6pt, y: 2pt))[#text(size: 7.5pt, weight: \"bold\", fill: rgb(\"#111317\"))[{title}]]]]]"
            );
        }
    }
}

fn append_callout_overlays(out: &mut String, step: &crate::project::AssemblyStep, aspect: f32) {
    if step.callouts.is_empty() {
        return;
    }
    let mut cam = crate::render::camera::OrbitCamera::default();
    cam.set_from_eye_target(step.camera.eye, step.camera.target, step.camera.fov_deg);
    let view_proj = cam.view_proj_matrix(aspect);

    for callout in &step.callouts {
        if callout
            .part_id
            .is_some_and(|pid| step.hidden_part_ids.contains(&pid))
        {
            continue;
        }
        let off = callout
            .part_id
            .and_then(|pid| step.part_offsets.get(&pid).copied())
            .unwrap_or_default();
        let anchor_world =
            glam::Vec3::from(callout.anchor) + glam::Vec3::new(off.dx, off.dy, off.dz);
        let Some(p0) = crate::render::gizmo::project_point(
            anchor_world,
            view_proj,
            [0.0, 0.0],
            [100.0, 100.0],
        ) else {
            continue;
        };

        let x_frac = (p0[0] + callout.label_offset_norm[0] * 100.0).clamp(3.0, 97.0) / 100.0;
        let y_frac = (p0[1] + callout.label_offset_norm[1] * 100.0).clamp(3.0, 97.0) / 100.0;
        let go_right = x_frac * 100.0 >= p0[0];
        let label = escape_typst(callout.text.trim());
        if label.is_empty() {
            continue;
        }
        let content = match callout.style {
            crate::project::CalloutStyle::Shelf => format!(
                "#box(height: 9pt, stroke: (bottom: 0.75pt + rgb(\"#111317\")), inset: (x: 2.5pt, bottom: 1pt))[#align(bottom)[#text(fill: rgb(\"#111317\"), size: 6.8pt)[{label}]]]"
            ),
            crate::project::CalloutStyle::Plain => format!(
                "#box(height: 8.5pt)[#align(horizon)[#text(fill: rgb(\"#111317\"), size: 6.8pt)[{label}]]]"
            ),
        };
        let dy_offset = match callout.style {
            crate::project::CalloutStyle::Shelf => "- 9pt",
            crate::project::CalloutStyle::Plain => "- 4.25pt",
        };
        if go_right {
            let _ = writeln!(
                out,
                "      #place(top + left, dx: size.width * {x_frac:.4}, dy: h * {y_frac:.4} {dy_offset})[{content}]"
            );
        } else {
            let inv_x = 1.0 - x_frac;
            let _ = writeln!(
                out,
                "      #place(top + right, dx: -(size.width * {inv_x:.4}), dy: h * {y_frac:.4} {dy_offset})[{content}]"
            );
        }
    }
}

fn collect_step_bom(highlighted_ids: &[u32], parts: &[PartInfo]) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for &id in highlighted_ids {
        if let Some(part) = parts.iter().find(|p| p.id == id) {
            *counts.entry(part.name.clone()).or_insert(0) += 1;
        }
    }
    counts.into_iter().collect()
}

fn escape_typst(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '#' | '*' | '_' | '$' | '\\' | '[' | ']' | '<' | '>' | '@' => {
                escaped.push('\\');
                escaped.push(ch);
            }
            _ => escaped.push(ch),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::mesh::build_test_assembly;

    #[test]
    fn typst_template_includes_header_steps_and_bom() {
        let mut project = Project::default();
        project.steps[0].highlighted_part_ids = vec![1, 3];
        project.steps[0].instructions = String::from("Install Base_Plate & Standoff #1.");
        let mesh = build_test_assembly();

        let doc = generate_typst_document(&project, &mesh.parts, "2026-12-17");
        assert!(doc.contains("Untitled Assembly"));
        assert!(doc.contains("step_01.png"));
        assert!(doc.contains("Base\\_Plate"));
        assert!(doc.contains("Standoff\\_FL"));
    }
}
