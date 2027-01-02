use crate::UiInteractionState;
use crate::UiMessage;
use crate::assets::*;
use crate::constants::*;
use crate::editor_state::EditorState;
use crate::sim::*;
use crate::utils::*;
use bary_core::prelude::PI;
use bary_core::prelude::*;
use bary_factory::*;
use bary_orbital::SparseOrbit;
use bary_orbital::TerrainMaterial;
use bary_parts::*;
use bary_sim::Camera;
use bary_sim::*;
use bary_terminal::*;
use bary_ui::*;
use early_returns::*;
use log::info;
use log::warn;
use raylib::prelude::*;

pub fn to_raylib_camera(camera: &Camera, screen_dims: Vec2) -> Camera2D {
    Camera2D {
        offset: glam_to_raylib(screen_dims) / 2.0,
        target: Vector2::new(
            camera.isometry.translation.x as f32,
            -camera.isometry.translation.y as f32,
        ),
        rotation: camera.isometry.rotation.to_degrees() as f32,
        zoom: camera.zoom,
    }
}

fn draw_text(d: &mut RaylibDrawHandle, iso: Isometry2d, text: &str, font_size: f32) {
    let p = glam_to_raylib_swap_y(iso.translation.as_vec2());
    if !text.is_empty() {
        d.draw_text_pro(
            d.get_font_default(),
            text,
            p,
            Vector2::zero(),
            -iso.rotation.to_degrees() as f32,
            font_size,
            font_size / 20.0,
            Color::ORANGE,
        );
    }
}

fn draw_text_centered_bg(d: &mut RaylibDrawHandle, iso: Isometry2d, text: &str, font_size: f32) {
    if text.is_empty() {
        return;
    }

    let spacing = font_size / 20.0;
    let dims = raylib_to_glam(d.get_font_default().measure_text(text, font_size, spacing));
    let iso = iso.offset(-dims / 2.0);

    fill_rectangle(d, iso, dims, Color::BLACK);

    let text_iso = iso.offset(Vec2::Y * font_size);
    let p = glam_to_raylib_swap_y(text_iso.translation);

    d.draw_text_pro(
        d.get_font_default(),
        text,
        p,
        Vector2::zero(),
        -iso.rotation.to_degrees() as f32,
        font_size,
        font_size / 20.0,
        Color::WHITE,
    );
}

fn draw_isometry_axes(d: &mut RaylibDrawHandle, iso: Isometry2d, label: &str, scale: DVec2) {
    let x = iso.translation + iso.local_x() * scale.x;
    let y = iso.translation + iso.local_y() * scale.y;

    let p = glam_to_raylib_swap_y(iso.translation);
    let x = glam_to_raylib_swap_y(x);
    let y = glam_to_raylib_swap_y(y);

    // d.draw_circle_v(p, 0.1, Color::WHITE);
    // d.draw_circle_v(x, 0.1, Color::RED);
    // d.draw_circle_v(y, 0.1, Color::GREEN);

    d.draw_line_ex(p, x, 0.1, Color::RED);
    d.draw_line_ex(p, y, 0.1, Color::GREEN);

    draw_text(d, iso, label, scale.max_element() as f32);
}

fn draw_origin_and_range_indicators(d: &mut RaylibDrawHandle) {
    let c = Color::GRAY;
    draw_line(d, -Vec2::X * 10000.0, Vec2::X * 10000.0, c.alpha(0.4));
    draw_line(d, -Vec2::Y * 10000.0, Vec2::Y * 10000.0, c.alpha(0.4));
    draw_line(d, Vec2::ZERO, Vec2::X * 10.0, c);
    draw_line(d, Vec2::ZERO, Vec2::Y * 10.0, c);
    for r in (1000..=10000).step_by(1000) {
        draw_circle(d, Vec2::ZERO, r as f32, Color::GRAY.alpha(0.2));
    }
}

const CENTROID_COLOR: Color = Color::GREEN;
const CENTER_OF_MASS_COLOR: Color = Color::RED;
const ORIGIN_COLOR: Color = Color::BLUE;

fn draw_trackers(d: &mut RaylibDrawHandle, trackers: &Components<Tracker>, detailed: bool) {
    for tracker in trackers.values() {
        let series = tracker.series();

        if detailed {
            let colors = [ORIGIN_COLOR, CENTER_OF_MASS_COLOR, CENTROID_COLOR];
            for (s, c) in series.iter().zip(colors) {
                let strip: Vec<_> = s.iter().map(|p| glam_to_raylib_swap_y(*p)).collect();
                d.draw_line_strip(&strip, c)
            }
        } else {
            let s = tracker.center_of_mass();
            let strip: Vec<_> = s.iter().map(|p| glam_to_raylib_swap_y(*p)).collect();
            d.draw_line_strip(&strip, Color::GRAY.alpha(0.7));
        }
    }
}

fn draw_hovered_inventory(d: &mut RaylibDrawHandle, world: &World, client: &FrontEnd) {
    let _free = some_or_return!(client.scene_graph.free());
    let loc = some_or_return!(client.hovered_grid_loc());
    let grid = ok_or_return!(world.grids.try_get(loc.grid_id));
    let occ = some_or_return!(grid.get_parts_at(loc.coord));
    let part_id = some_or_return!(occ.at_layer(PartLayer::Internal));
    let part = ok_or_return!(world.parts.try_get(part_id));
    let inv = ok_or_return!(world.inventories.try_get(part_id));
    let local = part.region.to_local(loc.coord);
    let slot_id = some_or_return!(inv.get_slot_at(local));
    let slot = some_or_return!(inv.get_slot(slot_id));

    let part_iso = grid.origin() * part.region.origin_isometry();
    draw_inventory_slot(d, slot, part_iso);
}

fn draw_inventory_slot(d: &mut RaylibDrawHandle, slot: &InvSlot, part_iso: Isometry2d) {
    let (min, max) = slot.location();
    let avg = (max + min).to_meters() / 2.0;
    let center_iso = part_iso.offset(avg);

    let dims = (max - min).inner().as_uvec2();
    let pl = GridRegion::new(min, Rotation::East, dims);
    let color = if let Some(item) = slot.item() {
        let c = item.color();
        Color::new(c[0], c[1], c[2], 200)
    } else {
        Color::GRAY.alpha(0.6)
    };
    draw_grid_region(d, part_iso, pl, color, Color::BLACK, slot.fill_percentage());

    let font_size = (pl.grid_aligned_dims().to_meters().min_element() / 5.0).max(0.08);

    if let Some(item) = slot.item() {
        let text = format!("{:?}", item);
        draw_text_centered_bg(d, center_iso, &text, font_size);
    }
}

fn draw_inventories(
    d: &mut RaylibDrawHandle,
    grids: &Components<VehicleGrid>,
    parts: &Components<Part>,
    inventories: &Components<Inventory>,
) {
    for grid in grids.values() {
        let origin = grid.origin();
        for part_id in &grid.parts {
            let inv = ok_or_continue!(inventories.try_get(*part_id));
            let part = ok_or_continue!(parts.try_get(*part_id));
            let part_iso = origin * part.region.origin_isometry();

            for slot in inv.slots() {
                draw_inventory_slot(d, slot, part_iso);
            }
        }
    }
}

fn draw_docking_interface(
    d: &mut RaylibDrawHandle,
    world: &World,
    docking: &DockingInterface,
) -> BaryResult<()> {
    let parent = world.grids.try_get(docking.parent.grid_id)?;
    let child = world.grids.try_get(docking.child.grid_id)?;

    for (grid, color, is_child) in [(parent, Color::WHITE, false), (child, Color::ORANGE, true)] {
        for part_id in &grid.parts {
            let part = world.parts.try_get(*part_id)?;
            let mut pl = part.region;

            if is_child {
                pl.rotate(docking.rotation);
                pl.shift(docking.offset);
            }

            draw_grid_region(d, parent.origin(), pl, color.alpha(0.2), color, 1.0);
        }
    }

    Ok(())
}

fn draw_grid_far_indicators(
    grids: &Components<VehicleGrid>,
    d: &mut RaylibDrawHandle,
    client: &FrontEnd,
    camera: &Camera2D,
    assets: &Assets,
) {
    if camera.zoom > ZOOM_NEAR_FAR_THRESHOLD {
        return;
    }

    let marker_radius = 8.0f32;

    let mut markers = Vec::new();

    struct Marker<'a> {
        id: Ent,
        screen_pos: Vector2,
        moved_screen_pos: Vector2,
        angle: f32,
        name: &'a str,
        is_controllable: bool,
    }

    for (id, grid) in grids.iter() {
        let loc = grid.centroid_isometry();
        let p = glam_to_raylib_swap_y(loc.translation);
        let q = d.get_world_to_screen2D(p, camera);
        let angle = loc.rotation as f32 - camera.rotation.to_radians();

        let marker = Marker {
            id: *id,
            screen_pos: q,
            moved_screen_pos: q,
            angle,
            name: grid.name.as_str(),
            is_controllable: !grid.computers.is_empty(),
        };

        markers.push(marker);
    }

    for _ in 0..4 {
        for i in 0..markers.len() {
            let mut push = Vector2::zero();

            for other in &markers {
                let current_marker = &markers[i];

                if current_marker.id == other.id {
                    continue;
                }

                let ds = current_marker.moved_screen_pos - other.moved_screen_pos;

                let ds = ds.normalized() * 30.0 / (0.3 + ds.length());

                push += ds;
            }

            let marker = markers.get_mut(i).unwrap();
            marker.moved_screen_pos += push;
        }
    }

    let get_triangle = |center: Vector2, angle: f32| {
        let o = raylib_to_glam_invert_y(center);
        let u = Vec2::X * marker_radius;
        let a = o + rotate(u, angle);
        let b = o + rotate(u, angle + PI * 0.75);
        let c = o + rotate(u, angle - PI * 0.75);

        (
            glam_to_raylib_swap_y(a),
            glam_to_raylib_swap_y(b),
            glam_to_raylib_swap_y(c),
        )
    };

    let font = assets.ui_font();

    // draw the markers
    for marker in markers {
        let color = if marker.is_controllable {
            Color::ORANGE
        } else {
            Color::GRAY
        };
        d.draw_line_v(marker.screen_pos, marker.moved_screen_pos, color);
        if marker.is_controllable {
            let (v1, v2, v3) = get_triangle(marker.moved_screen_pos, marker.angle);
            d.draw_triangle(v1, v2, v3, color);
        } else {
            d.draw_circle_lines_v(marker.moved_screen_pos, 6.0, Color::ORANGE);
        }

        if let Some(free) = client.scene_graph.free() {
            let is_hovered = Some(marker.id) == free.hovered_vehicle.map(|g| g.grid_id);

            if !marker.name.is_empty() {
                let color = if is_hovered {
                    Color::WHITE
                } else if client.input.is_key_pressed(rdev::Key::ShiftLeft) {
                    Color::WHITE.alpha(0.4)
                } else {
                    Color::WHEAT.alpha(0.0)
                };
                let q = marker.moved_screen_pos - Vector2::new(0.0, 35.0);
                draw_text_centered(d, &font, marker.name, q, 30.0, color);
            }
        }
    }
}

