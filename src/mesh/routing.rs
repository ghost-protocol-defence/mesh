use std::collections::HashMap;
use std::sync::RwLock;
use std::time::{Duration, Instant};

use crate::mesh::protocol::{MeshPacket, BEACON_MAGIC, BROADCAST_NODE_ID};

const MAX_OGM_HOPS: u8 = 15;
const ROUTE_TIMEOUT: Duration = Duration::from_secs(15);

const OGM_ORIGINATOR_OFF: usize = 1;
const OGM_RSSI_OFF: usize = 2;
const OGM_HOP_OFF: usize = 3;
const OGM_SEQ_OFF: usize = 4;
#[derive(Debug, Clone)]
pub struct RouteEntry {
    pub destination: u8,
    pub nexthop: u8,
    pub metric: i8,
    pub hop_count: u8,
    pub last_seen: Instant,
}

pub struct RoutingTable {
    routes: HashMap<u8, RouteEntry>,
}

impl RoutingTable {
    pub fn new() -> Self {
        Self {
            routes: HashMap::new(),
        }
    }

    pub fn update(&mut self, destination: u8, nexthop: u8, metric: i8, hop_count: u8) {
        let now = Instant::now();
        if let Some(existing) = self.routes.get(&destination) {
            let is_better = metric > existing.metric
                || (metric == existing.metric && hop_count < existing.hop_count);
            if is_better {
                self.routes.insert(
                    destination,
                    RouteEntry {
                        destination,
                        nexthop,
                        metric,
                        hop_count,
                        last_seen: now,
                    },
                );
            }
        } else {
            self.routes.insert(
                destination,
                RouteEntry {
                    destination,
                    nexthop,
                    metric,
                    hop_count,
                    last_seen: now,
                },
            );
        }
    }

    pub fn lookup(&self, destination: u8) -> Option<RouteEntry> {
        self.routes
            .get(&destination)
            .filter(|e| Instant::now().duration_since(e.last_seen) < ROUTE_TIMEOUT)
            .cloned()
    }

    pub fn evict_stale(&mut self) {
        let now = Instant::now();
        self.routes
            .retain(|_, e| now.duration_since(e.last_seen) < ROUTE_TIMEOUT);
    }

    pub fn expire_nexthop(&mut self, nexthop: u8) {
        self.routes.retain(|_, e| e.nexthop != nexthop);
    }

    pub fn snapshot(&self) -> Vec<RouteEntry> {
        let now = Instant::now();
        self.routes
            .values()
            .filter(|e| now.duration_since(e.last_seen) < ROUTE_TIMEOUT)
            .cloned()
            .collect()
    }
}

pub struct RoutingService {
    local_node_id: u8,
    table: RwLock<RoutingTable>,
    ogm_seq: u32,
}

impl RoutingService {
    pub fn new(local_node_id: u8) -> Self {
        Self {
            local_node_id,
            table: RwLock::new(RoutingTable::new()),
            ogm_seq: 1,
        }
    }

    pub fn table(&self) -> &RwLock<RoutingTable> {
        &self.table
    }

    pub fn embed_ogm(&mut self, payload: &mut [u8; 512]) {
        let seq = self.ogm_seq;
        self.ogm_seq = self.ogm_seq.wrapping_add(1);

        payload[OGM_ORIGINATOR_OFF] = self.local_node_id;
        payload[OGM_RSSI_OFF] = 0u8;
        payload[OGM_HOP_OFF] = 0;
        payload[OGM_SEQ_OFF..OGM_SEQ_OFF + 4].copy_from_slice(&seq.to_be_bytes());
    }

    pub fn handle_ogm(&self, packet: &MeshPacket, sender_rssi: i8) -> Option<MeshPacket> {
        if packet.payload[0] != BEACON_MAGIC {
            return None;
        }

        let originator = packet.payload[OGM_ORIGINATOR_OFF];
        if originator == 0 || originator == self.local_node_id {
            return None;
        }

        let path_rssi = packet.payload[OGM_RSSI_OFF] as i8;
        let hop_count = packet.payload[OGM_HOP_OFF];
        let ogm_seq = u32::from_be_bytes([
            packet.payload[OGM_SEQ_OFF],
            packet.payload[OGM_SEQ_OFF + 1],
            packet.payload[OGM_SEQ_OFF + 2],
            packet.payload[OGM_SEQ_OFF + 3],
        ]);

        let new_bottleneck = if path_rssi == 0 {
            sender_rssi
        } else {
            path_rssi.min(sender_rssi)
        };

        {
            let mut table = self.table.write().expect("routing lock");
            table.update(
                originator,
                packet.src_node_id,
                new_bottleneck,
                hop_count + 1,
            );
        }

        if hop_count >= MAX_OGM_HOPS {
            return None;
        }

        let mut payload = [0u8; 512];
        payload[0] = BEACON_MAGIC;
        payload[OGM_ORIGINATOR_OFF] = originator;
        payload[OGM_RSSI_OFF] = new_bottleneck as u8;
        payload[OGM_HOP_OFF] = hop_count + 1;
        payload[OGM_SEQ_OFF..OGM_SEQ_OFF + 4].copy_from_slice(&ogm_seq.to_be_bytes());

        Some(MeshPacket {
            src_node_id: self.local_node_id,
            dst_node_id: BROADCAST_NODE_ID,
            sequence_num: 0,
            ttl: 1,
            via_node_id: self.local_node_id,
            payload,
        })
    }

