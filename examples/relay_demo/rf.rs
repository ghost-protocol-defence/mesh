use macroquad::math::Vec2;

#[derive(Clone)]
pub struct JamZone {
    pub center: Vec2,
    pub radius: f32,
    pub attenuation: f32,
    pub active: bool,
}

impl JamZone {
    pub fn blocks(&self, a: Vec2, b: Vec2) -> bool {
        if !self.active {
            return false;
        }
        let da = (a - self.center).length();
        let db = (b - self.center).length();
        if da <= self.radius || db <= self.radius {
            return true;
        }
        let ab = b - a;
        let ab_len = ab.length();
        if ab_len < 0.001 {
            return false;
        }
        let t = ((self.center - a).dot(ab) / (ab_len * ab_len)).clamp(0.0, 1.0);
        let closest = a + ab * t;
        (closest - self.center).length() <= self.radius
    }
}

pub struct RFModel {
    pub base_rssi_1m: f32,
    pub jamming_zones: Vec<JamZone>,
    pub noise_floor: i8,
}

impl RFModel {
    pub fn new() -> Self {
        Self {
            base_rssi_1m: -35.0,
            jamming_zones: Vec::new(),
            noise_floor: -95,
        }
    }

    pub fn calc_rssi(&self, from: Vec2, to: Vec2) -> i8 {
        let dist = from.distance(to).max(1.0);
        let mut rssi = self.base_rssi_1m - 20.0 * dist.log10();
        for zone in &self.jamming_zones {
            if zone.active && zone.blocks(from, to) {
                rssi -= zone.attenuation;
            }
        }
        (rssi.round() as i8).max(self.noise_floor)
    }
}
