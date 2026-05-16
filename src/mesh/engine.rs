use std::collections::{HashMap, HashSet, VecDeque};

use crate::mesh::protocol::{
    MeshPacket, ACK_MAGIC, BEACON_MAGIC, BROADCAST_NODE_ID, MESH_PAYLOAD_SIZE,
};

pub const BEACON_INTERVAL_TICKS: u64 = 10;
pub const NEIGHBOR_STALE_TICKS: u64 = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForwardPolicy {
    AlwaysForward,
    OnlyIfHeardSource,
    NeverForward,
}

pub struct StepOutput {
    pub transmit: Vec<MeshPacket>,
    pub delivered: Vec<MeshPacket>,
    pub forwarded: usize,
    pub suppressed: usize,
    pub dup_dropped: usize,
    pub ttl_dropped: usize,
}

const DEDUP_CAP: usize = 512;

pub struct NodeActor {
    pub id: u8,
    seq: u32,
    pub next_beacon_tick: u64,
    neighbors: HashMap<u8, u64>,
    dedup: HashSet<(u8, u32)>,
    dedup_order: VecDeque<(u8, u32)>,
}

impl NodeActor {
    pub fn new(id: u8) -> Self {
        Self {
            id,
            seq: 0,
            next_beacon_tick: (id as u64) % BEACON_INTERVAL_TICKS,
            neighbors: HashMap::new(),
            dedup: HashSet::new(),
            dedup_order: VecDeque::new(),
        }
    }

    pub fn with_next_beacon_tick(id: u8, tick: u64) -> Self {
        let mut actor = Self::new(id);
        actor.next_beacon_tick = tick;
        actor
    }

    pub fn is_neighbor(&self, id: u8, current_tick: u64) -> bool {
        if let Some(&stored_tick) = self.neighbors.get(&id) {
            current_tick.saturating_sub(stored_tick) < NEIGHBOR_STALE_TICKS
        } else {
            false
        }
    }

    pub fn neighbor_count(&self, current_tick: u64) -> usize {
        self.neighbors
            .iter()
            .filter(|&(_, &stored_tick)| {
                current_tick.saturating_sub(stored_tick) < NEIGHBOR_STALE_TICKS
            })
            .count()
    }

    pub fn inject_neighbor(&mut self, id: u8, at_tick: u64) {
        self.neighbors.insert(id, at_tick);
    }

    pub fn originate(&mut self, dst: u8) -> MeshPacket {
        let seq = self.seq;
        self.seq = self.seq.wrapping_add(1);
        let mut payload = [0u8; MESH_PAYLOAD_SIZE];
        payload[0] = 0xDA;
        MeshPacket {
            src_node_id: self.id,
            dst_node_id: dst,
            sequence_num: seq,
            ttl: 10,
            via_node_id: self.id,
            payload,
        }
    }

    fn dedup_insert(&mut self, key: (u8, u32)) -> bool {
        if self.dedup.contains(&key) {
            return false;
        }
        if self.dedup.len() >= DEDUP_CAP {
            if let Some(oldest) = self.dedup_order.pop_front() {
                self.dedup.remove(&oldest);
            }
        }
        self.dedup.insert(key);
        self.dedup_order.push_back(key);
        true
    }