fn draw_planets(d: &mut RaylibDrawHandle, world: &World) {
    for planet in world.planets.values() {
        fill_circle(d, planet.pos.tr(), planet.body.radius, Color::LIGHTBLUE);
        fill_circle(d, planet.pos.tr(), planet.body.radius * 0.95, Color::BLUE);
        fill_circle(
            d,
            planet.pos.tr(),
            planet.body.radius * 0.9,
            Color::DARKBLUE,
        );
        draw_circle(d, planet.pos.tr(), planet.body.radius, Color::WHITE);
        draw_circle(d, planet.pos.tr(), planet.body.soi, Color::RED);
    }
}

fn draw_orbit(d: &mut RaylibDrawHandle, planet_pos: DVec2, orbit: &SparseOrbit, color: Color) {
    let mut iso = Isometry2d::new(planet_pos, 0.0).offset(orbit.center());
    iso.rotation = orbit.arg_periapsis;
    if orbit.is_hyperbolic() {
        draw_hyperbola(
            d,
            iso,
            orbit.semi_major_axis,
            orbit.semi_minor_axis(),
            orbit.ecc(),
            color,
        );
        return;
    }
    let dims = DVec2::new(orbit.semi_major_axis, orbit.semi_minor_axis()) * 2.0;
    draw_ellipse(d, iso, dims, color);
}

fn draw_orbits(d: &mut RaylibDrawHandle, world: &World) {
    for grid in world.grids.values() {
        let parent_id = some_or_continue!(grid.orbital_parent());
        let planet = some_or_continue!(world.planets.get(parent_id));
        let orbit = some_or_continue!(grid.orbit());
        let color = if grid.prop.is_error() {
            Color::RED
        } else {
            Color::ORANGE
        };
        draw_orbit(d, planet.pos.tr(), &orbit, color);
    }

    for player in world.players.values() {
        if let PlayerPosition::Free(prop) = player.pos {
            let parent_id = some_or_continue!(prop.parent());
            let planet = some_or_continue!(world.planets.get(parent_id));
            let orbit = some_or_continue!(prop.orbit());
            let color = if prop.is_error() {
                Color::RED
            } else {
                Color::TEAL
            };
            draw_orbit(d, planet.pos.tr(), &orbit, color);
        }
    }
}

pub fn draw_world(world: &World, client: &mut FrontEnd, d: &mut RaylibDrawHandle) {
    let camera = some_or_return!(client.scene_graph.camera(world, client.camera_mode));

    draw_stars(d, &world.stars, &camera, client.screen_dims);

    draw_parts(d, world, client, &camera);

    let raylib_camera = to_raylib_camera(&camera, client.screen_dims);

    // this apparently is incredibly slow; curious
    let mut c = d.begin_mode2D(raylib_camera);

    draw_planets(&mut c, world);

    draw_orbits(&mut c, world);

    draw_origin_and_range_indicators(&mut c);

    draw_asteroids(&mut c, world, client);

    if client.scene_graph.is_real_view() {
        draw_computer_targets(&mut c, world);
    }

    draw_excavators(&mut c, world);

    draw_selection_info(&mut c, &world.grids, client);

    draw_trackers(&mut c, &world.tracking, client.alt_mode);

    if let SceneGraph::Editor(e) = &client.scene_graph {
        draw_grid_lines(&mut c, &world.grids, e);
    }

    if client.alt_mode {
        draw_grid_outlines(&mut c, &world.grids);
        draw_thruster_classification(&mut c, world);
    }

    draw_outline_hovered_parts(&mut c, &world.grids, &world.parts, client);

    draw_mouse_world_position(
        &mut c,
        client.mouse_screen_position,
        &camera,
        client.screen_dims,
    );

    draw_waypoint_widget(&mut c, client);

    draw_ping_particles(&mut c, &world.particles, world.ticks);

    draw_radio_transmissions(&mut c, &world.transmissions);

    draw_transmission_rx_locations(&mut c, &client.transmissions);

    draw_editor_part(&mut c, world, client);

    draw_selected_part_cursors(&mut c, world, client);

    draw_hovered_part_cursor(&mut c, world, client);

    draw_editor_selection_region(&mut c, client, world);

    if client.alt_mode {
        draw_pipes(&mut c, &world.grids, &world.parts, &world.pipes);
        draw_inventories(&mut c, &world.grids, &world.parts, &world.inventories);
    } else {
        draw_hovered_inventory(&mut c, world, client);
    }

    if let Some(free) = client.scene_graph.free()
        && let Some(docking) = free.docking_interface()
    {
        _ = draw_docking_interface(&mut c, world, &docking);
    }

    draw_parts_under_players(&mut c, world);

    drop(c);

    draw_players(d, world, client, &camera);

    draw_grid_far_indicators(&world.grids, d, client, &raylib_camera, &client.assets);

    draw_editor_rename_field(d, client);

    draw_chat(d, &client.chat, client.screen_dims, &client.assets);

    draw_thruster_plumes_shader(d, world, client, &camera);

    draw_lights_with_shaders(d, world, client);

    draw_compass_shader(d, client, world, &camera);

    draw_attachment_points(d, client, world, &camera);

    // draw_imgui(d, gui, assets);

    // draw_animation(d, assets);

    // draw_item_menu(d, (300, 200).into());

    // draw_test_isos(&mut d)
}

fn draw_attachment_points(
    d: &mut RaylibDrawHandle,
    client: &FrontEnd,
    world: &World,
    camera: &Camera,
) {
    let mouse = some_or_return!(client.mouse_screen_position);
    let player_id = some_or_return!(client.player_id);
    let player = world
        .players
        .expect(player_id, "Expected a player for raycast");
    let PlayerPosition::Attached { grid_id, pos, .. } = player.pos else {
        return;
    };
    let grid = world.grids.expect(grid_id, "Expected a grid for raycast");
    let mouse_world = screen_to_world(camera, mouse, client.screen_dims);

    let mouse_in_grid = grid.origin().in_frame(mouse_world);
    let p = PartCoord::from_meters_floored(mouse_in_grid);

    let part_id = some_or_return!(grid.get_parts_at(p).and_then(|o| o.top()));
    let part = world.parts.expect(part_id, "Part for render");
    let proto = world
        .prototypes
        .expect(part.prototype, "Prototype for attachment");

    let color = match part.region.rot() {
        Rotation::East => Color::RED,
        Rotation::North => Color::GREEN,
        Rotation::West => Color::BLUE,
        Rotation::South => Color::YELLOW,
    };

    for iso in part.region.test_lattice_isometry() {
        let iso = grid.origin() * iso;
        let (p, _) = get_w2s_iso(camera, iso, client.screen_dims);
        d.draw_circle_v(p, 5.0, color.alpha(0.7));
    }

    let part_root = part.region.origin_isometry();

    for attach in proto.attachment.clone().unwrap_or_default() {
        let attach = PartCoord::new(attach);
        let iso = grid.origin() * part_root.offset(attach.to_meters_center());
        let (p, _) = get_w2s_iso(camera, iso, client.screen_dims);
        d.draw_circle_v(p, 9.0, Color::PURPLE);
    }
}

fn draw_compass_shader(
    d: &mut RaylibDrawHandle,
    client: &mut FrontEnd,
    world: &World,
    camera: &Camera,
) {
    let grid_id = some_or_return!(get_piloted_ship(client, world));
    let grid = ok_or_return!(world.grids.try_get(grid_id));

    let shader = &mut client.assets.compass_shader;

    set_standard_shader_values(d, 0, shader);

    let center: [f32; 2] = [
        d.get_render_width() as f32 / 2.0,
        d.get_render_height() as f32 / 2.0,
    ];

    let heading: f32 = grid.pos().rotation as f32;
    let radius: f32 = grid.bounding_radius() * camera.zoom * 1.3;
    let dot: f32 = grid.vel().tr().to_angle() as f32;

    set_shader_value(shader, "_center", center);
    set_shader_value(shader, "_radius", radius);
    set_shader_value(shader, "_heading", heading);
    set_shader_value(shader, "_direction_of_travel", dot);

    let mut s = d.begin_shader_mode(shader);

    s.draw_rectangle(
        0,
        0,
        s.get_render_width(),
        s.get_render_height(),
        Color::WHITE,
    );
}

fn draw_parts_under_players(d: &mut RaylibDrawHandle, world: &World) {
    for player in world.players.values() {
        let PlayerPosition::Attached { grid_id, pos, .. } = player.pos else {
            continue;
        };
        let grid = world.grids.get(grid_id).expect("Expected a grid");
        let p = PartCoord::from_meters_floored(pos.translation);
        let parts = grid.get_parts_at(p);
        if let Some(parts) = parts {
            for (_, part_id) in parts.iter() {
                let part = world.parts.get(part_id).expect("Expected a part");
                draw_grid_region(
                    d,
                    grid.origin(),
                    part.region,
                    Color::WHITE.alpha(0.1),
                    Color::WHITE.alpha(0.7),
                    1.0,
                );
            }
            draw_grid_coord(d, grid.origin(), p, Color::ORANGE.alpha(0.2), true);
        }
    }
}

fn get_player_pos(player: &Player, grids: &Components<VehicleGrid>) -> Option<Isometry2d> {
    match player.pos {
        PlayerPosition::Free(prop) => Some(prop.pos()),
        PlayerPosition::Piloting(..) => None,
        PlayerPosition::Attached { grid_id, pos, .. } => {
            let grid = grids.get(grid_id)?;
            Some(grid.origin() * pos)
        }
    }
}

fn draw_player_debug_info(
    d: &mut RaylibDrawHandle,
    player: &Player,
    world: &World,
    frontend: &FrontEnd,
    camera: &Camera,
) {
    let Some(iso) = get_player_pos(player, &world.grids) else {
        return;
    };

    let vel = match player.pos {
        PlayerPosition::Attached { grid_id, pos, vel } => {
            let grid = world.grids.get(grid_id).expect("Expected a grid");
            let com_offset = pos.translation - grid.center_of_mass;
            let added_vel = rotate_f64(
                grid.vel().rotation * com_offset,
                PI_64 / 2.0 + grid.pos().rotation,
            );
            rotate_f64(vel.translation, grid.pos().rotation) + added_vel
        }
        PlayerPosition::Free(prop) => prop.vel().translation,
        _ => return,
    };

    let q = get_world_to_screen(camera, iso.translation, frontend.screen_dims);
    let r = get_world_to_screen(camera, iso.translation + vel, frontend.screen_dims);

    d.draw_line_v(glam_to_raylib(q), glam_to_raylib(r), Color::RED);
}

