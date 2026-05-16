mod coverage;
mod movement;
mod radio;
mod rf;
mod sim;
mod viz;

use gamepads::Gamepads;
use macroquad::prelude::*;

use crate::sim::CoverageSim;

fn conf() -> Conf {
    Conf {
        window_title: "WFB Coverage Mesh Demo".to_string(),
        window_width: 1210,
        window_height: 710,
        window_resizable: false,
        ..Default::default()
    }
}

const BOUNDS: (f32, f32) = (20.0, 980.0);
const VBOUNDS: (f32, f32) = (20.0, 780.0);

#[macroquad::main(conf)]
async fn main() {
    let mut sim = CoverageSim::new();
    let mut gamepads = Gamepads::new();
    let mut tick_timer = 0.0;
    let tick_interval = 0.1;
    let mut paused = false;
    let mut last_pause = false;
    let mut last_reset = false;
    let mut last_mode = false;
    let mut last_jam_key = [false; 3];

    loop {
        let dt = get_frame_time();

        if is_key_pressed(KeyCode::P) && !last_pause {
            paused = !paused;
        }
        last_pause = is_key_down(KeyCode::P);

        if is_key_pressed(KeyCode::R) && !last_reset {
            sim = CoverageSim::new();
        }
        last_reset = is_key_down(KeyCode::R);

        if is_key_pressed(KeyCode::M) && !last_mode {
            sim.toggle_mode();
        }
        last_mode = is_key_down(KeyCode::M);

        for i in 0..3 {
            let key = match i {
                0 => KeyCode::Key1,
                1 => KeyCode::Key2,
                2 => KeyCode::Key3,
                _ => unreachable!(),
            };
            if is_key_pressed(key) && !last_jam_key[i] {
                if i < sim.channel.rf.jamming_zones.len() {
                    sim.channel.rf.jamming_zones[i].active = !sim.channel.rf.jamming_zones[i].active;
                }
            }
            last_jam_key[i] = is_key_down(key);
        }

        if !paused {
            gamepads.poll();
            let speed = 3.0;
            let mut d0_dx = 0.0;
            let mut d0_dy = 0.0;
            let mut d1_dx = 0.0;
            let mut d1_dy = 0.0;

            for (i, gamepad) in gamepads.all().enumerate() {
                let (lx, ly) = gamepad.left_stick();
                let dead = 0.2;
                if i == 0 {
                    if lx.abs() > dead {
                        d0_dx += lx * speed * 2.0;
                    }
                    if ly.abs() > dead {
                        d0_dy += ly * speed * 2.0;
                    }
                } else if i == 1 {
                    if lx.abs() > dead {
                        d1_dx += lx * speed * 2.0;
                    }
                    if ly.abs() > dead {
                        d1_dy += ly * speed * 2.0;
                    }
                }
            }

            if is_key_down(KeyCode::W) {
                d0_dy -= speed;
            }
            if is_key_down(KeyCode::S) {
                d0_dy += speed;
            }
            if is_key_down(KeyCode::A) {
                d0_dx -= speed;
            }
            if is_key_down(KeyCode::D) {
                d0_dx += speed;
            }

            if is_key_down(KeyCode::Up) {
                d1_dy -= speed;
            }
            if is_key_down(KeyCode::Down) {
                d1_dy += speed;
            }
            if is_key_down(KeyCode::Left) {
                d1_dx -= speed;
            }
            if is_key_down(KeyCode::Right) {
                d1_dx += speed;
            }

            if let Some(node) = sim.get_node_mut(0) {
                node.pos.x = (node.pos.x + d0_dx).clamp(BOUNDS.0, BOUNDS.1);
                node.pos.y = (node.pos.y + d0_dy).clamp(VBOUNDS.0, VBOUNDS.1);
            }
            if let Some(node) = sim.get_node_mut(1) {
                node.pos.x = (node.pos.x + d1_dx).clamp(BOUNDS.0, BOUNDS.1);
                node.pos.y = (node.pos.y + d1_dy).clamp(VBOUNDS.0, VBOUNDS.1);
            }

            tick_timer += dt;
            while tick_timer >= tick_interval {
                sim.tick();
                tick_timer -= tick_interval;
            }
        }

        render(&sim, paused);
        next_frame().await;
    }
}

fn render(sim: &CoverageSim, paused: bool) {
    clear_background(Color::from_rgba(10, 10, 18, 255));
    crate::viz::render(sim, paused);
}
