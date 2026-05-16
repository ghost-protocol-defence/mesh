use std::sync::Arc;

use macroquad::math::Vec2;

use wfb_rs::mesh::{
    AckManager, BeaconService, MeshPacket, NeighborTable, PathRouter, Router, RoutingAction,
};

use crate::events::{EventBus, EventKind};
use crate::movement::AutoMover;
use crate::rf::{JamZone, RFModel};
use crate::spoof::SpoofDetector;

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
    pub inbox: Vec<(MeshPacket, i8, Vec2)>,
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
            for (receiver_idx, node) in self.nodes.iter_mut().enumerate() {
                if receiver_idx == sender_idx {
                    continue;
                }
                let rssi = self.rf.calc_rssi(sender_pos, node.pos);
                if rssi > self.rf.noise_floor {
                    node.inbox.push((*packet, rssi, sender_pos));
                }
            }
        }
    }

    fn process_inbound(&mut self) {
        let nodes_len = self.nodes.len();
        for i in 0..nodes_len {
            let inbox: Vec<(MeshPacket, i8, Vec2)> = self.nodes[i].inbox.drain(..).collect();
            for (mut pkt, rssi, sender_pos) in inbox {
                let src = pkt.src_node_id;
                let dst = pkt.dst_node_id;

                self.nodes[i].beacon.handle_inbound(&pkt, rssi);
                self.nodes[i].path_router.learn_from_packet(src);
                self.spoof
                    .record(src, sender_pos, self.tick_count, &mut self.events);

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
                                "Node{} from Node{}: {} bytes",
                                self.nodes[i].node_id,
                                src,
                                pkt.payload.len()
                            ),
                        );
                        if dst == self.nodes[i].node_id {
                            let ack_pkt = AckManager::build_ack(
                                src,
                                pkt.get_seq(),
                                self.nodes[i].node_id,
                                self.nodes[i].next_seq,
                            );
                            self.nodes[i].next_seq = self.nodes[i].next_seq.wrapping_add(1);
                            self.nodes[i].outbox.push(ack_pkt);
                        }
                    }
                    RoutingAction::Forward => {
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
                        self.nodes[i].outbox.push(pkt);
                    }
                    RoutingAction::Drop => {}
                }
            }
        }
    }

    fn run_attacker(&mut self) {
        let attacker_idx = match self.nodes.iter().position(|n| n.role == NodeRole::Attacker) {
            Some(i) => i,
            None => return,
        };

        if self.tick_count % 25 != 0 {
            return;
        }

        let target_id = if self.tick_count % 50 == 0 { 1u8 } else { 2u8 };
        let attacker_pos = self.nodes[attacker_idx].pos;
        self.nodes[attacker_idx].next_seq = self.nodes[attacker_idx].next_seq.wrapping_add(1);

        for j in 0..self.nodes.len() {
            if j == attacker_idx {
                continue;
            }
            let rssi = self.rf.calc_rssi(attacker_pos, self.nodes[j].pos);
            if rssi > self.rf.noise_floor {
                let detected =
                    self.spoof
                        .record(target_id, attacker_pos, self.tick_count, &mut self.events);
                if detected {
                    let detail = format!(
                        "Node{} spoofed by attacker @ ({:.0},{:.0})",
                        target_id, attacker_pos.x, attacker_pos.y,
                    );
                    self.events
                        .push(EventKind::SpoofDetected, self.tick_count, detail);
                }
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