fn draw_players(d: &mut RaylibDrawHandle, world: &World, frontend: &FrontEnd, camera: &Camera) {
    for (id, player) in world.players.iter() {
        let Some(iso) = get_player_pos(player, &world.grids) else {
            continue;
        };

        let q = get_world_to_screen(camera, iso.translation, frontend.screen_dims);

        let p = q.with_y(-q.y);

        let r = 0.1 * camera.zoom;

        if player.is_connected {
            fill_circle(d, p, r, Color::GRAY);
            draw_isometry_axes(d, q.into(), "", DVec2::splat(r as f64 * 3.0));
        } else {
            draw_circle(d, p, r, Color::TEAL);
            draw_circle(d, p, r * 0.3, Color::BLUE);
        }
        if frontend.alt_mode {
            let text = format!("{} {} {:?}", id, player.username, player.controls);
            draw_text(d, p.into(), &text, 30.0);
            draw_player_debug_info(d, player, world, frontend, camera);
        }
    }
}

fn draw_excavator(
    d: &mut RaylibDrawHandle,
    part_id: Ent,
    ex: &Excavator,
    world: &World,
) -> BaryResult<()> {
    let part = world.parts.try_get(part_id)?;
    let grid = world.grids.try_get(part.grid_id)?;
    let part_iso = grid.origin() * part.region.center_isometry();
    draw_circle(d, part_iso.translation, ex.radius, Color::RED);

    let tiles = get_excavator_tiles(part_id, ex, world)?;

    let Some((ast_id, tiles)) = tiles else {
        return Ok(());
    };

    let ast = world.asteroids.try_get(ast_id)?;
    let tile_dims = DVec2::splat(TERRAIN_TILE_WIDTH_METERS);

    for tile in tiles {
        let o = tile.origin_isometry();
        draw_rectangle(d, ast.iso * o, tile_dims, Color::TEAL.alpha(0.5), 0.1);
    }

    Ok(())
}

fn draw_excavators(d: &mut RaylibDrawHandle, world: &World) {
    for (part_id, ex) in world.excavators.iter() {
        _ = draw_excavator(d, *part_id, ex, world);
    }
}

fn get_terrain_tile_rect(material: TerrainMaterial, variant: usize) -> Rectangle {
    let x = PIXELS_IN_TERRAIN_TILE as usize * variant;
    let y = PIXELS_IN_TERRAIN_TILE as usize * material as usize;
    Rectangle::new(
        x as f32,
        y as f32,
        PIXELS_IN_TERRAIN_TILE as f32,
        PIXELS_IN_TERRAIN_TILE as f32,
    )
}

#[allow(unused)]
fn draw_animation(d: &mut RaylibDrawHandle, assets: &Assets) {
    if let Some(anim) = &assets.terrain_spritesheet {
        d.draw_texture(anim, 100, 100, Color::WHITE);

        let i = d.get_time() * 10.0;

        let rec = Rectangle::new(i as f32, 0.0, 100.0, 100.0);

        d.draw_texture_rec(anim, rec, Vector2::new(100.0, 250.0), Color::WHITE);
    }
}

pub fn draw_selected_part_cursors(d: &mut RaylibDrawHandle, world: &World, client: &FrontEnd) {
    let free = some_or_return!(client.scene_graph.free());
    for loc in &free.selected_vehicles {
        let grid = ok_or_continue!(world.grids.try_get(loc.grid_id));
        let occ = some_or_continue!(grid.get_parts_at(loc.coord));
        for (_layer, id) in occ.iter() {
            let part = ok_or_continue!(world.parts.try_get(id));
            draw_grid_region(
                d,
                grid.origin(),
                part.region,
                Color::WHITE.alpha(0.0),
                Color::ORANGE,
                1.0,
            );

            let region = GridRegion::new(loc.coord, Rotation::East, (1, 1));

            draw_grid_region(
                d,
                grid.origin(),
                region,
                Color::TEAL.alpha(0.4),
                Color::WHITE,
                1.0,
            );
        }
    }
}

pub fn draw_editor_selection_region(d: &mut RaylibDrawHandle, client: &FrontEnd, world: &World) {
    let editor = some_or_return!(client.scene_graph.editor());
    let grid = ok_or_return!(world.grids.try_get(editor.vehicle));
    let hovered = some_or_return!(editor.hovered);
    let select_start = some_or_return!(editor.select_start);
    let start = grid.origin().offset(select_start.to_meters());
    draw_rectangle(
        d,
        start,
        Vec2::splat(PartCoord::CELL_WIDTH),
        Color::TEAL,
        0.03,
    );
    let end = grid.origin().offset(hovered.to_meters());
    draw_rectangle(
        d,
        end,
        Vec2::splat(PartCoord::CELL_WIDTH),
        Color::TEAL,
        0.03,
    );
    draw_line(d, start.translation, end.translation, Color::TEAL);
}

pub fn draw_grid_coord(
    d: &mut RaylibDrawHandle,
    origin: Isometry2d,
    coord: PartCoord,
    color: Color,
    fill: bool,
) {
    let iso = origin.offset(coord.to_meters());
    if fill {
        fill_rectangle(d, iso, Vec2::splat(PartCoord::CELL_WIDTH), color);
    } else {
        draw_rectangle(d, iso, Vec2::splat(PartCoord::CELL_WIDTH), color, 0.03);
    }
}

pub fn draw_grid_lattice_point(
    d: &mut RaylibDrawHandle,
    grid: &VehicleGrid,
    coord: PartCoord,
    color: Color,
) {
    let dims = Vec2::splat(PartCoord::CELL_WIDTH * 0.5);
    let iso = grid.origin().offset(coord.to_meters() - dims / 2.0);
    draw_rectangle(d, iso, dims, color, 0.03);
}

pub fn draw_hovered_part_cursor(d: &mut RaylibDrawHandle, world: &World, client: &FrontEnd) {
    let gridloc = some_or_return!(client.hovered_grid_loc());
    let grid = ok_or_return!(world.grids.try_get(gridloc.grid_id));

    let occ = grid
        .get_parts_at(gridloc.coord)
        .unwrap_or(&PartOccupancy::EMPTY);

    let color = if occ.has_any() {
        Color::GREEN
    } else {
        Color::GRAY
    };

    draw_grid_coord(d, grid.origin(), gridloc.coord, color, false);
}

pub fn draw_mouse_screen_position(d: &mut RaylibDrawHandle, mouse_screen_position: Option<Vec2>) {
    if let Some(pos) = mouse_screen_position {
        d.draw_circle(pos.x as i32, pos.y as i32, 4.0, Color::GRAY);
    }
}

fn draw_chat(d: &mut RaylibDrawHandle, chat: &Chat, screen_dims: Vec2, assets: &Assets) {
    let font_size = 22f32;
    let x = 10;
    let mut y = screen_dims.y - font_size - 10.0;

    for log in chat.logs() {
        let t = format_log(log);
        let pos = Vector2::new(x as f32, y);
        let font = assets.ui_font();
        d.draw_text_ex(font.as_ref(), &t, pos, font_size, 0.0, Color::WHITE);
        y -= font_size;
    }
}

pub fn draw_text_centered(
    d: &mut RaylibDrawHandle,
    font: &Font,
    text: &str,
    pos: Vector2,
    font_size: f32,
    color: Color,
) {
    if text.is_empty() {
        return;
    }

    let spacing = 0.0;
    let dims = font.measure_text(text, font_size, spacing);
    let text_origin = Vector2::new(pos.x - dims.x / 2.0, pos.y - dims.y / 2.0);

    d.draw_text_ex(font, text, text_origin, font_size, spacing, color);
}

pub fn draw_text_centered_weak(
    d: &mut RaylibDrawHandle,
    font: &WeakFont,
    text: &str,
    pos: Vector2,
    font_size: i32,
    color: Color,
) {
    if text.is_empty() {
        return;
    }

    let spacing = 1.0;
    let dims = font.measure_text(text, font_size as f32, spacing);
    let text_origin = Vector2::new(pos.x - dims.x / 2.0, pos.y - dims.y / 2.0);

    d.draw_text_ex(font, text, text_origin, font_size as f32, spacing, color);
}

fn draw_grid_region(
    d: &mut RaylibDrawHandle,
    root: Isometry2d,
    pl: GridRegion,
    fill: Color,
    border: Color,
    fill_pct: f32,
) {
    let bottom_left = pl.bottom_left().to_meters().as_dvec2();
    let dims = pl.grid_aligned_dims().to_meters();
    let mut iso = root;
    iso.translation += iso.local_x() * bottom_left.x + iso.local_y() * bottom_left.y;

    let mut partial_dims = dims;
    partial_dims.x *= fill_pct;

    fill_rectangle(d, iso, partial_dims, fill);
    draw_rectangle(d, iso, dims, border, 0.08);
}

fn draw_outline_hovered_parts(
    d: &mut RaylibDrawHandle,
    grids: &Components<VehicleGrid>,
    parts: &Components<Part>,
    client: &FrontEnd,
) {
    let loc = some_or_return!(client.hovered_grid_loc());
    let grid = ok_or_return!(grids.try_get(loc.grid_id));
    let occ = some_or_return!(grid.get_parts_at(loc.coord));
    let origin = grid.origin();

    for (layer, id) in occ.iter() {
        let border_color = match layer {
            PartLayer::Internal => Color::WHITE,
            PartLayer::Exterior => Color::PURPLE,
            PartLayer::Structural => Color::RED,
            _ => continue,
        };

        if let Ok(part) = parts.try_get(id) {
            draw_grid_region(
                d,
                origin,
                part.region,
                Color::PURPLE.alpha(0.3),
                border_color,
                1.0,
            );
        }
    }
}

fn draw_stars(
    d: &mut RaylibDrawHandle,
    stars: &Components<Star>,
    camera: &Camera,
    screen_dims: Vec2,
) {
    for star in stars.values() {
        let xy = Vec2::new(star.pos.x, star.pos.y);
        let offset = (xy - camera.isometry.translation.as_vec2()) * star.pos.z;
        let offset = offset.with_y(-offset.y);
        let offset =
            camera.zoom * rotate(offset, camera.isometry.rotation as f32) + screen_dims / 2.0;
        d.draw_pixel(
            offset.x as i32,
            offset.y as i32,
            Color::WHITE.alpha(star.alpha),
        );
    }
}

fn get_orbital_parent_name(world: &World, parent: Ent) -> Option<&str> {
    let planet = world.planets.get(parent)?;
    Some(&planet.name)
}

fn get_piloted_ship(fr: &FrontEnd, world: &World) -> Option<Ent> {
    let SceneGraph::LockedToPlayer(state) = &fr.scene_graph else {
        return None;
    };

    let Some(player) = world.players.get(state.player_id) else {
        return None;
    };

    if let PlayerPosition::Piloting(id, ..) = &player.pos {
        Some(*id)
    } else {
        None
    }
}

