use macroquad::math::Vec2;
use macroquad::prelude::*;

use crate::events::{Event, EventKind};
use crate::sim::{DemoMode, MeshNode, NodeRole, Particle, ParticleKind, SimContext};

const GRID_X: f32 = 0.0;
const GRID_Y: f32 = 40.0;
const GRID_W: f32 = 1000.0;
const GRID_H: f32 = 600.0;
const PANEL_X: f32 = 1010.0;
const PANEL_W: f32 = 270.0;
const STATUS_Y: f32 = 650.0;
const SECURITY_PANEL_H: f32 = 210.0;

fn world_to_screen(pos: Vec2) -> Vec2 {
    Vec2::new(GRID_X + pos.x, GRID_Y + pos.y)
}

fn link_color(rssi: i8) -> Color {
    if rssi > -60 {
        Color::from_rgba(0, 200, 0, 200)
    } else if rssi > -70 {
        Color::from_rgba(120, 200, 0, 200)
    } else if rssi > -80 {
        Color::from_rgba(200, 180, 0, 200)
    } else if rssi > -90 {
        Color::from_rgba(200, 80, 0, 200)
    } else {
        Color::from_rgba(200, 0, 0, 80)
    }
}

fn draw_grid_background() {
    draw_rectangle(
        GRID_X,
        GRID_Y,
        GRID_W,
        GRID_H,
        Color::from_rgba(20, 20, 30, 255),
    );
    for x in (0..1001).step_by(100) {
        let sx = GRID_X + x as f32;
        draw_line(
            sx,
            GRID_Y,
            sx,
            GRID_Y + GRID_H,
            1.0,
            Color::from_rgba(40, 40, 55, 255),
        );
    }
    for y in (0..601).step_by(100) {
        let sy = GRID_Y + y as f32;
        draw_line(
            GRID_X,
            sy,
            GRID_X + GRID_W,
            sy,
            1.0,
            Color::from_rgba(40, 40, 55, 255),
        );
    }
}

fn draw_header_bar() {
    draw_rectangle(0.0, 0.0, 1290.0, 38.0, Color::from_rgba(10, 10, 22, 255));
    draw_text(
        "WFB-MESH",
        10.0,
        26.0,
        22.0,
        Color::from_rgba(80, 160, 255, 255),
    );
    draw_text(
        "Encrypted  |  Authenticated  |  Anti-Spoof  |  Multi-Hop  |  Jam-Resilient",
        110.0,
        26.0,
        16.0,
        Color::from_rgba(140, 200, 140, 255),
    );
}

fn draw_jamming_zones(zones: &[crate::rf::JamZone]) {
    for zone in zones {
        if !zone.active {
            continue;
        }
        let screen_center = world_to_screen(zone.center);
        draw_circle(
            screen_center.x,
            screen_center.y,
            zone.radius,
            Color::from_rgba(180, 30, 30, 50),
        );
        draw_circle_lines(
            screen_center.x,
            screen_center.y,
            zone.radius,
            2.0,
            Color::from_rgba(200, 50, 50, 160),
        );
        let label = format!("JAM {}dB", zone.attenuation as i32);
        draw_text(
            &label,
            screen_center.x - 28.0,
            screen_center.y - zone.radius - 8.0,
            13.0,
            Color::from_rgba(220, 80, 80, 200),
        );
    }
}

fn draw_links(ctx: &SimContext) {
    for i in 0..ctx.nodes.len() {
        for j in (i + 1)..ctx.nodes.len() {
            let a = &ctx.nodes[i];
            let b = &ctx.nodes[j];
            if a.role == NodeRole::Attacker || b.role == NodeRole::Attacker {
                continue;
            }
            let rssi = ctx.rf.calc_rssi(a.pos, b.pos);
            if rssi <= -95 {
                continue;
            }
            let pa = world_to_screen(a.pos);
            let pb = world_to_screen(b.pos);
            let color = link_color(rssi);
            let thickness = if rssi > -70 { 2.5 } else { 1.2 };
            draw_line(pa.x, pa.y, pb.x, pb.y, thickness, color);

            let mid = (pa + pb) * 0.5;
            let rssi_label = format!("{}dBm", rssi);
            draw_text(&rssi_label, mid.x - 18.0, mid.y - 6.0, 11.0, color);

            // Show encryption lock icon on each link
            let lock_pos = (pa + pb) * 0.5 + Vec2::new(0.0, 10.0);
            draw_text("🔒", lock_pos.x - 6.0, lock_pos.y, 10.0, Color::from_rgba(100, 200, 100, 120));
        }
    }
}

