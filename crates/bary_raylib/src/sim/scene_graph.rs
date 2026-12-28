use crate::{CameraMode, EditorState, FreeFlying};
use bary_core::prelude::*;
use bary_input::InputState;
use bary_sim::{Camera, PlayerPosition, Propagator, World};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scene {
    MainMenu,
    ListSaves,
    Kicked,
    Settings,
    Editor(Ent),
    Free,
}

#[derive(Debug)]
pub struct PartFocusState {
    pub part_id: Ent,
    pub command_prompt: String,
}

impl PartFocusState {
    pub fn new(part_id: Ent) -> Self {
        Self {
            part_id,
            command_prompt: String::new(),
        }
    }
}

#[derive(Debug)]
pub struct LockedState {
    pub player_id: Ent,
    pub zoom: f32,
}

impl LockedState {
    pub fn new(player_id: Ent) -> Self {
        Self {
            player_id,
            zoom: 100.0,
        }
    }

    pub fn step(&mut self, input: &InputState) {
        let scale = 1.15;
        for event in input.events() {
            if let rdev::EventType::Wheel {
                delta_x: _,
                delta_y,
            } = event.event_type
            {
                if delta_y > 0 {
                    self.zoom *= scale;
                } else if delta_y < 0 {
                    self.zoom /= scale;
                }
            }
        }
    }

    fn get_orbital_camera(target: Isometry2d, parent: Option<Ent>, world: &World) -> Isometry2d {
        let Some(parent) = parent else {
            return target;
        };

        let parent = world.planets.get(parent).expect("Expected a planet");
        let delta = target - parent.pos;
        let mut ret = target;
        ret.rotation = delta.translation.to_angle() - PI_64 / 2.0;
        ret
    }

    pub fn get_camera(&self, world: &World, mode: CameraMode) -> Option<Camera> {
        let player = world.players.get(self.player_id)?;

        let iso = match &player.pos {
            PlayerPosition::Free(prop) => prop.pos(),
            PlayerPosition::Piloting(id, _) => {
                let grid = world.grids.get(*id)?;
                let mut iso = grid.centroid_isometry();
                match mode {
                    CameraMode::LockedToVehicle => {
                        iso.rotation -= PI_64 / 2.0;
                        iso
                    }
                    CameraMode::NorthAligned => {
                        iso.rotation = 0.0;
                        iso
                    }
                    CameraMode::Orbital => {
                        Self::get_orbital_camera(iso, grid.orbital_parent(), world)
                    }
                }
            }
            PlayerPosition::Attached { grid_id, pos, .. } => {
                let grid = world.grids.get(*grid_id)?;

                grid.origin() * *pos
            }
        };

        Some(Camera::new(iso, self.zoom))
    }
}

#[derive(Debug)]
pub enum SceneGraph {
    MainMenu,
    ListSaves,
    Kicked,
    Settings,
    Editor(EditorState),
    Free(FreeFlying),
    LockedToPlayer(LockedState),
}

impl SceneGraph {
    pub fn should_draw_world(&self) -> bool {
        match self {
            SceneGraph::MainMenu => true,
            SceneGraph::ListSaves => true,
            SceneGraph::Kicked => true,
            SceneGraph::Settings => true,
            SceneGraph::Editor(..) => true,
            SceneGraph::Free(..) => true,
            SceneGraph::LockedToPlayer(..) => true,
        }
    }

    pub fn handle_navigation(&mut self, nav: Scene) {
        *self = match (&self, nav) {
            (_, Scene::ListSaves) => Self::ListSaves,
            (_, Scene::Editor(id)) => Self::Editor(EditorState::new(id, Vec2::ZERO)),
            (Self::Editor(state), Scene::Free) => {
                Self::Free(FreeFlying::new(state.camera, Some(state.vehicle)))
            }
            (SceneGraph::LockedToPlayer(_pilot), Scene::Free) => {
                Self::Free(FreeFlying::new(Camera::default(), None))
            }
            (_, Scene::Free) => Self::Free(FreeFlying::at_zero()),
            (_, Scene::MainMenu) => Self::MainMenu,
            (_, Scene::Kicked) => Self::Kicked,
            (_, Scene::Settings) => Self::Settings,
        }
    }

    pub fn look_at(&mut self, id: Ent) -> bool {
        if let Self::Free(fly) = self {
            let ret = fly.follow_vehicle != Some(id);
            fly.follow_vehicle = Some(id);
            ret
        } else {
            false
        }
    }

    pub fn is_real_view(&self) -> bool {
        match self {
            Self::Free(_) => true,
            _ => false,
        }
    }

    pub fn free(&self) -> Option<&FreeFlying> {
        match self {
            Self::Free(free) => Some(free),
            _ => None,
        }
    }

    pub fn free_mut(&mut self) -> Option<&mut FreeFlying> {
        match self {
            Self::Free(free) => Some(free),
            _ => None,
        }
    }

    pub fn editor(&self) -> Option<&EditorState> {
        match self {
            Self::Editor(e) => Some(e),
            _ => None,
        }
    }

    pub fn editor_mut(&mut self) -> Option<&mut EditorState> {
        match self {
            Self::Editor(e) => Some(e),
            _ => None,
        }
    }

    pub fn camera(&self, world: &World, mode: CameraMode) -> Option<Camera> {
        match self {
            SceneGraph::MainMenu => None,
            SceneGraph::ListSaves => None,
            SceneGraph::Kicked => None,
            SceneGraph::Settings => None,
            SceneGraph::Editor(editor) => Some(editor.camera),
            SceneGraph::Free(free) => Some(free.camera),
            SceneGraph::LockedToPlayer(locked) => locked.get_camera(world, mode),
        }
    }
}