pub fn draw_selected_grid_info(d: &mut RaylibDrawHandle, client: &FrontEnd, world: &World) {
    let font_size = 18.0;

    let player_id = some_or_return!(client.player_id);
    let player = world.players.get(player_id).expect("Expected a player");

    let labels = match player.pos {
        PlayerPosition::Free(prop) => {
            let orbital_label = prop
                .parent()
                .and_then(|id| get_orbital_parent_name(world, id))
                .map(|s| format!("Orbiting {s}"))
                .unwrap_or_default();

            let p = prop.pos().as_vec3();
            let v = prop.vel().as_vec3();
            let a = prop.acc().as_vec3();
            let b = prop.body_fixed_accel().as_vec3();

            let mut labels = vec![
                Some(format!("ORBIT     {orbital_label}")),
                Some(String::new()),
                Some(format!("      {:>9}{:>9}{:>9}", "X", "Y", "A")),
                Some(format!("POS   {:>9.1}{:>9.1}{:>9.1}", p.x, p.y, p.z)),
                Some(format!("VEL   {:>9.1}{:>9.1}{:>9.1}", v.x, v.y, v.z)),
                Some(format!("ACC   {:>9.1}{:>9.1}{:>9.1}", a.x, a.y, a.z)),
                Some(format!("BFA   {:>9.1}{:>9.1}{:>9.1}", b.x, b.y, b.z)),
            ];

            if let Some(orbit) = prop.orbit() {
                labels.push(Some("".into()));
                let rp = orbit.periapsis_r();
                let ra = orbit.apoapsis_r();
                let e = orbit.ecc();
                labels.push(Some(format!("OBT   {:>15.6}{:>15.6}{:>5.2}", rp, ra, e)));
            }

            labels
        }
        PlayerPosition::Attached { .. } => {
            vec![]
        }
        PlayerPosition::Piloting(grid_id, _) => {
            let grid = world.grids.get(grid_id).expect("Expected a grid");
            let blueprint_label = grid
                .blueprint
                .as_ref()
                .map(|bp| format!("{}-{}", bp.0.to_uppercase(), bp.1));

            let p = grid.pos().as_vec3();
            let v = grid.vel().as_vec3();
            let a = grid.acc().as_vec3();
            let b = grid.body_fixed_accel().as_vec3();

            let orbital_label = grid
                .orbital_parent()
                .and_then(|id| get_orbital_parent_name(world, id))
                .map(|s| format!("Orbiting {s}"))
                .unwrap_or_default();

            let tons = grid.parts_mass.to_kg_f64() / 1000.0;

            let mut labels = vec![
                Some(format!("NAME      {}", grid.name)),
                blueprint_label.map(|s| format!("MODEL     {}", s)),
                Some(format!("PARTS     {}", grid.parts.len())),
                Some(format!("MASS      {:.1} TONS", tons,)),
                Some(format!("ORBIT     {orbital_label}")),
                Some(String::new()),
                Some(format!("      {:>9}{:>9}{:>9}", "X", "Y", "A")),
                Some(format!("POS   {:>9.1}{:>9.1}{:>9.1}", p.x, p.y, p.z)),
                Some(format!("VEL   {:>9.1}{:>9.1}{:>9.1}", v.x, v.y, v.z)),
                Some(format!("ACC   {:>9.1}{:>9.1}{:>9.1}", a.x, a.y, a.z)),
                Some(format!("BFA   {:>9.1}{:>9.1}{:>9.1}", b.x, b.y, b.z)),
            ];

            if let Some(orbit) = grid.orbit() {
                labels.push(Some("".into()));
                let rp = orbit.periapsis_r();
                let ra = orbit.apoapsis_r();
                labels.push(Some(format!("OBT   {:>15.6}{:>15.6}", rp, ra)));
            }

            labels
        }
    };

    let font = client.assets.ui_font();
    let mut y = 400.0;
    for label in labels {
        let Some(label) = label else {
            continue;
        };
        let pos = Vector2::new(200.0, y);
        d.draw_text_ex(font.as_ref(), &label, pos, font_size, 0.0, Color::GRAY);
        y += font_size * 1.3;
    }
}

pub fn draw_blueprint(bp: &Blueprint, isometry: Isometry2d, d: &mut RaylibDrawHandle) {
    for draw_layer in PartLayer::draw_order() {
        let color = match draw_layer {
            PartLayer::Exterior => Color::WHITE,
            PartLayer::Internal => Color::BLUE,
            PartLayer::Plumbing => continue,
            PartLayer::Structural => Color::GRAY,
        };
        for (_, part) in bp.parts() {
            if part.layer() != draw_layer {
                continue;
            }

            let iso = part_isometry(isometry, part.region);

            let dims = part.region.part_aligned_dims().to_meters();
            fill_rectangle(d, iso, dims, color.alpha(0.4));
        }
    }
}

pub fn is_zoomed_out(camera: &Camera2D) -> bool {
    camera.zoom > 0.1
}

pub fn draw_thruster_classification(d: &mut RaylibDrawHandle, world: &World) {
    for grid in world.grids.values() {
        let root = grid.origin();
        for thruster_id in &grid.thrusters {
            let part = ok_or_continue!(world.parts.try_get(*thruster_id));
            let thruster = ok_or_continue!(world.thrusters.try_get(*thruster_id));
            let part_iso = part.region.center_isometry();
            let wrench = body_frame_wrench(
                thruster.max_thrust(),
                part_iso.translation,
                part.region.rot(),
                grid.center_of_mass,
            );

            let color = if !thruster.is_rcs() {
                Color::TEAL
            } else {
                if wrench.rotation > 0.0 {
                    Color::RED
                } else {
                    Color::GREEN
                }
            };

            draw_grid_region(d, root, part.region, color.alpha(0.7), Color::MAROON, 1.0);
        }
    }
}

pub fn draw_grid_outlines(d: &mut RaylibDrawHandle, grids: &Components<VehicleGrid>) {
    for grid in grids.values() {
        let origin = grid.origin();
        let pose = grid.pos();
        let centroid = grid.centroid_isometry();
        let bottom_left = PartCoord::new(grid.vehicle_bounds.0).to_meters();
        let top_right = PartCoord::new(grid.vehicle_bounds.1).to_meters();
        let bl_iso = origin.offset(bottom_left);
        let dims = top_right - bottom_left;
        draw_rectangle(d, bl_iso, dims, Color::WHITE, 0.03);

        let markers = [
            (origin, ORIGIN_COLOR),
            (centroid, CENTROID_COLOR),
            (pose, CENTER_OF_MASS_COLOR),
        ];

        for (p, _color) in markers {
            fill_circle(d, p.translation, 0.11, Color::BLACK);
        }

        for (p, c) in markers {
            draw_circle(d, p.translation, 0.1, c);
        }

        for (p, c) in markers {
            fill_circle(d, p.translation, 0.05, c);
        }

        // axes
        let origin = grid.origin();
        let x_axis = origin.offset(Vec2::X * 10.0).translation;
        let y_axis = origin.offset(Vec2::Y * 10.0).translation;
        draw_line(d, origin.translation, x_axis, Color::RED);
        draw_line(d, origin.translation, y_axis, Color::GREEN);
        draw_circle(d, origin.translation, 0.15, Color::BLUE);

        draw_circle(
            d,
            grid.centroid_isometry().tr(),
            grid.bounding_radius(),
            Color::PURPLE,
        );
    }
}

pub fn draw_editor_part(d: &mut RaylibDrawHandle, world: &World, client: &FrontEnd) {
    let editor = some_or_return!(client.scene_graph.editor());
    let proto_id = some_or_return!(editor.prototype_id);
    let coord = some_or_return!(editor.hovered);
    let proto = ok_or_return!(world.prototypes.try_get(proto_id));
    let grid_pose = some_or_return!(get_grid_origin(&world.grids, editor.vehicle));
    let cl = proto.classification();
    let pl = GridRegion::new(coord, editor.part_rotation, proto.dims);
    draw_part(d, pl, cl, grid_pose, false, false);
    draw_part_arrow(d, pl, grid_pose);
}

pub fn draw_editor_rename_field(d: &mut RaylibDrawHandle, fe: &FrontEnd) {
    let font = fe.assets.ui_font();
    let editor = some_or_return!(fe.scene_graph.editor());
    let (field, is_name) = some_or_return!(&editor.vehicle_name_field);

    let pos = glam_to_raylib(fe.screen_dims / 2.0);

    let font_size = 48.0;
    let spacing = 0.0;
    let padding = 20;

    let (text, text_color) = if field.contents().is_empty() {
        if *is_name {
            ("(type here to rename ship)".to_string(), Color::GRAY)
        } else {
            ("(type here to rename blueprint)".to_string(), Color::GRAY)
        }
    } else {
        (field.contents().to_string(), Color::WHITE)
    };

    let dims = font.measure_text(&text, font_size, spacing)
        + Vector2::new(padding as f32, padding as f32) * 2.0;

    let width = d.get_render_width() + padding * 2;
    let height = dims.y as i32;

    let x = -padding;
    let y = pos.y as i32 - height / 2;

    d.draw_rectangle(x, y, width, height, Color::BLACK.alpha(0.8));
    d.draw_rectangle_lines(x, y, width, height, Color::WHITE);
    draw_text_centered(d, font.as_ref(), &text, pos, font_size, text_color);
}

pub fn get_hovered_prototype(client: &FrontEnd, world: &World) -> Option<Ent> {
    let editor = client.scene_graph.editor()?;
    let layer = editor.layer?;
    let coord = editor.hovered?;
    let grid = world.grids.try_get(editor.vehicle).ok()?;
    let occ = grid.get_parts_at(coord)?;
    let part_id = occ.at_layer(layer)?;
    let part = world.parts.try_get(part_id).ok()?;
    Some(part.prototype)
}

pub fn draw_part(
    d: &mut RaylibDrawHandle,
    pl: GridRegion,
    cl: PartClassification,
    grid_isometry: Isometry2d,
    grayed: bool,
    border: bool,
) {
    let class_color = match cl {
        PartClassification::Cargo => Color::GREEN,
        PartClassification::Machine => Color::PURPLE,
        PartClassification::Thruster => Color::MAROON,
        PartClassification::Auxiliary => Color::YELLOW,
        PartClassification::DockingPort => Color::ORANGE,
        PartClassification::Computer => Color::RED,
        PartClassification::Structure => Color::GRAY.alpha(0.7),
        PartClassification::Decoration => Color::WHITE.alpha(0.7),
        PartClassification::Other => Color::GRAY,
    };

    let color = if grayed {
        Color::GRAY.alpha(0.2)
    } else {
        class_color
    };

    let iso = grid_isometry * pl.origin_isometry();
    let dims = pl.part_aligned_dims().to_meters();
    fill_rectangle(d, iso, dims, color);

    if border {
        draw_rectangle(d, iso, dims, Color::WHITE, 0.03);
    }
}