fn draw_attacker_links(ctx: &SimContext) {
    let attacker = match ctx.nodes.iter().find(|n| n.role == NodeRole::Attacker) {
        Some(n) => n,
        None => return,
    };
    let ap = world_to_screen(attacker.pos);
    for node in &ctx.nodes {
        if node.role == NodeRole::Attacker {
            continue;
        }
        let rssi = ctx.rf.calc_rssi(attacker.pos, node.pos);
        if rssi <= -95 {
            continue;
        }
        let np = world_to_screen(node.pos);
        draw_line(
            ap.x,
            ap.y,
            np.x,
            np.y,
            1.0,
            Color::from_rgba(180, 0, 180, 70),
        );
    }
}

fn draw_node(node: &MeshNode, tick: u64) {
    let sp = world_to_screen(node.pos);
    let (color, radius, label) = match node.role {
        NodeRole::Hub => (Color::from_rgba(60, 120, 255, 255), 18.0, "HUB"),
        NodeRole::Drone => (Color::from_rgba(0, 210, 100, 255), 14.0, "DRONE"),
        NodeRole::Attacker => (Color::from_rgba(200, 0, 200, 255), 12.0, "ATK"),
    };

    // Security glow rings
    if node.role != NodeRole::Attacker {
        let ticks_since_fail = tick.saturating_sub(node.last_auth_fail_tick);
        if ticks_since_fail < 10 {
            let alpha = ((1.0 - ticks_since_fail as f32 / 10.0) * 180.0) as u8;
            draw_circle_lines(
                sp.x,
                sp.y,
                radius + 10.0,
                4.0,
                Color::from_rgba(255, 40, 40, alpha),
            );
            draw_circle_lines(
                sp.x,
                sp.y,
                radius + 6.0,
                2.0,
                Color::from_rgba(255, 100, 100, alpha / 2),
            );
        }

        let ticks_since_rx = tick.saturating_sub(node.last_rx_ok_tick);
        if ticks_since_rx < 6 && node.last_rx_ok_tick > 0 {
            let alpha = ((1.0 - ticks_since_rx as f32 / 6.0) * 120.0) as u8;
            draw_circle_lines(
                sp.x,
                sp.y,
                radius + 8.0,
                2.0,
                Color::from_rgba(0, 220, 100, alpha),
            );
        }
    }

    draw_circle(sp.x, sp.y, radius + 4.0, Color::from_rgba(0, 0, 0, 120));
    draw_circle(sp.x, sp.y, radius, color);
    draw_text(label, sp.x - 20.0, sp.y - radius - 10.0, 13.0, color);

    let id_label = format!("ID:{}", node.node_id);
    draw_text(&id_label, sp.x - 14.0, sp.y + 5.0, 12.0, WHITE);

    let pos_label = format!("({:.0},{:.0})", node.pos.x, node.pos.y);
    draw_text(
        &pos_label,
        sp.x - 22.0,
        sp.y + radius + 18.0,
        11.0,
        GRAY,
    );

    // Attacker label shows BLOCKED when active
    if node.role == NodeRole::Attacker {
        draw_text(
            "BLOCKED",
            sp.x - 28.0,
            sp.y + radius + 32.0,
            12.0,
            Color::from_rgba(255, 60, 60, 200),
        );
    }
}

fn draw_particles(particles: &[Particle]) {
    for p in particles {
        let pos = Vec2::lerp(p.from, p.to, p.progress);
        let sp = world_to_screen(pos);

        let (inner, glow, radius) = match p.kind {
            ParticleKind::Encrypted => (
                Color::from_rgba(0, 240, 100, 230),
                Color::from_rgba(0, 240, 100, 50),
                4.5,
            ),
            ParticleKind::AuthFail => (
                Color::from_rgba(255, 50, 50, 240),
                Color::from_rgba(255, 50, 50, 60),
                4.0,
            ),
            ParticleKind::Relay => (
                Color::from_rgba(255, 170, 0, 220),
                Color::from_rgba(255, 170, 0, 50),
                3.5,
            ),
        };

        draw_circle(sp.x, sp.y, radius + 3.0, glow);
        draw_circle(sp.x, sp.y, radius, inner);

        // Auth fail particles show an X at the leading edge
        if p.kind == ParticleKind::AuthFail && p.progress > 0.8 {
            let burst_alpha =
                ((p.progress - 0.8) / 0.2 * 200.0) as u8;
            draw_circle_lines(
                sp.x,
                sp.y,
                radius + (p.progress - 0.8) * 30.0,
                1.5,
                Color::from_rgba(255, 80, 80, burst_alpha),
            );
        }
    }
}

