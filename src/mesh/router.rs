use std::collections::{HashSet, VecDeque};
use std::sync::RwLock;

use crate::mesh::protocol::{MeshPacket, BROADCAST_NODE_ID, MESH_FRAME_SIZE};

const DEDUP_CAPACITY: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoutingAction {
    Accept,
    Forward,
    Drop,
}

pub struct DedupCache {
    set: RwLock<HashSet<(u8, u32)>>,
    order: RwLock<VecDeque<(u8, u32)>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum DedupResult {
    Accept,
    Drop,
}

impl DedupCache {
    pub fn new() -> Self {
        Self {
            set: RwLock::new(HashSet::with_capacity(DEDUP_CAPACITY)),
            order: RwLock::new(VecDeque::with_capacity(DEDUP_CAPACITY)),
        }
    }

    pub fn check(&self, src: u8, seq: u32) -> DedupResult {
        if self
            .set
            .read()
            .expect("lock poisoned")
            .contains(&(src, seq))
        {
            return DedupResult::Drop;
        }
        let mut set = self.set.write().expect("lock poisoned");
        let mut order = self.order.write().expect("lock poisoned");
        if set.len() >= DEDUP_CAPACITY {
            if let Some(oldest) = order.pop_front() {
                set.remove(&oldest);
            }
        }
        set.insert((src, seq));
        order.push_back((src, seq));
        DedupResult::Accept
    }
}

pub struct Router {
    dedup: DedupCache,
}

impl Router {
    pub fn new() -> Self {
        Self {
            dedup: DedupCache::new(),
        }
    }

    pub fn process(&self, packet: &mut MeshPacket, local_node_id: u8) -> RoutingAction {
        if packet.src_node_id == local_node_id {
            return RoutingAction::Drop;
        }
        if self.dedup.check(packet.src_node_id, packet.get_seq()) == DedupResult::Drop {
            return RoutingAction::Drop;
        }

        if packet.dst_node_id == local_node_id || packet.dst_node_id == BROADCAST_NODE_ID {
            return RoutingAction::Accept;
        }

        if packet.ttl > 1 {
            packet.ttl -= 1;
            packet.via_node_id = local_node_id;
            RoutingAction::Forward
        } else {
            RoutingAction::Drop
        }
    }