    pub fn evict_stale(&self) {
        let mut table = self.table.write().expect("routing lock");
        table.evict_stale();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routing_table_new_entry() {
        let mut table = RoutingTable::new();
        table.update(5, 3, -70, 1);
        let entry = table.lookup(5);
        assert!(entry.is_some());
        assert_eq!(entry.unwrap().nexthop, 3);
    }

    #[test]
    fn routing_table_better_metric_wins() {
        let mut table = RoutingTable::new();
        table.update(5, 3, -80, 2);
        table.update(5, 4, -60, 1);
        let entry = table.lookup(5).unwrap();
        assert_eq!(entry.nexthop, 4);
        assert_eq!(entry.metric, -60);
    }

    #[test]
    fn routing_table_same_metric_lower_hop_wins() {
        let mut table = RoutingTable::new();
        table.update(5, 3, -70, 5);
        table.update(5, 4, -70, 2);
        let entry = table.lookup(5).unwrap();
        assert_eq!(entry.nexthop, 4);
        assert_eq!(entry.hop_count, 2);
    }

    #[test]
    fn routing_table_stale_eviction() {
        let mut table = RoutingTable::new();
        table.update(5, 3, -70, 1);
        let mut entry = table.lookup(5).unwrap();
        entry.last_seen = Instant::now() - ROUTE_TIMEOUT - Duration::from_secs(1);
        table.routes.insert(5, entry);
        table.evict_stale();
        assert!(table.lookup(5).is_none());
    }

    #[test]
    fn routing_table_snapshot() {
        let mut table = RoutingTable::new();
        table.update(1, 2, -70, 1);
        table.update(3, 2, -80, 2);
        assert_eq!(table.snapshot().len(), 2);
    }

    fn make_beacon(
        src: u8,
        originator: u8,
        path_rssi: i8,
        hop_count: u8,
        ogm_seq: u32,
    ) -> MeshPacket {
        let mut payload = [0u8; 512];
        payload[0] = BEACON_MAGIC;
        payload[OGM_ORIGINATOR_OFF] = originator;
        payload[OGM_RSSI_OFF] = path_rssi as u8;
        payload[OGM_HOP_OFF] = hop_count;
        payload[OGM_SEQ_OFF..OGM_SEQ_OFF + 4].copy_from_slice(&ogm_seq.to_be_bytes());
        MeshPacket {
            src_node_id: src,
            dst_node_id: BROADCAST_NODE_ID,
            sequence_num: ogm_seq as u32,
            ttl: 1,
            via_node_id: src,
            payload,
        }
    }

    #[test]
    fn handle_ogm_learns_route() {
        let svc = RoutingService::new(7);
        let beacon = make_beacon(3, 1, 0, 0, 10);
        let result = svc.handle_ogm(&beacon, -70);
        assert!(result.is_some());
        let table = svc.table.read().expect("lock");
        let entry = table.lookup(1).unwrap();
        assert_eq!(entry.nexthop, 3);
        assert_eq!(entry.metric, -70);
    }

    #[test]
    fn handle_ogm_drops_self_originator() {
        let svc = RoutingService::new(7);
        let beacon = make_beacon(3, 7, 0, 0, 10);
        let result = svc.handle_ogm(&beacon, -70);
        assert!(result.is_none());
    }

    #[test]
    fn handle_ogm_drops_zero_originator() {
        let svc = RoutingService::new(7);
        let mut payload = [0u8; 512];
        payload[0] = BEACON_MAGIC;
        payload[OGM_ORIGINATOR_OFF] = 0;
        let beacon = MeshPacket {
            src_node_id: 3,
            dst_node_id: BROADCAST_NODE_ID,
            sequence_num: 10,
            ttl: 1,
            via_node_id: 3,
            payload,
        };
        let result = svc.handle_ogm(&beacon, -70);
        assert!(result.is_none());
    }

    #[test]
    fn handle_ogm_forwards_with_updated_metric() {
        let svc = RoutingService::new(7);
        let beacon = make_beacon(3, 1, -50, 3, 10);
        let result = svc.handle_ogm(&beacon, -70);
        assert!(result.is_some());
        let fwd = result.unwrap();
        assert_eq!(fwd.payload[OGM_ORIGINATOR_OFF], 1);
        assert_eq!(fwd.payload[OGM_RSSI_OFF] as i8, -70);
        assert_eq!(fwd.payload[OGM_HOP_OFF], 4);
    }

    #[test]
    fn handle_ogm_max_hops_drops() {
        let svc = RoutingService::new(7);
        let beacon = make_beacon(3, 1, 0, 15, 10);
        let result = svc.handle_ogm(&beacon, -70);
        assert!(result.is_none());
    }

    #[test]
    fn embed_ogm_writes_payload() {
        let mut svc = RoutingService::new(5);
        let mut payload = [0u8; 512];
        payload[0] = BEACON_MAGIC;
        svc.embed_ogm(&mut payload);
        assert_eq!(payload[OGM_ORIGINATOR_OFF], 5);
        assert_eq!(payload[OGM_RSSI_OFF] as i8, 0);
        assert_eq!(payload[OGM_HOP_OFF], 0);
    }

    #[test]
    fn route_expire_nexthop() {
        let mut table = RoutingTable::new();
        table.update(5, 3, -70, 1);
        table.update(7, 3, -60, 1);
        table.expire_nexthop(3);
        assert!(table.lookup(5).is_none());
        assert!(table.lookup(7).is_none());
    }

    #[test]
    fn handle_ogm_non_beacon_ignored() {
        let svc = RoutingService::new(7);
        let mut payload = [0u8; 512];
        payload[0] = 0x00;
        let pkt = MeshPacket {
            src_node_id: 3,
            dst_node_id: BROADCAST_NODE_ID,
            sequence_num: 1,
            ttl: 1,
            via_node_id: 3,
            payload,
        };
        assert!(svc.handle_ogm(&pkt, -70).is_none());
    }
}
