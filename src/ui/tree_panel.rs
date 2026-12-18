//! Virtualized left-hand Assembly Tree panel (`ScrollArea::show_rows` for 10,000+ nodes).

use std::collections::HashSet;

use egui::{Align, Layout, Pos2, RichText, ScrollArea, Stroke, TextEdit, Ui, vec2};

use crate::cad::{AssemblyNode, collect_descendant_parts, find_node, flatten_tree};
use crate::i18n::I18n;
use crate::ui::theme::{Theme, section_header};

/// Mutable UI state for the assembly tree panel.
#[derive(Debug)]
pub struct TreePanelState {
    pub search_query: String,
    pub expanded_nodes: HashSet<u32>,
    pub scroll_to_part: Option<u32>,
    pub selection_from_tree: bool,
}

impl Default for TreePanelState {
    fn default() -> Self {
        Self {
            search_query: String::new(),
            expanded_nodes: HashSet::from([100, 101]),
            scroll_to_part: None,
            selection_from_tree: false,
        }
    }
}

/// Renders the Assembly Tree panel and syncs selection/visibility with 3D state.
#[allow(clippy::too_many_arguments)]
pub fn render_tree_panel(
    ui: &mut Ui,
    theme: &Theme,
    i18n: &I18n,
    root: &AssemblyNode,
    tree_state: &mut TreePanelState,
    selected_parts: &mut Vec<u32>,
    hidden_parts: &mut HashSet<u32>,
    part_count: usize,
    triangle_count: usize,
) {
    section_header(ui, theme, i18n.t("panels.assembly_tree"));
    ui.add_space(theme.spacing.xs);

    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .add_enabled(!tree_state.search_query.is_empty(), egui::Button::new("x"))
                .clicked()
            {
                tree_state.search_query.clear();
            }
            ui.add(
                TextEdit::singleline(&mut tree_state.search_query)
                    .desired_width(f32::INFINITY)
                    .hint_text(i18n.t("tree.search_placeholder")),
            );
        });
    });

    ui.add_space(theme.spacing.xs);
    if ui
        .add_enabled(
            !hidden_parts.is_empty(),
            egui::Button::new(i18n.t("tree.show_all_hidden")),
        )
        .clicked()
    {
        hidden_parts.clear();
    }

    ui.add_space(theme.spacing.xs);
    ui.separator();

    let rows = flatten_tree(root, &tree_state.expanded_nodes, &tree_state.search_query);
    let row_height = ui.text_style_height(&egui::TextStyle::Body) + theme.spacing.xs * 2.0;
    let footer_height = ui.text_style_height(&egui::TextStyle::Small) + theme.spacing.md;
    let list_height = (ui.available_height() - footer_height).max(80.0);

    let mut scroll = ScrollArea::vertical()
        .max_height(list_height)
        .auto_shrink([false, false]);
    if let Some(target_part) = tree_state.scroll_to_part.take()
        && let Some(row_idx) = rows.iter().position(|r| r.part_id == Some(target_part))
    {
        let target_y = (row_idx as f32 * row_height - list_height * 0.35).max(0.0);
        scroll = scroll.vertical_scroll_offset(target_y);
    }

    scroll.show_rows(ui, row_height, rows.len(), |ui, row_range| {
        for row in &rows[row_range] {
            render_tree_row(
                ui,
                theme,
                root,
                row,
                row_height,
                tree_state,
                selected_parts,
                hidden_parts,
            );
        }
    });

    ui.separator();
    ui.label(
        RichText::new(format!(
            "{}: {}  |  {}: {}",
            i18n.t("tree.parts_label"),
            part_count,
            i18n.t("tree.tris_label"),
            triangle_count
        ))
        .monospace()
        .color(theme.colors.text_muted),
    );
}