pub fn draw_part_arrow(d: &mut RaylibDrawHandle, pl: GridRegion, grid_isometry: Isometry2d) {
    let center = grid_isometry * pl.center_isometry();
    let dims = pl.part_aligned_dims().to_meters();
    let length = 0.2;
    let bottom_mid = center.offset(Vec2::X * (dims.x / 2.0 + length / 8.0));
    let v1 = glam_to_raylib_swap_y(bottom_mid.offset(Vec2::Y * length).translation);
    let v2 = glam_to_raylib_swap_y(bottom_mid.offset(-Vec2::Y * length).translation);
    let v3 = glam_to_raylib_swap_y(bottom_mid.offset(Vec2::X * length).translation);

    d.draw_triangle(v1, v2, v3, Color::GREENYELLOW);
}

pub fn draw_parts(d: &mut RaylibDrawHandle, world: &World, client: &FrontEnd, camera: &Camera) {
    if camera.zoom < 2.0 {
        return;
    }

    let (focus_vehicle, focus_layer) = if let SceneGraph::Editor(e) = &client.scene_graph {
        (Some(e.vehicle), e.layer)
    } else {
        (None, None)
    };

    for (grid_id, grid) in world.grids.iter() {
        let is_focus_vehicle = focus_vehicle == Some(*grid_id) || focus_vehicle.is_none();

        for draw_layer in PartLayer::draw_order() {
            for part_id in &grid.parts {
                let Ok(part) = world.parts.try_get(*part_id) else {
                    continue;
                };

                let Ok(proto) = world.prototypes.try_get(part.prototype) else {
                    continue;
                };

                if part.layer != draw_layer {
                    continue;
                }

                let is_focus_layer = Some(part.layer) == focus_layer || focus_layer.is_none();

                let is_shown = is_focus_layer && is_focus_vehicle;

                let tint = if is_shown {
                    Color::WHITE
                } else {
                    Color::WHITE.alpha(0.1)
                };

                let pct = part.construction.pct();
                let tint = tint.alpha(pct * 0.8 + 0.2);

                let sprite = client
                    .assets
                    .part_textures
                    .get(&proto.name)
                    .expect(&format!("Expected sprite with name {}", proto.name));

                let part_iso = match part.region.rot() {
                    Rotation::East => part.region.top_left_isometry(),
                    Rotation::North => part.region.bottom_left_isometry(),
                    Rotation::South => part.region.top_right_isometry(),
                    Rotation::West => part.region.bottom_right_isometry(),
                };

                let iso = grid.origin() * part_iso;
                let (p, angle) = get_w2s_iso(camera, iso, client.screen_dims);
                let scale = camera.zoom / 20.0;
                d.draw_texture_ex(sprite, p, angle.to_degrees(), scale, tint);

                let dims = part.region.part_aligned_dims().to_meters();

                if !part.construction.is_done() {
                    let progress = 1.0 - part.construction.pct();

                    let mut w = dims.x * scale * 20.0;
                    let mut h = dims.y * scale * 20.0;

                    if w < h {
                        h *= progress;
                    } else {
                        w *= progress;
                    }

                    let rec = Rectangle::new(p.x, p.y, w, h);
                    d.draw_rectangle_pro(
                        rec,
                        Vector2::zero(),
                        angle.to_degrees(),
                        Color::BLUE.alpha(0.3),
                    );
                }
            }

            // if draw_layer == PartLayer::Plumbing {
            //     let is_shown = focus_layer == Some(PartLayer::Plumbing) || focus_layer.is_none();
            //     let alpha = if is_shown { 1.0 } else { 0.2 };
            //     // _ = draw_pipes_for_grid(d, &world, *grid_id, assets, alpha);
            // }
        }
    }
}

pub fn draw_grid_silhouette(
    d: &mut RaylibDrawHandle,
    grid: &VehicleGrid,
    grid_origin: Isometry2d,
    color: Color,
) {
    for occ in grid.occupied_cells() {
        draw_grid_coord(d, grid_origin, occ, color, true);
    }
}

pub fn draw_computer_targets(d: &mut RaylibDrawHandle, world: &World) {
    for (cpu_id, cpu) in world.computers.iter() {
        let Ok(part) = world.parts.try_get(*cpu_id) else {
            continue;
        };

        let Ok(grid) = world.grids.try_get(part.grid_id) else {
            continue;
        };

        let Some(pose) = cpu.current_waypoint() else {
            continue;
        };

        draw_grid_silhouette(
            d,
            grid,
            pose.offset(-grid.center_of_mass),
            Color::GRAY.alpha(0.2),
        );
    }
}

pub fn draw_grid_blueprints(d: &mut RaylibDrawHandle, world: &World, camera: &Camera2D) {
    for (grid_id, grid) in world.grids.iter() {
        if camera.zoom > 0.1 {
            let Ok(bp) = get_blueprint(world, *grid_id) else {
                continue;
            };
            let origin = grid.origin();
            draw_blueprint(&bp, origin, d);
            // draw_isometry_axes(d, grid.pose, &grid.name);
            let s = format!("{} / {}", grid.parts.len(), grid.parts_mass);
            draw_text(d, origin, &s, 1.5);
        }
    }
}

#[allow(unused)]
fn draw_test_isos(d: &mut RaylibDrawHandle) {
    let test_isos = [
        (
            Color::RED,
            Isometry2d::new((10.0, 20.0), 40.0f32.to_radians()),
        ),
        (
            Color::GREEN,
            Isometry2d::new((40.0, 12.0), -10.0f32.to_radians()),
        ),
        (
            Color::BLUE,
            Isometry2d::new((70.0, 50.0), d.get_time() as f32),
        ),
    ];

    for (color, iso) in test_isos {
        let dims = Vec2::new(10.0, 4.0);
        fill_rectangle(d, iso, dims, color.alpha(0.5));
        draw_isometry_axes(d, iso, "TST", DVec2::splat(8.0));
    }
}

fn draw_ping_particles(d: &mut RaylibDrawHandle, particles: &Vec<Particle>, current_tick: u64) {
    for particle in particles {
        match particle {
            Particle::Dust(dust) => {
                fill_circle(
                    d,
                    dust.pos(current_tick),
                    0.11,
                    Color::GRAY.alpha(0.6 * dust.alpha(current_tick)),
                );
            }
            Particle::Ping(ping) => {
                let wavelength = 1.0;
                let ticks_per_wave = 25;
                let n_waves = 10;
                let vel = wavelength / ticks_per_wave as f32;
                let init_offset = (current_tick - ping.start_tick()) % ticks_per_wave;

                let r0 = init_offset as f32 * vel;

                let rmax = wavelength * n_waves as f32;

                for r in linspace(r0, r0 + rmax, n_waves) {
                    let a = (1.0 - r / rmax).clamp(0.0, 1.0);
                    draw_circle(d, ping.pos(), r, Color::ORANGE.alpha(a));
                }
            }
        }
    }
}

fn draw_radio_transmissions(
    d: &mut RaylibDrawHandle,
    transmissions: &Components<RadioTransmission>,
) {
    for tr in transmissions.values() {
        let color = if tr.is_response() {
            Color::TEAL
        } else {
            Color::RED
        };

        let alpha = (tr.remaining_range() / 2000.0).clamp(0.0, 0.8);

        draw_circle(d, tr.origin(), tr.radius(), color.alpha(alpha as f32));
    }
}

fn draw_transmission_rx_locations(
    d: &mut RaylibDrawHandle,
    rts: &Components<ReceivedTransmission>,
) {
    for rt in rts.values() {
        draw_circle(d, rt.received_location, 50.0, Color::RED);
        draw_circle(d, rt.original.origin(), 50.0, Color::GREEN);
        draw_line(d, rt.received_location, rt.original.origin(), Color::TEAL);
    }
}

fn draw_waypoint_widget(d: &mut RaylibDrawHandle, client: &FrontEnd) {
    let free = some_or_return!(client.scene_graph.free());
    if free.selected_vehicles.is_empty() {
        return;
    }
    let start = some_or_return!(free.waypoint_widget);
    let screen_pos = some_or_return!(client.mouse_screen_position);
    let end = screen_to_world(&free.camera, screen_pos, client.screen_dims);
    draw_line(d, start, end, Color::GRAY);

    let n_ships = free.selected_vehicles.len();

    for i in 0..n_ships {
        let s = if n_ships == 1 {
            1.0
        } else {
            i as f64 / (n_ships - 1) as f64
        };

        let p = start.lerp(end, s);

        draw_circle(d, p, 10.0 / free.camera.zoom, Color::GRAY)
    }
}

fn draw_mouse_world_position(
    d: &mut RaylibDrawHandle,
    mouse_screen_position: Option<Vec2>,
    camera: &Camera,
    screen_dims: Vec2,
) {
    let Some(screen_pos) = mouse_screen_position else {
        return;
    };

    let world_pos = screen_to_world(camera, screen_pos, screen_dims);
    let r = 10.0 / camera.zoom;
    draw_circle(d, world_pos, r, Color::WHITE);
}

pub fn draw_line(
    d: &mut RaylibDrawHandle,
    start: impl Into<DVec2>,
    end: impl Into<DVec2>,
    color: Color,
) {
    let start = glam_to_raylib_swap_y(start);
    let end = glam_to_raylib_swap_y(end);
    d.draw_line_v(start, end, color);
}

pub fn draw_line_width(
    d: &mut RaylibDrawHandle,
    start: impl Into<DVec2>,
    end: impl Into<DVec2>,
    thick: f32,
    color: Color,
) {
    let start = glam_to_raylib_swap_y(start);
    let end = glam_to_raylib_swap_y(end);
    d.draw_line_ex(start, end, thick, color);
}

#[allow(unused)]
fn draw_parts_zoo(parts: &Components<PartPrototype>, d: &mut RaylibDrawHandle) {
    let x = 0;
    let mut y = 0;
    for proto in parts.values() {
        // if let Some(t) = texture {
        //     d.draw_texture_ex(
        //         t,
        //         Vector2::new(x as f32, y as f32),
        //         0.0,
        //         1.0 / 5.0,
        //         Color::WHITE,
        //     );
        // }

        let rect = Rectangle::new(x as f32, y as f32, proto.dims.x as f32, proto.dims.y as f32);

        d.draw_rectangle_lines_ex(rect, 0.3, Color::TEAL.alpha(0.7));

        y += proto.dims.y as i32 + 1;
    }
}

fn draw_rectangle(
    d: &mut RaylibDrawHandle,
    iso: Isometry2d,
    dims: impl Into<DVec2>,
    color: Color,
    t: impl Into<f64>,
) {
    let dims = dims.into();
    let t = t.into() as f32;
    let xoff = iso.local_x() * dims.x;
    let yoff = iso.local_y() * dims.y;
    let w = glam_to_raylib_swap_y(iso.translation);
    let x = glam_to_raylib_swap_y(iso.translation + xoff);
    let y = glam_to_raylib_swap_y(iso.translation + xoff + yoff);
    let z = glam_to_raylib_swap_y(iso.translation + yoff);
    for window in [w, x, y, z, w].windows(2) {
        d.draw_line_ex(window[0], window[1], t, color);
    }
}

