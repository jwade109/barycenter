use crate::backend::{Backend, BackendEvent};
use bary_core::prelude::{Ent, Isometry2d, WallTimer};
use bary_ipc::*;
use bary_sim::*;
use log::*;

pub struct SinglePlayerBackend {
    username: String,
    world: World,
    sim_speed: u32,
    allocated_player_id: Option<Ent>,
    events: Vec<BackendEvent>,
    step_timer: WallTimer,
}

impl SinglePlayerBackend {
    pub fn new(username: String, world: World) -> Self {
        Self {
            username,
            world,
            sim_speed: 1,
            allocated_player_id: None,
            events: Vec::new(),
            step_timer: WallTimer::hz(50),
        }
    }

    fn append_event(&mut self, msg: impl Into<BackendEvent>) {
        self.events.push(msg.into());
    }

    fn allocate_player(&mut self) {
        self.allocated_player_id = Some(Player::allocate(&mut self.world, &self.username));
    }
}

impl Backend for SinglePlayerBackend {
    fn world(&self) -> &World {
        &self.world
    }

    fn request_delta(&mut self, delta: WorldDelta) {
        _ = apply_delta(&mut self.world, delta);
    }

    fn load_save(&mut self, path: String) {
        match load_world(&path) {
            Ok(world) => {
                self.world = world;
            }
            Err(e) => {
                error!("Failed to load world: {e}");
            }
        }

        self.allocate_player();

        self.append_event(ServerResponse::HaveNewSave);
        self.append_event(BackendEvent::FinishedWorldDownload(path));
    }

    fn set_sim_speed(&mut self, speed: u32) {
        self.sim_speed = speed;
    }

    fn decrease_sim_speed(&mut self) {
        if self.sim_speed > 0 {
            self.sim_speed -= 1;
        }
    }

    fn reset_sim_speed(&mut self) {
        self.sim_speed = 1;
    }

    fn increase_sim_speed(&mut self) {
        self.sim_speed += 1;
    }

    fn request_world_download(&mut self) {}

    fn network(&self) -> Option<&ClientNode> {
        None
    }

    fn username(&self) -> &String {
        &self.username
    }

    fn allocated_player_id(&self) -> Option<Ent> {
        self.allocated_player_id
    }

    fn update(&mut self) -> Vec<BackendEvent> {
        if self.step_timer.tick() {
            for _ in 0..self.sim_speed {
                _ = apply_delta(&mut self.world, WorldDelta::PhysicsTick);
                let events = self.world.events.drain();
                if !events.is_empty() {
                    self.events.extend(
                        events
                            .into_iter()
                            .map(|s| ServerResponse::Simulation(s).into()),
                    );
                }
            }
        }

        std::mem::take(&mut self.events)
    }
}
