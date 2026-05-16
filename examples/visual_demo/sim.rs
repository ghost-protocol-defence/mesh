use std::sync::Arc;

use macroquad::math::Vec2;

use wfb_rs::mesh::{
    AckManager, BeaconService, MeshPacket, NeighborTable, PathRouter, Router, RoutingAction,
    BEACON_MAGIC, BROADCAST_NODE_ID, MESH_PAYLOAD_SIZE,
};

use crate::events::{EventBus, EventKind};
use crate::movement::AutoMover;
use crate::rf::{JamZone, RFModel};
use crate::spoof::SpoofDetector;

pub struct Particle {
    pub from: Vec2,
    pub to: Vec2,
    pub progress: f32,
    pub kind: ParticleKind,
}

#[derive(Clone, Copy, PartialEq)]
pub enum ParticleKind {
    Encrypted,
    AuthFail,
    Relay,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NodeRole {
    Hub,
    Drone,
    Attacker,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DemoMode {
    Auto,
    Gamepad,
    Paused,
}

pub struct MeshNode {
    pub node_id: u8,
    pub role: NodeRole,
    pub pos: Vec2,
    pub next_seq: u32,
    pub mover: Option<AutoMover>,
    pub router: Router,
    pub path_router: PathRouter,
    pub beacon: BeaconService,
    pub ack: AckManager,
    pub outbox: Vec<MeshPacket>,
    // (packet, rssi, sender_pos, is_authenticated)
    pub inbox: Vec<(MeshPacket, i8, Vec2, bool)>,
    pub last_rx_ok_tick: u64,
    pub last_auth_fail_tick: u64,
}

impl MeshNode {
    pub fn new(node_id: u8, role: NodeRole, pos: Vec2, bounds: (f32, f32, f32, f32)) -> Self {
        let table = Arc::new(NeighborTable::new());
        let beacon = BeaconService::with_table(node_id, table.clone());
        let path_router = PathRouter::new(table);
        let mover = match role {
            NodeRole::Hub => None,
            _ => Some(AutoMover::new(bounds.0, bounds.1, bounds.2, bounds.3)),
        };
        Self {
            node_id,
            role,
            pos,
            next_seq: 1,
            mover,
            router: Router::new(),
            path_router,
            beacon,
            ack: AckManager::new(),
            outbox: Vec::new(),
            inbox: Vec::new(),
            last_rx_ok_tick: 0,
            last_auth_fail_tick: 0,
        }
    }

    pub fn label(&self) -> String {
        match self.role {
            NodeRole::Hub => format!("Hub({})", self.node_id),
            NodeRole::Drone => format!("D{}", self.node_id),
            NodeRole::Attacker => "ATK".to_string(),
        }
    }
}

pub struct SimContext {
    pub nodes: Vec<MeshNode>,
    pub rf: RFModel,
    pub spoof: SpoofDetector,
    pub events: EventBus,
    pub mode: DemoMode,
    pub tick_count: u64,
    pub attacker_active: bool,
    pub particles: Vec<Particle>,
    pub packets_encrypted: u64,
    pub auth_failures: u64,
    pub spoof_blocks: u64,
    pub data_packets_relayed: u64,
}

impl SimContext {
    pub fn new() -> Self {
        let events = EventBus::new(100);
        let mut ctx = Self {
            nodes: Vec::new(),
            rf: RFModel::new(),
            spoof: SpoofDetector::new(),
            events,
            mode: DemoMode::Auto,
            tick_count: 0,
            attacker_active: true,
            particles: Vec::new(),
            packets_encrypted: 0,
            auth_failures: 0,
            spoof_blocks: 0,
            data_packets_relayed: 0,
        };

        ctx.nodes.push(MeshNode::new(
            0,
            NodeRole::Hub,
            Vec2::new(500.0, 300.0),
            (0.0, 0.0, 0.0, 0.0),
        ));
        ctx.nodes.push(MeshNode::new(
            1,
            NodeRole::Drone,
            Vec2::new(200.0, 150.0),
            (50.0, 950.0, 30.0, 570.0),
        ));
        ctx.nodes.push(MeshNode::new(
            2,
            NodeRole::Drone,
            Vec2::new(800.0, 450.0),
            (50.0, 950.0, 30.0, 570.0),
        ));
        ctx.nodes.push(MeshNode::new(
            3,
            NodeRole::Attacker,
            Vec2::new(100.0, 500.0),
            (30.0, 970.0, 30.0, 570.0),
        ));

        ctx.rf
            .jamming_zones
            .push(JamZone::new(Vec2::new(500.0, 300.0), 100.0, 40.0));
        ctx.rf
            .jamming_zones
            .push(JamZone::new(Vec2::new(200.0, 180.0), 90.0, 35.0));
        ctx.rf
            .jamming_zones
            .push(JamZone::new(Vec2::new(780.0, 420.0), 110.0, 45.0));

        ctx
    }

    pub fn reset(&mut self) {
        let mut fresh = Self::new();
        std::mem::swap(&mut fresh.events, &mut self.events);
        self.events.clear();
        std::mem::swap(self, &mut fresh);
    }

    pub fn get_node_mut(&mut self, id: u8) -> Option<&mut MeshNode> {
        self.nodes.iter_mut().find(|n| n.node_id == id)
    }

    pub fn get_node(&self, id: u8) -> Option<&MeshNode> {
        self.nodes.iter().find(|n| n.node_id == id)
    }

    fn collect_transmissions(&mut self) -> Vec<(usize, MeshPacket)> {
        let mut all_tx: Vec<(usize, MeshPacket)> = Vec::new();
        for (i, node) in self.nodes.iter_mut().enumerate() {
            if let Some(mut beacon) = node.beacon.tick() {
                beacon.set_seq(node.next_seq);
                node.next_seq = node.next_seq.wrapping_add(1);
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
            let sender_pos = self.nodes[sender_idx].pos;
            let is_authenticated = self.nodes[sender_idx].role != NodeRole::Attacker;
            for (receiver_idx, node) in self.nodes.iter_mut().enumerate() {
                if receiver_idx == sender_idx {
                    continue;
                }
                let rssi = self.rf.calc_rssi(sender_pos, node.pos);
                if rssi > self.rf.noise_floor {
                    node.inbox.push((*packet, rssi, sender_pos, is_authenticated));
                }
            }
        }
    }

    fn process_inbound(&mut self) {
        let nodes_len = self.nodes.len();
        for i in 0..nodes_len {
            let inbox: Vec<(MeshPacket, i8, Vec2, bool)> =
                self.nodes[i].inbox.drain(..).collect();
            for (mut pkt, rssi, sender_pos, is_authenticated) in inbox {
                let src = pkt.src_node_id;
                let dst = pkt.dst_node_id;

                if !is_authenticated {
                    // AEAD tag verification fails for attacker packets (wrong mesh key)
                    self.auth_failures += 1;
                    self.nodes[i].last_auth_fail_tick = self.tick_count;
                    self.events.push(
                        EventKind::AuthFail,
                        self.tick_count,
                        format!(
                            "Node{} blocked forged ID{} [AEAD]",
                            self.nodes[i].node_id, src,
                        ),
                    );
                    let detected = self
                        .spoof
                        .record(src, sender_pos, self.tick_count, &mut self.events);
                    if detected {
                        self.spoof_blocks += 1;
                    }
                    self.particles.push(Particle {
                        from: sender_pos,
                        to: self.nodes[i].pos,
                        progress: 0.0,
                        kind: ParticleKind::AuthFail,
                    });
                    continue;
                }

                // Authenticated packet passes AEAD verification
                self.packets_encrypted += 1;
                self.nodes[i].last_rx_ok_tick = self.tick_count;

                self.nodes[i].beacon.handle_inbound(&pkt, rssi);
                self.nodes[i].path_router.learn_from_packet(src);

                if self.nodes[i].ack.handle_ack(&pkt).is_some() {
                    continue;
                }

                match self.nodes[i]
                    .router
                    .process(&mut pkt, self.nodes[i].node_id)
                {
                    RoutingAction::Accept => {
                        self.events.push(
                            EventKind::PacketAccepted,
                            self.tick_count,
                            format!(
                                "Node{} from Node{}: {} B",
                                self.nodes[i].node_id,
                                src,
                                pkt.payload.len()
                            ),
                        );
                        self.particles.push(Particle {
                            from: sender_pos,
                            to: self.nodes[i].pos,
                            progress: 0.0,
                            kind: ParticleKind::Encrypted,
                        });
                        if dst == self.nodes[i].node_id {
                            let ack_pkt = AckManager::build_ack(
                                src,
                                pkt.get_seq(),
                                self.nodes[i].node_id,
                                self.nodes[i].next_seq,
                            );
                            self.nodes[i].next_seq =
                                self.nodes[i].next_seq.wrapping_add(1);
                            self.nodes[i].outbox.push(ack_pkt);
                        }
                    }
                    RoutingAction::Forward => {
                        self.data_packets_relayed += 1;
                        self.events.push(
                            EventKind::PacketRelayed,
                            self.tick_count,
                            format!(
                                "Node{} relay {}→{} seq={}",
                                self.nodes[i].node_id,
                                src,
                                dst,
                                pkt.get_seq()
                            ),
                        );
                        self.particles.push(Particle {
                            from: sender_pos,
                            to: self.nodes[i].pos,
                            progress: 0.0,
                            kind: ParticleKind::Relay,
                        });
                        self.nodes[i].outbox.push(pkt);
                    }
                    RoutingAction::Drop => {}
                }
            }
        }
    }

    fn run_attacker(&mut self) {
        if !self.attacker_active {
            return;
        }
        let attacker_idx =
            match self.nodes.iter().position(|n| n.role == NodeRole::Attacker) {
                Some(i) => i,
                None => return,
            };

        if self.tick_count % 25 != 0 {
            return;
        }

        // Forge a beacon claiming to be drone 1 or 2 — will fail AEAD at all receivers
        let target_id = if self.tick_count % 50 == 0 { 1u8 } else { 2u8 };
        let seq = self.nodes[attacker_idx].next_seq;
        self.nodes[attacker_idx].next_seq =
            self.nodes[attacker_idx].next_seq.wrapping_add(1);

        let mut payload = [0u8; MESH_PAYLOAD_SIZE];
        payload[0] = BEACON_MAGIC;

        let forged = MeshPacket {
            src_node_id: target_id,
            dst_node_id: BROADCAST_NODE_ID,
            sequence_num: seq,
            ttl: 5,
            via_node_id: target_id,
            payload,
        };
        self.nodes[attacker_idx].outbox.push(forged);
    }

    fn generate_data_packets(&mut self) {
        // Drones send telemetry to hub periodically to demonstrate multi-hop routing
        if self.tick_count % 40 != 20 {
            return;
        }
        let drone_ids: Vec<u8> = self
            .nodes
            .iter()
            .filter(|n| n.role == NodeRole::Drone)
            .map(|n| n.node_id)
            .collect();
        for drone_id in drone_ids {
            if let Some(idx) = self.nodes.iter().position(|n| n.node_id == drone_id) {
                let seq = self.nodes[idx].next_seq;
                self.nodes[idx].next_seq = self.nodes[idx].next_seq.wrapping_add(1);
                let mut payload = [0u8; MESH_PAYLOAD_SIZE];
                payload[0] = 0xDA; // telemetry magic
                let pkt = MeshPacket {
                    src_node_id: drone_id,
                    dst_node_id: 0,
                    sequence_num: seq,
                    ttl: 5,
                    via_node_id: drone_id,
                    payload,
                };
                self.nodes[idx].outbox.push(pkt);
            }
        }
    }

    pub fn tick(&mut self) {
        if self.mode == DemoMode::Paused {
            return;
        }
        self.tick_count += 1;

        if self.mode == DemoMode::Auto {
            for node in &mut self.nodes {
                if let Some(ref mut mover) = node.mover {
                    mover.update(&mut node.pos);
                }
            }
        }

        self.generate_data_packets();
        let all_tx = self.collect_transmissions();
        self.deliver_transmissions(&all_tx);
        self.process_inbound();

        if self.attacker_active {
            self.run_attacker();
        }

        if self.tick_count % 10 == 0 {
            for i in 0..self.nodes.len() {
                for j in (i + 1)..self.nodes.len() {
                    if self.nodes[i].role == NodeRole::Attacker
                        || self.nodes[j].role == NodeRole::Attacker
                    {
                        continue;
                    }
                    let rssi = self.rf.calc_rssi(self.nodes[i].pos, self.nodes[j].pos);
                    if rssi > -85 {
                        self.events.push(
                            EventKind::LinkUp,
                            self.tick_count,
                            format!(
                                "Node{}↔Node{} RSSI={}dBm",
                                self.nodes[i].node_id, self.nodes[j].node_id, rssi
                            ),
                        );
                    }
                }
            }
        }
    }

    pub fn link_rssi(&self, a_id: u8, b_id: u8) -> Option<i8> {
        let a = self.get_node(a_id)?;
        let b = self.get_node(b_id)?;
        Some(self.rf.calc_rssi(a.pos, b.pos))
    }
}
