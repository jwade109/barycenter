use bary_core::prelude::*;
use bary_orbital::SparseOrbit;
use bary_parts::*;
use early_returns::some_or_continue;
use log::{debug, error, info, warn};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::{NOMINAL_DT, Part, Planet, RadioTransmission, World, insert_part, insert_pipe_at_c};

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum PropagatorType {
    Numerical,
    Keplerian,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct VehicleGrid {
    pub name: String,
    pub blueprint: Option<BlueprintId>,
    pub parts_mass: Mass,
    pub center_of_mass: DVec2,
    pub particle_location: Isometry2d,
    pub velocity: Isometry2d,
    pub body_frame_forces: Isometry2d,
    pub parts: BTreeSet<Ent>,
    pub thrusters: BTreeSet<Ent>,
    pub computers: BTreeSet<Ent>,
    pub lights: BTreeSet<Ent>,
    pub pipes: BTreeSet<Ent>,
    /// Lower bound is inclusive; upper is exclusive.
    /// Extent is upper minus lower. An empty grid
    /// will have zero extent.
    pub vehicle_bounds: (IVec2, IVec2),

    // TODO this is not tested in any way.
    occupancy: BTreeMap<(i32, i32), PartOccupancy>,
    pub orbital_parent: Option<Ent>,

    pub(crate) transmission_inbox: VecDeque<RadioTransmission>,
    pub(crate) controlled_by: Option<String>,

    pub orbit: Option<SparseOrbit>,
    pub(crate) propagator: PropagatorType,
    pub(crate) orbit_delta: Nanotime,
}

impl VehicleGrid {
    pub fn empty() -> Self {
        Self::with_name("", None)
    }

    pub fn can_insert_part(&self, pl: GridRegion, layer: PartLayer) -> bool {
        for cell in pl.cells() {
            if let Some(occ) = self.get_parts_at(cell)
                && occ.at_layer(layer).is_some()
            {
                return false;
            }
        }
        true
    }

    pub fn occupied_cells(&self) -> impl Iterator<Item = PartCoord> {
        self.occupancy.keys().map(|k| (*k).into())
    }

    pub fn occupants(&self) -> impl Iterator<Item = &PartOccupancy> {
        self.occupancy.values()
    }

    pub fn origin(&self) -> Isometry2d {
        self.particle_location.offset(-self.center_of_mass)
    }

    pub fn receive_transmission(&mut self, rt: RadioTransmission) {
        self.transmission_inbox.push_back(rt);
        if self.transmission_inbox.len() > 20 {
            self.transmission_inbox.pop_front();
        }
    }

    pub fn with_name(name: impl Into<String>, bp_id: Option<BlueprintId>) -> Self {
        VehicleGrid {
            name: name.into(),
            blueprint: bp_id,
            parts_mass: Mass::ZERO,
            center_of_mass: DVec2::ZERO,
            particle_location: Isometry2d::ZERO,
            velocity: Isometry2d::ZERO,
            body_frame_forces: Isometry2d::ZERO,
            parts: BTreeSet::new(),
            thrusters: BTreeSet::new(),
            computers: BTreeSet::new(),
            lights: BTreeSet::new(),
            pipes: BTreeSet::new(),
            vehicle_bounds: (IVec2::ZERO, IVec2::ZERO),
            occupancy: BTreeMap::new(),
            orbital_parent: None,
            transmission_inbox: VecDeque::new(),
            controlled_by: None,
            orbit: None,
            propagator: PropagatorType::Numerical,
            orbit_delta: Nanotime::ZERO,
        }
    }

    pub fn parts_mass(&self) -> Mass {
        self.parts_mass
    }

    pub fn centroid(&self) -> DVec2 {
        let lower = PartCoord::new(self.vehicle_bounds.0).to_meters().as_dvec2();
        let upper = PartCoord::new(self.vehicle_bounds.1).to_meters().as_dvec2();
        (upper + lower) / 2.0
    }

    pub fn centroid_isometry(&self) -> Isometry2d {
        let c = self.centroid();
        let origin = self.origin();
        origin.offset(c)
    }

    pub fn linear_acceleration(&self) -> DVec2 {
        self.body_frame_forces.translation / self.parts_mass.to_kg_f64()
    }

    pub fn angular_acceleration(&self) -> f64 {
        let moment_of_inertia = self.parts_mass.to_kg_f64() * 10.0;
        self.body_frame_forces.rotation / moment_of_inertia
    }

    /// The radius of a circle which is guaranteed to contain the entire
    /// grid. Might be a little bigger.
    pub fn bounding_radius(&self) -> f32 {
        let half_dims = self.dims().to_meters() / 2.0;
        half_dims.length() * 1.03
    }

    /// The radius within which collisions might occur.
    pub fn collision_radius(&self) -> f32 {
        self.bounding_radius() / 2.0
    }

    pub fn dims(&self) -> PartCoord {
        PartCoord::new(self.vehicle_bounds.1 - self.vehicle_bounds.0)
    }

    /// TODO test this.
    pub fn get_parts_at(&self, p: PartCoord) -> Option<&PartOccupancy> {
        let p = (p.0.x, p.0.y);
        self.occupancy.get(&p)
    }

    pub fn update_bounds(&mut self) {
        let mut bounds: Option<(IVec2, IVec2)> = None;
        for cell in self.occupancy.keys() {
            let lower = IVec2::new(cell.0, cell.1);
            let upper = lower + IVec2::ONE;
            if let Some(c) = &mut bounds {
                c.0.x = c.0.x.min(lower.x);
                c.0.y = c.0.y.min(lower.y);
                c.1.x = c.1.x.max(upper.x);
                c.1.y = c.1.y.max(upper.y);
            } else {
                bounds = Some((lower, upper));
            }
        }
        self.vehicle_bounds = bounds.unwrap_or((IVec2::ZERO, IVec2::ZERO));
    }

    pub fn mark_occupied(&mut self, region: GridRegion, layer: PartLayer, id: Ent) {
        for cell in region.cells() {
            let key = (cell.0.x, cell.0.y);
            self.occupancy
                .entry(key)
                .and_modify(|e| {
                    e.mark(layer, id);
                })
                .or_insert({
                    let mut occ = PartOccupancy::default();
                    occ.mark(layer, id);
                    occ
                });
        }
        self.parts.insert(id);
        self.update_bounds();
    }

    pub fn remove_from_index(&mut self, id: Ent) {
        for occ in self.occupancy.values_mut() {
            occ.remove(id);
        }

        self.occupancy.retain(|_, e| e.has_any());

        self.parts.retain(|e| *e != id);
        self.thrusters.retain(|e| *e != id);
        self.computers.retain(|e| *e != id);
        self.lights.retain(|e| *e != id);
        self.update_bounds();
    }

    pub fn calculate_islands(&self) -> Vec<BTreeSet<Ent>> {
        let mut unvisited = BTreeSet::new();

        for key in self.occupancy.keys() {
            unvisited.insert(*key);
        }

        let get_neighbors = |(x, y): (i32, i32)| [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)];

        let mut ret = Vec::new();

        while let Some(seed) = unvisited.first().cloned() {
            let mut parts = BTreeSet::new();

            let mut open_set: BTreeSet<(i32, i32)> = [seed].into();
            let mut closed_set = BTreeSet::new();
            while let Some(current) = open_set.pop_first() {
                if closed_set.contains(&current) {
                    continue;
                }
                closed_set.insert(current);
                if !unvisited.contains(&current) {
                    continue;
                };
                unvisited.remove(&current);

                if let Some(occ) = self.occupancy.get(&current) {
                    for (_, id) in occ.iter() {
                        parts.insert(id);
                    }
                }

                for n in get_neighbors(current) {
                    open_set.insert(n);
                }
            }

            ret.push(parts);
        }

        ret.sort_by_key(|e| -(e.len() as i32));

        ret
    }

    pub(crate) fn propagate_gravity(world: &mut World) {
        for grid in world.grids.values_mut() {
            match grid.propagator {
                PropagatorType::Keplerian => {
                    let parent = grid.orbital_parent.unwrap();
                    let parent = world.planets.get(parent).unwrap();
                    let dt = Nanotime::millis(1000 / 50);
                    grid.orbit_delta += dt;
                    if let Some(orbit) = grid.orbit {
                        match orbit.pv(grid.orbit_delta) {
                            Ok(pv) => {
                                grid.particle_location.translation =
                                    pv.pos + parent.pos.translation;
                                grid.velocity.translation = pv.vel + parent.vel.translation;
                            }
                            Err(uldata) => {
                                log::error!("Failed to get orbit PV: {uldata:?}");
                                grid.propagator = PropagatorType::Numerical;
                            }
                        }
                    }
                }
                PropagatorType::Numerical => {
                    let planet_id = some_or_continue!(grid.orbital_parent);
                    let planet = some_or_continue!(world.planets.get(planet_id));
                    let v = grid.particle_location.translation - planet.pos.translation;
                    let accel = planet.gravity(v);
                    grid.velocity.translation += accel * NOMINAL_DT;

                    let pos = grid.particle_location.tr() - planet.pos.tr();
                    let vel = grid.velocity.tr() - planet.vel.tr();

                    if let Some(orbit) =
                        SparseOrbit::from_pv((pos, vel), planet.body, Nanotime::zero())
                    {
                        grid.orbit_delta = Nanotime::ZERO;
                        grid.orbit = Some(orbit);
                        grid.propagator = PropagatorType::Keplerian;
                        log::info!("Switching to keplerian propagator")
                    }
                }
            }
        }
    }

    pub(crate) fn handle_collisions(world: &mut World) {
        let mut collisions = Vec::new();
        // TODO(optimization) need a spatial data structure
        // for grids!

        // note: keplerian propagators do not participate in collisions (yet)

        for (a_id, first) in world.grids.iter() {
            if first.propagator == PropagatorType::Keplerian {
                continue;
            }

            for (b_id, second) in world.grids.iter() {
                if b_id <= a_id {
                    continue;
                }

                if second.propagator == PropagatorType::Keplerian {
                    continue;
                }

                let r1 = first.bounding_radius() as f64 / 2.0;
                let r2 = second.bounding_radius() as f64 / 2.0;

                let collision_distance = r1 + r2;

                let p = first.centroid_isometry().tr();
                let q = second.centroid_isometry().tr();
                let r = q - p;

                let u = first.velocity.tr();
                let v = second.velocity.tr();
                let w = v - u;

                let moving_towards = w.dot(r) < 0.0;

                let close_enough = r.length_squared() < collision_distance.powi(2);

                if close_enough && moving_towards {
                    let info = CollisionInfo {
                        primary: *a_id,
                        secondary: *b_id,
                        primary_mass: first.parts_mass(),
                        secondary_mass: second.parts_mass(),
                        primary_pos: p,
                        secondary_pos: q,
                        delta_pos: r,
                        primary_vel: u,
                        secondary_vel: v,
                        delta_vel: w,
                    };

                    collisions.push(info);
                }
            }
        }

        for col in collisions {
            let grid = world.grids.try_get_mut(col.primary).unwrap();
            grid.velocity.translation += col.delta_vel;
            let grid = world.grids.try_get_mut(col.secondary).unwrap();
            grid.velocity.translation -= col.delta_vel;
            warn!("Collision: {col:?}");
        }
    }

    pub(crate) fn despawn(world: &mut World, grid_id: Ent) -> BaryResult<()> {
        let grid = world.grids.despawn(grid_id)?;
        for id in grid.parts {
            world.parts.despawn(id)?;
        }
        for id in grid.thrusters {
            world.thrusters.despawn(id)?;
        }
        for id in grid.computers {
            world.computers.despawn(id)?;
        }
        for id in grid.lights {
            world.lights.despawn(id)?;
        }
        for id in grid.pipes {
            world.pipes.despawn(id)?;
        }
        Ok(())
    }

    pub(crate) fn set_propagator(
        world: &mut World,
        grid_id: Ent,
        propagator: PropagatorType,
    ) -> BaryResult<()> {
        let grid = world.grids.try_get_mut(grid_id)?;
        grid.propagator = propagator;
        Ok(())
    }

    pub(crate) fn time_warp(grid: &mut Self, planets: &Components<Planet>, delta_time: Nanotime) {
        if grid.propagator != PropagatorType::Keplerian {
            return;
        }

        let Some(orbit) = grid.orbit else {
            return;
        };
        let Some(parent) = grid.orbital_parent else {
            return;
        };

        let planet = planets.get(parent).unwrap();

        grid.orbit_delta += delta_time;

        let Ok(pv) = orbit.pv(grid.orbit_delta) else {
            log::error!("Failed to propagate orbit");
            return;
        };

        grid.particle_location.translation = pv.pos + planet.pos.translation;
        grid.velocity.translation = pv.vel + planet.vel.translation;
    }

    pub(crate) fn update_grid_physical_props(
        grid: &mut VehicleGrid,
        parts: &mut Components<Part>,
    ) -> BaryResult<()> {
        grid.occupancy.clear();
        grid.update_bounds();

        for part_id in grid.parts.clone() {
            let part = parts.try_get_mut(part_id)?;
            grid.mark_occupied(part.region, part.layer, part_id);
        }

        let old_com = grid.center_of_mass;

        let (mass, com) = Self::get_physical_props(grid, parts)?;

        let delta = com - old_com;

        grid.particle_location.translation += rotate_f64(delta, grid.particle_location.rotation);
        grid.parts_mass = mass;
        grid.center_of_mass = com;

        Ok(())
    }

    pub(crate) fn get_physical_props(
        grid: &VehicleGrid,
        parts: &Components<Part>,
    ) -> BaryResult<(Mass, DVec2)> {
        let mut total_mass = Mass::ZERO;
        for part_id in &grid.parts {
            let part = parts.try_get(*part_id)?;
            total_mass += part.mass;
        }
        let mut com = DVec2::ZERO;
        for part_id in &grid.parts {
            let part = parts.try_get(*part_id)?;
            let center = part.region.center_isometry();
            let mass_portion = part.mass.to_kg_f64() / total_mass.to_kg_f64();
            com += center.translation * mass_portion;
        }
        Ok((total_mass, com))
    }

    /// Spawns a grid according to the given blueprint.
    pub fn spawn_grid_from_blueprint(
        world: &mut World,
        grid_name: impl Into<String>,
        bp_id: Option<&BlueprintId>,
        bp: &Blueprint,
    ) -> BaryResult<Ent> {
        let grid_name = grid_name.into();
        info!(
            "Spawning grid with name \"{}\" from blueprint {:?}",
            grid_name, bp_id
        );
        let grid = VehicleGrid::with_name(grid_name, bp_id.cloned());
        let grid_id = world.spawner.get_and_increment();
        world.grids.spawn(grid_id, grid.clone());
        for (_id, instance) in bp.parts() {
            insert_part(grid_id, world, instance, false)?;
        }

        if !bp.pipe_count() == 0 {
            debug!("Ignoring {} pipes", bp.pipe_count());
        }

        // for (_id, pipe) in bp.pipes() {
        //     if let Err(e) = insert_pipe_at_c(
        //         grid_id,
        //         pipe.start,
        //         pipe.end,
        //         &mut world.spawner,
        //         &mut world.grids,
        //         &world.parts,
        //         &world.inventories,
        //         &mut world.pipes,
        //     ) {
        //         error!("Failed to insert pipe: {:?}", e);
        //     }
        // }

        let grid = world.grids.try_get_mut(grid_id)?;

        VehicleGrid::update_grid_physical_props(grid, &mut world.parts)?;

        Ok(grid_id)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CollisionInfo {
    pub primary: Ent,
    pub secondary: Ent,

    pub primary_mass: Mass,
    pub secondary_mass: Mass,

    pub primary_pos: DVec2,
    pub secondary_pos: DVec2,
    pub delta_pos: DVec2,

    pub primary_vel: DVec2,
    pub secondary_vel: DVec2,
    pub delta_vel: DVec2,
}
