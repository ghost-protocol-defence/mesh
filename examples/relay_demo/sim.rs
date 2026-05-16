use std::collections::HashMap;
use std::collections::VecDeque;
use std::sync::Arc;

use macroquad::math::Vec2;
use macroquad::rand::gen_range;

use wfb_rs::mesh::{
    AckManager, BeaconService, MeshPacket, NeighborTable, PathRouter, Router, RoutingAction,
};

use crate::rf::{JamZone, RFModel};

const TICK_INTERVAL: u64 = 10;
const SPOOF_INTERVAL_MIN: u64 = 30;
const SPOOF_INTERVAL_MAX: u64 = 70;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventKind {
    LinkUp,
    PacketRelayed,
    PacketAccepted,
    SpoofDetected,
    RelayActive,
}

#[derive(Debug, Clone)]
pub struct Event {
    pub kind: EventKind,
    pub tick: u64,
    pub detail: String,
}

pub struct EventBus {
    events: VecDeque<Event>,
    max_events: usize,
}

impl EventBus {
    fn new(max_events: usize) -> Self {
        Self {
            events: VecDeque::with_capacity(max_events),
            max_events,
        }
    }

    fn push(&mut self, kind: EventKind, tick: u64, detail: String) {
        if self.events.len() >= self.max_events {
            self.events.pop_front();
        }
        self.events.push_back(Event { kind, tick, detail });
    }

    pub fn recent(&self) -> impl Iterator<Item = &Event> {
        self.events.iter().rev()
    }

