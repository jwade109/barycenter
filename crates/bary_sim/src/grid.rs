use bary_core::prelude::*;
use bary_orbital::SparseOrbit;
use bary_parts::*;
use early_returns::some_or_continue;
use log::{debug, info, warn};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::{
    NOMINAL_DT, Part, Propagator, RadioTransmission, Thruster, World, build_part, insert_part,
};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct VehicleGrid {
    pub name: String,
    pub blueprint: Option<BlueprintId>,
    pub parts_mass: Mass,
    pub center_of_mass: DVec2,
    body_frame_accel: Isometry2d,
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

    pub(crate) transmission_inbox: VecDeque<RadioTransmission>,
    pub(crate) controlled_by: Option<String>,

    pub prop: Propagator,
}

#[derive(Debug)]
pub struct GridRaycast {
    pub sample_points: Vec<DVec2>,
    pub edges: Vec<DVec2>,
}

impl VehicleGrid {
    pub fn empty() -> Self {
        Self::with_name("", None)
    }

    pub fn pos(&self) -> Isometry2d {
        self.prop.pos()
    }

    pub fn vel(&self) -> Isometry2d {
        self.prop.vel()
    }

    pub fn body_fixed_accel(&self) -> Isometry2d {
        self.body_frame_accel
    }

    pub fn orbital_parent(&self) -> Option<Ent> {
        self.prop.parent
    }