fn draw_security_panel(ctx: &SimContext) {
    let x = PANEL_X;
    let y = GRID_Y;
    let w = PANEL_W;
    let h = SECURITY_PANEL_H;

    draw_rectangle(x, y, w, h, Color::from_rgba(12, 18, 12, 240));
    draw_rectangle_lines(x, y, w, h, 1.0, Color::from_rgba(0, 80, 0, 180));

    draw_text(
        "SECURITY STATUS",
        x + 8.0,
        y + 18.0,
        15.0,
        Color::from_rgba(80, 220, 80, 255),
    );
    draw_line(
        x,
        y + 24.0,
        x + w,
        y + 24.0,
        1.0,
        Color::from_rgba(0, 100, 0, 180),
    );

    draw_text(
        "ChaCha20-Poly1305 AEAD",
        x + 8.0,
        y + 40.0,
        12.0,
        Color::from_rgba(100, 200, 100, 200),
    );
    draw_text(
        "Position-based anti-spoof",
        x + 8.0,
        y + 54.0,
        12.0,
        Color::from_rgba(100, 200, 100, 160),
    );

    draw_line(
        x,
        y + 62.0,
        x + w,
        y + 62.0,
        1.0,
        Color::from_rgba(0, 80, 0, 120),
    );

    // Encrypted packets
    draw_circle(x + 14.0, y + 77.0, 5.0, Color::from_rgba(0, 220, 100, 200));
    draw_text(
        &format!("Enc packets:  {}", ctx.packets_encrypted),
        x + 26.0,
        y + 81.0,
        13.0,
        Color::from_rgba(0, 220, 100, 255),
    );

    // Auth failures
    let fail_color = if ctx.auth_failures > 0 {
        Color::from_rgba(255, 60, 60, 255)
    } else {
        Color::from_rgba(100, 100, 100, 180)
    };
    draw_circle(x + 14.0, y + 97.0, 5.0, fail_color);
    draw_text(
        &format!("Auth failures: {}", ctx.auth_failures),
        x + 26.0,
        y + 101.0,
        13.0,
        fail_color,
    );

    // Spoof blocks
    let spoof_color = if ctx.spoof_blocks > 0 {
        Color::from_rgba(255, 180, 0, 255)
    } else {
        Color::from_rgba(100, 100, 100, 180)
    };
    draw_circle(x + 14.0, y + 117.0, 5.0, spoof_color);
    draw_text(
        &format!("Spoof blocks:  {}", ctx.spoof_blocks),
        x + 26.0,
        y + 121.0,
        13.0,
        spoof_color,
    );

    // Relayed
    draw_circle(
        x + 14.0,
        y + 137.0,
        5.0,
        Color::from_rgba(255, 160, 0, 180),
    );
    draw_text(
        &format!("Pkts relayed:  {}", ctx.data_packets_relayed),
        x + 26.0,
        y + 141.0,
        13.0,
        Color::from_rgba(255, 160, 0, 200),
    );

    draw_line(
        x,
        y + 152.0,
        x + w,
        y + 152.0,
        1.0,
        Color::from_rgba(0, 80, 0, 120),
    );

    // Per-node security state
    draw_text(
        "NODE SECURITY",
        x + 8.0,
        y + 167.0,
        12.0,
        Color::from_rgba(140, 140, 160, 200),
    );

    let mut ny = y + 183.0;
    for node in &ctx.nodes {
        if node.role == NodeRole::Attacker {
            continue;
        }
        let ticks_since_fail = ctx.tick_count.saturating_sub(node.last_auth_fail_tick);
        let (state_label, state_color) = if node.last_auth_fail_tick > 0 && ticks_since_fail < 15 {
            ("ALERT ", Color::from_rgba(255, 60, 60, 255))
        } else {
            ("SECURE", Color::from_rgba(0, 200, 80, 200))
        };
        let node_label = format!("{:<8} {}", node.label(), state_label);
        draw_text(&node_label, x + 8.0, ny, 12.0, state_color);
        ny += 14.0;
    }
}

