use std::time::{Duration, Instant};

use wfb_rs::mesh::{
    AckManager, BeaconService, LinkState, MeshPacket, Router, RoutingAction, RoutingService,
};

pub const BETA: usize = 0;
pub const ALPHA: usize = 1;
pub const BASE: usize = 5;
pub const NODE_COUNT: usize = 6;

pub const NODE_IDS: [u8; NODE_COUNT] = [1, 2, 3, 4, 5, 6];
pub const NODE_NAMES: [&str; NODE_COUNT] = ["Beta", "Alpha", "Hop1", "Hop2", "AltRelay", "Base"];
pub const NODE_POS: [(f32, f32); NODE_COUNT] = [
    (60.0, 300.0),
    (240.0, 180.0),
    (420.0, 200.0),
    (600.0, 280.0),
    (420.0, 440.0),
    (800.0, 300.0),
];

const BASE_RSSI: [[i8; NODE_COUNT]; NODE_COUNT] = [
    [0, -45, 0, 0, -75, 0],
    [-45, 0, -55, 0, -65, 0],
    [0, -55, 0, -55, 0, 0],
    [0, 0, -55, 0, -70, -45],
    [-75, -65, 0, -70, 0, 0],
    [0, 0, 0, -45, 0, 0],
];

const FOIL_PENALTY: i8 = 30;
const BURST_INTERVAL: Duration = Duration::from_secs(5);

pub struct SimNode {
    pub node_id: u8,
    pub foiled: bool,
    pub router: Router,
    pub beacon: BeaconService,
    pub routing: RoutingService,
    pub ack: AckManager,
    pub outbox: Vec<MeshPacket>,
    pub inbox: Vec<(MeshPacket, i8)>,
    pub next_mesh_seq: u32,
}

impl SimNode {
    fn new(node_id: u8) -> Self {
        Self {
            node_id,
            foiled: false,
            router: Router::new(),
            beacon: BeaconService::new(node_id),
            routing: RoutingService::new(node_id),
            ack: AckManager::new(),
            outbox: Vec::new(),
            inbox: Vec::new(),
            next_mesh_seq: 1,
        }
    }
}

pub fn link_rssi(from: usize, to: usize, foiled: &[bool; NODE_COUNT]) -> i8 {
    let base = BASE_RSSI[from][to];
    if base == 0 {
        return -128;
    }
    let mut penalty = 0i8;
    if foiled[from] {
        penalty += FOIL_PENALTY;
    }
    if foiled[to] {
        penalty += FOIL_PENALTY;
    }
    (base as i16 - penalty as i16).max(-120) as i8
}

pub struct AnimPacket {
    pub path: Vec<usize>,
    pub progress: f32,
}

pub struct SimContext {
    pub nodes: Vec<SimNode>,
    pub foiled: [bool; NODE_COUNT],
    pub anim_packets: Vec<AnimPacket>,
    pub path_nodes: Vec<usize>,
    last_burst: Instant,
    first_burst_sent: bool,
    pub burst_count: u64,
    tick_count: u64,
}

impl SimContext {
    pub fn new() -> Self {
        let nodes: Vec<SimNode> = NODE_IDS.iter().map(|&id| SimNode::new(id)).collect();
        Self {
            nodes,
            foiled: [false; NODE_COUNT],
            anim_packets: Vec::new(),
            path_nodes: vec![BETA],
            last_burst: Instant::now(),
            first_burst_sent: false,
            burst_count: 0,
            tick_count: 0,
        }
    }

    pub fn toggle_foil(&mut self, idx: usize) {
        if idx < NODE_COUNT {
            self.foiled[idx] = !self.foiled[idx];
            self.nodes[idx].foiled = self.foiled[idx];
        }
    }

    fn collect_transmissions(&mut self) -> Vec<(usize, MeshPacket)> {
        let mut all_tx = Vec::new();
        for i in 0..NODE_COUNT {
            let node = &mut self.nodes[i];
            if let Some(mut beacon) = node.beacon.tick() {
                node.routing.embed_ogm(&mut beacon.payload);
                beacon.set_seq(node.next_mesh_seq);
                node.next_mesh_seq = node.next_mesh_seq.wrapping_add(1);
                all_tx.push((i, beacon));
            }
            for (payload, dst, ack_seq) in node.ack.tick() {
                let mut retry = MeshPacket {
                    src_node_id: node.node_id,
                    dst_node_id: dst,
                    sequence_num: ack_seq,
                    ttl: 10,
                    via_node_id: node.node_id,
                    payload,
                };
                retry.set_seq(ack_seq);
                all_tx.push((i, retry));
            }
            all_tx.extend(node.outbox.drain(..).map(|pkt| (i, pkt)));
        }
        all_tx
    }

    fn deliver_transmissions(&mut self, all_tx: &[(usize, MeshPacket)]) {
        for &(sender_idx, ref packet) in all_tx {
            for recv_idx in 0..NODE_COUNT {
                if recv_idx == sender_idx {
                    continue;
                }
                let rssi = link_rssi(sender_idx, recv_idx, &self.foiled);
                if rssi > -120 {
                    self.nodes[recv_idx].inbox.push((*packet, rssi));
                }
            }
        }
    }

