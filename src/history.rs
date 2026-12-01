//! Undo and redo of topology edits, as snapshots.
//!
//! The app never records commands: once per frame, when nothing is being dragged or typed,
//! it hands the current topology to [`History::commit`], which keeps the previous one if
//! they differ. So a drag is one step, a value typed in the configuration window is one
//! step, and every way of editing (canvas, menus, shortcuts) is covered without extra code.
//! Pings, ARP caches and MAC tables are simulation state, not topology: they are not undone.

use crate::model::Topology;

/// Steps kept; older ones are dropped.
const LIMIT: usize = 100;

pub struct History {
    undo: Vec<Topology>,
    redo: Vec<Topology>,
    /// The topology as of the last committed step.
    committed: Topology,
}

impl History {
    pub fn new(topo: &Topology) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            committed: topo.clone(),
        }
    }

    /// Forget everything: a file was opened or a new one started.
    pub fn reset(&mut self, topo: &Topology) {
        *self = Self::new(topo);
    }

    /// Records `topo` as a new step if it differs from the last one. Returns true when it did.
    pub fn commit(&mut self, topo: &Topology) -> bool {
        if *topo == self.committed {
            return false;
        }
        let previous = std::mem::replace(&mut self.committed, topo.clone());
        self.undo.push(previous);
        if self.undo.len() > LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        true
    }

    pub fn can_undo(&self, current: &Topology) -> bool {
        !self.undo.is_empty() || *current != self.committed
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The topology before the last step (an edit still in progress counts as a step).
    pub fn undo(&mut self, current: &Topology) -> Option<Topology> {
        self.commit(current);
        let previous = self.undo.pop()?;
        let now = std::mem::replace(&mut self.committed, previous.clone());
        self.redo.push(now);
        Some(previous)
    }

    /// The topology the last undo went back from.
    pub fn redo(&mut self, current: &Topology) -> Option<Topology> {
        if *current != self.committed {
            // Edited since the undo: that edit is the newest step, nothing to redo.
            self.commit(current);
            return None;
        }
        let next = self.redo.pop()?;
        let now = std::mem::replace(&mut self.committed, next.clone());
        self.undo.push(now);
        Some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::DeviceKind;

    #[test]
    fn undo_then_redo_gives_back_the_same_topology() {
        let mut t = Topology::default();
        let mut h = History::new(&t);
        t.add_device(DeviceKind::Pc, [0.0, 0.0]);
        h.commit(&t);
        let one = t.clone();
        t.add_device(DeviceKind::Switch, [50.0, 0.0]);
        h.commit(&t);
        let two = t.clone();

        let back = h.undo(&t).unwrap();
        assert_eq!(back, one);
        let back = h.undo(&back).unwrap();
        assert_eq!(back, Topology::default());
        assert!(h.undo(&back).is_none());
        let fwd = h.redo(&back).unwrap();
        assert_eq!(fwd, one);
        assert_eq!(h.redo(&fwd).unwrap(), two);
    }

    #[test]
    fn a_new_edit_after_undo_drops_the_redo_steps() {
        let mut t = Topology::default();
        let mut h = History::new(&t);
        t.add_device(DeviceKind::Pc, [0.0, 0.0]);
        h.commit(&t);
        let mut back = h.undo(&t).unwrap();
        back.add_device(DeviceKind::Router, [0.0, 0.0]);
        assert!(h.redo(&back).is_none());
        assert!(!h.can_redo());
    }
}
