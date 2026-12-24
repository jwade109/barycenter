use crate::World;
use bary_core::prelude::{Components, DVec2, Ent, Isometry2d};
use bary_orbital::Body;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Planet {
    pub name: String,
    pub pos: Isometry2d,
    pub vel: Isometry2d,
    pub body: Body,
    pub parent: Option<Ent>,
}

impl Planet {
    pub fn gravity(&self, loc: DVec2) -> DVec2 {
        self.body.gravity(loc)
    }

    /// Determines which SOI a point is in.
    pub fn get_soi(planets: &Components<Planet>, p: DVec2) -> Option<Ent> {
        let mut dist = f64::INFINITY;
        let mut best = None;

        for (id, planet) in planets.iter() {
            let d = planet.pos.translation.distance(p);
            if d < dist && d <= planet.body.soi {
                best = Some(*id);
                dist = d;
            }
        }

        best
    }

    pub fn spawn(world: &mut World, planet: Planet) -> Ent {
        world.planets.spawn_new(planet)
    }
}

#[cfg(test)]
mod tests {
    use bary_core::prelude::*;
    use bary_orbital::GRAVITATIONAL_CONSTANT;

    #[test]
    fn orbital_math() {
        const BODY_MASS: f64 = 3E15; // kg
        const SEMI_MAJOR_AXIS: f64 = 1200.0; // meters

        const MU: f64 = BODY_MASS * GRAVITATIONAL_CONSTANT;

        assert_eq!(MU, 200228.99999999997);

        let orbital_period = 2.0 * PI_64 * (SEMI_MAJOR_AXIS.powi(3) / MU).sqrt(); // seconds

        assert_eq!(orbital_period, 583.6980578027278);

        let orbital_velocity = 2.0 * PI_64 * SEMI_MAJOR_AXIS / orbital_period;

        let accel = MU / SEMI_MAJOR_AXIS.powi(2);

        let accel_two = orbital_velocity.powi(2) / SEMI_MAJOR_AXIS;

        assert_eq!(
            (orbital_velocity, accel, accel_two),
            (12.91733331612992, 0.13904791666666666, 0.13904791666666666)
        );
    }
}