    fn process_inbound(&mut self) {
        for i in 0..NODE_COUNT {
            let inbox: Vec<(MeshPacket, i8)> = self.nodes[i].inbox.drain(..).collect();
            let mut ogm_originators: Vec<u8> = Vec::with_capacity(NODE_COUNT);
            for (mut pkt, rssi) in inbox {
                let src = pkt.src_node_id as usize;
                let dst = pkt.dst_node_id;

                self.nodes[i].beacon.handle_inbound(&pkt, rssi);

                if let Some(mut fwd) = self.nodes[i].routing.handle_ogm(&pkt, rssi) {
                    let originator = fwd.payload[1];
                    if originator != 0 && !ogm_originators.contains(&originator) {
                        ogm_originators.push(originator);
                        fwd.set_seq(self.nodes[i].next_mesh_seq);
                        self.nodes[i].next_mesh_seq = self.nodes[i].next_mesh_seq.wrapping_add(1);
                        self.nodes[i].outbox.push(fwd);
                    }
                }

                if self.nodes[i].ack.handle_ack(&pkt).is_some() {
                    continue;
                }

                match self.nodes[i]
                    .router
                    .process(&mut pkt, self.nodes[i].node_id)
                {
                    RoutingAction::Accept => {
                        if dst == self.nodes[i].node_id {
                            let ack_pkt = AckManager::build_ack(
                                src as u8,
                                pkt.get_seq(),
                                self.nodes[i].node_id,
                                self.nodes[i].next_mesh_seq,
                            );
                            self.nodes[i].next_mesh_seq =
                                self.nodes[i].next_mesh_seq.wrapping_add(1);
                            self.nodes[i].outbox.push(ack_pkt);
                        }
                    }
                    RoutingAction::Forward => {
                        self.nodes[i].outbox.push(pkt);
                    }
                    RoutingAction::Drop => {}
                }
            }
        }
    }

    fn emit_burst(&mut self) {
        self.burst_count += 1;
        let mut payload = [0u8; 512];
        let msg = format!("burst#{}", self.burst_count);
        let bytes = msg.as_bytes();
        let copy_len = bytes.len().min(511);
        payload[..copy_len].copy_from_slice(&bytes[..copy_len]);
        let pkt = MeshPacket {
            src_node_id: NODE_IDS[BETA],
            dst_node_id: NODE_IDS[BASE],
            sequence_num: self.nodes[BETA].next_mesh_seq,
            ttl: 10,
            via_node_id: NODE_IDS[BETA],
            payload,
        };
        self.nodes[BETA].next_mesh_seq = self.nodes[BETA].next_mesh_seq.wrapping_add(1);
        self.nodes[BETA].outbox.push(pkt);
    }

    fn generate_burst(&mut self) -> bool {
        let now = Instant::now();
        if now.duration_since(self.last_burst) < BURST_INTERVAL {
            return false;
        }
        self.last_burst = now;
        self.emit_burst();
        true
    }

    pub fn trace_route(&self, from: usize, to: usize) -> Vec<usize> {
        let target_nid = NODE_IDS[to];
        let mut path = vec![from];
        let mut current = from;
        for _ in 0..15 {
            if current == to {
                break;
            }
            let entry = match self.nodes[current].routing.table().read() {
                Ok(table) => match table.lookup(target_nid) {
                    Some(e) => e,
                    None => break,
                },
                Err(_) => break,
            };
            let next_nid = entry.nexthop as usize - 1;
            if next_nid >= NODE_COUNT || next_nid == current || path.contains(&next_nid) {
                break;
            }
            current = next_nid;
            path.push(current);
        }
        path
    }

    pub fn tick(&mut self) {
        self.tick_count += 1;

        let bursted = self.generate_burst();

        let all_tx = self.collect_transmissions();
        self.deliver_transmissions(&all_tx);
        self.process_inbound();

        for node in &mut self.nodes {
            let degraded: Vec<u8> = node
                .beacon
                .table()
                .snapshot()
                .iter()
                .filter(|e| matches!(e.link_state, LinkState::Degraded | LinkState::Dead))
                .map(|e| e.node_id)
                .collect();
            for nid in degraded {
                if let Ok(mut table) = node.routing.table().write() {
                    table.expire_nexthop(nid);
                }
            }
            node.routing.evict_stale();
        }

        let route = self.trace_route(BETA, BASE);
        if route.len() >= 2 {
            self.path_nodes = route.clone();
        }

        if !self.first_burst_sent && self.path_nodes.len() >= 2 {
            self.first_burst_sent = true;
            self.emit_burst();
            let path = self.path_nodes.clone();
            self.anim_packets.push(AnimPacket {
                path,
                progress: 0.0,
            });
        }

        if bursted {
            let path = self.path_nodes.clone();
            if path.len() >= 2 {
                self.anim_packets.push(AnimPacket {
                    path,
                    progress: 0.0,
                });
            }
        }

        for pkt in &mut self.anim_packets {
            pkt.progress += 0.012;
        }
        self.anim_packets.retain(|p| p.progress < 1.0);
    }
}
