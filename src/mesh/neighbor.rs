use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use crate::mesh::protocol::{MeshPacket, BEACON_MAGIC, BROADCAST_NODE_ID};

const BEACON_INTERVAL: Duration = Duration::from_secs(1);
const STALE_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct NeighborEntry {
    pub node_id: u8,
    pub rssi: i8,
    pub last_seen: Instant,
}

impl NeighborEntry {
    fn new(node_id: u8, rssi: i8) -> Self {
        Self {
            node_id,
            rssi,
            last_seen: Instant::now(),
        }
    }

    fn touch(&mut self, rssi: i8) {
        self.rssi = rssi;
        self.last_seen = Instant::now();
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

    pub fn upsert(&self, node_id: u8, rssi: i8) {
        let mut map = self.inner.write().expect("neighbor lock");
        if let Some(entry) = map.get_mut(&node_id) {
            entry.touch(rssi);
        } else {
            map.insert(node_id, NeighborEntry::new(node_id, rssi));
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
        self.table.upsert(src, rssi);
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
        table.upsert(5, -70);
        assert!(table.is_reachable(5));
    }

    #[test]
    fn neighbor_table_upsdate_rssi() {
        let table = NeighborTable::new();
        table.upsert(5, -70);
        table.upsert(5, -60);
        let snap = table.snapshot();
        assert_eq!(snap.len(), 1);
        assert_eq!(snap[0].rssi, -60);
    }

    #[test]
    fn neighbor_table_multiple_nodes() {
        let table = NeighborTable::new();
        table.upsert(1, -70);
        table.upsert(2, -80);
        assert_eq!(table.snapshot().len(), 2);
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
            payload,
        };
        svc.handle_inbound(&pkt, -75);
        assert!(!svc.table.is_reachable(7));
    }
}
