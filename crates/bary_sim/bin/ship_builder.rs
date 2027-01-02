use std::collections::BTreeMap;

use bary_core::prelude::{Ent, IVec2, PartLayer};
use bary_parts::BlueprintId;
use bary_sim::{VehicleGrid, World, WorldBuilder, get_blueprint_by_id};

struct Display {
    buffer: BTreeMap<i32, BTreeMap<i32, char>>,
    bounds: Option<(IVec2, IVec2)>,
}

fn insert(display: &mut Display, p: IVec2, c: char) {
    if let Some((min, max)) = &mut display.bounds {
        min.x = min.x.min(p.x - 2);
        min.y = min.y.min(p.y - 2);
        max.x = max.x.max(p.x + 2);
        max.y = max.y.max(p.y + 2);
    } else {
        display.bounds = Some((p, p));
    }

    display.buffer.entry(p.y).or_default().insert(p.x, c);
}

fn get(display: &Display, p: IVec2) -> char {
    *display
        .buffer
        .get(&p.y)
        .map(|e| e.get(&p.x).unwrap_or(&' '))
        .unwrap_or(&' ')
}

fn is_structurally_supported(world: &World, part_id: Ent) -> bool {
    let part = world.parts.expect(part_id, "is_structurally_supported");
    let grid = world
        .grids
        .expect(part.grid_id, "is_structurally_supported");

    part.region.cells().any(|c| {
        grid.get_parts_at(c)
            .map(|o| o.at_layer(PartLayer::Structural).is_some())
            .unwrap_or(false)
    })
}

fn render_grid_as_ascii(world: &World, grid_id: Ent) {
    let mut display = Display {
        buffer: BTreeMap::new(),
        bounds: None,
    };

    let grid = world.grids.expect(grid_id, "Grid for rendering");
    for coord in grid.occupied_cells() {
        if let Some(occ) = grid.get_parts_at(coord) {
            if let Some(id) = occ.at_layer(PartLayer::Internal) {
                let part = world.parts.expect(id, "part");
                let proto = world.prototypes.expect(part.prototype, "proto");
                let char = proto.name.chars().next().unwrap();

                let char = if is_structurally_supported(world, id) {
                    char
                } else {
                    '!'
                };

                insert(&mut display, coord.0, char);
            }
        }
    }

    let (min, max) = display.bounds.unwrap_or((IVec2::ZERO, IVec2::splat(3)));

    for y in min.y..=max.y {
        for x in min.x..=max.x {
            let c = get(&display, (x, y).into());
            print!("{c}{c} ");
        }
        println!();
    }
}

fn main() {
    let bp_id = BlueprintId("pollux".into(), 2);

    let mut world = WorldBuilder::new()
        .assets()
        .blueprint(bp_id.clone())
        .build();

    let bp = get_blueprint_by_id(&world.blueprints, &bp_id)
        .unwrap()
        .clone();

    let grid_id =
        VehicleGrid::spawn_from_blueprint(&mut world, "Ronda", Some(&bp_id), &bp).unwrap();

    render_grid_as_ascii(&world, grid_id);
}
