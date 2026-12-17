//! CAD import, assembly hierarchy, and geometry caching subsystem.

pub mod importer;
pub mod pcache;

use std::collections::HashSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Node in the CAD assembly hierarchy tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssemblyNode {
    pub id: u32,
    pub name: String,
    /// `Some(part_id)` for leaf parts; `None` for assemblies/sub-assemblies.
    pub part_id: Option<u32>,
    pub children: Vec<AssemblyNode>,
}

/// Flattened row used by the virtualized tree widget (`ScrollArea::show_rows`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlatTreeRow {
    pub node_id: u32,
    pub depth: usize,
    pub name: String,
    pub part_id: Option<u32>,
    pub has_children: bool,
    pub is_expanded: bool,
}

/// Request sent to the background CAD import worker (Stage 4).
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct CadImportRequest {
    pub step_path: PathBuf,
    pub cache_path: PathBuf,
}

/// Builds the hierarchical assembly tree matching `render::mesh::build_test_assembly()`.
#[must_use]
pub fn build_test_tree() -> AssemblyNode {
    AssemblyNode {
        id: 100,
        name: String::from("Test_Enclosure_Assy"),
        part_id: None,
        children: vec![
            AssemblyNode {
                id: 1,
                name: String::from("Base_Plate"),
                part_id: Some(1),
                children: Vec::new(),
            },
            AssemblyNode {
                id: 2,
                name: String::from("Top_Cover_Stepped"),
                part_id: Some(2),
                children: Vec::new(),
            },
            AssemblyNode {
                id: 101,
                name: String::from("Fasteners_SubAssy"),
                part_id: None,
                children: vec![
                    AssemblyNode {
                        id: 3,
                        name: String::from("Standoff_FL"),
                        part_id: Some(3),
                        children: Vec::new(),
                    },
                    AssemblyNode {
                        id: 4,
                        name: String::from("Standoff_FR"),
                        part_id: Some(4),
                        children: Vec::new(),
                    },
                    AssemblyNode {
                        id: 5,
                        name: String::from("Standoff_RL"),
                        part_id: Some(5),
                        children: Vec::new(),
                    },
                    AssemblyNode {
                        id: 6,
                        name: String::from("Standoff_RR"),
                        part_id: Some(6),
                        children: Vec::new(),
                    },
                ],
            },
        ],
    }
}

/// Flattens visible tree nodes according to expansion state and search filter.
#[must_use]
pub fn flatten_tree(
    root: &AssemblyNode,
    expanded: &HashSet<u32>,
    filter: &str,
) -> Vec<FlatTreeRow> {
    let query = filter.trim().to_lowercase();
    let mut out = Vec::new();
    collect_rows(root, 0, expanded, &query, &mut out);
    out
}

fn collect_rows(
    node: &AssemblyNode,
    depth: usize,
    expanded: &HashSet<u32>,
    query: &str,
    out: &mut Vec<FlatTreeRow>,
) -> bool {
    let self_matches = query.is_empty() || node.name.to_lowercase().contains(query);
    let is_expanded = !query.is_empty() || expanded.contains(&node.id);

    let start_len = out.len();
    out.push(FlatTreeRow {
        node_id: node.id,
        depth,
        name: node.name.clone(),
        part_id: node.part_id,
        has_children: !node.children.is_empty(),
        is_expanded,
    });

    let mut any_child_matches = false;
    if is_expanded || !query.is_empty() {
        for child in &node.children {
            if collect_rows(child, depth + 1, expanded, query, out) {
                any_child_matches = true;
            }
        }
    }

    if self_matches || any_child_matches {
        true
    } else {
        out.truncate(start_len);
        false
    }
}

/// Collects all leaf `part_id` values under `node` (inclusive).
pub fn collect_descendant_parts(node: &AssemblyNode, out: &mut Vec<u32>) {
    if let Some(pid) = node.part_id {
        out.push(pid);
    }
    for child in &node.children {
        collect_descendant_parts(child, out);
    }
}

/// Finds a node by `node_id` in the assembly tree.
#[must_use]
pub fn find_node(root: &AssemblyNode, node_id: u32) -> Option<&AssemblyNode> {
    if root.id == node_id {
        return Some(root);
    }
    for child in &root.children {
        if let Some(found) = find_node(child, node_id) {
            return Some(found);
        }
    }
    None
}

/// Expands all ancestor nodes leading to `target_part_id` so it becomes visible in the tree.
pub fn expand_ancestors_for_part(
    node: &AssemblyNode,
    target_part_id: u32,
    expanded: &mut HashSet<u32>,
) -> bool {
    if node.part_id == Some(target_part_id) {
        return true;
    }
    for child in &node.children {
        if expand_ancestors_for_part(child, target_part_id, expanded) {
            expanded.insert(node.id);
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flatten_and_filter_respect_hierarchy() {
        let root = build_test_tree();
        let mut expanded = HashSet::from([100]);
        let rows = flatten_tree(&root, &expanded, "");
        assert_eq!(rows.len(), 4); // root + Base_Plate + Top_Cover + Fasteners_SubAssy

        let filtered = flatten_tree(&root, &expanded, "standoff");
        assert_eq!(filtered.len(), 6); // root + Fasteners_SubAssy + 4 standoffs

        assert!(expand_ancestors_for_part(&root, 4, &mut expanded));
        assert!(expanded.contains(&101));
    }
}