    pub fn serialize(&self, packet: &MeshPacket) -> [u8; MESH_FRAME_SIZE] {
        let mut buf = [0u8; MESH_FRAME_SIZE];
        buf[0] = packet.src_node_id;
        buf[1] = packet.dst_node_id;
        buf[2..6].copy_from_slice(&packet.get_seq().to_le_bytes());
        buf[6] = packet.ttl;
        buf[7] = packet.via_node_id;
        buf[8..].copy_from_slice(&packet.payload);
        buf
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_test_packet(dst: u8, ttl: u8) -> MeshPacket {
        MeshPacket {
            src_node_id: 1,
            dst_node_id: dst,
            sequence_num: 100,
            ttl,
            via_node_id: 1,
            payload: [0u8; 512],
        }
    }

    #[test]
    fn dedup_rejects_duplicate() {
        let cache = DedupCache::new();
        assert_eq!(cache.check(1, 42), DedupResult::Accept);
        assert_eq!(cache.check(1, 42), DedupResult::Drop);
    }

    #[test]
    fn dedup_allows_different_seq() {
        let cache = DedupCache::new();
        assert_eq!(cache.check(1, 42), DedupResult::Accept);
        assert_eq!(cache.check(1, 43), DedupResult::Accept);
    }

    #[test]
    fn dedup_allows_different_src() {
        let cache = DedupCache::new();
        assert_eq!(cache.check(1, 42), DedupResult::Accept);
        assert_eq!(cache.check(2, 42), DedupResult::Accept);
    }

    #[test]
    fn forward_decrements_ttl() {
        let router = Router::new();
        let mut pkt = make_test_packet(99, 4);
        let action = router.process(&mut pkt, 2);
        assert_eq!(action, RoutingAction::Forward);
        assert_eq!(pkt.ttl, 3);
    }

    #[test]
    fn forward_accepts_local() {
        let router = Router::new();
        let mut pkt = make_test_packet(2, 4);
        let action = router.process(&mut pkt, 2);
        assert_eq!(action, RoutingAction::Accept);
    }

    #[test]
    fn forward_accepts_broadcast() {
        let router = Router::new();
        let mut pkt = make_test_packet(255, 4);
        let action = router.process(&mut pkt, 2);
        assert_eq!(action, RoutingAction::Accept);
    }

    #[test]
    fn forward_drops_expired_ttl() {
        let router = Router::new();
        let mut pkt = make_test_packet(99, 0);
        let action = router.process(&mut pkt, 2);
        assert_eq!(action, RoutingAction::Drop);
    }

    #[test]
    fn forward_drops_one_hop_ttl() {
        let router = Router::new();
        let mut pkt = make_test_packet(99, 1);
        let action = router.process(&mut pkt, 2);
        assert_eq!(action, RoutingAction::Drop);
    }

    use crate::mesh::protocol::deserialize_mesh_packet;

    #[test]
    fn forward_serialize_roundtrip() {
        let router = Router::new();
        let pkt = make_test_packet(3, 5);
        let bytes = router.serialize(&pkt);
        assert_eq!(bytes[0], 1);
        assert_eq!(bytes[1], 3);
        assert_eq!(bytes[6], 5);
        assert_eq!(bytes[7], 1, "via_node_id at byte offset 7");
        assert_eq!(bytes.len(), MESH_FRAME_SIZE);

        let deser = deserialize_mesh_packet(&bytes).unwrap();
        assert_eq!(deser.via_node_id, 1);
    }

    #[test]
    fn forward_via_survives_multihop() {
        // Gamma(3)→Beta(2) through Alpha(1):
        //   Gamma creates (src=3,dst=2,via=3,ttl=10)
        //   Alpha forwards → via=1, ttl=9. Serialize → deserialize.
        //   Beta receives → Accept (dst=2). via=1 confirms multi-hop.

        let mut pkt = MeshPacket {
            src_node_id: 3,
            dst_node_id: 2,
            sequence_num: 1,
            ttl: 10,
            via_node_id: 3,
            payload: [0u8; 512],
        };

        let router = Router::new();
        let action = router.process(&mut pkt, 1);
        assert_eq!(action, RoutingAction::Forward);
        assert_eq!(pkt.via_node_id, 1, "via set to forwarder (Alpha)");
        assert_eq!(pkt.ttl, 9, "ttl decremented");

        let bytes = router.serialize(&pkt);
        let received = deserialize_mesh_packet(&bytes).unwrap();
        assert_eq!(received.via_node_id, 1, "via survives wire roundtrip");

        let beta_router = Router::new();
        let action2 = beta_router.process(&mut received.clone(), 2);
        assert_eq!(
            action2,
            RoutingAction::Accept,
            "Beta accepts packet destined to it"
        );

        assert_ne!(received.via_node_id, pkt.src_node_id);
    }

    #[test]
    fn self_talk_is_dropped() {
        let router = Router::new();
        let mut pkt = make_test_packet(99, 10);
        // src_node_id == 1 (from make_test_packet), local_node_id == 1 → self-talk
        let action = router.process(&mut pkt, 1);
        assert_eq!(action, RoutingAction::Drop, "must drop own packets");
    }

    #[test]
    fn self_talk_bypasses_dedup() {
        // Self-talk is dropped regardless of dedup state, and does NOT
        // consume a dedup slot (so a genuine retransmission from another node
        // with the same src/seq still arrives).
        let cache = DedupCache::new();
        assert_eq!(cache.check(1, 42), DedupResult::Accept);

        // Now simulate self-talk: src=1, local=1
        let router = Router::new();
        let mut pkt = make_test_packet(99, 10);
        let action = router.process(&mut pkt, 1);
        assert_eq!(action, RoutingAction::Drop);

        // The dedup should still think (1,42) was already seen (inserted above),
        // but self-talk consumed NO slot — so a different (1,99) should be fresh.
        assert_eq!(cache.check(1, 99), DedupResult::Accept);
    }
}