    pub fn step(
        &mut self,
        tick: u64,
        inbox: &[(MeshPacket, i8)],
        policy: ForwardPolicy,
    ) -> StepOutput {
        let mut out = StepOutput {
            transmit: Vec::new(),
            delivered: Vec::new(),
            forwarded: 0,
            suppressed: 0,
            dup_dropped: 0,
            ttl_dropped: 0,
        };

        // 1. Beacon emission
        if tick >= self.next_beacon_tick {
            let mut payload = [0u8; MESH_PAYLOAD_SIZE];
            payload[0] = BEACON_MAGIC;
            let beacon = MeshPacket {
                src_node_id: self.id,
                dst_node_id: BROADCAST_NODE_ID,
                sequence_num: 0,
                ttl: 1,
                via_node_id: self.id,
                payload,
            };
            out.transmit.push(beacon);
            self.next_beacon_tick = tick + BEACON_INTERVAL_TICKS;
        }

        // 2. Process inbox
        for (pkt, _rssi) in inbox {
            let mut pkt = *pkt;

            // a. Beacon handling
            if pkt.payload[0] == BEACON_MAGIC {
                if pkt.src_node_id != self.id {
                    self.neighbors.insert(pkt.src_node_id, tick);
                }
                continue;
            }

            // b. ACK handling
            if pkt.payload[0] == ACK_MAGIC {
                continue;
            }

            // c. Dedup
            let key = (pkt.src_node_id, pkt.get_seq());
            if !self.dedup_insert(key) {
                out.dup_dropped += 1;
                continue;
            }

            // d. Addressed to us
            if pkt.dst_node_id == self.id {
                out.delivered.push(pkt);
                continue;
            }

            // e. Non-beacon broadcast
            if pkt.dst_node_id == BROADCAST_NODE_ID {
                continue;
            }

            // f. TTL check
            if pkt.ttl <= 1 {
                out.ttl_dropped += 1;
                continue;
            }

            // g. Policy
            let should_forward = match policy {
                ForwardPolicy::AlwaysForward => true,
                ForwardPolicy::OnlyIfHeardSource => self.is_neighbor(pkt.src_node_id, tick),
                ForwardPolicy::NeverForward => false,
            };

            if !should_forward {
                out.suppressed += 1;
                continue;
            }

            // h. Forward
            pkt.ttl -= 1;
            out.transmit.push(pkt);
            out.forwarded += 1;
        }

        out
    }
}

// Channel helpers

fn lcg_next(state: &mut u64) -> f32 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (*state >> 32) as f32 / (u32::MAX as f32)
}

pub fn node_distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    ((dx * dx + dy * dy).sqrt()).max(1.0)
}

pub fn rssi_at_distance(dist: f32, base_rssi_1m: f32) -> i8 {
    (base_rssi_1m - 20.0 * dist.log10()).round() as i8
}

