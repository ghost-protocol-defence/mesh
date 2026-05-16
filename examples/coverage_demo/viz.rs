use macroquad::math::Vec2;
use macroquad::prelude::*;

use crate::coverage::ZONES;
use crate::rf::JamZone;
use crate::sim::{CoverageSim, MeshNode, NodeRole, RoutingMode};

const SCALE: f32 = 0.8;
const GRID_X: f32 = 10.0;
const GRID_Y: f32 = 10.0;
const GRID_W: f32 = 800.0;
const GRID_H: f32 = 640.0;
const PANEL_X: f32 = 820.0;
const PANEL_W: f32 = 380.0;
const STATUS_Y: f32 = 660.0;
const WIN_W: f32 = 1210.0;

fn world_to_screen(pos: Vec2) -> Vec2 {
    Vec2::new(GRID_X + pos.x * SCALE, GRID_Y + pos.y * SCALE)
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
    draw_rectangle(GRID_X, GRID_Y, GRID_W, GRID_H, Color::from_rgba(20, 20, 30, 255));
    for x in (0..=1000).step_by(100) {
        let sx = GRID_X + x as f32 * SCALE;
        draw_line(sx, GRID_Y, sx, GRID_Y + GRID_H, 1.0, Color::from_rgba(40, 40, 55, 255));
    }
    for y in (0..=800).step_by(100) {
        let sy = GRID_Y + y as f32 * SCALE;
        draw_line(GRID_X, sy, GRID_X + GRID_W, sy, 1.0, Color::from_rgba(40, 40, 55, 255));
    }
}

fn draw_zone_boundaries() {
    for (x_min, x_max, y_min, y_max) in ZONES {
        let sx = GRID_X + x_min * SCALE;
        let sy = GRID_Y + y_min * SCALE;
        let sw = (x_max - x_min) * SCALE;
        let sh = (y_max - y_min) * SCALE;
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
                let x = GRID_X + (ox + c as f32 * cw) * SCALE;
                let y = GRID_Y + (oy + r as f32 * ch) * SCALE;
                draw_rectangle(x, y, cw * SCALE, ch * SCALE, Color::from_rgba(0, 180, 50, 30));
            }
        }
    }
}

fn draw_jamming_zones(zones: &[JamZone]) {
    for zone in zones {
        if !zone.active {
            continue;
        }
        let sc = world_to_screen(zone.center);
        let sr = zone.radius * SCALE;
        draw_circle(sc.x, sc.y, sr, Color::from_rgba(180, 30, 30, 60));
        draw_circle_lines(sc.x, sc.y, sr, 2.0, Color::from_rgba(200, 50, 50, 180));
    }
}

