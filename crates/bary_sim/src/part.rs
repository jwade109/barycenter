use bary_core::prelude::*;
use bary_parts::PartClassification;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize, Clone, Copy)]
pub struct Part {
    pub region: GridRegion,
    // TODO this field is kinda duplicated
    // with the prototype information.
    pub mass: Mass,
    pub layer: PartLayer,
    pub prototype: Ent,
    pub grid_id: Ent,
    pub classification: PartClassification,
    pub construction: ConstructionState,
}

#[derive(Debug, Deserialize, Serialize, Clone, Copy)]
pub struct ConstructionState {
    progress: u16,
    max: u16,
}

impl ConstructionState {
    pub fn unbuilt(max: u16) -> Self {
        Self { progress: 0, max }
    }

    pub fn built(max: u16) -> Self {
        Self { progress: max, max }
    }

    pub fn pct(&self) -> f32 {
        self.progress as f32 / self.max as f32
    }

    pub fn is_done(&self) -> bool {
        self.progress == self.max
    }

    /// Increments the build progress towards completion.
    /// Returns true if the build was just completed.
    pub fn build(&mut self) -> bool {
        if self.progress < self.max {
            self.progress += 1;
            self.progress == self.max
        } else {
            false
        }
    }

    pub fn build_all(&mut self) {
        self.progress = self.max;
    }
}