pub fn aloha_deliver(
    transmissions: &[(usize, MeshPacket)],
    positions: &[(f32, f32)],
    base_rssi_1m: f32,
    noise_floor: i8,
    rng: &mut u64,
) -> Vec<(usize, MeshPacket, i8)> {
    let mut results = Vec::new();

    for (sender_idx, pkt) in transmissions {
        let sender_pos = positions[*sender_idx];

        for receiver_idx in 0..positions.len() {
            if receiver_idx == *sender_idx {
                continue;
            }
            let receiver_pos = positions[receiver_idx];
            let dist = node_distance(sender_pos, receiver_pos);
            let rssi = rssi_at_distance(dist, base_rssi_1m);

            if rssi <= noise_floor {
                continue;
            }

            // Count interferers: other senders that can reach this receiver above noise floor
            let interferers = transmissions
                .iter()
                .filter(|(other_idx, _)| {
                    *other_idx != *sender_idx && {
                        let other_pos = positions[*other_idx];
                        let d = node_distance(other_pos, receiver_pos);
                        let r = rssi_at_distance(d, base_rssi_1m);
                        r > noise_floor
                    }
                })
                .count();

            let drop_prob = if interferers == 0 {
                0.0f32
            } else {
                1.0 - 1.0 / (interferers as f32 + 1.0)
            };

            if drop_prob == 0.0 || lcg_next(rng) >= drop_prob {
                results.push((receiver_idx, *pkt, rssi));
            }
        }
    }

    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::protocol::{BEACON_MAGIC, BROADCAST_NODE_ID, MESH_PAYLOAD_SIZE};

    fn make_data(src: u8, dst: u8, seq: u32) -> MeshPacket {
        let mut payload = [0u8; MESH_PAYLOAD_SIZE];
        payload[0] = 0xDA;
        MeshPacket {
            src_node_id: src,
            dst_node_id: dst,
            sequence_num: seq,
            ttl: 10,
            via_node_id: src,
            payload,
        }
    }

    fn make_beacon(src: u8, seq: u32) -> MeshPacket {
        let mut payload = [0u8; MESH_PAYLOAD_SIZE];
        payload[0] = BEACON_MAGIC;
        MeshPacket {
            src_node_id: src,
            dst_node_id: BROADCAST_NODE_ID,
            sequence_num: seq,
            ttl: 1,
            via_node_id: src,
            payload,
        }
    }

    #[test]
    fn test_01_actor_accepts_own_packet() {
        let mut actor = NodeActor::new(1);
        let pkt = make_data(0, 1, 1);
        // Step at tick=100 (past stagger, no beacon due at tick=1 already fired)
        let result = actor.step(100, &[(pkt, -60)], ForwardPolicy::AlwaysForward);
        assert_eq!(result.delivered.len(), 1, "expected 1 delivered packet");
        assert_eq!(result.forwarded, 0, "expected 0 forwarded packets");
    }

    #[test]
    fn test_02_actor_floods_in_always_forward() {
        let mut actor = NodeActor::new(5);
        let pkt = make_data(0, 1, 1);
        let result = actor.step(100, &[(pkt, -60)], ForwardPolicy::AlwaysForward);
        assert_eq!(result.forwarded, 1, "expected 1 forwarded packet");
        assert_eq!(result.delivered.len(), 0, "expected 0 delivered packets");
        assert_eq!(
            result.transmit.last().unwrap().ttl,
            9,
            "ttl should be decremented to 9"
        );
    }

    #[test]
    fn test_03_suppresses_unknown_source_in_only_if_heard_source() {
        let mut actor = NodeActor::new(5);
        let pkt = make_data(0, 1, 1);
        let result = actor.step(100, &[(pkt, -60)], ForwardPolicy::OnlyIfHeardSource);
        assert_eq!(result.forwarded, 0, "expected 0 forwarded (source unknown)");
        assert_eq!(result.suppressed, 1, "expected 1 suppressed packet");
    }

    #[test]
    fn test_04_forwards_known_source_in_only_if_heard_source() {
        let mut actor = NodeActor::new(5);

        // Step at tick=5: process beacon from node 0, which registers it as neighbor
        let beacon = make_beacon(0, 0);
        actor.step(5, &[(beacon, -60)], ForwardPolicy::OnlyIfHeardSource);

        // Step at tick=10: data packet from node 0 should now be forwarded
        let pkt = make_data(0, 1, 1);
        let result = actor.step(10, &[(pkt, -60)], ForwardPolicy::OnlyIfHeardSource);
        assert_eq!(
            result.forwarded, 1,
            "expected 1 forwarded packet after hearing source beacon"
        );
    }

    #[test]
    fn test_05_neighbor_expires_after_stale_ticks() {
        let mut actor = NodeActor::new(5);
        actor.inject_neighbor(0, 0);

        assert!(
            actor.is_neighbor(0, NEIGHBOR_STALE_TICKS - 1),
            "neighbor should still be fresh at tick NEIGHBOR_STALE_TICKS-1"
        );
        assert!(
            !actor.is_neighbor(0, NEIGHBOR_STALE_TICKS),
            "neighbor should be stale at tick NEIGHBOR_STALE_TICKS"
        );
    }

    #[test]
    fn test_06_dedup_drops_second_copy() {
        let mut actor = NodeActor::new(5);
        let pkt = make_data(0, 1, 42);

        let r1 = actor.step(10, &[(pkt, -60)], ForwardPolicy::AlwaysForward);
        assert_eq!(r1.forwarded, 1, "first copy should be forwarded");
        assert_eq!(r1.dup_dropped, 0, "no dups yet");

        let r2 = actor.step(11, &[(pkt, -60)], ForwardPolicy::AlwaysForward);
        assert_eq!(r2.dup_dropped, 1, "second copy should be dup-dropped");
        assert_eq!(r2.forwarded, 0, "duplicate should not be forwarded");
    }

    #[test]
    fn test_07_ttl_one_is_dropped_not_forwarded() {
        let mut actor = NodeActor::new(5);
        let mut pkt = make_data(0, 99, 1);
        pkt.ttl = 1;
        let result = actor.step(100, &[(pkt, -60)], ForwardPolicy::AlwaysForward);
        assert_eq!(result.ttl_dropped, 1, "ttl=1 packet should be dropped");
        assert_eq!(result.forwarded, 0, "ttl=1 packet should not be forwarded");
    }

    #[test]
    fn test_08_beacon_emitted_on_staggered_schedule() {
        // id=3 → next_beacon_tick = 3 % 10 = 3
        let mut actor = NodeActor::new(3);

        let r1 = actor.step(2, &[], ForwardPolicy::AlwaysForward);
        let beacon_count_1 = r1
            .transmit
            .iter()
            .filter(|p| p.payload[0] == BEACON_MAGIC)
            .count();
        assert_eq!(
            beacon_count_1, 0,
            "no beacon should fire at tick=2 (due at tick=3)"
        );

        let r2 = actor.step(3, &[], ForwardPolicy::AlwaysForward);
        let beacon_count_2 = r2
            .transmit
            .iter()
            .filter(|p| p.payload[0] == BEACON_MAGIC)
            .count();
        assert_eq!(beacon_count_2, 1, "beacon should fire at tick=3");

        let r3 = actor.step(4, &[], ForwardPolicy::AlwaysForward);
        let beacon_count_3 = r3
            .transmit
            .iter()
            .filter(|p| p.payload[0] == BEACON_MAGIC)
            .count();
        assert_eq!(
            beacon_count_3, 0,
            "no beacon at tick=4 (next due at tick=13)"
        );
    }

    #[test]
    fn test_09_aloha_zero_interferers_always_delivers() {
        let positions: Vec<(f32, f32)> = vec![(0.0, 0.0), (100.0, 0.0)];
        let pkt = make_data(0, 1, 1);
        let transmissions = vec![(0usize, pkt)];
        let mut rng: u64 = 12345;
        let results = aloha_deliver(&transmissions, &positions, -42.0, -95, &mut rng);
        assert_eq!(
            results.len(),
            1,
            "single sender with no interferer should always deliver"
        );
        assert_eq!(
            results[0].0, 1,
            "packet should be delivered to receiver at index 1"
        );
    }

    #[test]
    fn test_10_aloha_drop_rate_matches_aloha_formula() {
        // positions: sender A at (0,0), sender B at (50,0), receiver at (400,0)
        // Both senders can reach receiver. With 1 interferer each, drop_prob = 0.5.
        let positions: Vec<(f32, f32)> = vec![(0.0, 0.0), (50.0, 0.0), (400.0, 0.0)];
        let mut rng: u64 = 99999;
        let trials = 2000;
        let mut delivered_from_a = 0usize;

        for trial in 0..trials {
            let pkt_a = make_data(0, 99, trial as u32);
            let pkt_b = make_data(1, 99, trial as u32);
            let transmissions = vec![(0usize, pkt_a), (1usize, pkt_b)];
            let results = aloha_deliver(&transmissions, &positions, -42.0, -95, &mut rng);
            for (recv_idx, pkt, _rssi) in &results {
                if *recv_idx == 2 && pkt.src_node_id == 0 {
                    delivered_from_a += 1;
                }
            }
        }

        let rate = delivered_from_a as f64 / trials as f64;
        assert!(
            rate >= 0.35 && rate <= 0.65,
            "delivery rate for sender A should be ~50% with 1 interferer, got {:.2}%",
            rate * 100.0
        );
    }

    #[test]
    fn test_11_synchronized_beacons_cause_high_collision() {
        // 6 actors all forced to beacon at tick=10 simultaneously
        let mut actors: Vec<NodeActor> = (0u8..6)
            .map(|id| NodeActor::with_next_beacon_tick(id, 10))
            .collect();

        let positions: Vec<(f32, f32)> = vec![
            (0.0, 0.0),
            (100.0, 0.0),
            (200.0, 0.0),
            (100.0, 100.0),
            (50.0, 50.0),
            (150.0, 50.0),
        ];

        // All 6 step at tick=10, emit beacons
        let mut all_beacons: Vec<(usize, MeshPacket)> = Vec::new();
        for (i, actor) in actors.iter_mut().enumerate() {
            let result = actor.step(10, &[], ForwardPolicy::AlwaysForward);
            for pkt in result.transmit {
                if pkt.payload[0] == BEACON_MAGIC {
                    all_beacons.push((i, pkt));
                }
            }
        }
        assert_eq!(
            all_beacons.len(),
            6,
            "all 6 actors should emit beacons at tick=10"
        );

        let mut rng: u64 = 42;
        let deliveries = aloha_deliver(&all_beacons, &positions, -42.0, -95, &mut rng);

        // Maximum possible deliveries: 6 senders * 5 receivers = 30
        // With ~83% drop rate, expect far below 30 * 0.4 = 12
        let max_threshold = (6 * 5) as f64 * 0.4;
        assert!(
            (deliveries.len() as f64) < max_threshold,
            "synchronized beacons should cause high collision: got {} deliveries, expected < {:.0}",
            deliveries.len(),
            max_threshold
        );
    }

    #[test]
    fn test_12_two_relay_bridge_achieves_good_delivery() {
        // 4 nodes: id=0 at (200,200), id=1 at (800,600), relay id=2 at (500,340), relay id=3 at (500,460)
        // node0 <-> relay2: ~331 units, node0 <-> relay3: ~397 units (both reachable)
        // relay2 <-> node1: ~397 units, relay3 <-> node1: ~331 units (both reachable)
        let node_positions: Vec<(f32, f32)> = vec![
            (200.0, 200.0), // id=0: source
            (800.0, 600.0), // id=1: destination
            (500.0, 340.0), // id=2: relay (AlwaysForward)
            (500.0, 460.0), // id=3: relay (AlwaysForward)
        ];

        let policies = [
            ForwardPolicy::OnlyIfHeardSource, // node 0
            ForwardPolicy::OnlyIfHeardSource, // node 1
            ForwardPolicy::AlwaysForward,     // relay 2
            ForwardPolicy::AlwaysForward,     // relay 3
        ];

        let mut actors: Vec<NodeActor> = (0u8..4).map(NodeActor::new).collect();
        let base_rssi_1m = -42.0f32;
        let noise_floor: i8 = -95;
        let mut rng: u64 = 777;

        let mut data_injected = 0usize;
        let mut delivered_at_node1 = 0usize;

        // Run 400 ticks: inject data every 20 ticks starting at tick 20 → 19 packets total (ticks 20,40,...,380)
        let mut inboxes: Vec<Vec<(MeshPacket, i8)>> = vec![Vec::new(); 4];

        for tick in 0u64..400 {
            // Inject data packet from node0 to node1 every 20 ticks starting at tick 20
            let mut all_tx: Vec<(usize, MeshPacket)> = Vec::new();
            if tick >= 20 && tick % 20 == 0 {
                let pkt = actors[0].originate(1);
                all_tx.push((0, pkt));
                data_injected += 1;
            }

            // Step all actors with their inboxes, collect outgoing transmissions
            for (i, actor) in actors.iter_mut().enumerate() {
                let result = actor.step(tick, &inboxes[i], policies[i]);
                for pkt in result.transmit {
                    all_tx.push((i, pkt));
                }
                for pkt in result.delivered {
                    if i == 1 && pkt.src_node_id == 0 {
                        delivered_at_node1 += 1;
                    }
                }
            }

            // Propagate packets through the wireless channel
            let deliveries = aloha_deliver(
                &all_tx,
                &node_positions,
                base_rssi_1m,
                noise_floor,
                &mut rng,
            );

            // Build new inboxes for next tick
            let mut new_inboxes: Vec<Vec<(MeshPacket, i8)>> = vec![Vec::new(); 4];
            for (recv_idx, pkt, rssi) in deliveries {
                new_inboxes[recv_idx].push((pkt, rssi));
            }
            inboxes = new_inboxes;
        }

        // Process final inboxes from last tick
        for (i, actor) in actors.iter_mut().enumerate() {
            let result = actor.step(400, &inboxes[i], policies[i]);
            for pkt in result.delivered {
                if i == 1 && pkt.src_node_id == 0 {
                    delivered_at_node1 += 1;
                }
            }
        }

        assert!(data_injected > 0, "should have injected some data packets");
        let delivery_rate = delivered_at_node1 as f64 / data_injected as f64;
        assert!(
            delivery_rate > 0.60,
            "expected delivery rate > 60%, got {}/{} = {:.1}%",
            delivered_at_node1,
            data_injected,
            delivery_rate * 100.0
        );
    }

    #[test]
    fn test_13_nodes_out_of_range_get_zero_delivery() {
        let positions: Vec<(f32, f32)> = vec![(0.0, 0.0), (1000.0, 0.0)];
        let mut rng: u64 = 1234;
        let mut total_delivered = 0usize;

        for i in 0..10 {
            let pkt = make_data(0, 1, i as u32);
            let transmissions = vec![(0usize, pkt)];
            let results = aloha_deliver(&transmissions, &positions, -42.0, -95, &mut rng);
            total_delivered += results.len();
        }

        assert_eq!(
            total_delivered, 0,
            "nodes 1000 units apart should have zero delivery (rssi well below noise floor)"
        );
    }

    #[test]
    fn test_14_midpoint_at_500_units_is_below_noise_floor() {
        let rssi = rssi_at_distance(500.0, -42.0);
        assert!(
            rssi <= -95,
            "rssi at 500 units with base -42 dBm should be <= -95 (noise floor), got {}",
            rssi
        );
    }
}
