use std::collections::HashMap;
use std::io;
use std::time::{Duration, Instant};

pub const HEARTBEAT_MAGIC: u32 = 0x54424857; // "WBHT" in ASCII

// ---------------------------------------------------------------------------
// Per-channel noise statistics
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct ChannelNoiseStats {
    pub samples: usize,
    sum_noise: i64,
    pub max_noise: i8,
    pub per: f64,
}

impl ChannelNoiseStats {
    pub fn record(&mut self, noise_dbm: i8) {
        self.samples += 1;
        self.sum_noise += noise_dbm as i64;
        if noise_dbm > self.max_noise {
            self.max_noise = noise_dbm;
        }
    }

    pub fn avg_noise(&self) -> i8 {
        if self.samples == 0 {
            return 0;
        }
        (self.sum_noise / self.samples as i64) as i8
    }
}

// ---------------------------------------------------------------------------
// Peer state from heartbeats
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
#[allow(dead_code)]
struct PeerState {
    pub last_seen: Instant,
    pub current_channel: u8,
    pub noise_reports: Vec<(u8, i8, i8)>,
}

// ---------------------------------------------------------------------------
// Channel manager
// ---------------------------------------------------------------------------

pub struct ChannelManager {
    pub current_channel: u8,
    pub candidate_channels: Vec<u8>,
    pub bad_noise_threshold: i8,

    noise_stats: HashMap<u8, ChannelNoiseStats>,
    peers: HashMap<u32, PeerState>,
    last_hop: Instant,
    min_hop_interval: Duration,
}

impl ChannelManager {
    pub fn new(
        _iface: &str,
        initial_channel: u8,
        candidate_channels: Vec<u8>,
        bad_noise_threshold: i8,
    ) -> Self {
        let mut noise_stats = HashMap::new();
        for &ch in &candidate_channels {
            noise_stats.insert(ch, ChannelNoiseStats::default());
        }
        Self {
            current_channel: initial_channel,
            candidate_channels,
            bad_noise_threshold,
            noise_stats,
            peers: HashMap::new(),
            last_hop: Instant::now(),
            min_hop_interval: Duration::from_millis(200),
        }
    }

    pub fn record_noise(&mut self, channel: u8, noise_dbm: i8) {
        self.noise_stats
            .entry(channel)
            .or_default()
            .record(noise_dbm);
    }

    pub fn noise_stats(&self) -> &HashMap<u8, ChannelNoiseStats> {
        &self.noise_stats
    }

