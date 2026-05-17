use macroquad::math::Vec2;
use macroquad::rand::gen_range;

/// Pseudorandom waypoint-based movement for auto-demo mode.
pub struct AutoMover {
    waypoint: Vec2,
    speed: f32,
    x_min: f32,
    x_max: f32,
    y_min: f32,
    y_max: f32,
    pause_ticks: u32,
    pause_counter: u32,
}

impl AutoMover {
    pub fn new(x_min: f32, x_max: f32, y_min: f32, y_max: f32) -> Self {
        let waypoint = Vec2::new(gen_range(x_min, x_max), gen_range(y_min, y_max));
        Self {
            waypoint,
            speed: 1.5,
            x_min,
            x_max,
            y_min,
            y_max,
            pause_ticks: 0,
            pause_counter: 0,
        }
    }

    pub fn update(&mut self, pos: &mut Vec2) {
        if self.pause_counter > 0 {
            self.pause_counter -= 1;
            return;
        }

        let dir = self.waypoint - *pos;
        let dist = dir.length();

        if dist < 3.0 {
            if gen_range(0, 100) < 30 {
                self.pause_ticks = gen_range(10, 40);
                self.pause_counter = self.pause_ticks;
            }
            self.waypoint = Vec2::new(
                gen_range(self.x_min, self.x_max),
                gen_range(self.y_min, self.y_max),
            );
            return;
        }

        let step = (dir / dist) * self.speed;
        *pos += step;
        pos.x = pos.x.clamp(self.x_min, self.x_max);
        pos.y = pos.y.clamp(self.y_min, self.y_max);
    }
}