fn draw_event_panel(events: &[Event], y_start: f32) {
    let x = PANEL_X;
    let w = PANEL_W;

    draw_rectangle(
        x,
        y_start,
        w,
        GRID_Y + GRID_H - y_start,
        Color::from_rgba(12, 12, 22, 220),
    );
    draw_text("EVENT LOG", x + 8.0, y_start + 16.0, 14.0, DARKGRAY);
    draw_line(
        x,
        y_start + 22.0,
        x + w,
        y_start + 22.0,
        1.0,
        DARKGRAY,
    );

    let mut y = y_start + 34.0;
    let max_y = GRID_Y + GRID_H - 8.0;
    for event in events.iter().take(28) {
        if y > max_y {
            break;
        }
        let (prefix, color) = match event.kind {
            EventKind::LinkUp => ("LINK", Color::from_rgba(80, 160, 80, 200)),
            EventKind::PacketRelayed => ("FWD ", ORANGE),
            EventKind::PacketAccepted => ("RX  ", Color::from_rgba(0, 200, 100, 255)),
            EventKind::SpoofDetected => ("SPOOF", Color::from_rgba(255, 140, 0, 255)),
            EventKind::AuthFail => ("FAIL ", Color::from_rgba(255, 50, 50, 255)),
        };
        let tick_str = format!("[{}]", event.tick);
        draw_text(&tick_str, x + 4.0, y, 10.0, DARKGRAY);
        draw_text(prefix, x + 42.0, y, 10.0, color);
        // Truncate detail to fit panel width
        let max_chars = 22;
        let detail = if event.detail.len() > max_chars {
            &event.detail[..max_chars]
        } else {
            &event.detail
        };
        draw_text(detail, x + 80.0, y, 10.0, Color::from_rgba(160, 160, 160, 200));
        y += 13.0;
    }
}

fn draw_status_bar(ctx: &SimContext) {
    draw_rectangle(
        0.0,
        STATUS_Y,
        1300.0,
        30.0,
        Color::from_rgba(10, 10, 20, 240),
    );
    let mode_str = match ctx.mode {
        DemoMode::Auto => "AUTO",
        DemoMode::Gamepad => "GAMEPAD",
        DemoMode::Paused => "PAUSED",
    };
    let mode_color = match ctx.mode {
        DemoMode::Auto => GREEN,
        DemoMode::Gamepad => YELLOW,
        DemoMode::Paused => RED,
    };
    draw_text(
        &format!("Mode: {}", mode_str),
        10.0,
        STATUS_Y + 20.0,
        14.0,
        mode_color,
    );
    draw_text(
        &format!("Tick: {}", ctx.tick_count),
        140.0,
        STATUS_Y + 20.0,
        14.0,
        GRAY,
    );
    let jam_count = ctx.rf.jamming_zones.iter().filter(|z| z.active).count();
    draw_text(
        &format!("Jams: {}", jam_count),
        260.0,
        STATUS_Y + 20.0,
        14.0,
        if jam_count > 0 { ORANGE } else { GRAY },
    );

    let fail_color = if ctx.auth_failures > 0 {
        Color::from_rgba(255, 60, 60, 255)
    } else {
        GRAY
    };
    draw_text(
        &format!("Auth Fails: {}  Spoof Blocks: {}  Enc Pkts: {}",
            ctx.auth_failures, ctx.spoof_blocks, ctx.packets_encrypted),
        370.0,
        STATUS_Y + 20.0,
        13.0,
        fail_color,
    );
}

fn draw_help_overlay(ctx: &SimContext) {
    draw_rectangle(0.0, 683.0, 1300.0, 34.0, Color::from_rgba(10, 10, 20, 220));
    let dim = Color::from_rgba(100, 100, 120, 255);
    draw_text(
        "[P] pause  [Tab] auto  [G] gamepad  [1-3] jam zones  [R] reset  [T] toggle attacker  |  GREEN=enc  RED=auth-fail  ORANGE=relay",
        10.0,
        697.0,
        12.0,
        dim,
    );
    if ctx.mode == DemoMode::Gamepad {
        draw_text(
            "Gamepad: WASD=Drone1  Arrows=Drone2  (L-stick on connected gamepads)",
            10.0,
            713.0,
            12.0,
            YELLOW,
        );
    }
}

pub fn render(ctx: &SimContext) {
    clear_background(Color::from_rgba(10, 10, 18, 255));

    draw_header_bar();
    draw_grid_background();
    draw_jamming_zones(&ctx.rf.jamming_zones);
    draw_links(ctx);
    draw_attacker_links(ctx);
    draw_particles(&ctx.particles);

    for node in &ctx.nodes {
        draw_node(node, ctx.tick_count);
    }

    draw_security_panel(ctx);
    let event_log_y = GRID_Y + SECURITY_PANEL_H + 5.0;
    let events: Vec<Event> = ctx.events.recent().cloned().collect();
    draw_event_panel(&events, event_log_y);

    draw_status_bar(ctx);
    draw_help_overlay(ctx);
}