pub fn fill_rectangle(
    d: &mut RaylibDrawHandle,
    iso: Isometry2d,
    dims: impl Into<DVec2>,
    color: Color,
) {
    let dims = dims.into().as_vec2();
    let rec = Rectangle::new(
        iso.translation.x as f32,
        -iso.translation.y as f32,
        dims.x,
        dims.y,
    );
    let origin = Vector2::new(0.0, dims.y);
    let rotation = -iso.rotation.to_degrees() as f32;
    d.draw_rectangle_pro(rec, origin, rotation, color);
}

pub fn fill_circle(d: &mut RaylibDrawHandle, p: impl Into<DVec2>, r: impl Into<f64>, color: Color) {
    let center = glam_to_raylib_swap_y(p);
    d.draw_circle_v(center, r.into() as f32, color);
}

pub fn draw_circle(d: &mut RaylibDrawHandle, p: impl Into<DVec2>, r: impl Into<f64>, color: Color) {
    let center = glam_to_raylib_swap_y(p);
    d.draw_circle_lines_v(center, r.into() as f32, color);
}

pub fn draw_hyperbola(
    d: &mut RaylibDrawHandle,
    iso: Isometry2d,
    a: f64,
    b: f64,
    e: f64,
    color: Color,
) {
    let amax = (-1.0 / e).acos() - 0.04;
    let amin = -amax;
    let p = b.powi(2) / a;
    let points = linspace_f64(amin, amax, 500)
        .into_iter()
        .map(|a| {
            let r = p / (1.0 + e * a.cos());
            let x = -r * a.cos();
            let y = r * a.sin();
            let p = DVec2::new(x, y);
            let p = rotate_f64(p, iso.rotation);
            glam_to_raylib_swap_y(p)
        })
        .collect::<Vec<_>>();

    d.draw_line_strip(&points, color);
}

pub fn draw_ellipse(d: &mut RaylibDrawHandle, iso: Isometry2d, dims: DVec2, color: Color) {
    let points = linspace_f64(0.0, 2.0 * PI_64, 2000)
        .into_iter()
        .map(|a| {
            let x = a.cos() * dims.x / 2.0;
            let y = a.sin() * dims.y / 2.0;
            glam_to_raylib_swap_y(iso.offset((x, y)).tr())
        })
        .collect::<Vec<_>>();

    d.draw_line_strip(&points, color);
}

fn draw_selection_info(
    d: &mut RaylibDrawHandle,
    grids: &Components<VehicleGrid>,
    client: &FrontEnd,
) {
    let free = some_or_return!(client.scene_graph.free());
    if let Some(gridloc) = free.hovered_vehicle {
        let grid = ok_or_return!(grids.try_get(gridloc.grid_id));
        let loc = grid.centroid_isometry();
        let r = grid.bounding_radius();
        draw_circle(d, loc.translation, r, Color::GREEN);
        let r = grid.collision_radius();
        draw_circle(d, loc.translation, r, Color::YELLOW);
    }
    for loc in &free.selected_vehicles {
        let grid = ok_or_return!(grids.try_get(loc.grid_id));
        let loc = grid.centroid_isometry();
        let r = grid.bounding_radius() * 1.4 + 0.5;
        draw_circle(d, loc.translation, r, Color::ORANGE);
    }
}

fn get_pipe_joint_location(
    joint: PipeJoint,
    grids: &Components<VehicleGrid>,
    parts: &Components<Part>,
) -> BaryResult<Isometry2d> {
    let part = parts.try_get(joint.part_id)?;
    let grid = grids.try_get(part.grid_id)?;
    let grid_root = grid.origin();
    let part_root = part.region.origin_isometry();
    let offset = joint.offset.to_meters();
    Ok(grid_root * part_root.offset(offset))
}

fn draw_pipes_for_grid(
    d: &mut RaylibDrawHandle,
    world: &World,
    grid_id: Ent,
    assets: &Assets,
    alpha: f32,
) -> BaryResult<()> {
    let grid = world.grids.try_get(grid_id)?;
    for id in &grid.pipes {
        let pipe = world.pipes.try_get(*id)?;
        draw_pipe(d, grid, pipe, world, assets, alpha)?;
    }
    Ok(())
}

fn pipe_tile_bounds(idx: usize) -> Rectangle {
    let size = 5;
    let xoff = idx % 5;
    let yoff = idx / 5;
    let x = xoff * size;
    let y = yoff * size;
    Rectangle::new(x as f32, y as f32, size as f32, size as f32)
}

fn draw_pipe_sprite(
    d: &mut RaylibDrawHandle,
    sprites: &Texture2D,
    grid_iso: Isometry2d,
    coord: PartCoord,
    idx: usize,
    alpha: f32,
) {
    let half_cell = Vec2::splat(PartCoord::CELL_WIDTH) / 2.0;
    let iso = grid_iso * Isometry2d::from_pos(coord.to_meters());
    let p = iso.offset(half_cell).translation.as_vec2();
    let source_rec = pipe_tile_bounds(idx);
    let w = PartCoord::CELL_WIDTH;
    let dest_rec = Rectangle::new(p.x - w / 2.0, -p.y - w / 2.0, w, w);
    d.draw_texture_pro(
        sprites,
        source_rec,
        dest_rec,
        Vector2::zero(),
        -grid_iso.rotation.to_degrees() as f32,
        Color::WHITE.alpha(alpha),
    );
}

fn draw_pipe(
    d: &mut RaylibDrawHandle,
    grid: &VehicleGrid,
    pipe: &Pipe,
    world: &World,
    assets: &Assets,
    alpha: f32,
) -> BaryResult<()> {
    let sprites = assets.pipe_tilemap.as_ref().unwrap();

    let src_part = world.parts.try_get(pipe.src.part_id)?;
    let dst_part = world.parts.try_get(pipe.dst.part_id)?;
    let start = src_part.region.to_global(pipe.src.offset);
    let end = dst_part.region.to_global(pipe.dst.offset);

    let geo = PipeGeometry {
        start,
        end,
        x_first: true,
    };

    let iso = grid.origin();

    match geo.segments() {
        PipeSegments::Single(start, end) => {
            if start.0.x == end.0.x {
                if start.0.y < end.0.y {
                    // straight up
                    draw_pipe_sprite(d, sprites, iso, start, 5, alpha);
                    draw_pipe_sprite(d, sprites, iso, end, 6, alpha);
                    for y in start.0.y + 1..end.0.y {
                        let c = PartCoord::new((start.0.x, y));
                        draw_pipe_sprite(d, sprites, iso, c, 2, alpha);
                    }
                } else {
                    // straight down
                    draw_pipe_sprite(d, sprites, iso, start, 6, alpha);
                    draw_pipe_sprite(d, sprites, iso, end, 5, alpha);
                    for y in end.0.y + 1..start.0.y {
                        let c = PartCoord::new((start.0.x, y));
                        draw_pipe_sprite(d, sprites, iso, c, 2, alpha);
                    }
                }
            } else {
                if start.0.x < end.0.x {
                    // straight to the right
                    draw_pipe_sprite(d, sprites, iso, start, 0, alpha);
                    draw_pipe_sprite(d, sprites, iso, end, 7, alpha);
                    for x in start.0.x + 1..end.0.x {
                        let c = PartCoord::new((x, start.0.y));
                        draw_pipe_sprite(d, sprites, iso, c, 1, alpha);
                    }
                } else {
                    // straight to the left
                    draw_pipe_sprite(d, sprites, iso, start, 7, alpha);
                    draw_pipe_sprite(d, sprites, iso, end, 0, alpha);
                    for x in end.0.x + 1..start.0.x {
                        let c = PartCoord::new((x, start.0.y));
                        draw_pipe_sprite(d, sprites, iso, c, 1, alpha);
                    }
                }
            }
        }
        PipeSegments::Double(_start, _mid, _end) => {
            // draw_pipe_sprite(d, sprites, iso, start, 3, alpha);
            // draw_pipe_sprite(d, sprites, iso, mid, 5, alpha);
            // draw_pipe_sprite(d, sprites, iso, end, 4, alpha);
        }
    }

    Ok(())
}

fn draw_pipes(
    d: &mut RaylibDrawHandle,
    grids: &Components<VehicleGrid>,
    parts: &Components<Part>,
    pipes: &Components<Pipe>,
) {
    for pipe in pipes.values() {
        let src = ok_or_continue!(get_pipe_joint_location(pipe.src, grids, parts));
        let dst = ok_or_continue!(get_pipe_joint_location(pipe.dst, grids, parts));

        let dims = Vec2::new(0.6, 0.6) * PartCoord::CELL_WIDTH;

        let half_cell = Vec2::splat(PartCoord::CELL_WIDTH) / 2.0;
        let offset = half_cell - dims / 2.0;

        let p = src.offset(half_cell).translation;
        let q = dst.offset(half_cell).translation;

        let color = match pipe.status {
            MachineStatus::NoRoom => Color::ORANGE,
            MachineStatus::Starved => Color::BLUE,
            _ => Color::TEAL,
        };

        draw_rectangle(d, src.offset(offset), dims, Color::GREEN, 0.03);
        draw_rectangle(d, dst.offset(offset), dims, Color::RED, 0.03);
        draw_line_width(d, p, q, 0.04, color);
    }
}

fn draw_grid_lines(
    d: &mut RaylibDrawHandle,
    grids: &Components<VehicleGrid>,
    editor: &EditorState,
) {
    let grid = ok_or_return!(grids.try_get(editor.vehicle));
    let iso = grid.origin();
    let dims = grid.dims().to_meters();

    let x = (-2, dims.x.ceil() as i32 + 2);
    let y = (-2, dims.y.ceil() as i32 + 2);

    for x in x.0..=x.1 {
        let start = iso.offset(Vec2::new(x as f32, y.0 as f32)).translation;
        let end = iso.offset(Vec2::new(x as f32, y.1 as f32)).translation;
        draw_line(d, start, end, Color::GRAY.alpha(0.5));
    }
    for y in y.0..=y.1 {
        let start = iso.offset(Vec2::new(x.0 as f32, y as f32)).translation;
        let end = iso.offset(Vec2::new(x.1 as f32, y as f32)).translation;
        draw_line(d, start, end, Color::GRAY.alpha(0.5));
    }
}

fn set_shader_value<T: ShaderV>(shader: &mut Shader, name: &str, value: T) {
    let loc = shader.get_shader_location(name);
    shader.set_shader_value(loc, value);
}

