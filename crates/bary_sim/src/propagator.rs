use bary_core::prelude::*;
use bary_orbital::SparseOrbit;
use early_returns::some_or_return;
use log::info;
use serde::{Deserialize, Serialize};

use crate::{NOMINAL_DT, Planet};

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub struct Propagator {
    pub(crate) parent: Option<Ent>,
    pub(crate) orbit: Option<SparseOrbit>,
    pos: Isometry2d,
    vel: Isometry2d,
    acc: Isometry2d,
    pub(crate) orbit_delta: Nanotime,
    is_error: bool,
}

impl Propagator {
    pub fn new(
        pos: Isometry2d,
        vel: Isometry2d,
        parent: Option<Ent>,
        orbit: Option<SparseOrbit>,
    ) -> Self {
        Self {
            pos,
            vel,
            acc: Isometry2d::ZERO,
            parent,
            orbit,
            orbit_delta: Nanotime::ZERO,
            is_error: false,
        }
    }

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

    pub fn acc(&self) -> Isometry2d {
        self.acc
    }

    pub fn body_fixed_accel(&self) -> Isometry2d {
        let mut acc = self.acc;
        acc.translation = rotate_f64(acc.translation, -self.pos.rotation);
        acc
    }

    pub(crate) fn set_pos(&mut self, pos: Isometry2d) {
        self.pos = pos;
    }

    pub(crate) fn set_vel(&mut self, vel: Isometry2d) {
        self.vel = vel;
    }

    pub(crate) fn set_accel(&mut self, acc: Isometry2d) {
        self.acc = acc;
    }

    pub(crate) fn apply_delta_pos(&mut self, ds: DVec2) {
        self.pos.translation += ds;
    }

    pub(crate) fn apply_linear_dv(&mut self, dv: DVec2) {
        self.vel.translation += dv;
    }

    pub(crate) fn propagate_linear(&mut self) {
        self.pos.translation += self.vel.translation * NOMINAL_DT;
        self.vel.translation += self.acc.translation * NOMINAL_DT;
        self.pos.rotation += self.vel.rotation * NOMINAL_DT;
        self.vel.rotation += self.acc.rotation * NOMINAL_DT;
        self.pos.rotation = wrap_pi_npi_f64(self.pos.rotation);
    }

    pub fn propagate(&mut self, planets: &Components<Planet>, desc: &str) {
        let is_accelerating = self.acc.as_vec3().length() > 1E-3;
        if self.orbit.is_none() || is_accelerating {
            self.propagate_orbital_numerical(planets);
        } else {
            self.propagate_keplerian(planets, desc);
        }
    }

    fn propagate_orbital_numerical(&mut self, planets: &Components<Planet>) {
        self.propagate_linear();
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
        let accel = planet.gravity(p) + self.acc.translation;
        self.vel.translation += accel * NOMINAL_DT;
        let pv = PV::from_f64(p, v);
        self.orbit = SparseOrbit::from_pv(pv, planet.body, Nanotime::ZERO);
        self.orbit_delta = Nanotime::ZERO;
    }

    fn propagate_keplerian(&mut self, planets: &Components<Planet>, desc: &str) {
        self.propagate_linear();
        let parent = self.parent.expect("Expected an orbital parent");
        let planet = planets.get(parent).expect("Expected a planet");
        let orbit = self.orbit.expect("Expected an orbit");
        self.orbit_delta += Nanotime::secs_f64(NOMINAL_DT);

        let Ok(pv) = orbit.pv(self.orbit_delta) else {
            log::error!("Failed to propagate orbit: {desc}");
            log::error!("Orbit: {}", orbit);
            log::error!("P: {:5.18}", self.pos.translation);
            log::error!("V: {:5.18}", self.vel.translation);
            self.is_error = true;
            return;
        };

        if self.is_error {
            info!("Succeeded in propagating");
        }

        self.is_error = false;
        self.pos.translation = pv.pos + planet.pos.translation;
        self.vel.translation = pv.vel + planet.vel.translation;
    }

    pub fn is_error(&self) -> bool {
        self.is_error
    }
}
