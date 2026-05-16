use macroquad::math::Vec2;
use macroquad::prelude::*;

use crate::coverage::ZONES;
use crate::rf::JamZone;
use crate::sim::{CoverageSim, MeshNode, NodeRole};

const GRID_X: f32 = 10.0;
const GRID_Y: f32 = 10.0;
const GRID_W: f32 = 1000.0;
const GRID_H: f32 = 800.0;
const PANEL_X: f32 = 1020.0;
const PANEL_W: f32 = 490.0;
const STATUS_Y: f32 = 830.0;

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
    for y in (0..=800).step_by(100) {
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

fn draw_zone_boundaries() {
    for (x_min, x_max, y_min, y_max) in ZONES {
        let sx = GRID_X + x_min;
        let sy = GRID_Y + y_min;
        let sw = x_max - x_min;
        let sh = y_max - y_min;
        draw_rectangle_lines(sx, sy, sw, sh, 1.0, Color::from_rgba(80, 80, 120, 100));
    }
}

fn draw_coverage_heatmap(sim: &CoverageSim) {
    let (cols, rows) = sim.coverage_map.dims();
    let (cw, ch) = sim.coverage_map.cell_size();
    let (ox, oy) = sim.coverage_map.origin();
    let cells = sim.coverage_map.covered_cells();
    for r in 0..rows {
        for c in 0..cols {
            if cells[r * cols + c] {
                let x = GRID_X + ox + c as f32 * cw;
                let y = GRID_Y + oy + r as f32 * ch;
                draw_rectangle(x, y, cw, ch, Color::from_rgba(0, 180, 50, 30));
            }
        }
    }
}

fn draw_jamming_zones(zones: &[JamZone]) {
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
    }
}

fn draw_links(sim: &CoverageSim) {
    for i in 0..sim.nodes.len() {
        for j in (i + 1)..sim.nodes.len() {
            let a = &sim.nodes[i];
            let b = &sim.nodes[j];
            let rssi = sim.rf.calc_rssi(a.pos, b.pos);
            if rssi <= -95 {
                continue;
            }
            let pa = world_to_screen(a.pos);
            let pb = world_to_screen(b.pos);
            let color = link_color(rssi);
            let thickness = if rssi > -70 { 2.0 } else { 1.0 };
            draw_line(pa.x, pa.y, pb.x, pb.y, thickness, color);
        }
    }
}

fn node_color(role: NodeRole) -> Color {
    match role {
        NodeRole::Controllable => Color::from_rgba(0, 220, 255, 255),
        NodeRole::Coverage => Color::from_rgba(50, 200, 80, 255),
    }
}

fn draw_node(node: &MeshNode) {
    let sp = world_to_screen(node.pos);
    let color = node_color(node.role);
    let radius = match node.role {
        NodeRole::Controllable => 16.0,
        NodeRole::Coverage => 12.0,
    };

    draw_circle(sp.x, sp.y, radius + 4.0, Color::from_rgba(0, 0, 0, 120));
    draw_circle(sp.x, sp.y, radius, color);

    let id_label = format!("{}", node.node_id);
    draw_text(&id_label, sp.x - 5.0, sp.y + 4.0, 13.0, BLACK);

    let role_tag = match node.role {
        NodeRole::Controllable => "CTRL",
        NodeRole::Coverage => "COV",
    };
    draw_text(role_tag, sp.x - 16.0, sp.y - radius - 8.0, 11.0, color);
}