    /// Process an incoming heartbeat payload. Returns true if the heartbeat
    /// was valid and processed.
    pub fn process_heartbeat(&mut self, payload: &[u8]) -> bool {
        if payload.len() < 9 {
            return false;
        }
        let magic = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]);
        if magic != HEARTBEAT_MAGIC {
            return false;
        }
        let node_id = u32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]);
        let channel = payload[8];
        let num_reports = if payload.len() > 9 { payload[9] } else { 0 } as usize;

        let mut reports = Vec::new();
        let mut offset = 10usize;
        for _ in 0..num_reports {
            if offset + 3 > payload.len() {
                break;
            }
            let ch = payload[offset];
            let noise = payload[offset + 1] as i8;
            let rssi = payload[offset + 2] as i8;
            reports.push((ch, noise, rssi));
            offset += 3;
        }

        self.peers.insert(
            node_id,
            PeerState {
                last_seen: Instant::now(),
                current_channel: channel,
                noise_reports: reports,
            },
        );
        true
    }

    /// Build a heartbeat payload for transmission.
    pub fn build_heartbeat(&self, node_id: u32) -> Vec<u8> {
        let num_channels = self.candidate_channels.len();
        let mut payload = Vec::with_capacity(10 + num_channels * 3);
        payload.extend_from_slice(&HEARTBEAT_MAGIC.to_le_bytes());
        payload.extend_from_slice(&node_id.to_le_bytes());
        payload.push(self.current_channel);
        payload.push(num_channels as u8);
        for &ch in &self.candidate_channels {
            let stats = self.noise_stats.get(&ch).cloned().unwrap_or_default();
            payload.push(ch);
            payload.push(stats.avg_noise() as u8 as i8 as u8);
            payload.push(0i8 as u8); // rssi placeholder
        }
        payload
    }

    /// Check if a channel switch is advisable based on noise readings.
    /// Returns the best alternative channel when the current one is degraded.
    pub fn should_hop(&self) -> Option<u8> {
        let current_noise = self
            .noise_stats
            .get(&self.current_channel)
            .map(|s| s.avg_noise())
            .unwrap_or(0);

        if current_noise < self.bad_noise_threshold {
            return None;
        }

        let peer_on_channel = self
            .peers
            .values()
            .any(|p| p.current_channel == self.current_channel);
        if !peer_on_channel {
            return None;
        }

        let best = self
            .candidate_channels
            .iter()
            .filter(|&&ch| ch != self.current_channel)
            .min_by_key(|&&ch| {
                self.noise_stats
                    .get(&ch)
                    .map(|s| s.avg_noise())
                    .unwrap_or(0)
            })
            .copied();

        let best = best?;
        let best_noise = self
            .noise_stats
            .get(&best)
            .map(|s| s.avg_noise())
            .unwrap_or(0);

        if best_noise < current_noise - 5 {
            Some(best)
        } else {
            None
        }
    }

    /// Switch the physical NIC to a new channel via `iw` command.
    pub fn switch_to_channel(iface: &str, channel: u8) -> io::Result<()> {
        let status = std::process::Command::new("iw")
            .args(["dev", iface, "set", "channel", &channel.to_string(), "HT20"])
            .status()?;
        if !status.success() {
            return Err(io::Error::new(
                io::ErrorKind::Other,
                format!("iw failed to switch channel to {channel}"),
            ));
        }
        Ok(())
    }

    /// Apply a channel switch: calls `switch_to_channel` and updates internal state.
    pub fn apply_hop(&mut self, iface: &str, new_channel: u8) -> io::Result<()> {
        if new_channel == self.current_channel {
            return Ok(());
        }
        Self::switch_to_channel(iface, new_channel)?;
        self.current_channel = new_channel;
        self.last_hop = Instant::now();
        Ok(())
    }

    pub fn can_hop(&self) -> bool {
        self.last_hop.elapsed() >= self.min_hop_interval
    }

    pub fn peer_count(&self) -> usize {
        self.peers.len()
    }

    /// Remove peers not seen within the timeout.
    pub fn evict_stale_peers(&mut self, timeout: Duration) {
        self.peers.retain(|_, p| p.last_seen.elapsed() < timeout);
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heartbeat_roundtrip() {
        let mut cm = ChannelManager::new("wlan0", 36, vec![36, 40, 44], -70);
        // Simulate some noise on channel 36
        cm.record_noise(36, -60);
        cm.record_noise(36, -58);

        let payload = cm.build_heartbeat(42);
        assert!(payload.len() > 10);

        // Roundtrip through another manager
        let mut cm2 = ChannelManager::new("wlan0", 36, vec![36, 40, 44], -70);
        assert!(cm2.process_heartbeat(&payload));
        assert_eq!(cm2.peers.len(), 1);
    }

    #[test]
    fn noise_threshold_triggers_hop() {
        let mut cm = ChannelManager::new("wlan0", 36, vec![36, 40, 44], -70);
        cm.current_channel = 36;

        // Channel 36 has bad noise, channel 40 is clean
        cm.record_noise(36, -50);
        cm.record_noise(36, -48);
        cm.record_noise(40, -85);
        cm.record_noise(40, -88);

        // Simulate a peer on channel 36
        let mut hb = cm.build_heartbeat(1);
        // Rewrite the channel to 36 so peer confirms
        hb[8] = 36;
        cm.process_heartbeat(&hb);

        let hop_to = cm.should_hop();
        assert_eq!(hop_to, Some(40), "should hop to quieter channel");
    }

    #[test]
    fn no_hop_when_noise_ok() {
        let mut cm = ChannelManager::new("wlan0", 36, vec![36, 40, 44], -70);
        cm.current_channel = 36;

        cm.record_noise(36, -85);
        cm.record_noise(36, -88);

        let mut hb = cm.build_heartbeat(1);
        hb[8] = 36;
        cm.process_heartbeat(&hb);

        assert_eq!(cm.should_hop(), None, "should not hop when noise is low");
    }
}
