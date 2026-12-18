//! Undo/Redo snapshot history for step edits, part offsets, and visibility.

use std::collections::{HashMap, HashSet};

use crate::project::{AssemblyStep, PartOffset};

const MAX_HISTORY_ENTRIES: usize = 64;

/// Captured editor state for a single undo/redo point.
#[derive(Debug, Clone, PartialEq)]
pub struct EditorSnapshot {
    pub steps: Vec<AssemblyStep>,
    pub active_step_idx: usize,
    pub hidden_parts: HashSet<u32>,
    pub part_offsets: HashMap<u32, PartOffset>,
    pub selected_parts: Vec<u32>,
}

impl EditorSnapshot {
    /// Returns `true` when editable data changed (ignoring pure selection/step-switch changes).
    #[must_use]
    pub fn has_material_change(&self, other: &Self) -> bool {
        self.steps != other.steps
            || self.hidden_parts != other.hidden_parts
            || self.part_offsets != other.part_offsets
    }
}

/// Bounded undo/redo stack with drag/text coalescing support.
#[derive(Debug, Default)]
pub struct HistoryStack {
    undo_stack: Vec<EditorSnapshot>,
    redo_stack: Vec<EditorSnapshot>,
    pending_coalesce: Option<EditorSnapshot>,
}

impl HistoryStack {
    /// Clears all undo/redo history (e.g. when opening or importing a project).
    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.pending_coalesce = None;
    }

    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Starts or continues a coalesced interaction (e.g. gizmo drag or text edit).
    pub fn begin_coalesce(&mut self, snapshot: EditorSnapshot) {
        if self.pending_coalesce.is_none() {
            self.pending_coalesce = Some(snapshot);
        }
    }

    /// Finalizes a coalesced interaction if material state changed.
    pub fn end_coalesce(&mut self, current: &EditorSnapshot) {
        if let Some(prev) = self.pending_coalesce.take()
            && prev.has_material_change(current)
        {
            self.push_undo(prev);
        }
    }

    /// Cancels any pending coalesced snapshot (e.g. on step switch).
    pub fn cancel_coalesce(&mut self) {
        self.pending_coalesce = None;
    }

    /// Records a discrete edit immediately if material state changed.
    pub fn record_if_changed(&mut self, prev: EditorSnapshot, current: &EditorSnapshot) {
        if prev.has_material_change(current) {
            self.push_undo(prev);
        }
    }

    /// Pops the previous snapshot and pushes `current` onto the redo stack.
    pub fn undo(&mut self, current: EditorSnapshot) -> Option<EditorSnapshot> {
        self.pending_coalesce = None;
        let prev = self.undo_stack.pop()?;
        self.redo_stack.push(current);
        Some(prev)
    }

    /// Pops the next redo snapshot and pushes `current` onto the undo stack.
    pub fn redo(&mut self, current: EditorSnapshot) -> Option<EditorSnapshot> {
        self.pending_coalesce = None;
        let next = self.redo_stack.pop()?;
        self.undo_stack.push(current);
        Some(next)
    }

    fn push_undo(&mut self, snapshot: EditorSnapshot) {
        if self.undo_stack.len() >= MAX_HISTORY_ENTRIES {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(snapshot);
        self.redo_stack.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(dx: f32) -> EditorSnapshot {
        let mut part_offsets = HashMap::new();
        if dx != 0.0 {
            part_offsets.insert(
                1,
                PartOffset {
                    dx,
                    dy: 0.0,
                    dz: 0.0,
                },
            );
        }
        EditorSnapshot {
            steps: vec![AssemblyStep::new(1, "Step 01")],
            active_step_idx: 0,
            hidden_parts: HashSet::new(),
            part_offsets,
            selected_parts: vec![1],
        }
    }

    #[test]
    fn undo_redo_roundtrip_and_coalesce() {
        let mut hist = HistoryStack::default();
        hist.begin_coalesce(snap(0.0));
        hist.begin_coalesce(snap(5.0));
        hist.end_coalesce(&snap(10.0));

        assert!(hist.can_undo());
        assert!(!hist.can_redo());

        let restored = hist.undo(snap(10.0)).expect("undo snapshot");
        assert!(restored.part_offsets.is_empty());
        assert!(hist.can_redo());

        let redone = hist.redo(restored).expect("redo snapshot");
        assert_eq!(redone.part_offsets.get(&1).map(|o| o.dx), Some(10.0));
    }
}
