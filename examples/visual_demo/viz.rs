use macroquad::math::Vec2;
use macroquad::prelude::*;

use crate::events::{Event, EventKind};
use crate::sim::{MeshNode, NodeRole, SimContext};

const GRID_X: f32 = 0.0;
const GRID_Y: f32 = 40.0;
const GRID_W: f32 = 1000.0;
const GRID_H: f32 = 600.0;
const PANEL_X: f32 = 1010.0;
const PANEL_W: f32 = 280.0;
const STATUS_Y: f32 = 650.0;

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
            Color::from_rgba(180, 30, 30, 60),
        );
        draw_circle_lines(
            screen_center.x,
            screen_center.y,
            zone.radius,
            2.0,
            Color::from_rgba(200, 50, 50, 180),
        );
        let label = format!("JAM {}dB", zone.attenuation as i32);
        draw_text(
            &label,
            screen_center.x - 30.0,
            screen_center.y - zone.radius - 8.0,
            14.0,
            RED,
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
            let thickness = if rssi > -70 { 3.0 } else { 1.5 };
            draw_line(pa.x, pa.y, pb.x, pb.y, thickness, color);

            let mid = (pa + pb) * 0.5;
            let rssi_label = format!("{}dBm", rssi);
            draw_text(&rssi_label, mid.x - 18.0, mid.y - 6.0, 12.0, color);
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
            Color::from_rgba(180, 0, 180, 100),
        );
    }
}

fn draw_node(node: &MeshNode) {
    let sp = world_to_screen(node.pos);
    let (color, radius, label) = match node.role {
        NodeRole::Hub => (BLUE, 18.0, "HUB"),
        NodeRole::Drone => (GREEN, 14.0, "DRONE"),
        NodeRole::Attacker => (Color::from_rgba(180, 0, 180, 255), 12.0, "ATK"),
    };

    draw_circle(sp.x, sp.y, radius + 4.0, Color::from_rgba(0, 0, 0, 120));
    draw_circle(sp.x, sp.y, radius, color);
    draw_text(label, sp.x - 20.0, sp.y - radius - 10.0, 13.0, color);

    let id_label = format!("ID:{}", node.node_id);
    draw_text(&id_label, sp.x - 14.0, sp.y + 5.0, 12.0, WHITE);

    let pos_label = format!("({:.0},{:.0})", node.pos.x, node.pos.y);
    draw_text(&pos_label, sp.x - 22.0, sp.y + radius + 18.0, 11.0, GRAY);
}

fn draw_event_panel(events: &[Event]) {
    draw_rectangle(
        PANEL_X,
        GRID_Y,
        PANEL_W,
        GRID_H,
        Color::from_rgba(15, 15, 25, 230),
    );
    draw_text("EVENT LOG", PANEL_X + 10.0, GRID_Y + 18.0, 15.0, GRAY);
    draw_line(
        PANEL_X,
        GRID_Y + 24.0,
        PANEL_X + PANEL_W,
        GRID_Y + 24.0,
        1.0,
        DARKGRAY,
    );

    let mut y = GRID_Y + 36.0;
    for event in events.iter().take(20) {
        if y > GRID_Y + GRID_H - 10.0 {
            break;
        }
        let (prefix, color) = match event.kind {
            EventKind::LinkUp => ("LINK", GREEN),
            EventKind::PacketRelayed => ("FWD", ORANGE),
            EventKind::PacketAccepted => ("RX", GREEN),
            EventKind::SpoofDetected => ("SPOOF", Color::from_rgba(255, 0, 200, 255)),
        };
        let tick_str = format!("[{}]", event.tick);
        draw_text(&tick_str, PANEL_X + 5.0, y, 11.0, DARKGRAY);
        let kind_str = format!("{}:", prefix);
        draw_text(&kind_str, PANEL_X + 45.0, y, 11.0, color);
        draw_text(&event.detail, PANEL_X + 85.0, y, 11.0, GRAY);
        y += 14.0;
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
        crate::sim::DemoMode::Auto => "AUTO",
        crate::sim::DemoMode::Gamepad => "GAMEPAD",
        crate::sim::DemoMode::Paused => "PAUSED",
    };
    let mode_color = match ctx.mode {
        crate::sim::DemoMode::Auto => GREEN,
        crate::sim::DemoMode::Gamepad => YELLOW,
        crate::sim::DemoMode::Paused => RED,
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
        &format!("Jam zones: {} active", jam_count),
        280.0,
        STATUS_Y + 20.0,
        14.0,
        if jam_count > 0 { ORANGE } else { GRAY },
    );

    let spacer = 460.0;
    for node in &ctx.nodes {
        if node.role == NodeRole::Attacker {
            continue;
        }
        let col = match node.role {
            NodeRole::Hub => BLUE,
            NodeRole::Drone => GREEN,
            _ => GRAY,
        };
        let rssi_to_hub = ctx.link_rssi(node.node_id, 0).unwrap_or(-99);
        let label = format!(
            "{}: ID{} @({:.0},{:.0}) RSSI:{}dBm  ",
            node.label(),
            node.node_id,
            node.pos.x,
            node.pos.y,
            rssi_to_hub,
        );
        draw_text(&label, spacer, STATUS_Y + 20.0, 12.0, col);
    }
}

fn draw_help_overlay(ctx: &SimContext) {
    draw_rectangle(0.0, 683.0, 1300.0, 34.0, Color::from_rgba(10, 10, 20, 220));
    let dim = Color::from_rgba(100, 100, 120, 255);
    draw_text(
        "[P] pause  [Tab] auto  [G] gamepad  [1-3] jam zones  [R] reset  [T] toggle attacker",
        10.0, 697.0, 13.0, dim,
    );
    if ctx.mode == crate::sim::DemoMode::Gamepad {
        draw_text(
            "Gamepad: WASD=Drone1  Arrows=Drone2  (L-stick on connected gamepads)",
            10.0, 713.0, 12.0, YELLOW,
        );
    }
}

pub fn render(ctx: &SimContext) {
    clear_background(Color::from_rgba(10, 10, 18, 255));

    draw_grid_background();
    draw_jamming_zones(&ctx.rf.jamming_zones);
    draw_links(ctx);
    draw_attacker_links(ctx);

    for node in &ctx.nodes {
        draw_node(node);
    }

    let events: Vec<Event> = ctx.events.recent().cloned().collect();
    draw_event_panel(&events);
    draw_status_bar(ctx);
    draw_help_overlay(ctx);
}
