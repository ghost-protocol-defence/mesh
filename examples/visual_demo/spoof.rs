use std::collections::HashMap;

use macroquad::math::Vec2;

use crate::events::{EventBus, EventKind};

/// Tracks observed (node_id, sender_position) pairs and detects spoofing.
/// Spoofing = same node_id observed from two different positions within a time window.
pub struct SpoofDetector {
    /// Map from node_id to list of (position, tick) observations.
    observations: HashMap<u8, Vec<(Vec2, u64)>>,
    /// Observations older than this many ticks are pruned.
    window_ticks: u64,
    /// Two positions closer than this are considered the same location.
    position_threshold: f32,
}

impl SpoofDetector {
    pub fn new() -> Self {
        Self {
            observations: HashMap::new(),
            window_ticks: 50,
            position_threshold: 30.0,
        }
    }

    /// Record a received packet. Returns true if spoofing was detected for this observation.
    pub fn record(
        &mut self,
        claimed_node_id: u8,
        sender_pos: Vec2,
        tick: u64,
        events: &mut EventBus,
    ) -> bool {
        self.prune(tick);

        let entries = self.observations.entry(claimed_node_id).or_default();

        let is_new_position = entries
            .iter()
            .all(|(pos, _)| pos.distance(sender_pos) > self.position_threshold);

        if is_new_position && !entries.is_empty() {
            let detail = format!(
                "Node{} seen at 2 positions! pos1=({:.0},{:.0}) pos2=({:.0},{:.0})",
                claimed_node_id, entries[0].0.x, entries[0].0.y, sender_pos.x, sender_pos.y,
            );
            events.push(EventKind::SpoofDetected, tick, detail);
            entries.push((sender_pos, tick));
            return true;
        }

        if let Some(existing) = entries
            .iter_mut()
            .find(|(pos, _)| pos.distance(sender_pos) <= self.position_threshold)
        {
            existing.1 = tick;
        } else {
            entries.push((sender_pos, tick));
        }

        false
    }

    fn prune(&mut self, current_tick: u64) {
        let window = self.window_ticks;
        self.observations.retain(|_, entries| {
            entries.retain(|(_, tick)| current_tick.saturating_sub(*tick) <= window);
            !entries.is_empty()
        });
    }
}