fn draw_links(sim: &CoverageSim) {
    for i in 0..sim.nodes.len() {
        for j in (i + 1)..sim.nodes.len() {
            let a = &sim.nodes[i];
            let b = &sim.nodes[j];
            let rssi = sim.channel.rf.calc_rssi(a.pos, b.pos);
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
        NodeRole::Relay => Color::from_rgba(255, 200, 0, 255),
    }
}

fn draw_node(node: &MeshNode) {
    let sp = world_to_screen(node.pos);
    let color = node_color(node.role);
    let radius = match node.role {
        NodeRole::Controllable => 14.0,
        NodeRole::Coverage => 10.0,
        NodeRole::Relay => 12.0,
    };
    draw_circle(sp.x, sp.y, radius + 3.0, Color::from_rgba(0, 0, 0, 120));
    draw_circle(sp.x, sp.y, radius, color);
    draw_text(&format!("{}", node.node_id), sp.x - 4.0, sp.y + 4.0, 12.0, BLACK);
    let role_tag = match node.role {
        NodeRole::Controllable => "CTRL",
        NodeRole::Coverage => "COV",
        NodeRole::Relay => "RLY",
    };
    draw_text(role_tag, sp.x - 14.0, sp.y - radius - 5.0, 10.0, color);
}

fn draw_info_panel(sim: &CoverageSim) {
    draw_rectangle(PANEL_X, GRID_Y, PANEL_W, GRID_H, Color::from_rgba(15, 15, 25, 230));

    draw_text("COVERAGE MESH DEMO", PANEL_X + 10.0, GRID_Y + 24.0, 18.0, WHITE);

    let (mode_label, mode_color) = match sim.mode {
        RoutingMode::Standard => ("STANDARD (flood)", Color::from_rgba(255, 140, 0, 255)),
        RoutingMode::Improved => ("IMPROVED (path-routed)", Color::from_rgba(80, 220, 100, 255)),
    };
    draw_text(mode_label, PANEL_X + 10.0, GRID_Y + 44.0, 16.0, mode_color);
    draw_line(PANEL_X, GRID_Y + 52.0, PANEL_X + PANEL_W, GRID_Y + 52.0, 1.0, DARKGRAY);

    let mut y = GRID_Y + 70.0;

    draw_text(
        &format!("Coverage: {:.1}%", sim.coverage_map.coverage_pct()),
        PANEL_X + 10.0, y, 20.0, GREEN,
    );
    y += 28.0;

    draw_text(
        &format!("Tick: {}  Nodes: {}", sim.tick_count, sim.nodes.len()),
        PANEL_X + 10.0, y, 16.0, GRAY,
    );
    y += 26.0;

    draw_text("ID  ROLE   POS           LINKS", PANEL_X + 10.0, y, 14.0, DARKGRAY);
    y += 6.0;
    draw_line(PANEL_X, y, PANEL_X + PANEL_W, y, 1.0, Color::from_rgba(40, 40, 60, 255));
    y += 6.0;

    for node in &sim.nodes {
        if y > GRID_Y + GRID_H - 200.0 {
            break;
        }
        let col = node_color(node.role);
        let role_str = match node.role {
            NodeRole::Controllable => "CTRL",
            NodeRole::Coverage => "COV ",
            NodeRole::Relay => "RLY ",
        };
        let neighbor_count = sim
            .nodes
            .iter()
            .filter(|other| other.node_id != node.node_id)
            .filter(|other| sim.channel.rf.calc_rssi(node.pos, other.pos) > -90)
            .count();
        draw_text(
            &format!("{:<3} {}  ({:>4.0},{:>4.0})  {}", node.node_id, role_str, node.pos.x, node.pos.y, neighbor_count),
            PANEL_X + 10.0, y, 14.0, col,
        );
        y += 18.0;
    }

    y += 10.0;
    draw_line(PANEL_X, y, PANEL_X + PANEL_W, y, 1.0, Color::from_rgba(40, 40, 60, 255));
    y += 18.0;

    draw_text("BANDWIDTH EFFICIENCY", PANEL_X + 10.0, y, 16.0, WHITE);
    y += 22.0;

    let s = &sim.stats;

    draw_text(
        &format!("Originated : {} pkts", s.packets_originated),
        PANEL_X + 10.0, y, 15.0, GRAY,
    );
    y += 20.0;

    let ratio_color = if s.delivery_ratio() > 80.0 { GREEN } else if s.delivery_ratio() > 40.0 { YELLOW } else { RED };
    draw_text(
        &format!("Delivered  : {} pkts  ({:.0}%)", s.packets_delivered, s.delivery_ratio()),
        PANEL_X + 10.0, y, 15.0, ratio_color,
    );
    y += 20.0;

    draw_text(
        &format!("Fwd hops   : {}", s.forward_hops),
        PANEL_X + 10.0, y, 15.0, GRAY,
    );
    y += 20.0;

    draw_text(
        &format!("Bytes on air: {:.1} KB", s.bytes_on_air as f64 / 1024.0),
        PANEL_X + 10.0, y, 15.0, GRAY,
    );
    y += 20.0;

    let overhead_color = if s.overhead_ratio() < 2.0 { GREEN } else if s.overhead_ratio() < 4.0 { YELLOW } else { RED };
    draw_text(
        &format!("Overhead   : {:.2}x per delivery", s.overhead_ratio()),
        PANEL_X + 10.0, y, 15.0, overhead_color,
    );
    y += 20.0;

    let drop_color = if s.congestion_drops == 0 { GREEN } else if s.congestion_drops < 20 { YELLOW } else { RED };
    draw_text(
        &format!("Cong.drops : {}", s.congestion_drops),
        PANEL_X + 10.0, y, 15.0, drop_color,
    );
}

fn draw_status_bar(sim: &CoverageSim, paused: bool) {
    draw_rectangle(0.0, STATUS_Y, WIN_W, 36.0, Color::from_rgba(10, 10, 20, 240));

    let pct = sim.coverage_map.coverage_pct();
    let cov_color = if pct > 80.0 { GREEN } else if pct > 40.0 { YELLOW } else { RED };
    draw_text(&format!("Cov: {:.1}%", pct), 10.0, STATUS_Y + 24.0, 18.0, cov_color);

    draw_text(&format!("Tick: {}", sim.tick_count), 150.0, STATUS_Y + 24.0, 17.0, GRAY);

    let eff_color = if sim.stats.delivery_ratio() > 80.0 { GREEN } else if sim.stats.delivery_ratio() > 40.0 { YELLOW } else { GRAY };
    draw_text(
        &format!("Del: {:.0}%  OH: {:.2}x", sim.stats.delivery_ratio(), sim.stats.overhead_ratio()),
        300.0, STATUS_Y + 24.0, 17.0, eff_color,
    );

    let (mode_short, mode_col) = match sim.mode {
        RoutingMode::Standard => ("STD", Color::from_rgba(255, 140, 0, 255)),
        RoutingMode::Improved => ("IMP", Color::from_rgba(80, 220, 100, 255)),
    };
    draw_text(mode_short, 520.0, STATUS_Y + 24.0, 18.0, mode_col);

    if paused {
        draw_text("PAUSED", 580.0, STATUS_Y + 24.0, 17.0, RED);
    }

    draw_text(
        "WASD/Arrows  [M]ode  [P]ause  [R]eset  [1-3]Jam",
        660.0, STATUS_Y + 24.0, 15.0,
        Color::from_rgba(100, 100, 120, 255),
    );
}

pub fn render(sim: &CoverageSim, paused: bool) {
    clear_background(Color::from_rgba(10, 10, 18, 255));
    draw_grid_background();
    draw_coverage_heatmap(sim);
    draw_zone_boundaries();
    draw_jamming_zones(&sim.channel.rf.jamming_zones);
    draw_links(sim);
    for node in &sim.nodes {
        draw_node(node);
    }
    draw_info_panel(sim);
    draw_status_bar(sim, paused);
}