#[allow(clippy::too_many_arguments)]
fn render_tree_row(
    ui: &mut Ui,
    theme: &Theme,
    root: &AssemblyNode,
    row: &crate::cad::FlatTreeRow,
    row_height: f32,
    tree_state: &mut TreePanelState,
    selected_parts: &mut Vec<u32>,
    hidden_parts: &mut HashSet<u32>,
) {
    let is_selected = row.part_id.is_some_and(|pid| selected_parts.contains(&pid));
    let is_hidden = is_row_hidden(root, row, hidden_parts);

    let bg_color = if is_selected {
        theme.colors.bg_active
    } else {
        theme.colors.bg_panel
    };

    let (row_rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), row_height),
        egui::Sense::hover(),
    );
    if is_selected || ui.rect_contains_pointer(row_rect) {
        let fill = if is_selected {
            bg_color
        } else {
            theme.colors.bg_hover
        };
        ui.painter().rect_filled(row_rect, theme.rounding.sm, fill);
    }

    for depth in 0..row.depth {
        let gx = row_rect.min.x
            + theme.spacing.xs
            + (depth as f32) * theme.spacing.tree_indent
            + theme.spacing.sm;
        ui.painter().line_segment(
            [Pos2::new(gx, row_rect.min.y), Pos2::new(gx, row_rect.max.y)],
            Stroke::new(1.0_f32, theme.colors.border_subtle),
        );
    }

    let mut child_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(row_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child_ui.set_clip_rect(row_rect);
    child_ui.add_space(theme.spacing.xs + (row.depth as f32) * theme.spacing.tree_indent);

    // Visibility toggle (vector indicator — font-independent)
    let vis_color = if is_hidden {
        theme.colors.text_muted
    } else {
        theme.colors.text_secondary
    };
    let (vis_rect, vis_resp) = child_ui.allocate_exact_size(
        vec2(theme.spacing.md, theme.spacing.md),
        egui::Sense::click(),
    );
    if is_hidden {
        child_ui
            .painter()
            .circle_stroke(vis_rect.center(), 3.5, Stroke::new(1.2_f32, vis_color));
    } else {
        child_ui
            .painter()
            .circle_filled(vis_rect.center(), 3.5, vis_color);
    }
    if vis_resp.clicked() {
        toggle_node_visibility(root, row, hidden_parts, is_hidden);
    }

    // Expand/collapse vector triangle for assemblies
    if row.has_children {
        let (arrow_rect, arrow_resp) = child_ui.allocate_exact_size(
            vec2(theme.spacing.md, theme.spacing.md),
            egui::Sense::click(),
        );
        draw_tree_chevron(
            &child_ui,
            arrow_rect.center(),
            row.is_expanded,
            theme.colors.text_secondary,
        );
        if arrow_resp.clicked() {
            if tree_state.expanded_nodes.contains(&row.node_id) {
                tree_state.expanded_nodes.remove(&row.node_id);
            } else {
                tree_state.expanded_nodes.insert(row.node_id);
            }
        }
    } else {
        child_ui.add_space(theme.spacing.md);
    }

    let label_color = if is_hidden {
        theme.colors.text_muted
    } else if is_selected {
        theme.colors.text_primary
    } else {
        theme.colors.text_secondary
    };

    let label_resp =
        child_ui.add(egui::Button::new(RichText::new(&row.name).color(label_color)).frame(false));
    if label_resp.clicked() {
        tree_state.selection_from_tree = true;
        let ctrl = ui.input(|i| i.modifiers.ctrl);
        if let Some(pid) = row.part_id {
            if ctrl {
                if let Some(pos) = selected_parts.iter().position(|&id| id == pid) {
                    selected_parts.remove(pos);
                } else {
                    selected_parts.push(pid);
                }
            } else {
                selected_parts.clear();
                selected_parts.push(pid);
            }
        } else if let Some(node) = find_node(root, row.node_id) {
            let mut ids = Vec::new();
            collect_descendant_parts(node, &mut ids);
            if !ctrl {
                selected_parts.clear();
            }
            for id in ids {
                if !selected_parts.contains(&id) {
                    selected_parts.push(id);
                }
            }
        }
    }
}

fn is_row_hidden(
    root: &AssemblyNode,
    row: &crate::cad::FlatTreeRow,
    hidden_parts: &HashSet<u32>,
) -> bool {
    if let Some(pid) = row.part_id {
        return hidden_parts.contains(&pid);
    }
    let Some(node) = find_node(root, row.node_id) else {
        return false;
    };
    let mut ids = Vec::new();
    collect_descendant_parts(node, &mut ids);
    !ids.is_empty() && ids.iter().all(|id| hidden_parts.contains(id))
}

fn toggle_node_visibility(
    root: &AssemblyNode,
    row: &crate::cad::FlatTreeRow,
    hidden_parts: &mut HashSet<u32>,
    currently_hidden: bool,
) {
    let mut ids = Vec::new();
    if let Some(pid) = row.part_id {
        ids.push(pid);
    } else if let Some(node) = find_node(root, row.node_id) {
        collect_descendant_parts(node, &mut ids);
    }
    for id in ids {
        if currently_hidden {
            hidden_parts.remove(&id);
        } else {
            hidden_parts.insert(id);
        }
    }
}

fn draw_tree_chevron(ui: &Ui, center: Pos2, expanded: bool, color: egui::Color32) {
    let pts = if expanded {
        vec![
            Pos2::new(center.x - 3.5, center.y - 2.0),
            Pos2::new(center.x + 3.5, center.y - 2.0),
            Pos2::new(center.x, center.y + 3.0),
        ]
    } else {
        vec![
            Pos2::new(center.x - 2.0, center.y - 3.5),
            Pos2::new(center.x + 3.0, center.y),
            Pos2::new(center.x - 2.0, center.y + 3.5),
        ]
    };
    ui.painter()
        .add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}
