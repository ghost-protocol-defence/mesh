mod rf;
mod sim;
mod viz;

use macroquad::prelude::*;
use gamepads::Gamepads;

use crate::sim::RelaySim;

fn conf() -> Conf {
    Conf {
        window_title: "WFB Relay Demo — Mesh Through Jamming".to_string(),
        window_width: 1300,
        window_height: 670,
        window_resizable: false,
        ..Default::default()
    }
}

#[macroquad::main(conf)]
async fn main() {
    let mut sim = RelaySim::new();
    let mut gamepads = Gamepads::new();
    let mut tick_timer = 0.0;
    let tick_interval = 0.1;
    let mut paused = false;
    let mut last_pause = false;
    let mut last_reset = false;
    let mut last_jam_key = [false; 2];

    loop {
        let dt = get_frame_time();

        if is_key_pressed(KeyCode::P) && !last_pause {
            paused = !paused;
        }
        last_pause = is_key_down(KeyCode::P);

        if is_key_pressed(KeyCode::R) && !last_reset {
            sim.reset();
        }
        last_reset = is_key_down(KeyCode::R);

        for i in 0..2 {
            let key = match i {
                0 => KeyCode::Key1,
                1 => KeyCode::Key2,
                _ => unreachable!(),
            };
            if is_key_pressed(key) && !last_jam_key[i] {
                if i < sim.rf.jamming_zones.len() {
                    sim.rf.jamming_zones[i].active = !sim.rf.jamming_zones[i].active;
                }
            }
            last_jam_key[i] = is_key_down(key);
        }

        if !paused {
            gamepads.poll();
            let speed = 3.0;
            let mut d1_dx = 0.0;
            let mut d1_dy = 0.0;
            let mut d2_dx = 0.0;
            let mut d2_dy = 0.0;

            for (i, gamepad) in gamepads.all().enumerate() {
                let (lx, ly) = gamepad.left_stick();
                let dead = 0.2;
                if i == 0 {
                    if lx.abs() > dead { d1_dx += lx * speed * 2.0; }
                    if ly.abs() > dead { d1_dy += ly * speed * 2.0; }
                } else if i == 1 {
                    if lx.abs() > dead { d2_dx += lx * speed * 2.0; }
                    if ly.abs() > dead { d2_dy += ly * speed * 2.0; }
                }
            }

            if is_key_down(KeyCode::W) { d1_dy -= speed; }
            if is_key_down(KeyCode::S) { d1_dy += speed; }
            if is_key_down(KeyCode::A) { d1_dx -= speed; }
            if is_key_down(KeyCode::D) { d1_dx += speed; }

            if is_key_down(KeyCode::Up) { d2_dy -= speed; }
            if is_key_down(KeyCode::Down) { d2_dy += speed; }
            if is_key_down(KeyCode::Left) { d2_dx -= speed; }
            if is_key_down(KeyCode::Right) { d2_dx += speed; }

            if let Some(node) = sim.get_mut(1) {
                node.pos.x = (node.pos.x + d1_dx).clamp(20.0, 980.0);
                node.pos.y = (node.pos.y + d1_dy).clamp(20.0, 580.0);
            }
            if let Some(node) = sim.get_mut(2) {
                node.pos.x = (node.pos.x + d2_dx).clamp(20.0, 980.0);
                node.pos.y = (node.pos.y + d2_dy).clamp(20.0, 580.0);
            }

            tick_timer += dt;
            while tick_timer >= tick_interval {
                sim.tick();
                tick_timer -= tick_interval;
            }
        }

        clear_background(Color::from_rgba(10, 10, 18, 255));
        viz::render(&sim);
        next_frame().await;
    }
}