fn draw_thruster_plumes_shader(
    d: &mut RaylibDrawHandle,
    world: &World,
    client: &mut FrontEnd,
    camera: &Camera,
) {
    for (thruster_id, thruster) in world.thrusters.iter() {
        if !thruster.is_visibly_firing() {
            continue;
        }

        let part = world.parts.get(*thruster_id).unwrap();
        let grid = world.grids.get(part.grid_id).unwrap();
        let mut iso = grid.origin() * part.region.center_isometry();

        let screen_size = DVec2::new(d.get_screen_width() as f64, d.get_screen_height() as f64);
        iso.translation = camera.world_to_screen(iso.translation, screen_size);
        iso.rotation += PI_64 - camera.isometry.rotation;

        draw_thruster_shader(d, client, iso, camera.zoom, world.ticks)
    }
}

fn set_standard_shader_values(d: &mut RaylibDrawHandle, ticks: u64, shader: &mut Shader) {
    let current_time: f32 = apparent_elapsed_time(ticks).as_secs_f32();
    set_shader_value(shader, "_current_time", current_time);

    let resolution = [d.get_render_width() as f32, d.get_render_height() as f32];
    set_shader_value(shader, "_resolution", resolution);

    let mouse_pos = [
        d.get_mouse_x() as f32,
        d.get_render_height() as f32 - d.get_mouse_y() as f32,
    ];
    set_shader_value(shader, "_mouse_pos", mouse_pos);
}

fn draw_thruster_shader(
    d: &mut RaylibDrawHandle,
    client: &mut FrontEnd,
    iso: Isometry2d,
    zoom: f32,
    ticks: u64,
) {
    if !client.assets.thruster_shader.is_shader_valid() {
        warn!("Invalid thruster shader");
        return;
    }

    let shader = &mut client.assets.thruster_shader;

    set_standard_shader_values(d, ticks, shader);

    let p = iso.translation.as_vec2();
    let r = iso.rotation as f32;
    set_shader_value(shader, "_isometry", [p.x, p.y, r]);

    set_shader_value(shader, "_scale", zoom);

    let mut s = d.begin_shader_mode(&mut client.assets.thruster_shader);
    s.draw_rectangle(
        0,
        0,
        s.get_render_width(),
        s.get_render_height(),
        Color::WHITE,
    );
}

fn draw_lights_with_shaders(d: &mut RaylibDrawHandle, world: &World, client: &mut FrontEnd) {
    let camera = some_or_return!(client.scene_graph.camera(world, client.camera_mode));

    let screen_size = DVec2::new(d.get_render_width() as f64, d.get_render_height() as f64);

    if camera.zoom < 2.0 {
        return;
    }

    for grid in world.grids.values() {
        let Some(cpu_id) = grid.computers.first() else {
            continue;
        };

        let Ok(cpu) = world.computers.try_get(*cpu_id) else {
            continue;
        };

        if !cpu.is_on() {
            continue;
        }

        let origin = grid.origin();

        for light_id in &grid.lights {
            let Ok(light) = world.lights.try_get(*light_id) else {
                continue;
            };
            let Ok(part) = world.parts.try_get(*light_id) else {
                continue;
            };

            if !light.is_on(world.ticks as u32) {
                continue;
            }

            let light_isometry = origin * part.region.center_isometry();

            let mut pos = camera
                .world_to_screen(light_isometry.tr(), screen_size)
                .as_vec2();

            pos.y = screen_size.y as f32 - pos.y;

            let light_color = Color::YELLOW.lerp(Color::WHITE, 0.4);

            draw_circle_shader(
                d,
                &mut client.assets.circle_shader,
                pos,
                Vec2::splat(1.5) * camera.zoom,
                light_color.alpha(0.9),
                Color::WHITE.alpha(0.0),
            );
        }
    }
}

fn draw_light_source(d: &mut RaylibDrawHandle, p: impl Into<DVec2>, r_scale: f64, color: Color) {
    let p = p.into();
    for r in [1.0f32, 1.5, 3.0] {
        let r = r_scale as f32 * r.powi(2);
        let a = 0.06;
        let color = color.alpha(a);
        fill_circle(d, p, r, color);
    }
}

#[allow(unused)]
fn draw_item_menu(d: &mut RaylibDrawHandle, origin: IVec2) {
    let n_cols: i32 = 5;

    let item_width = 24;
    let padding = 9;
    let margin = 10;

    let mut x = origin.x;
    let mut y = origin.y;
    let mut n_col = 0;

    let n_items = Item::all().count() as i32;
    let n_rows = n_items / n_cols + 1;

    {
        let bg_color = Color::new(40, 40, 40, 220);
        let bx = origin.x - margin;
        let by = origin.y - margin;
        let wx = 2 * margin + n_cols * (item_width + padding) - padding;
        let wy = 2 * margin + n_rows * (item_width + padding) - padding;
        d.draw_rectangle(bx, by, wx, wy, bg_color);
    }

    for item in Item::all() {
        let color = item.color();
        let color = Color::new(color[0], color[1], color[2], 255);
        d.draw_rectangle(x, y, item_width, item_width, color);

        x += item_width + padding;
        n_col += 1;

        if n_col == n_cols {
            x = origin.x;
            y += item_width + padding;
            n_col = 0;
        }
    }
}

fn draw_terrain_chunk(
    d: &mut RaylibDrawHandle,
    rock: &BigRock,
    chunk_index: ChunkIndex,
    chunk_id: Ent,
    world: &World,
    spritesheet: &Texture2D,
) -> bool {
    let Ok(chunk) = world.terrain_chunks.try_get(chunk_id) else {
        return false;
    };

    if chunk.visible_count == 0 {
        return false;
    }

    let iso = rock.iso * chunk_index.origin_isometry();

    let mut drew_tiles = false;

    for (tile_index, tile_id) in &chunk.tiles {
        let tile = ok_or_continue!(world.terrain_tiles.try_get(*tile_id));
        if tile.light_level() == 0 {
            continue;
        }
        drew_tiles = true;
        let top_left = iso * tile_index.top_left_isometry();
        let p = glam_to_raylib_swap_y(top_left.translation);
        let rot = -top_left.rotation.to_degrees() as f32;
        let scale = TERRAIN_TILE_WIDTH_METERS as f32;
        let source_rec = get_terrain_tile_rect(tile.material(), tile.variant());
        let dest_rec = Rectangle::new(p.x, p.y, scale, scale);
        let alpha = tile.light_level() as f32 / 10.0;
        d.draw_texture_pro(
            spritesheet,
            source_rec,
            dest_rec,
            Vector2::zero(),
            rot,
            Color::WHITE.alpha(alpha),
        );
    }

    drew_tiles
}

fn is_chunk_onscreen(
    camera: Camera,
    rock_iso: Isometry2d,
    chunk: ChunkIndex,
    client: &FrontEnd,
) -> bool {
    let dims = client.screen_dims;
    let bb = chunk.bb();
    for corner in bb.corners().iter().chain(&[bb.center]) {
        let w = rock_iso * Isometry2d::from_pos(*corner);
        let s = get_world_to_screen(&camera, w.translation, dims);
        if s.min_element() > 0.0 && s.y < dims.y && s.x < dims.x {
            return true;
        }
    }
    // TODO stopgap; implement better BB collisions
    for corner in bb.corners().iter().chain(&[bb.center]) {
        let corner = (corner - bb.center) * 0.5 + bb.center;
        let w = rock_iso * Isometry2d::from_pos(corner);
        let s = get_world_to_screen(&camera, w.translation, dims);
        if s.min_element() > 0.0 && s.y < dims.y && s.x < dims.x {
            return true;
        }
    }
    false
}

fn draw_asteroid(d: &mut RaylibDrawHandle, rock: &BigRock, world: &World, client: &FrontEnd) {
    let camera = some_or_return!(client.scene_graph.camera(world, client.camera_mode));

    let spritesheet = client
        .assets
        .terrain_spritesheet
        .as_ref()
        .expect("No terrain spritesheet");

    let mut points = Vec::new();
    for theta in linspace(0.0, PI * 2.0, 200) {
        let r = rock.ast.radius_at(theta);
        let theta = theta + rock.iso.rotation as f32;
        let p = r * rotate(Vec2::X, theta);
        let p = glam_to_raylib_swap_y(rock.iso.translation + p.as_dvec2());
        points.push(p);
    }
    d.draw_line_strip(&points, Color::WHITE);

    let mut chunks_to_draw = Vec::new();

    if camera.zoom > 1.4 {
        let camera_bb = AABB::from_arbitrary(Vec2::ZERO, client.screen_dims);
        let mut bounds: Option<(ChunkIndex, ChunkIndex)> = None;

        for corner in camera_bb.corners() {
            let w = screen_to_world(&camera, corner, client.screen_dims);
            let wrt_asteroid = in_frame(rock.iso, w);
            let chunk_index = ChunkIndex(vfloor_f64(wrt_asteroid / TERRAIN_CHUNK_WIDTH_METERS));

            if let Some((min, max)) = &mut bounds {
                min.0.x = min.0.x.min(chunk_index.0.x);
                min.0.y = min.0.y.min(chunk_index.0.y);
                max.0.x = max.0.x.max(chunk_index.0.x);
                max.0.y = max.0.y.max(chunk_index.0.y);
            } else {
                bounds = Some((chunk_index, chunk_index));
            }
        }

        if let Some((min, max)) = bounds {
            for x in min.0.x..=max.0.x {
                for y in min.0.y..=max.0.y {
                    let c = ChunkIndex((x, y).into());
                    if is_chunk_onscreen(camera, rock.iso, c, client)
                        && let Some(id) = rock.chunks.get(&c)
                    {
                        chunks_to_draw.push((c, *id));
                    }
                }
            }
        }

        const MAX_CHUNKS_TO_DRAW: u32 = 60;
        let mut n_drawn = 0;

        for (chunk_index, chunk_id) in &chunks_to_draw {
            n_drawn +=
                draw_terrain_chunk(d, rock, *chunk_index, *chunk_id, world, spritesheet) as u32;
            if n_drawn == MAX_CHUNKS_TO_DRAW {
                break;
            }
        }
    }

    if client.alt_mode {
        draw_circle(d, rock.iso.translation, rock.ast.min_radius(), Color::RED);
        draw_circle(d, rock.iso.translation, rock.ast.base_radius(), Color::BLUE);
        draw_circle(d, rock.iso.translation, rock.ast.max_radius(), Color::GREEN);

        let o = rock.iso.translation;
        let x = o + rock.iso.local_x() * rock.ast.base_radius() as f64;
        let y = o + rock.iso.local_y() * rock.ast.base_radius() as f64;

        draw_line(d, o, x, Color::RED);
        draw_line(d, o, y, Color::GREEN);

        let t = 0.4 / camera.zoom;

        for (chunk_index, id) in chunks_to_draw {
            let chunk = ok_or_continue!(world.terrain_chunks.try_get(id));
            let iso = rock.iso * chunk_index.origin_isometry();
            let dims = DVec2::splat(TERRAIN_CHUNK_WIDTH_METERS);
            let color = if chunk.visible_count > 0 {
                Color::RED
            } else {
                Color::RED.alpha(0.2)
            };
            draw_rectangle(d, iso, dims, color, t);
        }
    }
}

