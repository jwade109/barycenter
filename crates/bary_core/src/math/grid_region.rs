use crate::math::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct GridRegion {
    /// the coordinate of the bottom
    /// left corner of the part
    bottom_left: PartCoord,

    /// the rotation of the part
    /// with respect to the root grid
    rotation: Rotation,

    /// the dimension of the part itself,
    /// irrespective of any rotation
    part_local_dims: UVec2,
}

impl GridRegion {
    pub fn new(bottom_left: impl Into<PartCoord>, rot: Rotation, dims: impl Into<UVec2>) -> Self {
        Self {
            bottom_left: bottom_left.into(),
            rotation: rot,
            part_local_dims: dims.into(),
        }
    }

    pub fn part_aligned_dims(&self) -> PartCoord {
        self.part_local_dims.as_ivec2().into()
    }

    pub fn grid_aligned_dims(&self) -> PartCoord {
        match self.rotation {
            Rotation::East | Rotation::West => {
                UVec2::new(self.part_local_dims.x, self.part_local_dims.y).into()
            }
            Rotation::North | Rotation::South => {
                UVec2::new(self.part_local_dims.y, self.part_local_dims.x).into()
            }
        }
    }

    pub fn set_bottom_left(&mut self, p: PartCoord) {
        self.bottom_left = p;
    }

    pub fn bottom_left(&self) -> PartCoord {
        self.bottom_left
    }

    pub fn bottom_right(&self) -> PartCoord {
        let off: PartCoord = self.grid_aligned_dims().0.with_y(0).into();
        self.bottom_left + off
    }

    pub fn top_left(&self) -> PartCoord {
        let off: PartCoord = self.grid_aligned_dims().0.with_x(0).into();
        self.bottom_left + off
    }

    pub fn top_right(&self) -> PartCoord {
        let off = self.grid_aligned_dims();
        self.bottom_left + off
    }

    pub fn rot(&self) -> Rotation {
        self.rotation
    }

    pub fn set_rot(&mut self, rot: Rotation) {
        self.rotation = rot;
    }

    pub fn origin(&self) -> PartCoord {
        match self.rotation {
            Rotation::East => self.bottom_left,
            Rotation::North => self.bottom_right(),
            Rotation::West => self.top_right(),
            Rotation::South => self.top_left(),
        }
    }

    pub fn origin_isometry(&self) -> Isometry2d {
        let rot = self.rotation.to_angle() as f32;
        Isometry2d::new(self.origin().to_meters(), rot)
    }

    pub fn bottom_right_isometry(&self) -> Isometry2d {
        let rot = self.rotation.to_angle() as f32;
        Isometry2d::new(self.bottom_right().to_meters(), rot)
    }

    pub fn top_left_isometry(&self) -> Isometry2d {
        let rot = self.rotation.to_angle() as f32;
        Isometry2d::new(self.top_left().to_meters(), rot)
    }

    pub fn bottom_left_isometry(&self) -> Isometry2d {
        let rot = self.rotation.to_angle() as f32;
        Isometry2d::new(self.bottom_left.to_meters(), rot)
    }

    pub fn top_right_isometry(&self) -> Isometry2d {
        let rot = self.rotation.to_angle() as f32;
        Isometry2d::new(self.top_right().to_meters(), rot)
    }

    pub fn origin_transform(&self) -> ! {
        todo!()
        // isometry_to_transform(self.origin_isometry())
    }

    pub fn center_isometry(&self) -> Isometry2d {
        let rot = self.rotation.to_angle() as f32;
        let half_dims = self.part_aligned_dims().to_meters() / 2.0;
        let offset = rotate(half_dims, rot);
        Isometry2d::new(self.origin().to_meters() + offset, rot)
    }

    pub fn center_transform(&self) -> ! {
        todo!()
        // isometry_to_transform(self.center_isometry())
    }

