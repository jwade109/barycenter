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
    pub progress: u8,
}
