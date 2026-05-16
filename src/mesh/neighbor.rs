use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use crate::mesh::protocol::{MeshPacket, BEACON_MAGIC, BROADCAST_NODE_ID};

const BEACON_INTERVAL: Duration = Duration::from_secs(3);
const STALE_TIMEOUT: Duration = Duration::from_secs(5);
const RSSI_WINDOW_SIZE: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LinkState {
    Good,
    Degraded,
    Dead,
}

#[derive(Clone)]
pub struct NeighborEntry {
    pub node_id: u8,
    pub rssi: i8,
    pub last_seen: Instant,
    pub link_state: LinkState,
    rssi_history: [i8; RSSI_WINDOW_SIZE],
    rssi_idx: usize,
    rssi_count: usize,
    peak_rssi: i8,
    total_packets: u64,
    lost_packets: u64,
    last_seq: Option<u32>,
}

impl NeighborEntry {
    fn new(node_id: u8, rssi: i8, seq: u32) -> Self {
        let mut hist = [i8::MIN; RSSI_WINDOW_SIZE];
        hist[0] = rssi;
        Self {
            node_id,
            rssi,
            last_seen: Instant::now(),
            link_state: LinkState::Good,
            rssi_history: hist,
            rssi_idx: 0,
            rssi_count: 1,
            peak_rssi: rssi,
            total_packets: 1,
            lost_packets: 0,
            last_seq: Some(seq),
        }
    }

    pub fn update_quality(&mut self, new_rssi: i8, seq: u32) {
        self.rssi = new_rssi;
        self.last_seen = Instant::now();

        self.rssi_idx = (self.rssi_idx + 1) % RSSI_WINDOW_SIZE;
        self.rssi_history[self.rssi_idx] = new_rssi;
        if self.rssi_count < RSSI_WINDOW_SIZE {
            self.rssi_count += 1;
        }

        // Track peak RSSI
        if new_rssi > self.peak_rssi {
            self.peak_rssi = new_rssi;
        }

        self.total_packets += 1;
        if let Some(last) = self.last_seq {
            let expected = last.wrapping_add(1);
            if seq != expected {
                let gap = seq.wrapping_sub(expected);
                self.lost_packets += gap as u64;
                self.total_packets += gap as u64;
            }
        }
        self.last_seq = Some(seq);

        self.link_state = self.compute_link_state();
    }

    pub fn avg_rssi(&self) -> i8 {
        if self.rssi_count == 0 {
            return i8::MIN;
        }
        let sum: i32 = self.rssi_history[..self.rssi_count]
            .iter()
            .map(|&v| v as i32)
            .sum();
        (sum / self.rssi_count as i32) as i8
    }

    pub fn packet_error_rate(&self) -> f64 {
        if self.total_packets == 0 {
            return 0.0;
        }
        self.lost_packets as f64 / self.total_packets as f64
    }

    fn compute_link_state(&self) -> LinkState {
        let now = Instant::now();
        if now.duration_since(self.last_seen) >= STALE_TIMEOUT {
            return LinkState::Dead;
        }
        let avg = self.avg_rssi();
        if self.peak_rssi != i8::MIN && avg != i8::MIN && (self.peak_rssi as i32 - avg as i32) > 10
        {
            return LinkState::Degraded;
        }
        LinkState::Good
    }
}

pub struct NeighborTable {
    inner: RwLock<HashMap<u8, NeighborEntry>>,
}

impl NeighborTable {
    pub fn new() -> Self {
        Self {
            inner: RwLock::new(HashMap::new()),
        }
    }

    pub fn upsert(&self, node_id: u8, rssi: i8, seq: u32) {
        let mut map = self.inner.write().expect("neighbor lock");
        if let Some(entry) = map.get_mut(&node_id) {
            entry.update_quality(rssi, seq);
        } else {
            map.insert(node_id, NeighborEntry::new(node_id, rssi, seq));
        }
    }

    pub fn is_reachable(&self, node_id: u8) -> bool {
        let map = self.inner.read().expect("neighbor lock");
        let now = Instant::now();
        map.get(&node_id)
            .is_some_and(|e| now.duration_since(e.last_seen) < STALE_TIMEOUT)
    }

    pub fn snapshot(&self) -> Vec<NeighborEntry> {
        let map = self.inner.read().expect("neighbor lock");
        let now = Instant::now();
        map.values()
            .filter(|e| now.duration_since(e.last_seen) < STALE_TIMEOUT)
            .cloned()
            .collect()
    }

    pub fn evict_stale(&self) {
        let mut map = self.inner.write().expect("neighbor lock");
        let now = Instant::now();
        map.retain(|_, e| now.duration_since(e.last_seen) < STALE_TIMEOUT);
    }

    pub fn get(&self, node_id: u8) -> Option<NeighborEntry> {
        let map = self.inner.read().expect("neighbor lock");
        map.get(&node_id).cloned()
    }
}

pub struct BeaconService {
    local_node_id: u8,
    seq: u32,
    table: Arc<NeighborTable>,
    last_beacon: Option<Instant>,
}

impl BeaconService {
    pub fn new(local_node_id: u8) -> Self {
        Self {
            local_node_id,
            seq: 1,
            table: Arc::new(NeighborTable::new()),
            last_beacon: None,
        }
    }

