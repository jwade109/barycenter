use std::collections::{BTreeMap, BTreeSet};

use bary_core::prelude::*;
use bary_orbital::VehicleControl;
use early_returns::ok_or_return;
use log::{info, warn};
use serde::{Deserialize, Serialize};

use crate::{
    Instruction, NOMINAL_DT, Planet, Propagator, SimulationEvent, VehicleGrid, World, build_part,
    get_primary_cpu_id, set_cpu_instruction,
};

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub enum PlayerPosition {
    /// Moving in free space
    Free(Propagator),
    /// Piloting a vehicle; physically inside the spacecraft
    Piloting(Ent, Isometry2d),
    /// attached to a grid, walking on the outside
    /// TODO snap player positions to a grid?
    Attached {
        grid_id: Ent,
        pos: Isometry2d,
        vel: Isometry2d,
    },
}

impl std::fmt::Display for PlayerPosition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlayerPosition::Attached { grid_id, .. } => {
                write!(f, "Attached to grid {grid_id}")
            }
            PlayerPosition::Free(prop) => {
                write!(f, "Flying at {}", distance_str_v(prop.pos().tr()))
            }
            PlayerPosition::Piloting(id, ..) => {
                write!(f, "Piloting grid {id}")
            }
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Player {
    pub is_connected: bool,
    pub username: String,
    pub pos: PlayerPosition,
    pub controls: Option<PlayerControls>,
    pub home_grid: Option<Ent>,
}

impl Player {
    /// Spawns a new player at the given location.
    /// In release mode, this does not check if a player
    /// already exists with the given username.
    /// To spawn a new player iff they don't already exist,
    /// use [Self::allocate].
    pub fn spawn_at(world: &mut World, username: String, pos: Isometry2d, vel: Isometry2d) -> Ent {
        debug_assert!(Player::find_by_name(world, &username).is_none());

        let prop = Propagator::new(pos, vel, None, None);

        info!("Spawning player {username}");
        let player = Player {
            is_connected: true,
            username,
            pos: PlayerPosition::Free(prop),
            controls: None,
            home_grid: None,
        };

        world.players.spawn_new(player)
    }

    /// Spawns a player attached to the given grid.
    pub fn spawn_attached(world: &mut World, username: String, grid_id: Ent) -> Ent {
        debug_assert!(world.grids.has_entity(grid_id));
        debug_assert!(Player::find_by_name(world, &username).is_none());

        info!("Spawning player {username} attached to grid {grid_id}");
        let player = Player {
            is_connected: true,
            username,
            pos: PlayerPosition::Attached {
                grid_id,
                pos: Isometry2d::ZERO,
                vel: Isometry2d::ZERO,
            },
            controls: None,
            home_grid: Some(grid_id),
        };
        world.players.spawn_new(player)
    }

    /// Sets the given player's persistent control inputs.
    /// Control inputs define how a player changes state as time
    /// advances, rather than in instantaneous events.
    /// If the player is not connected, will also mark as connected.
    pub fn set_controls(world: &mut World, id: Ent, controls: PlayerControls) -> BaryResult<()> {
        let player = world.players.try_get_mut(id)?;
        player.is_connected = true;
        player.controls = Some(controls);
        Ok(())
    }

    /// Removes a player from the world.
    pub fn despawn(world: &mut World, id: Ent) -> BaryResult<Player> {
        world.players.despawn(id)
    }

    /// Marks a player as "connected". Connected players have full agency
    /// within the simulated world.
    pub fn connect(world: &mut World, id: Ent) -> BaryResult<()> {
        let player = world.players.try_get_mut(id)?;
        player.is_connected = true;
        player.controls = None;
        Ok(())
    }

    /// Respawns the player on their home grid. If their home grid no longer
    /// exists, or if they don't have a home grid, this operation does nothing.
    pub fn respawn_at_home(world: &mut World, id: Ent) -> BaryResult<()> {
        info!("Respawning player {id}");
        let player = world.players.try_get_mut(id)?;
        let Some(home_id) = player.home_grid else {
            return Err(BaryError::Generic("Player has no home grid".into()));
        };

        if !world.grids.has_entity(home_id) {
            return Err(BaryError::EntityNotFound(home_id));
        }

        player.pos = PlayerPosition::Attached {
            grid_id: home_id,
            pos: Isometry2d::ZERO,
            vel: Isometry2d::ZERO,
        };

        Ok(())
    }

