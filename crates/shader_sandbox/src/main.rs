/*******************************************************************************************
 *
 *   raylib [shaders] example - texture waves
 *
 *   Example complexity rating: [★★☆☆] 2/4
 *
 *   NOTE: This example requires raylib OpenGL 3.3 or ES2 versions for shaders support,
 *         OpenGL 1.1 does not support shaders, recompile raylib to OpenGL 3.3 version
 *
 *   NOTE: Shaders used in this example are #version 330 (OpenGL 3.3), to test this example
 *         on OpenGL ES 2.0 platforms (Android, Raspberry Pi, HTML5), use #version 100 shaders
 *         raylib comes with shaders ready for both versions, check raylib/shaders install folder
 *
 *   Example originally created with raylib 2.5, last time updated with raylib 3.7
 *
 *   Example contributed by Anata (@anatagawa) and reviewed by Ramon Santamaria (@raysan5)
 *
 *   Example licensed under an unmodified zlib/libpng license, which is an OSI-certified,
 *   BSD-like license that allows static linking with closed source software
 *
 *   Copyright (c) 2019-2025 Anata (@anatagawa) and Ramon Santamaria (@raysan5)
 *
 ********************************************************************************************/

use clap::Parser;
use raylib::core::shaders::RaylibShader;
use raylib::prelude::*;
use std::time::SystemTime;

pub struct ReloadableShader {
    path: String,
    shader: Shader,
    last_modified: SystemTime,
}

impl ReloadableShader {
    pub fn new(
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        path: impl Into<String>,
    ) -> std::io::Result<Self> {
        let path = path.into();
        let data = std::fs::metadata(&path)?;
        let last_modified = data.modified()?;
        let shader = rl.load_shader(thread, None, Some(&path));
        Ok(Self {
            path,
            shader,
            last_modified,
        })
    }

    pub fn update(&mut self, rl: &mut RaylibHandle, thread: &RaylibThread) -> std::io::Result<()> {
        let data = std::fs::metadata(&self.path)?;
        let last_modified = data.modified()?;
        if self.last_modified != last_modified {
            let shader = rl.load_shader(thread, None, Some(&self.path));
            self.last_modified = last_modified;
            if shader.is_shader_valid() {
                println!("Loaded new shader {}", self.path);
                self.shader = shader;
            }
        }
        Ok(())
    }
}

fn set_shader_value<T: ShaderV>(shader: &mut Shader, name: &str, value: T) {
    let loc = shader.get_shader_location(name);
    shader.set_shader_value(loc, value);
}

#[derive(Parser)]
struct Args {
    shader_paths: Vec<String>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();

    let (mut rl, thread) = raylib::init()
        .title("raylib [shaders] example - texture waves")
        .resizable()
        .build();

    let texture_path = "assets/space.png";

    // Load texture texture to apply shaders
    let texture = rl.load_texture(&thread, texture_path).unwrap();

    let mut shaders = Vec::new();

    for path in args.shader_paths {
        let shader = ReloadableShader::new(&mut rl, &thread, path)?;
        shaders.push(shader);
    }

    let mut seconds = 0.0f32;

    rl.set_target_fps(60); // Set our game to run at 60 frames-per-second

    // Main game loop
    while !rl.window_should_close() {
        seconds += rl.get_frame_time();

        let screen_size = [rl.get_screen_width() as f32, rl.get_screen_height() as f32];

        let mp = rl.get_mouse_position();
        let mp: [f32; 2] = [mp.x, screen_size[1] - mp.y];

        for shader in &mut shaders {
            shader.update(&mut rl, &thread)?;

            set_shader_value(&mut shader.shader, "_current_time", seconds);
            set_shader_value(&mut shader.shader, "_resolution", screen_size);
            set_shader_value(&mut shader.shader, "_mouse_pos", mp);
        }

        let mut d = rl.begin_drawing(&thread);

        d.clear_background(Color::PURPLE);

        let source_rec = Rectangle::new(0.0, 0.0, texture.width() as f32, texture.height() as f32);

        let dest_rec = Rectangle::new(
            0.0,
            0.0,
            d.get_render_width() as f32,
            d.get_render_height() as f32,
        );

        for shader in &mut shaders {
            d.draw_shader_mode(&mut shader.shader, |mut d| {
                d.draw_texture_pro(
                    &texture,
                    source_rec,
                    dest_rec,
                    Vector2::zero(),
                    0.0,
                    Color::WHITE,
                );
            });
        }

        // d.draw_texture_pro(
        //     &texture,
        //     source_rec,
        //     dest_rec,
        //     Vector2::zero(),
        //     0.0,
        //     Color::WHITE,
        // );

        // d.draw_texture_mode(&thread, framebuffer, func);

        // {
        //     let mut s = d.begin_shader_mode(&mut shader.shader);

        //     s.draw_texture_pro(
        //         &texture,
        //         source_rec,
        //         dest_rec,
        //         Vector2::zero(),
        //         0.0,
        //         Color::WHITE,
        //     );
        // }
    }

    Ok(())
}
