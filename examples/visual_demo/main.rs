mod events;
mod movement;
mod rf;
mod sim;
mod spoof;
mod viz;

use macroquad::prelude::*;
use macroquad::input::is_key_down;
use gamepads::Gamepads;

use crate::sim::{DemoMode, SimContext};
use crate::viz::render;

fn conf() -> Conf {
    Conf {
        window_title: "WFB-MESH | ChaCha20-Poly1305 | Anti-Spoof | Multi-Hop".to_string(),
        window_width: 1290,
        window_height: 720,
        window_resizable: false,
        ..Default::default()
    }
}

#[macroquad::main(conf)]
async fn main() {
    let mut ctx = SimContext::new();
    let mut gamepads = Gamepads::new();
    let mut tick_timer = 0.0;
    let tick_interval = 0.1;
    let mut last_pause_key = false;
    let mut last_gamepad_key = false;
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

        if is_key_pressed(KeyCode::G) && !last_gamepad_key {
            ctx.mode = DemoMode::Gamepad;
        }
        last_gamepad_key = is_key_down(KeyCode::G);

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

        // --- Gamepad / keyboard input (Gamepad mode) ---
        if ctx.mode == DemoMode::Gamepad {
            gamepads.poll();
            let speed = 2.5;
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

            if let Some(node) = ctx.get_node_mut(1) {
                node.pos.x = (node.pos.x + d1_dx).clamp(30.0, 970.0);
                node.pos.y = (node.pos.y + d1_dy).clamp(30.0, 570.0);
            }
            if let Some(node) = ctx.get_node_mut(2) {
                node.pos.x = (node.pos.x + d2_dx).clamp(30.0, 970.0);
                node.pos.y = (node.pos.y + d2_dy).clamp(30.0, 570.0);
            }
        }

        // --- Tick simulation ---
        tick_timer += dt;
        while tick_timer >= tick_interval {
            ctx.tick();
            tick_timer -= tick_interval;
        }

        // --- Animate particles (frame-rate independent) ---
        for p in &mut ctx.particles {
            p.progress = (p.progress + dt * 1.5).min(1.0);
        }
        ctx.particles.retain(|p| p.progress < 1.0);

        // --- Render ---
        render(&ctx);
        next_frame().await;
    }
}