fn draw_asteroids(d: &mut RaylibDrawHandle, world: &World, client: &FrontEnd) {
    for (_id, rock) in world.asteroids.iter() {
        draw_asteroid(d, rock, world, client);
    }
}

fn severity_to_color(s: LogLevel) -> Color {
    match s {
        LogLevel::Debug => Color::GRAY.alpha(0.5),
        LogLevel::Warning => Color::YELLOW,
        LogLevel::Error => Color::RED,
        LogLevel::Info => Color::GRAY,
        LogLevel::Terminal => Color::ORANGE,
        LogLevel::Command => Color::WHITE,
    }
}

fn color_to_gpu(color: Color) -> [f32; 4] {
    [
        color.r as f32,
        color.g as f32,
        color.b as f32,
        color.a as f32,
    ]
}

fn draw_circle_shader(
    d: &mut RaylibDrawHandle,
    shader: &mut Shader,
    pos: Vec2,
    dims: Vec2,
    inner_color: Color,
    outer_color: impl Into<Option<Color>>,
) {
    let res = [d.get_render_width() as f32, d.get_render_height() as f32];
    set_shader_value(shader, "_resolution", res);
    set_shader_value(shader, "_circle_center", [pos.x, pos.y]);
    set_shader_value(shader, "_circle_dims", [dims.x, dims.y]);
    set_shader_value(shader, "_circle_inner_color", color_to_gpu(inner_color));
    let outer_color = outer_color.into().unwrap_or(inner_color);
    set_shader_value(shader, "_circle_outer_color", color_to_gpu(outer_color));
    let x = pos.x - dims.x / 2.0;
    let y = pos.y - dims.y / 2.0;
    let mut s = d.begin_shader_mode(shader);
    s.draw_rectangle(
        x as i32,
        y as i32,
        dims.x as i32,
        dims.y as i32,
        Color::WHITE,
    );
}

pub fn draw_test_circles(d: &mut RaylibDrawHandle, assets: &mut Assets) {
    let shader = &mut assets.circle_shader;

    for i in 1..6 {
        let x = i as f32 * 100.0;
        draw_circle_shader(
            d,
            shader,
            Vec2::splat(x),
            Vec2::splat(100.0),
            Color::RED.alpha(0.4),
            None,
        );
    }

    draw_circle_shader(
        d,
        shader,
        Vec2::new(350.0, 200.0),
        Vec2::new(150.0, 100.0),
        Color::GREEN.alpha(0.6),
        None,
    );

    draw_circle_shader(
        d,
        shader,
        Vec2::new(600.0, 250.0),
        Vec2::new(300.0, 300.0),
        Color::GREEN.alpha(0.6),
        None,
    );
}

pub fn draw_terminal<T: std::fmt::Debug>(
    d: &mut RaylibDrawHandle,
    cmd: &Terminal<T>,
    assets: &Assets,
    bg_color: Color,
) {
    let cwd = "/b_/modules/";

    if !cmd.is_active() {
        return;
    };

    let font = assets.ui_font();

    d.draw_rectangle(0, 0, d.get_render_width(), d.get_render_height(), bg_color);

    let chars = cmd.display_text();

    let fg: String = chars
        .iter()
        .map(|(c, b)| if *b { *c } else { ' ' })
        .collect();

    let bg: String = chars
        .iter()
        .map(|(c, b)| if !*b { *c } else { ' ' })
        .collect();

    let display = format!("({}) bsh > {}", cwd, fg);
    let display_bg = format!("({}) bsh > {}", cwd, bg);
    // let width = d.get_render_width();
    let height = d.get_render_height();

    let padding = 14;
    let line_gap = 0;
    let font_size = cmd.font_size() as i32;

    let text_origin = IVec2::new(padding, height - padding - font_size);

    for (i, (line, severity)) in cmd.lines().enumerate() {
        let origin = text_origin - IVec2::Y * (font_size + line_gap) * (i as i32 + 1);
        d.draw_text_ex(
            font.as_ref(),
            line,
            Vector2::new(origin.x as f32, origin.y as f32),
            font_size as f32,
            1.0,
            severity_to_color(*severity),
        );
    }

    {
        d.draw_text_ex(
            font.as_ref(),
            &display_bg,
            Vector2::new(text_origin.x as f32, text_origin.y as f32),
            font_size as f32,
            1.0,
            Color::GRAY.alpha(0.6),
        );

        d.draw_text_ex(
            font.as_ref(),
            &display,
            Vector2::new(text_origin.x as f32, text_origin.y as f32),
            font_size as f32,
            1.0,
            Color::WHITE,
        );
    }
}

pub fn draw_ui(
    d: &mut RaylibDrawHandle,
    state: &UiInteractionState,
    gui: &Tree<UiMessage>,
    assets: &Assets,
) {
    let font = assets.ui_font();

    for node in gui.iter() {
        draw_node(state, d, node, font.as_ref(), assets);
    }
}

fn bary_to_raylib(c: BColor) -> Color {
    Color::new(c.r, c.g, c.b, c.a)
}

fn node_color<T: bary_ui::UiMsg>(node: &bary_ui::Node<T>) -> Color {
    match node.kind() {
        NodeType::Text(_) => Color::TEAL.alpha(0.3),
        NodeType::Button(_, _) => Color::BLACK,
        NodeType::Image(_) => Color::YELLOW,
        NodeType::Spacer => bary_to_raylib(BColor::gray(50)),
        NodeType::Row(_) => bary_to_raylib(BColor::gray(20)).alpha(0.95),
        NodeType::Column(_) => bary_to_raylib(BColor::BLACK).alpha(0.9),
        NodeType::DragHandle(_) => bary_to_raylib(BColor::gray(60)),
        NodeType::ProgressBar(_) => Color::TEAL,
    }
}

fn draw_ui_aabb(d: &mut RaylibDrawHandle, aabb: AABB, color: Color, fill: bool) {
    let tl = aabb.lower();
    if fill {
        d.draw_rectangle(
            tl.x as i32,
            tl.y as i32,
            aabb.span.x as i32,
            aabb.span.y as i32,
            color,
        );
    } else {
        d.draw_rectangle_lines(
            tl.x as i32,
            tl.y as i32,
            aabb.span.x as i32,
            aabb.span.y as i32,
            color,
        );
    }
}

fn draw_node(
    state: &UiInteractionState,
    d: &mut RaylibDrawHandle,
    node: &Node<UiMessage>,
    font: &Font,
    assets: &Assets,
) {
    if !node.is_visible() {
        return;
    }

    let color = node_color(node);
    let aabb = node.aabb();

    let is_clicked = state.active_path() == Some(node.path());
    let is_hovered = state.hot_path() == Some(node.path());

    let font_size = node.font_size();

    match node.kind() {
        NodeType::Button(text, _msg) => {
            let (color, scale) = if is_clicked {
                (color.lerp(Color::BLACK, 0.2), 0.98)
            } else if is_hovered {
                (color.lerp(Color::WHITE, 0.3), 1.02)
            } else {
                (color, 1.0)
            };
            let aabb = aabb.scale_about_center(scale);
            draw_ui_aabb(d, aabb, color.lerp(Color::BLACK, 0.2).alpha(0.4), true);
            let p = glam_to_raylib(aabb.center);
            let font_size = UI_FONT_SIZE as f32 * scale;
            draw_text_centered(d, font, text, p, font_size, Color::WHITE);
            draw_ui_aabb(d, aabb, Color::WHITE.alpha(0.5), false);
        }
        NodeType::Text(text) => {
            let c = node.color();
            let color = Color::new(
                (c[0] * 255.0) as u8,
                (c[1] * 255.0) as u8,
                (c[2] * 255.0) as u8,
                (c[3] * 255.0) as u8,
            );
            let p = glam_to_raylib(aabb.center);
            draw_text_centered(d, font, text, p, font_size, color);
        }
        NodeType::DragHandle(_) => {
            let color = if is_clicked {
                color.lerp(Color::BLACK, 0.2)
            } else if is_hovered {
                color.lerp(Color::WHITE, 0.3)
            } else {
                color
            };
            draw_ui_aabb(d, aabb, color, true);
        }
        NodeType::Image(name) => {
            let p = aabb.lower();
            if let Some(texture) = assets.part_textures.get(name) {
                let source_rec =
                    Rectangle::new(0.0, 0.0, texture.width as f32, texture.height as f32);
                let dest_rec = Rectangle::new(p.x, p.y, aabb.span.x, aabb.span.y);
                draw_ui_aabb(d, aabb, Color::new(90, 90, 90, 255), false);
                d.draw_texture_pro(
                    texture,
                    source_rec,
                    dest_rec,
                    Vector2::zero(),
                    0.0,
                    Color::WHITE,
                );
            }
        }
        NodeType::ProgressBar(val) => {
            let dims = Vec2::new(aabb.span.x * *val, aabb.span.y);
            let bar_aabb = AABB::from_arbitrary(aabb.lower(), aabb.lower() + dims);
            draw_ui_aabb(d, aabb, Color::new(40, 40, 40, 255), true);
            draw_ui_aabb(d, aabb, Color::new(10, 10, 10, 255), false);
            draw_ui_aabb(d, bar_aabb, color, true);
        }
        _ => {
            draw_ui_aabb(d, aabb, color, true);
        }
    };
}

// pub fn draw_debug_info(
//     world: &World,
//     client: &FrontEnd,
//     assets: &Assets,
//     timers: &DebugTimers,
//     node: &ClientNode,
//     update_timer: &WallTimer,
//     ping_timer: &WallTimer,
//     tlm_timer: &WallTimer,
//     username: &str,
//     user_id: Option<Ent>,
//     d: &mut RaylibDrawHandle,
// ) {
//     let lines = debug_lines(
//         world,
//         client,
//         timers,
//         node,
//         update_timer,
//         ping_timer,
//         tlm_timer,
//         username,
//         user_id,
//         d.get_fps(),
//     );

//     let font_size = 16.0;

//     let s = lines.concat();

//     let font = assets.ui_font();
//     let dims = font.measure_text(&s, font_size, 0.0);
//     let padding = 10;
//     let pos = Vector2::new(10.0, 60.0);

//     d.draw_rectangle(
//         pos.x as i32,
//         pos.y as i32,
//         dims.x as i32 + padding * 2,
//         dims.y as i32 + padding * 2,
//         Color::new(20, 20, 20, 255).alpha(0.9),
//     );

//     let rec = Rectangle::new(
//         pos.x,
//         pos.y,
//         dims.x + padding as f32 * 2.0,
//         dims.y + padding as f32 * 2.0,
//     );

//     d.draw_rectangle_lines_ex(rec, 3.0, Color::new(60, 60, 60, 255).alpha(0.9));

//     let pos = Vector2::new(pos.x + padding as f32, pos.y + padding as f32);

//     d.draw_text_ex(font.as_ref(), &s, pos, 16.0, 0.0, Color::ORANGE);
// }
