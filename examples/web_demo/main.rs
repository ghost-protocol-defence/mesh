mod events;
mod movement;
mod rf;
mod sim;
mod spoof;
mod viz;

use macroquad::prelude::*;
use macroquad::input::is_key_down;

use crate::sim::{DemoMode, SimContext};
use crate::viz::render;

fn conf() -> Conf {
    Conf {
        window_title: "WFB Mesh Web Demo".to_string(),
        window_width: 1280,
        window_height: 720,
        window_resizable: false,
        ..Default::default()
    }
}

#[macroquad::main(conf)]
async fn main() {
    let mut ctx = SimContext::new();
    let mut tick_timer = 0.0;
    let tick_interval = 0.1;
    let mut last_pause_key = false;
    let mut last_reset_key = false;
    let mut last_jam_key = [false; 3];
    let mut attacker_enabled = true;

    loop {
        let dt = get_frame_time();

        // --- Mode switching ---
        if is_key_pressed(KeyCode::P) && !last_pause_key {
            ctx.mode = if ctx.mode == DemoMode::Paused {
                DemoMode::Auto
            } else {
                DemoMode::Paused
            };
        }
        last_pause_key = is_key_down(KeyCode::P);

        if is_key_pressed(KeyCode::Tab) {
            ctx.mode = DemoMode::Auto;
        }

        if is_key_pressed(KeyCode::R) && !last_reset_key {
            ctx.reset();
        }
        last_reset_key = is_key_down(KeyCode::R);

        // --- Jamming zone toggling ---
        for i in 0..3 {
            let key = match i {
                0 => KeyCode::Key1,
                1 => KeyCode::Key2,
                2 => KeyCode::Key3,
                _ => unreachable!(),
            };
            if is_key_pressed(key) && !last_jam_key[i] {
                if i < ctx.rf.jamming_zones.len() {
                    ctx.rf.jamming_zones[i].active = !ctx.rf.jamming_zones[i].active;
                }
            }
            last_jam_key[i] = is_key_down(key);
        }

        // --- Attacker toggle ---
        if is_key_pressed(KeyCode::T) {
            attacker_enabled = !attacker_enabled;
            ctx.attacker_active = attacker_enabled;
        }

        // --- Tick simulation ---
        tick_timer += dt;
        while tick_timer >= tick_interval {
            ctx.tick();
            tick_timer -= tick_interval;
        }

        // --- Render ---
        render(&ctx);
        next_frame().await;
    }
}