fn draw_info_panel(sim: &CoverageSim) {
    draw_rectangle(
        PANEL_X,
        GRID_Y,
        PANEL_W,
        GRID_H,
        Color::from_rgba(15, 15, 25, 230),
    );
    draw_text(
        "COVERAGE MESH DEMO",
        PANEL_X + 10.0,
        GRID_Y + 22.0,
        17.0,
        WHITE,
    );
    draw_line(
        PANEL_X,
        GRID_Y + 30.0,
        PANEL_X + PANEL_W,
        GRID_Y + 30.0,
        1.0,
        DARKGRAY,
    );

    let mut y = GRID_Y + 44.0;

    let cov_text = format!("Coverage: {:.1}%", sim.coverage_map.coverage_pct());
    draw_text(&cov_text, PANEL_X + 10.0, y, 16.0, GREEN);
    y += 22.0;

    draw_text(
        &format!("Tick: {}", sim.tick_count),
        PANEL_X + 10.0,
        y,
        14.0,
        GRAY,
    );
    y += 18.0;

    draw_text(
        &format!("Nodes: {}/10", sim.nodes.len()),
        PANEL_X + 10.0,
        y,
        14.0,
        GRAY,
    );
    y += 18.0;

    let ctrl_count = sim
        .nodes
        .iter()
        .filter(|n| n.role == NodeRole::Controllable)
        .count();
    let cov_count = sim
        .nodes
        .iter()
        .filter(|n| n.role == NodeRole::Coverage)
        .count();
    draw_text(
        &format!("  {} controllable, {} coverage", ctrl_count, cov_count),
        PANEL_X + 10.0,
        y,
        13.0,
        GRAY,
    );
    y += 22.0;

    draw_text(
        "ID  ROLE    POSITION        NEIGHBORS",
        PANEL_X + 10.0,
        y,
        12.0,
        DARKGRAY,
    );
    y += 4.0;
    draw_line(
        PANEL_X,
        y,
        PANEL_X + PANEL_W,
        y,
        1.0,
        Color::from_rgba(40, 40, 60, 255),
    );
    y += 4.0;

    for node in &sim.nodes {
        if y > GRID_Y + GRID_H - 14.0 {
            break;
        }

        let col = node_color(node.role);
        let role_str = match node.role {
            NodeRole::Controllable => "CTRL",
            NodeRole::Coverage => "COV",
        };

        let neighbor_count = sim
            .nodes
            .iter()
            .filter(|other| other.node_id != node.node_id)
            .filter(|other| sim.rf.calc_rssi(node.pos, other.pos) > -90)
            .count();

        let entry = format!(
            "{:<4} {:<8} ({:<4.0},{:<4.0})  {} links",
            node.node_id, role_str, node.pos.x, node.pos.y, neighbor_count,
        );
        draw_text(&entry, PANEL_X + 10.0, y, 12.0, col);
        y += 16.0;
    }
}

fn draw_status_bar(sim: &CoverageSim, paused: bool) {
    draw_rectangle(
        0.0,
        STATUS_Y,
        1520.0,
        28.0,
        Color::from_rgba(10, 10, 20, 240),
    );
    let pct = sim.coverage_map.coverage_pct();
    let cov_color = if pct > 80.0 {
        GREEN
    } else if pct > 40.0 {
        YELLOW
    } else {
        RED
    };
    draw_text(
        &format!("Coverage: {:.1}%", pct),
        10.0,
        STATUS_Y + 19.0,
        15.0,
        cov_color,
    );
    draw_text(
        &format!("Tick: {}", sim.tick_count),
        200.0,
        STATUS_Y + 19.0,
        15.0,
        GRAY,
    );
    if paused {
        draw_text("PAUSED", 380.0, STATUS_Y + 19.0, 15.0, RED);
    }
    draw_text(
        "WASD=Drone0  Arrows=Drone1  [P]ause  [R]eset  [1-3]Jam",
        580.0,
        STATUS_Y + 19.0,
        14.0,
        Color::from_rgba(100, 100, 120, 255),
    );
}

pub fn render(sim: &CoverageSim, paused: bool) {
    clear_background(Color::from_rgba(10, 10, 18, 255));

    draw_grid_background();
    draw_coverage_heatmap(sim);
    draw_zone_boundaries();
    draw_jamming_zones(&sim.rf.jamming_zones);
    draw_links(sim);

    for node in &sim.nodes {
        draw_node(node);
    }

    draw_info_panel(sim);
    draw_status_bar(sim, paused);
}