    /// Marks a player as "disconnected". Disconnected players have a reduced
    /// role in the world (and may be entirely incorporeal),
    /// but are still considered extant entities.
    pub fn disconnect(world: &mut World, id: Ent) -> BaryResult<()> {
        let player = world.players.try_get_mut(id)?;
        player.is_connected = false;
        player.controls = None;
        Ok(())
    }

    /// Allocates a new player with the given username
    /// in the world. If the player does not exist,
    /// they will be spawned afresh.
    pub fn allocate(world: &mut World, username: &str) -> Ent {
        let id = Player::find_by_name(world, username);
        if let Some(id) = id {
            id
        } else {
            let grid_id = world.grids.ids().next();
            if let Some(id) = grid_id {
                Player::spawn_attached(world, username.to_string(), id)
            } else {
                Player::spawn_at(
                    world,
                    username.to_string(),
                    Isometry2d::ZERO,
                    Isometry2d::ZERO,
                )
            }
        }
    }

    /// Finds an arbitrary player with the given username, if one exists.
    pub fn find_by_name(world: &World, username: &str) -> Option<Ent> {
        world
            .players
            .iter()
            .find_map(|(id, player)| (player.username == username).then_some(*id))
    }

    fn update_orbital_dynamics(&mut self, planets: &Components<Planet>) {
        if let PlayerPosition::Free(prop) = &mut self.pos {
            prop.propagate(planets, &self.username);
        }
    }

    fn free_update(&mut self, planets: &Components<Planet>, grids: &Components<VehicleGrid>) {
        self.update_orbital_dynamics(planets);

        let PlayerPosition::Free(prop) = &mut self.pos else {
            return;
        };

        const PLAYER_LINEAR_ACCEL: f64 = 8.0;
        const PLAYER_ANGULAR_ACCEL: f64 = 6.0;

        let ctrl = self.controls.unwrap_or_default();
        let body_fixed_dir = ctrl.to_dir();
        let world_dir = rotate_f64(body_fixed_dir, prop.pos().rotation);
        let mut acc = Isometry2d::new(
            world_dir * PLAYER_LINEAR_ACCEL,
            ctrl.a.to_i8() as f64 * PLAYER_ANGULAR_ACCEL,
        );

        if ctrl.is_relative_braking {
            // TODO(optimization)
            let mut best: Option<(f64, DVec2)> = None;
            for grid in grids.values() {
                let dist = grid.centroid_isometry().tr().distance(prop.pos().tr());
                if dist < 1000.0 {
                    if let Some(best) = &mut best {
                        if dist < best.0 {
                            *best = (dist, grid.vel().tr());
                        }
                    } else {
                        best = Some((dist, grid.vel().tr()));
                    }
                }
            }

            if let Some((_, target_vel)) = best {
                let error = target_vel - prop.vel().tr();
                acc.translation += error * 3.0
            }
        }

        if ctrl.a == JoystickPosition::Zero {
            acc.rotation = 8.0 * -prop.vel().rotation;
        }

        prop.set_accel(acc);

        let pos = prop.pos();
        let vel = prop.vel();

        _ = self.try_attach_to_nearby_grid(&grids, pos, vel);
    }

    fn piloting_update(world: &mut World, player_id: Ent) {
        let player = world.players.try_get_mut(player_id).unwrap();

        let PlayerPosition::Piloting(grid_id, _) = player.pos else {
            return;
        };

        let grid = world.grids.get(grid_id).expect("Expected a grid");
        let ctrl = player.controls.unwrap_or_default();

        let rot_vel = grid.vel().rotation;

        let cpu_id = ok_or_return!(get_primary_cpu_id(grid_id, &world.grids));
        let mut vc = VehicleControl::default();

        vc.attitude = ctrl.a.to_i8() as f64 * 100.0;

        if ctrl.is_relative_braking {
            vc.attitude = -rot_vel;
        }

        vc.plus_x.throttle = (ctrl.y.to_i8() > 0) as u8 as f32;
        vc.plus_x.use_rcs = true;

        vc.neg_x.throttle = (ctrl.y.to_i8() < 0) as u8 as f32;
        vc.neg_x.use_rcs = true;

        vc.plus_y.throttle = (ctrl.x.to_i8() > 0) as u8 as f32;
        vc.plus_y.use_rcs = true;

        vc.neg_y.throttle = (ctrl.x.to_i8() < 0) as u8 as f32;
        vc.neg_y.use_rcs = true;

        let ti = Instruction::ManualControl(vc);
        _ = set_cpu_instruction(world, cpu_id, ti);
    }

