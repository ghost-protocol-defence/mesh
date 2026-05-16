use macroquad::math::Vec2;
use macroquad::rand::gen_range;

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
            speed: 2.0,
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

pub struct CoverageMover {
    zone: (f32, f32, f32, f32),
    step: f32,
    direction: f32,
    target_x: f32,
    target_y: f32,
    speed: f32,
}

impl CoverageMover {
    pub fn new(x_min: f32, x_max: f32, y_min: f32, y_max: f32) -> Self {
        Self {
            zone: (x_min, x_max, y_min, y_max),
            step: 40.0,
            direction: 1.0,
            target_x: x_max,
            target_y: y_min,
            speed: 3.0,
        }
    }

    pub fn update(&mut self, pos: &mut Vec2) {
        let target = Vec2::new(self.target_x, self.target_y);
        let dir = target - *pos;
        let dist = dir.length();

        if dist < 3.0 {
            self.advance_row();
            return;
        }

        let step = (dir / dist) * self.speed;
        *pos += step;
        pos.x = pos.x.clamp(self.zone.0, self.zone.1);
        pos.y = pos.y.clamp(self.zone.2, self.zone.3);
    }

    fn advance_row(&mut self) {
        let (x_min, x_max, y_min, y_max) = self.zone;
        if self.direction > 0.0 {
            self.target_x = x_min;
        } else {
            self.target_x = x_max;
        }
        self.target_y += self.step;
        self.direction = -self.direction;

        if self.target_y > y_max - self.step * 0.5 {
            self.target_y = y_min;
            self.target_x = if self.direction > 0.0 { x_max } else { x_min };
            self.direction = if self.target_x == x_max { 1.0 } else { -1.0 };
        }
    }
}