    pub fn cells(&self) -> impl Iterator<Item = PartCoord> + use<'_> {
        let wh = self.grid_aligned_dims().inner();
        let iter_y = 0..wh.y;
        let iter_coords = iter_y.flat_map(move |y| {
            let iter_x = 0..wh.x;
            iter_x.map(move |x| (x, y))
        });
        iter_coords.map(|p| self.bottom_left + PartCoord::new(p))
    }

    pub fn cell_count(&self) -> u32 {
        self.part_local_dims.x * self.part_local_dims.y
    }

    pub fn rotate_ccw(&mut self) {
        let upper_left = self.top_left();
        let new_bottom_left = IVec2::Y.rotate(upper_left.inner());
        self.rotation = enum_iterator::next_cycle(&self.rotation);
        self.bottom_left = new_bottom_left.into();
    }

    pub fn rotate(&mut self, rot: Rotation) {
        let n = match rot {
            Rotation::East => 0,
            Rotation::North => 1,
            Rotation::West => 2,
            Rotation::South => 3,
        };

        for _ in 0..n {
            self.rotate_ccw();
        }
    }

    pub fn shift(&mut self, offset: PartCoord) {
        self.bottom_left += offset;
    }

    pub fn contains(&self, coord: PartCoord) -> bool {
        // TODO(optimization) this doesn't have to be a loop,
        // can just do the math
        // TODO(testing) test this
        self.cells().any(|c| c == coord)
    }

    pub fn to_local(&self, grid: impl Into<PartCoord>) -> PartCoord {
        let e = self.origin().inner();
        let rotation = self.rot();
        let p = grid.into().origin_with(rotation).inner();

        let u = p - e;

        let v = match rotation {
            Rotation::East => u,
            Rotation::North => IVec2::new(u.y, -u.x),
            Rotation::West => IVec2::new(-u.x, -u.y),
            Rotation::South => IVec2::new(-u.y, u.x),
        };
        v.into()
    }

    pub fn to_global(&self, local: impl Into<PartCoord>) -> PartCoord {
        let u = local.into().inner();

        let v = match self.rot() {
            Rotation::East => u,
            Rotation::North => IVec2::new(-u.y - 1, u.x),
            Rotation::West => IVec2::new(-u.x - 1, -u.y - 1),
            Rotation::South => IVec2::new(u.y, -u.x - 1),
        };

        self.origin() + v.into()
    }

    pub fn less_broken_origin_isometry(&self) -> Isometry2d {
        let mut local_part_iso = self.origin_isometry();
        // TODO why the hell is this necessary
        local_part_iso.rotation /= 2.0;
        local_part_iso
    }

    pub fn test_lattice_isometry(&self) -> Vec<Isometry2d> {
        let local_part_iso = self.less_broken_origin_isometry();
        let mut ret = Vec::new();
        for x in 0..=self.part_local_dims.x + 3 {
            for y in 0..=self.part_local_dims.y + 1 {
                let x = x as f64 * PartCoord::CELL_WIDTH as f64;
                let y = y as f64 * PartCoord::CELL_WIDTH as f64;
                // let a = 1.0 / (1.0 + x.powi(2) + y.powi(2));
                let offset = local_part_iso.local_x() * x + local_part_iso.local_y() * y;
                let iso = local_part_iso.offset(offset);
                ret.push(iso);
            }
        }
        ret
    }
}

impl std::ops::Add<PartCoord> for GridRegion {
    type Output = GridRegion;
    fn add(self, rhs: PartCoord) -> Self::Output {
        let mut s = self;
        s.bottom_left += rhs;
        s
    }
}

impl std::ops::AddAssign<PartCoord> for GridRegion {
    fn add_assign(&mut self, rhs: PartCoord) {
        self.bottom_left += rhs;
    }
}

