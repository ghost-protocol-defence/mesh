use macroquad::math::Vec2;
use macroquad::prelude::*;

use crate::rf::JamZone;
use crate::sim::{Event, EventKind, NodeRole, RelaySim};

const GRID_X: f32 = 10.0;
const GRID_Y: f32 = 10.0;
const GRID_W: f32 = 1000.0;
const GRID_H: f32 = 600.0;
const PANEL_X: f32 = 1020.0;
const PANEL_W: f32 = 270.0;
const STATUS_Y: f32 = 630.0;

fn world_to_screen(pos: Vec2) -> Vec2 {
    Vec2::new(GRID_X + pos.x, GRID_Y + pos.y)
}

fn link_color(rssi: i8) -> Color {
    if rssi > -60 {
        Color::from_rgba(0, 220, 0, 220)
    } else if rssi > -70 {
        Color::from_rgba(120, 210, 0, 200)
    } else if rssi > -80 {
        Color::from_rgba(210, 190, 0, 200)
    } else if rssi > -90 {
        Color::from_rgba(210, 80, 0, 200)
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
    for x in (0..=1000).step_by(100) {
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
    for y in (0..=600).step_by(100) {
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

fn draw_jamming_zones(zones: &[JamZone]) {
    for zone in zones {
        if !zone.active {
            continue;
        }
        let sc = world_to_screen(zone.center);
        draw_circle(sc.x, sc.y, zone.radius, Color::from_rgba(180, 20, 20, 50));
        draw_circle_lines(
            sc.x,
            sc.y,
            zone.radius,
            2.0,
            Color::from_rgba(220, 40, 40, 180),
        );
        draw_text(
            "JAM",
            sc.x - 18.0,
            sc.y + 4.0,
            14.0,
            Color::from_rgba(255, 60, 60, 220),
        );
    }
}

fn draw_links(sim: &RelaySim) {
    for i in 0..sim.nodes.len() {
        for j in (i + 1)..sim.nodes.len() {
            let rssi = sim.rf.calc_rssi(sim.nodes[i].pos, sim.nodes[j].pos);
            if rssi <= -95 {
                continue;
            }
            let pa = world_to_screen(sim.nodes[i].pos);
            let pb = world_to_screen(sim.nodes[j].pos);
            let color = link_color(rssi);
            let thickness = if rssi > -70 { 3.0 } else { 1.5 };
            draw_line(pa.x, pa.y, pb.x, pb.y, thickness, color);

            let mid = (pa + pb) * 0.5;
            let rssi_label = format!("{}dBm", rssi);
            draw_text(&rssi_label, mid.x - 18.0, mid.y - 6.0, 11.0, color);
        }
    }
}

fn draw_relay_paths(sim: &RelaySim) {
    for (&drone_id, &relay_id) in &sim.relay_active {
        let drone = match sim.nodes.iter().find(|n| n.node_id == drone_id) {
            Some(n) => n,
            None => continue,
        };
        let relay = match sim.nodes.iter().find(|n| n.node_id == relay_id) {
            Some(n) => n,
            None => continue,
        };
        let base = &sim.nodes[0];

        let bp = world_to_screen(base.pos);
        let rp = world_to_screen(relay.pos);
        let dp = world_to_screen(drone.pos);

        draw_line(
            bp.x,
            bp.y,
            rp.x,
            rp.y,
            4.0,
            Color::from_rgba(0, 200, 255, 200),
        );
        draw_line(
            rp.x,
            rp.y,
            dp.x,
            dp.y,
            4.0,
            Color::from_rgba(0, 200, 255, 200),
        );

        draw_text(
            "RELAY",
            rp.x - 25.0,
            rp.y - 14.0,
            13.0,
            Color::from_rgba(0, 220, 255, 255),
        );
    }
}

fn draw_node(_sim: &RelaySim, node: &crate::sim::MeshNode) {
    let sp = world_to_screen(node.pos);
    let (color, radius, label) = match node.role {
        NodeRole::Base => (BLUE, 20.0, "BASE"),
        NodeRole::Drone => (Color::from_rgba(0, 220, 255, 255), 15.0, "DRONE"),
    };

    draw_circle(sp.x, sp.y, radius + 4.0, Color::from_rgba(0, 0, 0, 120));
    draw_circle(sp.x, sp.y, radius, color);

    if node.role == NodeRole::Base {
        draw_rectangle(sp.x - 8.0, sp.y - 8.0, 16.0, 16.0, color);
        draw_circle(sp.x, sp.y, 12.0, color);
    }

    let did = format!("{}", node.node_id);
    draw_text(&did, sp.x - 5.0, sp.y + 4.0, 13.0, BLACK);
    draw_text(label, sp.x - 20.0, sp.y - radius - 10.0, 13.0, color);

    if node.role == NodeRole::Base {
        let antenna_y = sp.y - radius - 18.0;
        draw_line(sp.x, sp.y - radius, sp.x, antenna_y, 2.0, GRAY);
        draw_line(
            sp.x - 6.0,
            antenna_y - 4.0,
            sp.x + 6.0,
            antenna_y - 4.0,
            2.0,
            GRAY,
        );
    }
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

    let mut y = GRID_Y + 34.0;
    for event in events.iter().take(30) {
        if y > GRID_Y + GRID_H - 10.0 {
            break;
        }
        let (tag, color) = match event.kind {
            EventKind::LinkUp => ("LINK", GRAY),
            EventKind::PacketRelayed => ("FWD", ORANGE),
            EventKind::PacketAccepted => ("RX", GREEN),
            EventKind::SpoofDetected => ("SPOOF", Color::from_rgba(255, 0, 200, 255)),
            EventKind::RelayActive => ("RLY", Color::from_rgba(0, 200, 255, 255)),
        };
        let line = format!("[{}] {}: {}", event.tick / 10, tag, event.detail);
        let truncated = if line.len() > 38 {
            format!("{}..", &line[..36])
        } else {
            line
        };
        draw_text(&truncated, PANEL_X + 6.0, y, 11.0, color);
        y += 13.0;
    }
}

fn draw_status_bar(sim: &RelaySim) {
    draw_rectangle(
        0.0,
        STATUS_Y,
        1300.0,
        24.0,
        Color::from_rgba(10, 10, 20, 240),
    );

    let mut info = format!("Tick: {}", sim.tick_count / 10);
    if !sim.relay_active.is_empty() {
        let relays: Vec<String> = sim
            .relay_active
            .iter()
            .map(|(&d, &r)| format!("Base->Node{} via Node{}", d, r))
            .collect();
        info.push_str(&format!("  |  RELAY: {}", relays.join(", ")));
    }
    draw_text(&info, 10.0, STATUS_Y + 16.0, 13.0, GRAY);
}

fn draw_help() {
    draw_rectangle(
        0.0,
        STATUS_Y + 24.0,
        1300.0,
        18.0,
        Color::from_rgba(10, 10, 20, 220),
    );
    draw_text(
        "WASD=Node1  Arrows=Node2  [P]ause  [R]eset  [1-2] toggle jam zones",
        10.0,
        STATUS_Y + 38.0,
        13.0,
        Color::from_rgba(100, 100, 120, 255),
    );
}

pub fn render(sim: &RelaySim) {
    clear_background(Color::from_rgba(10, 10, 18, 255));

    draw_grid_background();
    draw_jamming_zones(&sim.rf.jamming_zones);
    draw_links(sim);
    draw_relay_paths(sim);

    for node in &sim.nodes {
        draw_node(sim, node);
    }

    let events: Vec<Event> = sim.events.recent().cloned().collect();
    draw_event_panel(&events);
    draw_status_bar(sim);
    draw_help();
}
