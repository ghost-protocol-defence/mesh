mod sim;

use macroquad::prelude::*;
use sim::*;

fn conf() -> Conf {
    Conf {
        window_title: "WFB Path Demo".to_string(),
        window_width: 1000,
        window_height: 650,
        window_resizable: false,
        ..Default::default()
    }
}

fn rssi_color(rssi: i8) -> Color {
    if rssi < -85 { RED }
    else if rssi < -65 { YELLOW }
    else { GREEN }
}

fn node_color(i: usize, foiled: bool) -> Color {
    if foiled { return GRAY; }
    match i {
        BETA => BLUE,
        ALPHA => SKYBLUE,
        BASE => Color::new(0.2, 0.8, 0.2, 1.0),
        _ => Color::new(0.6, 0.6, 0.8, 1.0),
    }
}

fn line_offset(x1: f32, y1: f32, x2: f32, y2: f32, d: f32) -> (f32, f32, f32, f32) {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = (dx * dx + dy * dy).sqrt().max(0.001);
    let px = -dy / len * d;
    let py = dx / len * d;
    (x1 + px, y1 + py, x2 + px, y2 + py)
}

#[macroquad::main(conf)]
async fn main() {
    let mut ctx = SimContext::new();
    let mut tick_timer = 0.0_f32;
    let tick_interval = 0.05;
    let mut last_foil_keys = [false; NODE_COUNT];

    loop {
        let dt = get_frame_time();
        tick_timer += dt;

        for i in 0..NODE_COUNT {
            let k = match i {
                0 => KeyCode::Key1, 1 => KeyCode::Key2, 2 => KeyCode::Key3,
                3 => KeyCode::Key4, 4 => KeyCode::Key5, _ => KeyCode::Key6,
            };
            if is_key_pressed(k) && !last_foil_keys[i] { ctx.toggle_foil(i); }
            last_foil_keys[i] = is_key_down(k);
        }
        if is_key_pressed(KeyCode::R) { ctx = SimContext::new(); }

        while tick_timer >= tick_interval {
            tick_timer -= tick_interval;
            ctx.tick();
        }

        clear_background(Color::new(0.12, 0.12, 0.16, 1.0));

        for i in 0..NODE_COUNT {
            for j in (i + 1)..NODE_COUNT {
                let rssi = link_rssi(i, j, &ctx.foiled);
                if rssi <= -120 { continue; }
                let (x1, y1) = NODE_POS[i];
                let (x2, y2) = NODE_POS[j];
                let mut col = rssi_color(rssi);
                col.a = 0.35;
                draw_line(x1, y1, x2, y2, 2.0, col);
            }
        }

        let path = &ctx.path_nodes;
        if path.len() >= 2 {
            for w in path.windows(2) {
                let (x1, y1) = NODE_POS[w[0]];
                let (x2, y2) = NODE_POS[w[1]];
                let (ox1, oy1, ox2, oy2) = line_offset(x1, y1, x2, y2, 8.0);
                draw_line(ox1, oy1, ox2, oy2, 4.0, Color::new(0.0, 0.9, 1.0, 0.8));
            }
        }

        for ap in &ctx.anim_packets {
            let total = (ap.path.len() - 1) as f32;
            if total <= 0.0 { continue; }
            let raw = ap.progress * total;
            let seg = (raw as usize).min(ap.path.len() - 2);
            let t = raw - seg as f32;
            let (x1, y1) = NODE_POS[ap.path[seg]];
            let (x2, y2) = NODE_POS[ap.path[seg + 1]];
            let (ox1, oy1, ox2, oy2) = line_offset(x1, y1, x2, y2, 8.0);
            let px = ox1 + (ox2 - ox1) * t;
            let py = oy1 + (oy2 - oy1) * t;
            draw_circle(px, py, 6.0, Color::new(1.0, 0.8, 0.0, 0.9));
        }

        for i in 0..NODE_COUNT {
            let (x, y) = NODE_POS[i];
            let col = node_color(i, ctx.foiled[i]);
            draw_circle(x, y, 28.0, col);
            draw_circle_lines(x, y, 28.0, 2.0, BLACK);
            draw_text(NODE_NAMES[i], x - 14.0, y + 5.0, 16.0, BLACK);
        }

        if path.len() >= 2 {
            let s: String = path.iter().map(|&i| NODE_NAMES[i]).collect::<Vec<_>>().join("→");
            draw_text(&s, 20.0, 30.0, 20.0, WHITE);
        }
        draw_text(&format!("bursts:{}", ctx.burst_count), 20.0, 55.0, 16.0, GRAY);

        next_frame().await;
    }
}