/// Given the root isometry of a grid and a region within that grid,
/// returns the fully propagated isometry of the grid region.
pub fn part_isometry(root_isometry: Isometry2d, region: GridRegion) -> Isometry2d {
    let part_iso = region.origin_isometry();

    // TODO replace this with std::ops::Mul
    let rotation = root_isometry.rotation + part_iso.rotation;
    let offset = root_isometry.local_x() * part_iso.translation.x
        + root_isometry.local_y() * part_iso.translation.y;
    Isometry2d::new(root_isometry.translation + offset, rotation)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_global_conversions() {
        for x in -5..=20 {
            for y in -5..=20 {
                for rot in Rotation::all() {
                    let region = GridRegion::new((2, 3), rot, (2, 2));
                    let global = (x, y);

                    let local = region.to_local(global);

                    assert_eq!(
                        region.to_global(local),
                        global.into(),
                        "with rotation {:?}",
                        rot
                    );
                }
            }
        }
    }

    #[test]
    fn rotate_placement() {
        //    ^
        //    |
        // @@ <---
        // @@ |   |
        // @@ |   |
        //    |  ####
        //    |  ####
        //    *---------->

        let bottom_left = (3, 1);
        let rot = Rotation::East;
        let dims = (4, 2);

        let mut gp = GridRegion::new(bottom_left, rot, dims);

        let mut iter = gp.cells();

        assert_eq!(iter.next(), Some((3, 1).into()));
        assert_eq!(iter.next(), Some((4, 1).into()));
        assert_eq!(iter.next(), Some((5, 1).into()));
        assert_eq!(iter.next(), Some((6, 1).into()));
        assert_eq!(iter.next(), Some((3, 2).into()));
        assert_eq!(iter.next(), Some((4, 2).into()));
        assert_eq!(iter.next(), Some((5, 2).into()));
        assert_eq!(iter.next(), Some((6, 2).into()));
        assert_eq!(iter.next(), None);

        drop(iter);

        gp.rotate_ccw();

        let mut iter = gp.cells();

        assert_eq!(iter.next(), Some((-3, 3).into()));
        assert_eq!(iter.next(), Some((-2, 3).into()));
        assert_eq!(iter.next(), Some((-3, 4).into()));
        assert_eq!(iter.next(), Some((-2, 4).into()));
        assert_eq!(iter.next(), Some((-3, 5).into()));
        assert_eq!(iter.next(), Some((-2, 5).into()));
        assert_eq!(iter.next(), Some((-3, 6).into()));
        assert_eq!(iter.next(), Some((-2, 6).into()));
        assert_eq!(iter.next(), None);
    }

    #[test]
    fn grid_placement_math_east() {
        //        y
        //        ^
        //        |   EAST
        // (1, 4) |          (5, 4)
        //        *--*--*--*--*
        //        |  |  |  |  |
        //        *--*--*--*--*
        //        |  |  |  |  |
        //        *--*--*--*--*
        //        |  |  |  |  |
        //        *--*--*--*--*-------> x
        //      (1, 1)       (5, 1)
        //
        let gp = GridRegion::new((1, 1), Rotation::East, (4, 3));

        assert_eq!(gp.part_aligned_dims(), (4, 3).into());
        assert_eq!(gp.grid_aligned_dims(), (4, 3).into());

        assert_eq!(gp.bottom_left(), (1, 1).into());
        assert_eq!(gp.bottom_right(), (5, 1).into());
        assert_eq!(gp.top_left(), (1, 4).into());
        assert_eq!(gp.top_right(), (5, 4).into());

        assert_eq!(gp.origin(), (1, 1).into());

        assert_eq!(gp.origin_isometry(), Isometry2d::new((0.25, 0.25), 0.0));

        assert_eq!(gp.center_isometry(), Isometry2d::new((0.75, 0.625), 0.0));
    }

    #[test]
    fn grid_placement_math_north() {
        //              x
        //              ^
        //     NORTH    |
        // (5, 6) *--*--* (7, 6)
        //        |  |  |
        //        *--*--*
        //        |  |  |
        //        *--*--*
        //        |  |  |
        //  y <---*--*--* (7, 3)
        //     (5, 3)
        //
        let gp = GridRegion::new((5, 3), Rotation::North, (3, 2));

        assert_eq!(gp.part_aligned_dims(), (3, 2).into());
        assert_eq!(gp.grid_aligned_dims(), (2, 3).into());

        assert_eq!(gp.bottom_left(), (5, 3).into());
        assert_eq!(gp.bottom_right(), (7, 3).into());
        assert_eq!(gp.top_left(), (5, 6).into());
        assert_eq!(gp.top_right(), (7, 6).into());

        assert_eq!(gp.origin(), (7, 3).into());

        assert_eq!(
            gp.origin_isometry(),
            Isometry2d::new((1.75, 0.75), PI / 2.0)
        );

        assert_eq!(
            gp.center_isometry(),
            Isometry2d::new((1.5, 1.125), PI / 2.0)
        );
    }

    #[test]
    fn grid_placement_math_west() {
        //
        //   x <---*--*--*--* (15, 9)
        // (12, 9) |  |  |  |
        //         *--*--*--*
        //   WEST  |  |  |  |
        //         *--*--*--*
        //         |  |  |  |
        //         *--*--*--*
        //         |  |  |  |
        //         *--*--*--*
        //      (12, 5)     | (15, 5)
        //                  |
        //                  v
        //                  y
        let gp = GridRegion::new((12, 5), Rotation::West, (3, 4));

        assert_eq!(gp.part_aligned_dims(), (3, 4).into());
        assert_eq!(gp.grid_aligned_dims(), (3, 4).into());

        assert_eq!(gp.bottom_left(), (12, 5).into());
        assert_eq!(gp.bottom_right(), (15, 5).into());
        assert_eq!(gp.top_left(), (12, 9).into());
        assert_eq!(gp.top_right(), (15, 9).into());

        assert_eq!(gp.origin(), (15, 9).into());

        assert_eq!(gp.origin_isometry(), Isometry2d::new((3.75, 2.25), PI));

        assert_eq!(gp.center_isometry(), Isometry2d::new((3.375, 1.75), PI));
    }

    #[test]
    fn grid_placement_math_south() {
        //
        //         *--*--*--*--*----> y
        // (2, 17) |  |  |  |  | (12, 17)
        //         *--*--*--*--*
        //   SOUTH |  |  |  |  |
        //         *--*--*--*--*
        //         |  |  |  |  |
        //       -_-*-_-*-_-*-_-*-
        //         |  |  |  |  |
        //         *--*--*--*--*
        //         |  |  |  |  |
        // (2, -8) *--*--*--*--* (12, -8)
        //         |
        //         |
        //         v
        //         x

        let bottom_left = (2, -8);
        let rot = Rotation::South;
        let dims = (25, 10);

        let gp = GridRegion::new(bottom_left, rot, dims);

        assert_eq!(gp.part_aligned_dims(), (25, 10).into());
        assert_eq!(gp.grid_aligned_dims(), (10, 25).into());

        assert_eq!(gp.bottom_left(), (2, -8).into());
        assert_eq!(gp.bottom_right(), (12, -8).into());
        assert_eq!(gp.top_left(), (2, 17).into());
        assert_eq!(gp.top_right(), (12, 17).into());

        assert_eq!(gp.origin(), (2, 17).into());

        assert_eq!(gp.origin_isometry(), Isometry2d::new((0.5, 4.25), 1.5 * PI));

        assert_eq!(
            gp.center_isometry(),
            Isometry2d::new((1.75, 1.125), 1.5 * PI)
        );
    }

    #[test]
    fn grid_placement_cells_iterator() {
        //         x ^
        //           |
        //      @@@@@@
        //      @@@@@@
        // y <--@@@@@@
        //      \
        //     (3, 2)

        let bottom_left = (3, 2);
        let rot = Rotation::North;
        let dims = (3, 6);

        let gp = GridRegion::new(bottom_left, rot, dims);

        assert_eq!(gp.grid_aligned_dims(), (6, 3).into());

        assert_eq!(gp.bottom_left(), (3, 2).into());
        assert_eq!(gp.top_right(), (9, 5).into());

        let mut iter = gp.cells();

        assert_eq!(iter.next(), Some((3, 2).into()));
        assert_eq!(iter.next(), Some((4, 2).into()));
        assert_eq!(iter.next(), Some((5, 2).into()));
        assert_eq!(iter.next(), Some((6, 2).into()));
        assert_eq!(iter.next(), Some((7, 2).into()));
        assert_eq!(iter.next(), Some((8, 2).into()));

        assert_eq!(iter.next(), Some((3, 3).into()));
        assert_eq!(iter.next(), Some((4, 3).into()));
        assert_eq!(iter.next(), Some((5, 3).into()));
        assert_eq!(iter.next(), Some((6, 3).into()));
        assert_eq!(iter.next(), Some((7, 3).into()));
        assert_eq!(iter.next(), Some((8, 3).into()));

        assert_eq!(iter.next(), Some((3, 4).into()));
        assert_eq!(iter.next(), Some((4, 4).into()));
        assert_eq!(iter.next(), Some((5, 4).into()));
        assert_eq!(iter.next(), Some((6, 4).into()));
        assert_eq!(iter.next(), Some((7, 4).into()));
        assert_eq!(iter.next(), Some((8, 4).into()));

        assert_eq!(iter.next(), None);
    }
}