    fn attached_update(world: &mut World, player_id: Ent) {
        let player = world.players.try_get_mut(player_id).unwrap();
        let PlayerPosition::Attached { grid_id, pos, vel } = &mut player.pos else {
            return;
        };

        let grid = world.grids.get(*grid_id).expect("Expected a grid");

        let ctrl = player.controls.unwrap_or_default();
        let vel_mag = if ctrl.is_sprinting { 9.0 } else { 4.0 };
        let body_fixed_dir = ctrl.to_dir();
        let world_dir = rotate_f64(body_fixed_dir, pos.rotation);
        let target_vel = world_dir * vel_mag;

        let dv = (target_vel - vel.translation) * 0.2;
        vel.translation += dv;

        if vel.translation.length() < 1E-8 {
            vel.translation = DVec2::ZERO;
        }

        pos.translation += vel.translation * NOMINAL_DT;

        let target_rot = ctrl.a.to_i8() as f64 * 6.0;
        vel.rotation += (target_rot - vel.rotation) * 0.2;
        pos.rotation += vel.rotation * NOMINAL_DT;

        let parts_below_new_pos =
            grid.get_parts_at(PartCoord::from_meters_floored(pos.translation));

        let pos = *pos;
        let vel = *vel;

        let mut part_built = None;

        if let Some(parts) = parts_below_new_pos {
            if ctrl.is_relative_braking {
                for (_, part_id) in parts.iter() {
                    let part = world.parts.expect_mut(part_id, "Part for construction");
                    if part.construction.is_done() {
                        continue;
                    }
                    if part.construction.build() {
                        info!("Just built part: {part:?}");
                        let proto = world
                            .prototypes
                            .expect(part.prototype, "Prototype for construction");
                        dbg!(proto);
                        world.events.send(SimulationEvent::BuiltPart(part_id));
                        part_built = Some(part_id);
                    }
                    break;
                }
            }
        } else {
            player.detach(grid, pos, vel);
        }

        if let Some(part_id) = part_built {
            build_part(world, part_id).unwrap();
        }
    }

    fn update(world: &mut World, player_id: Ent) {
        let player = world.players.try_get_mut(player_id).unwrap();
        // only does anything if player is not attached to a grid
        player.free_update(&world.planets, &world.grids);
        // only does anything if player is piloting a grid
        Self::piloting_update(world, player_id);
        // only does anything if player is attached to a grid
        Self::attached_update(world, player_id);
    }

    /// Gets the nearest grid to the query position.
    /// TODO(optimization)
    fn get_nearest_grid_within(
        grids: &Components<VehicleGrid>,
        pos: DVec2,
        radius: Option<f64>,
    ) -> Option<(Ent, f64)> {
        let mut best_d = f64::INFINITY;
        let mut best_id = None;

        for (grid_id, grid) in grids.iter() {
            let dist = grid.centroid_isometry().tr().distance(pos);
            if dist < radius.unwrap_or(grid.bounding_radius() as f64)
                && dist < best_d
                && dist < radius.unwrap_or(grid.bounding_radius() as f64)
            {
                best_id = Some(*grid_id);
                best_d = dist;
            }
        }
        best_id.map(|b| (b, best_d))
    }

    fn try_attach_to_nearby_grid(
        &mut self,
        grids: &Components<VehicleGrid>,
        pos: Isometry2d,
        vel: Isometry2d,
    ) -> BaryResult<Ent> {
        let best = Self::get_nearest_grid_within(grids, pos.tr(), Some(100.0));
        if let Some((best_id, _)) = best {
            let grid = grids.get(best_id).expect("Expected a grid");
            info!("Attempting to attach to grid {best_id} {}", grid.name);

            let grid_local = grid.origin().in_frame(pos.translation);
            let p = PartCoord::from_meters_floored(grid_local);
            if grid.get_parts_at(p).is_none() {
                return Err(BaryError::NoPartsAt(p));
            }

            let translation = grid.origin().in_frame(pos.tr());
            let iso = Isometry2d::new(translation, pos.rotation - grid.pos().rotation);
            let mut dv = vel - grid.vel();
            dv.translation = rotate_f64(dv.translation, -grid.pos().rotation);
            self.pos = PlayerPosition::Attached {
                grid_id: best_id,
                pos: iso,
                vel: dv,
            };
            Ok(best_id)
        } else {
            warn!("No grid nearby!");
            Err(BaryError::Generic("Failed to enter".into()))
        }
    }