    pub fn orbit(&self) -> Option<SparseOrbit> {
        self.prop.orbit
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
        self.prop.pos().offset(-self.center_of_mass)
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
            body_frame_accel: Isometry2d::ZERO,
            parts: BTreeSet::new(),
            thrusters: BTreeSet::new(),
            computers: BTreeSet::new(),
            lights: BTreeSet::new(),
            pipes: BTreeSet::new(),
            vehicle_bounds: (IVec2::ZERO, IVec2::ZERO),
            occupancy: BTreeMap::new(),
            transmission_inbox: VecDeque::new(),
            controlled_by: None,
            prop: Propagator::new(Isometry2d::ZERO, Isometry2d::ZERO, None, None),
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

    pub fn acc(&self) -> Isometry2d {
        self.prop.acc()
    }

    #[deprecated(note = "use Self::acc")]
    pub fn linear_acceleration(&self) -> DVec2 {
        self.acc().translation
    }

    #[deprecated(note = "use Self::acc")]
    pub fn angular_acceleration(&self) -> f64 {
        self.acc().rotation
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

    fn recurse_on_edge(&self, a: DVec2, b: DVec2, exiting: bool) -> DVec2 {
        if a.distance(b) < 0.001 {
            return a;
        }

        let middle = (a + b) / 2.0;

        let inside = self
            .get_parts_at(PartCoord::from_meters_floored(middle))
            .is_some();

        if inside == exiting {
            self.recurse_on_edge(middle, b, exiting)
        } else {
            self.recurse_on_edge(a, middle, exiting)
        }
    }

    /// Calculates a raycast of the grid.
    pub fn raycast(&self, start: DVec2, angle: f64) -> GridRaycast {
        let r = self.bounding_radius() as f64;
        let u = rotate_f64(DVec2::X, angle);
        let mut cast = GridRaycast {
            sample_points: Vec::new(),
            edges: Vec::new(),
        };
        let mut was_inside = true;
        let mut prev_point = None;
        let mut p = start;
        let delta_pos = u * 0.05;
        while p.distance(self.centroid()) < r {
            cast.sample_points.push(p);
            let pc = PartCoord::from_meters_floored(p);
            let is_inside = self.get_parts_at(pc).is_some();
            if let Some(prev) = prev_point {
                if is_inside != was_inside {
                    let boundary = self.recurse_on_edge(prev, p, !is_inside);
                    cast.edges.push(boundary);
                }
            }
            was_inside = is_inside;
            prev_point = Some(p);
            p += delta_pos;
        }
        cast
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

    pub fn set_grid_pose(world: &mut World, grid_id: Ent, iso: Isometry2d) -> BaryResult<()> {
        debug!("Setting isometry of grid {} to {:?}", grid_id, iso);
        let grid = world.grids.try_get_mut(grid_id)?;
        grid.prop.set_pos(iso);
        Ok(())
    }

    pub fn set_grid_vel(world: &mut World, grid_id: Ent, vel: Isometry2d) -> BaryResult<()> {
        debug!("Setting velocity of grid {} to {:?}", grid_id, vel);
        let grid = world.grids.try_get_mut(grid_id)?;
        grid.prop.set_vel(vel);
        Ok(())
    }

    pub(crate) fn propagate(world: &mut World) {
        for grid in world.grids.values_mut() {
            let mut acc = grid.body_frame_accel;
            acc.translation = rotate_f64(acc.translation, grid.pos().rotation);
            grid.prop.set_accel(acc);
            grid.prop.propagate(&world.planets, &grid.name);
        }
    }

    pub(crate) fn handle_collisions(world: &mut World) {
        let mut collisions = Vec::new();
        // TODO(optimization) need a spatial data structure
        // for grids!

        // note: keplerian propagators do not participate in collisions (yet)

        for (a_id, first) in world.grids.iter() {
            for (b_id, second) in world.grids.iter() {
                if b_id <= a_id {
                    continue;
                }

                let r1 = first.bounding_radius() as f64 / 2.0;
                let r2 = second.bounding_radius() as f64 / 2.0;

                let collision_distance = r1 + r2;

                let p = first.centroid_isometry().tr();
                let q = second.centroid_isometry().tr();
                let r = q - p;

                let u = first.prop.vel().tr();
                let v = second.prop.vel().tr();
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
            grid.prop.apply_linear_dv(col.delta_vel);
            let grid = world.grids.try_get_mut(col.secondary).unwrap();
            grid.prop.apply_linear_dv(-col.delta_vel);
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

    pub(crate) fn update_physical_props(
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

        let new_pos = grid.prop.pos().translation + rotate_f64(delta, grid.prop.pos().rotation);

        let new_pos = (new_pos, grid.prop.pos().rotation).into();

        grid.prop.set_pos(new_pos);

        // grid.prop.pos.translation += rotate_f64(delta, grid.prop.pos.rotation);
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
    pub fn spawn_from_blueprint(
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
            insert_part(grid_id, world, instance, false, false)?;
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

        VehicleGrid::update_physical_props(grid, &mut world.parts)?;

        Ok(grid_id)
    }

    /// Updates the `body_frame_forces` field of a particular
    /// vehicle grid specified by the entity ID.
    pub(crate) fn update_single_grid_acceleration(
        grid_id: Ent,
        grids: &mut Components<VehicleGrid>,
        thrusters: &Components<Thruster>,
        parts: &Components<Part>,
    ) -> BaryResult<()> {
        let grid = grids.try_get_mut(grid_id)?;
        let mut body_frame_forces = Isometry2d::ZERO;

        for thruster_id in &grid.thrusters {
            let thruster = thrusters.try_get(*thruster_id)?;

            if !thruster.is_on() {
                continue;
            }

            let part = parts.try_get(*thruster_id)?;

            let center_of_thrust = part.region.center_isometry().translation;
            let rotation = part.region.rot();
            let wrench = body_frame_wrench(
                thruster.current_thrust(),
                center_of_thrust,
                rotation,
                grid.center_of_mass,
            );
            body_frame_forces.translation += wrench.translation;
            body_frame_forces.rotation += wrench.rotation;
        }

        let mut acc = body_frame_forces;

        acc.translation /= grid.parts_mass.to_kg_f64();
        let moment_of_inertia = grid.parts_mass.to_kg_f64() * 10.0;
        acc.rotation /= moment_of_inertia;

        info!("Setting body frame acceleration to {acc:?}");
        grid.body_frame_accel = acc;

        Ok(())
    }

    pub(crate) fn sys_report_acceleration_to_cpus(world: &mut World) {
        for grid in world.grids.values() {
            let cpu_id = some_or_continue!(grid.computers.first());
            let cpu = world
                .computers
                .try_get_mut(*cpu_id)
                .expect("Expected a computer");
            let dv_body = NOMINAL_DT * grid.acc().tr();
            let dv_world = rotate_f64(dv_body, grid.pos().rotation);
            cpu.report_dv(dv_world);
        }
    }

    pub(crate) fn build_all(world: &mut World, grid_id: Ent) -> BaryResult<()> {
        let grid = world.grids.try_get(grid_id)?;
        for id in grid.parts.clone() {
            build_part(world, id)?;
        }
        Ok(())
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

#[cfg(test)]
mod tests {
    use crate::*;
    use bary_core::prelude::*;
    use bary_parts::*;

    #[test]
    fn setting_thruster_state() {
        let mut world = WorldBuilder::new().test_assets().build();

        let expected_id = world.spawner.next();

        let grid_id = spawn_empty_grid(&mut world, "whatever");

        let grid = world.grids.try_get(grid_id).unwrap();

        assert_eq!(grid.parts.len(), 0);
        assert_eq!(grid.parts_mass, Mass::ZERO);

        assert_eq!(grid_id, expected_id);

        let instance_a = PartInstance::new(
            "motor",
            PartLayer::Internal,
            GridRegion::new((0, 0), Rotation::East, (6, 3)),
        );

        let instance_b = PartInstance::new(
            "small-motor",
            PartLayer::Internal,
            GridRegion::new((3, 3), Rotation::North, (4, 2)),
        );

        let a_id = insert_part(grid_id, &mut world, &instance_a, true, true).unwrap();
        let b_id = insert_part(grid_id, &mut world, &instance_b, true, true).unwrap();

        let grid = world.grids.try_get(grid_id).unwrap();

        assert_eq!(grid.parts.len(), 2);
        assert_eq!(grid.parts, [a_id, b_id].into());
        assert_eq!(grid.thrusters, [a_id, b_id].into());
        assert_eq!(grid.parts_mass, Mass::grams(870000));

        assert_eq!(a_id, Ent(0));
        assert_eq!(b_id, Ent(1));

        let r1 = set_thruster_state(a_id, &mut world, 1.0);
        let r2 = set_thruster_state(b_id, &mut world, 1.0);

        VehicleGrid::update_single_grid_acceleration(
            grid_id,
            &mut world.grids,
            &mut world.thrusters,
            &mut world.parts,
        )
        .unwrap();

        assert_eq!(r1, Ok(grid_id));
        assert_eq!(r2, Ok(grid_id));

        let sum =
            get_sum_linear_forces(grid_id, &world.grids, &world.parts, &world.thrusters).unwrap();

        assert_eq!(sum.x, 400000.0);
        assert_eq!(sum.y, 320000.0);

        let grid = world.grids.try_get(grid_id).unwrap();

        assert_eq!(
            grid.body_fixed_accel().tr() * grid.parts_mass.to_kg_f64(),
            DVec2::new(400000.0, 320000.0)
        );

        let r1 = set_thruster_state(a_id, &mut world, 0.0);
        let r2 = set_thruster_state(b_id, &mut world, 1.0);

        VehicleGrid::update_single_grid_acceleration(
            grid_id,
            &mut world.grids,
            &mut world.thrusters,
            &mut world.parts,
        )
        .unwrap();

        assert_eq!(r1, Ok(grid_id));
        assert_eq!(r2, Ok(grid_id));

        let grid = world.grids.try_get(grid_id).unwrap();

        assert_eq!(
            grid.body_fixed_accel().tr() * grid.parts_mass.to_kg_f64(),
            DVec2::new(0.0, 320000.0)
        );

        let r1 = set_thruster_state(a_id, &mut world, 0.0);
        let r2 = set_thruster_state(b_id, &mut world, 0.0);

        VehicleGrid::update_single_grid_acceleration(
            grid_id,
            &mut world.grids,
            &mut world.thrusters,
            &mut world.parts,
        )
        .unwrap();

        assert_eq!(r1, Ok(grid_id));
        assert_eq!(r2, Ok(grid_id));

        let grid = world.grids.try_get(grid_id).unwrap();

        assert_eq!(
            grid.acc().tr() * grid.parts_mass.to_kg_f64(),
            IVec2::new(0, 0).as_dvec2()
        );
    }

    #[test]
    fn pure_linear_acceleration() {
        let mut world = WorldBuilder::new().test_assets().build();

        // modifying the prototype for motor so it has easy quantities
        let proto_id = get_proto_by_name(&world.prototypes, "small-motor").unwrap();
        let proto = world.prototypes.try_get_mut(proto_id).unwrap();

        proto.mass = Mass::kilograms(1000);
        if let Some(t) = &mut proto.thruster_data {
            // 3500 newtons
            t.thrust = 3500.0;
        }

        let dims = proto.dims;

        let grid_id = spawn_empty_grid(&mut world, "testbed");

        let insert_location = IVec2::new(0, -1);

        let instance = PartInstance {
            name: "small-motor".to_string(),
            layer: PartLayer::Internal,
            region: GridRegion::new(insert_location, Rotation::East, dims),
        };

        let thruster_id = insert_part(grid_id, &mut world, &instance, true, true).unwrap();

        let grid = world.grids.try_get(grid_id).expect("Expected a grid");

        dbg!(grid);

        let expected_com = PartCoord(dims.as_ivec2()).to_meters().as_dvec2() / 2.0
            + PartCoord(insert_location).to_meters().as_dvec2();

        assert_eq!(grid.center_of_mass, expected_com);
        assert_eq!(grid.origin(), (0.0, 0.0, 0.0).into());

        let (_mass, com) =
            get_grid_physical_props_by_id(grid_id, &world.grids, &world.parts).unwrap();

        assert_eq!(com, expected_com);

        // obviously, turn the main thruster on
        let r = set_thruster_state(thruster_id, &mut world, 1.0);
        assert_eq!(r, Ok(grid_id));

        VehicleGrid::update_single_grid_acceleration(
            grid_id,
            &mut world.grids,
            &mut world.thrusters,
            &mut world.parts,
        )
        .unwrap();

        let grid = world.grids.try_get_mut(grid_id).unwrap();

        grid.prop.set_pos(DVec2::ZERO.into());

        let forces = grid.body_fixed_accel().tr() * grid.parts_mass.to_kg_f64();

        assert_eq!(forces, DVec2::new(3500.0, 0.0));
        assert_eq!(grid.acc().rotation, 0.0);
        assert_eq!(grid.parts_mass, Mass::kilograms(1000));

        // body frame acceleration should be 3.5 m/s^2
        assert_eq!(grid.body_fixed_accel().tr(), DVec2::new(3.5, 0.0));
        assert_eq!(grid.angular_acceleration(), 0.0);

        // run the simulation for 2 seconds at 50 Hz
        for _ in 0..100 {
            update_world(&mut world);
        }

        assert_eq!(apparent_elapsed_time(world.ticks).as_secs_f64(), 2.0);

        let iso = world.grids.try_get(grid_id).unwrap().pos();

        // this is an approximation of the following
        // continuous time kinematic equation:
        // d = 1/2 at^2  --> 0.5 * 3.5 * 2^2 = 7
        assert_eq!(iso.translation, DVec2::new(6.930000000000002, 0.0));
        assert_eq!(iso.rotation, 0.0);
    }
}