    pub fn clear(&mut self) {
        self.events.clear();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NodeRole {
    Base,
    Drone,
}

pub struct MeshNode {
    pub node_id: u8,
    pub role: NodeRole,
    pub pos: Vec2,
    pub next_seq: u32,
    pub router: Router,
    pub path_router: PathRouter,
    pub beacon: BeaconService,
    pub ack: AckManager,
    pub outbox: Vec<MeshPacket>,
    pub inbox: Vec<(MeshPacket, i8, Vec2)>,
    pub rx_this_tick: bool,
}

impl MeshNode {
    fn new(node_id: u8, role: NodeRole, pos: Vec2) -> Self {
        let table = Arc::new(NeighborTable::new());
        let beacon = BeaconService::with_table(node_id, table.clone());
        let path_router = PathRouter::new(table);
        Self {
            node_id,
            role,
            pos,
            next_seq: 1,
            router: Router::new(),
            path_router,
            beacon,
            ack: AckManager::new(),
            outbox: Vec::new(),
            inbox: Vec::new(),
            rx_this_tick: false,
        }
    }
}

struct SpooferState {
    pos: Vec2,
    next_tick: u64,
    target_id: u8,
}

pub struct RelaySim {
    pub nodes: Vec<MeshNode>,
    pub rf: RFModel,
    pub events: EventBus,
    pub tick_count: u64,
    pub base_heartbeat_seq: u32,
    spoofer: SpooferState,
    pub relay_active: HashMap<u8, u8>,
}

impl RelaySim {
    pub fn new() -> Self {
        let mut rf = RFModel::new();
        rf.jamming_zones.push(JamZone {
            center: Vec2::new(500.0, 300.0),
            radius: 180.0,
            attenuation: 50.0,
            active: true,
        });
        rf.jamming_zones.push(JamZone {
            center: Vec2::new(400.0, 150.0),
            radius: 100.0,
            attenuation: 40.0,
            active: true,
        });

        Self {
            nodes: vec![
                MeshNode::new(0, NodeRole::Base, Vec2::new(80.0, 520.0)),
                MeshNode::new(1, NodeRole::Drone, Vec2::new(300.0, 200.0)),
                MeshNode::new(2, NodeRole::Drone, Vec2::new(600.0, 200.0)),
            ],
            rf,
            events: EventBus::new(80),
            tick_count: 0,
            base_heartbeat_seq: 1,
            spoofer: SpooferState {
                pos: Vec2::new(900.0, 50.0),
                next_tick: gen_range(SPOOF_INTERVAL_MIN, SPOOF_INTERVAL_MAX),
                target_id: 0,
            },
            relay_active: HashMap::new(),
        }
    }

    pub fn reset(&mut self) {
        let events = std::mem::replace(&mut self.events, EventBus::new(80));
        *self = Self::new();
        self.events = events;
        self.events.clear();
    }

    pub fn get_mut(&mut self, id: u8) -> Option<&mut MeshNode> {
        self.nodes.iter_mut().find(|n| n.node_id == id)
    }

    fn run_spoofer(&mut self) {
        if self.tick_count < self.spoofer.next_tick {
            return;
        }

        self.spoofer.pos = Vec2::new(gen_range(50.0, 950.0), gen_range(20.0, 580.0));
        self.spoofer.target_id = if gen_range(0, 100) < 50 { 0u8 } else { 1u8 };

        let real_pos = self
            .nodes
            .iter()
            .find(|n| n.node_id == self.spoofer.target_id)
            .map(|n| n.pos)
            .unwrap_or(Vec2::ZERO);

        for node in &mut self.nodes {
            if node.node_id == self.spoofer.target_id {
                continue;
            }
            let rssi = self.rf.calc_rssi(self.spoofer.pos, node.pos);
            if rssi > self.rf.noise_floor {
                let dist = self.spoofer.pos.distance(real_pos);
                if dist > 200.0 {
                    self.events.push(
                        EventKind::SpoofDetected,
                        self.tick_count,
                        format!(
                            "Node{} spoofed @ ({:.0},{:.0})",
                            self.spoofer.target_id, self.spoofer.pos.x, self.spoofer.pos.y,
                        ),
                    );
                }
                let spoof_pkt = MeshPacket {
                    src_node_id: self.spoofer.target_id,
                    dst_node_id: 255,
                    sequence_num: gen_range(1000, 9999),
                    ttl: 5,
                    via_node_id: self.spoofer.target_id,
                    payload: [0u8; 512],
                };
                node.inbox.push((spoof_pkt, rssi, self.spoofer.pos));
            }
        }

        self.spoofer.next_tick =
            self.tick_count + gen_range(SPOOF_INTERVAL_MIN, SPOOF_INTERVAL_MAX);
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
            for (mut pkt, rssi, _sender_pos) in inbox {
                let src = pkt.src_node_id;
                let dst = pkt.dst_node_id;

                self.nodes[i].beacon.handle_inbound(&pkt, rssi);
                self.nodes[i].path_router.learn_from_packet(src);
                self.nodes[i].rx_this_tick = true;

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
                            format!("Node{} RX from Node{}", self.nodes[i].node_id, src),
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
                            format!("Node{} relay {}->{}", self.nodes[i].node_id, src, dst,),
                        );
                        self.nodes[i].outbox.push(pkt);
                    }
                    RoutingAction::Drop => {}
                }
            }
        }
    }

    fn detect_relays(&mut self) {
        self.relay_active.clear();
        let base_pos = self.nodes[0].pos;

        for drone_idx in 1..self.nodes.len() {
            let direct_rssi = self.rf.calc_rssi(base_pos, self.nodes[drone_idx].pos);
            if direct_rssi <= self.rf.noise_floor + 5 && self.nodes[drone_idx].rx_this_tick {
                for relay_idx in 1..self.nodes.len() {
                    if relay_idx == drone_idx {
                        continue;
                    }
                    let r1 = self.rf.calc_rssi(base_pos, self.nodes[relay_idx].pos);
                    let r2 = self
                        .rf
                        .calc_rssi(self.nodes[relay_idx].pos, self.nodes[drone_idx].pos);
                    if r1 > self.rf.noise_floor && r2 > self.rf.noise_floor {
                        self.relay_active
                            .insert(self.nodes[drone_idx].node_id, self.nodes[relay_idx].node_id);
                        self.events.push(
                            EventKind::RelayActive,
                            self.tick_count,
                            format!(
                                "Node{} relays Base->Node{}",
                                self.nodes[relay_idx].node_id, self.nodes[drone_idx].node_id,
                            ),
                        );
                        break;
                    }
                }
            }
        }
    }

    pub fn tick(&mut self) {
        self.tick_count += 1;

        for node in &mut self.nodes {
            node.rx_this_tick = false;
            node.path_router.evict_stale();
        }

        if self.tick_count % TICK_INTERVAL == 0 {
            let dst = match self.tick_count % (TICK_INTERVAL * 6) {
                0..=19 => self.nodes[1].node_id,
                _ => self.nodes[2].node_id,
            };
            let mut pkt = MeshPacket {
                src_node_id: 0,
                dst_node_id: dst,
                sequence_num: self.base_heartbeat_seq,
                ttl: 5,
                via_node_id: 0,
                payload: [0u8; 512],
            };
            pkt.set_seq(self.base_heartbeat_seq);
            self.base_heartbeat_seq = self.base_heartbeat_seq.wrapping_add(1);
            self.nodes[0].outbox.push(pkt);
        }

        self.run_spoofer();

        let all_tx = self.collect_transmissions();
        self.deliver_transmissions(&all_tx);
        self.process_inbound();
        self.detect_relays();

        if self.tick_count % (TICK_INTERVAL * 3) == 0 {
            for i in 0..self.nodes.len() {
                for j in (i + 1)..self.nodes.len() {
                    let rssi = self.rf.calc_rssi(self.nodes[i].pos, self.nodes[j].pos);
                    if rssi > -85 {
                        self.events.push(
                            EventKind::LinkUp,
                            self.tick_count,
                            format!(
                                "Node{}-Node{} RSSI={}dBm",
                                self.nodes[i].node_id, self.nodes[j].node_id, rssi,
                            ),
                        );
                    }
                }
            }
        }
    }
}