    pub fn with_table(local_node_id: u8, table: Arc<NeighborTable>) -> Self {
        Self {
            local_node_id,
            seq: 1,
            table,
            last_beacon: None,
        }
    }

    pub fn table(&self) -> &Arc<NeighborTable> {
        &self.table
    }

    pub fn handle_inbound(&self, packet: &MeshPacket, rssi: i8) {
        let src = packet.src_node_id;
        if src == self.local_node_id {
            return;
        }
        if packet.payload[0] != BEACON_MAGIC {
            return;
        }
        self.table.upsert(src, rssi, packet.get_seq());
    }

    pub fn tick(&mut self) -> Option<MeshPacket> {
        self.table.evict_stale();
        let now = Instant::now();
        let should_send = match self.last_beacon {
            None => true,
            Some(t) => now.duration_since(t) >= BEACON_INTERVAL,
        };
        if !should_send {
            return None;
        }
        self.last_beacon = Some(now);
        let seq = self.seq;
        self.seq = self.seq.wrapping_add(1);
        let mut payload = [0u8; 512];
        payload[0] = BEACON_MAGIC;
        Some(MeshPacket {
            src_node_id: self.local_node_id,
            dst_node_id: BROADCAST_NODE_ID,
            sequence_num: seq,
            ttl: 1,
            via_node_id: self.local_node_id,
            payload,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbor_table_upsert_and_check() {
        let table = NeighborTable::new();
        assert!(!table.is_reachable(5));
        table.upsert(5, -70, 1);
        assert!(table.is_reachable(5));
    }

    #[test]
    fn neighbor_table_update_rssi() {
        let table = NeighborTable::new();
        table.upsert(5, -70, 1);
        table.upsert(5, -60, 2);
        let snap = table.snapshot();
        assert_eq!(snap.len(), 1);
        assert_eq!(snap[0].rssi, -60);
    }

    #[test]
    fn neighbor_table_multiple_nodes() {
        let table = NeighborTable::new();
        table.upsert(1, -70, 1);
        table.upsert(2, -80, 1);
        assert_eq!(table.snapshot().len(), 2);
    }

    #[test]
    fn avg_rssi_computed_over_window() {
        let mut entry = NeighborEntry::new(1, -70, 1);
        entry.update_quality(-60, 2);
        entry.update_quality(-50, 3);
        let avg = entry.avg_rssi();
        assert_eq!(avg, -60);
    }

    #[test]
    fn per_tracks_seq_gaps() {
        let mut entry = NeighborEntry::new(1, -70, 1);
        entry.update_quality(-70, 2);
        entry.update_quality(-70, 5);
        assert!(entry.packet_error_rate() > 0.0);
        assert!(entry.total_packets >= 5);
        assert!(entry.lost_packets >= 2);
    }

    #[test]
    fn per_no_gaps_is_zero() {
        let mut entry = NeighborEntry::new(1, -70, 100);
        entry.update_quality(-70, 101);
        entry.update_quality(-70, 102);
        assert_eq!(entry.packet_error_rate(), 0.0);
    }

    #[test]
    fn peak_rssi_tracking() {
        let mut entry = NeighborEntry::new(1, -80, 1);
        entry.update_quality(-70, 2);
        entry.update_quality(-90, 3);
        assert_eq!(entry.peak_rssi, -70);
    }

    #[test]
    fn neighbor_entry_link_state_good() {
        let entry = NeighborEntry::new(1, -50, 1);
        assert_eq!(entry.link_state, LinkState::Good);
    }

    #[test]
    fn neighbor_table_get() {
        let table = NeighborTable::new();
        table.upsert(3, -60, 1);
        let entry = table.get(3);
        assert!(entry.is_some());
        assert_eq!(entry.unwrap().node_id, 3);
    }

    #[test]
    fn beacon_service_produces_packet_on_tick() {
        let mut svc = BeaconService::new(7);
        let pkt = svc.tick();
        assert!(pkt.is_some());
        let pkt = pkt.unwrap();
        assert_eq!(pkt.src_node_id, 7);
        assert_eq!(pkt.dst_node_id, BROADCAST_NODE_ID);
        assert_eq!(pkt.payload[0], BEACON_MAGIC);
    }

    #[test]
    fn beacon_service_no_duplicate_before_interval() {
        let mut svc = BeaconService::new(7);
        let _first = svc.tick();
        let second = svc.tick();
        assert!(second.is_none());
    }

    #[test]
    fn beacon_service_handle_inbound_upserts_table() {
        let svc = BeaconService::new(7);
        let mut payload = [0u8; 512];
        payload[0] = BEACON_MAGIC;
        let pkt = MeshPacket {
            src_node_id: 3,
            dst_node_id: BROADCAST_NODE_ID,
            sequence_num: 1,
            ttl: 1,
            via_node_id: 3,
            payload,
        };
        svc.handle_inbound(&pkt, -75);
        assert!(svc.table.is_reachable(3));
    }

    #[test]
    fn beacon_service_ignores_self_beacon() {
        let svc = BeaconService::new(7);
        let mut payload = [0u8; 512];
        payload[0] = BEACON_MAGIC;
        let pkt = MeshPacket {
            src_node_id: 7,
            dst_node_id: BROADCAST_NODE_ID,
            sequence_num: 1,
            ttl: 1,
            via_node_id: 7,
            payload,
        };
        svc.handle_inbound(&pkt, -75);
        assert!(!svc.table.is_reachable(7));
    }
}
