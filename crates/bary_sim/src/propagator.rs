use bary_core::prelude::*;
use bary_orbital::SparseOrbit;
use early_returns::some_or_return;
use serde::{Deserialize, Serialize};

use crate::{NOMINAL_DT, Planet};

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub struct Propagator {
    pub(crate) parent: Option<Ent>,
    pub(crate) orbit: Option<SparseOrbit>,
    pub(crate) pos: Isometry2d,
    pub(crate) vel: Isometry2d,
    pub(crate) orbit_delta: Nanotime,
}

impl Propagator {
    pub fn parent(&self) -> Option<Ent> {
        self.parent
    }

    pub fn orbit(&self) -> Option<SparseOrbit> {
        self.orbit
    }

    pub fn pos(&self) -> Isometry2d {
        self.pos
    }

    pub fn vel(&self) -> Isometry2d {
        self.vel
    }

    pub fn propagate_linear(&mut self, accel: Isometry2d) {
        self.pos.translation += self.vel.translation * NOMINAL_DT;
        self.vel.translation += accel.translation * NOMINAL_DT;
        self.pos.rotation += self.vel.rotation * NOMINAL_DT;
        self.vel.rotation += accel.rotation * NOMINAL_DT;
    }

    pub fn propagate_orbital_numerical(&mut self, planets: &Components<Planet>) {
        // TODO - stopgap.
        // just set the orbital parent to the nearest planet, if there is one
        self.parent = Planet::get_soi(planets, self.pos.translation);
        if self.parent.is_none() {
            self.orbit = None;
        }
        let planet_id = some_or_return!(self.parent);
        let planet = some_or_return!(planets.get(planet_id));
        let p = self.pos.translation - planet.pos.translation;
        let v = self.vel.translation - planet.vel.translation;
        let accel = planet.gravity(p);
        self.vel.translation += accel * NOMINAL_DT;
        let pv = PV::from_f64(p, v);
        self.orbit = SparseOrbit::from_pv(pv, planet.body, Nanotime::ZERO);
    }
}