    /// Detach the player from the provided grid. `offset` and `vel` are expressed
    /// wrt the origin of the parent grid.
    fn detach(&mut self, grid: &VehicleGrid, offset: Isometry2d, mut vel: Isometry2d) {
        let dv = rotate_f64(vel.translation, grid.pos().rotation);
        vel.translation = dv;

        let com_offset = offset.translation - grid.center_of_mass;
        let added_vel = rotate_f64(
            grid.vel().rotation * com_offset,
            PI_64 / 2.0 + grid.pos().rotation,
        );
        vel.translation += added_vel;

        vel.translation += grid.vel().translation;
        vel.rotation += grid.vel().rotation;

        let prop = Propagator::new(grid.origin() * offset, vel, None, None);

        self.pos = PlayerPosition::Free(prop);
    }

    fn pilot_if_over_cpu_otherwise_detach(
        &mut self,
        grids: &Components<VehicleGrid>,
        offset: Isometry2d,
        vel: Isometry2d,
        grid_id: Ent,
    ) -> Option<()> {
        debug_assert!(grids.has_entity(grid_id));

        let grid = grids.get(grid_id)?;
        let p = PartCoord::from_meters_floored(offset.tr());
        let internal_part = grid
            .get_parts_at(p)
            .and_then(|p| p.at_layer(PartLayer::Internal));
        let is_cpu = internal_part
            .map(|id| grid.computers.contains(&id))
            .unwrap_or(false);
        if is_cpu {
            self.pos = PlayerPosition::Piloting(grid_id, offset);
        } else {
            self.detach(grid, offset, vel);
        }
        Some(())
    }

    /// Places a player in the piloting state, commanding the given
    /// grid, whether or not they are close enough to enter it.
    /// Will nonetheless fail if the grid does not exist, or
    /// if the given grid doesn't have at least one computer.
    pub(crate) fn pilot_grid_unconditionally(
        world: &mut World,
        player_id: Ent,
        grid_id: Ent,
    ) -> BaryResult<()> {
        let player = world.players.try_get_mut(player_id)?;
        let grid = world.grids.try_get(grid_id)?;
        info!("Set {} to pilot {}", player_id, grid_id);
        if grid.computers.is_empty() {
            return Err(BaryError::NoPrimaryComputer);
        }
        player.pos = PlayerPosition::Piloting(grid_id, Isometry2d::ZERO);
        Ok(())
    }

    /// Attempts to pilot the nearby grid.
    /// Fails if the player is not near a grid,
    /// or if the grid is already being piloted by another player.
    /// On success, returns the ID of the newly piloted grid.
    /// Fails if the player is already piloting a grid.
    pub(crate) fn toggle_pilot_state(world: &mut World, player_id: Ent) -> BaryResult<Ent> {
        let player = world.players.try_get_mut(player_id)?;

        match player.pos {
            PlayerPosition::Free(prop) => {
                player.try_attach_to_nearby_grid(&world.grids, prop.pos(), prop.vel())
            }
            PlayerPosition::Piloting(id, offset) => {
                player.pos = PlayerPosition::Attached {
                    grid_id: id,
                    pos: offset,
                    vel: Isometry2d::ZERO,
                };
                Ok(id)
            }
            PlayerPosition::Attached { grid_id, pos, vel } => {
                player.pilot_if_over_cpu_otherwise_detach(&world.grids, pos, vel, grid_id);
                Ok(grid_id)
            }
        }
    }

    /// Updates all players.
    pub(crate) fn update_all(world: &mut World) {
        // TODO(gross) making a vector for every player??
        // this is borrow checker crap
        let keys: Vec<Ent> = world.players.ids().collect();
        for player_id in keys {
            Player::update(world, player_id);
        }
    }
}

#[derive(Debug, Default, Clone, Copy, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum JoystickPosition {
    Negative,
    #[default]
    Zero,
    Positive,
}

impl JoystickPosition {
    pub fn to_i8(&self) -> i8 {
        match self {
            Self::Negative => -1,
            Self::Zero => 0,
            Self::Positive => 1,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlayerControls {
    pub x: JoystickPosition,
    pub y: JoystickPosition,
    pub a: JoystickPosition,
    pub is_relative_braking: bool,
    pub is_sprinting: bool,
}

impl PlayerControls {
    pub fn to_dir(&self) -> DVec2 {
        let x = self.x.to_i8();
        let y = self.y.to_i8();

        DVec2::new(x as f64, y as f64).normalize_or_zero()
    }
}
