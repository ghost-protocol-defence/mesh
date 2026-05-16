use std::sync::Arc;

use macroquad::math::Vec2;
use macroquad::rand::gen_range;

use wfb_rs::mesh::{
    AckManager, BeaconService, MeshPacket, NeighborTable, PathRouter, Router, RoutingAction,
    ACK_MAGIC, BEACON_MAGIC, MESH_FRAME_SIZE, MESH_PAYLOAD_SIZE,
};

use crate::coverage::{CoverageMap, ZONES};
use crate::movement::AutoMover;
use crate::rf::RFModel;

fn is_data_packet(pkt: &MeshPacket) -> bool {
    pkt.payload[0] != BEACON_MAGIC && pkt.payload[0] != ACK_MAGIC
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RoutingMode {
    Standard,
    Improved,
}

pub struct BandwidthStats {
    pub packets_originated: u64,
    pub forward_hops: u64,
    pub packets_delivered: u64,
    pub bytes_on_air: u64,
    pub congestion_drops: u64,
}

impl BandwidthStats {
    pub fn delivery_ratio(&self) -> f32 {
        if self.packets_originated == 0 {
            return 0.0;
        }
        self.packets_delivered as f32 / self.packets_originated as f32 * 100.0
    }

    pub fn overhead_ratio(&self) -> f32 {
        if self.packets_delivered == 0 {
            return 0.0;
        }
        (self.packets_originated + self.forward_hops) as f32 / self.packets_delivered as f32
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NodeRole {
    Controllable,
    Coverage,
    Relay,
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
    pub auto_mover: Option<AutoMover>,
}

impl MeshNode {
    fn new(
        node_id: u8,
        role: NodeRole,
        pos: Vec2,
        bounds: (f32, f32, f32, f32),
    ) -> Self {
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
            auto_mover: Some(AutoMover::new(bounds.0, bounds.1, bounds.2, bounds.3)),
        }
    }
}

fn move_toward(pos: &mut Vec2, target: Vec2, speed: f32, bounds: (f32, f32, f32, f32)) {
    let dir = target - *pos;
    let dist = dir.length();
    if dist > 0.5 {
        let step = (dir / dist) * speed;
        pos.x = (pos.x + step.x).clamp(bounds.0, bounds.1);
        pos.y = (pos.y + step.y).clamp(bounds.2, bounds.3);
    }
}

pub struct CoverageSim {
    pub nodes: Vec<MeshNode>,
    pub rf: RFModel,
    pub coverage_map: CoverageMap,
    pub tick_count: u64,
    pub stats: BandwidthStats,
    pub mode: RoutingMode,
}

impl CoverageSim {
    pub fn new() -> Self {
        let bounds = (20.0, 980.0, 20.0, 780.0);
        let coverage_map = CoverageMap::new(1000.0, 800.0, 25.0, 25.0, 0.0, 0.0);

        let mut sim = Self {
            nodes: Vec::with_capacity(10),
            rf: RFModel::new(),
            coverage_map,
            tick_count: 0,
            stats: BandwidthStats {
                packets_originated: 0,
                forward_hops: 0,
                packets_delivered: 0,
                bytes_on_air: 0,
                congestion_drops: 0,
            },
            mode: RoutingMode::Standard,
        };

        sim.nodes.push(MeshNode::new(
            0,
            NodeRole::Controllable,
            Vec2::new(200.0, 200.0),
            bounds,
        ));
        sim.nodes.push(MeshNode::new(
            1,
            NodeRole::Controllable,
            Vec2::new(800.0, 600.0),
            bounds,
        ));

        for (i, zone) in ZONES.iter().enumerate() {
            let zone_center_x = (zone.0 + zone.1) / 2.0 + gen_range(-40.0, 40.0);
            let zone_center_y = (zone.2 + zone.3) / 2.0 + gen_range(-40.0, 40.0);
            let role = if i == 2 || i == 5 { NodeRole::Relay } else { NodeRole::Coverage };
            // Coverage nodes stay inside their mission zone; relay nodes roam the full grid.
            let node_bounds = if role == NodeRole::Coverage {
                (zone.0.max(20.0), zone.1.min(980.0), zone.2.max(20.0), zone.3.min(780.0))
            } else {
                bounds
            };
            sim.nodes.push(MeshNode::new(
                (i + 2) as u8,
                role,
                Vec2::new(zone_center_x, zone_center_y),
                node_bounds,
            ));
        }

        sim
    }

    pub fn toggle_mode(&mut self) {
        self.mode = match self.mode {
            RoutingMode::Standard => RoutingMode::Improved,
            RoutingMode::Improved => RoutingMode::Standard,
        };
        self.stats = BandwidthStats {
            packets_originated: 0,
            forward_hops: 0,
            packets_delivered: 0,
            bytes_on_air: 0,
            congestion_drops: 0,
        };
    }

    pub fn get_node_mut(&mut self, id: u8) -> Option<&mut MeshNode> {
        self.nodes.iter_mut().find(|n| n.node_id == id)
    }

    fn update_movement(&mut self) {
        let mode = self.mode;
        let ctrl0_pos = self.nodes.iter().find(|n| n.node_id == 0).map(|n| n.pos);
        let ctrl1_pos = self.nodes.iter().find(|n| n.node_id == 1).map(|n| n.pos);

        for node in self.nodes.iter_mut() {
            match (node.role, mode) {
                (NodeRole::Relay, RoutingMode::Improved) => {
                    if let (Some(p0), Some(p1)) = (ctrl0_pos, ctrl1_pos) {
                        // Both relay nodes target the midpoint of the ctrl pair (360 units from
                        // each endpoint, well inside the 447-unit RF range), offset perpendicularly
                        // so they remain visually distinct and provide redundancy.
                        let mid = (p0 + p1) * 0.5;
                        let diff = p1 - p0;
                        let len = diff.length();
                        let target = if len > 1.0 {
                            let dir = diff / len;
                            let perp = Vec2::new(-dir.y, dir.x);
                            let offset = if node.node_id == 4 { 60.0_f32 } else { -60.0_f32 };
                            mid + perp * offset
                        } else {
                            mid
                        };
                        move_toward(&mut node.pos, target, 2.0, (20.0, 980.0, 20.0, 780.0));
                    } else if let Some(ref mut mover) = node.auto_mover {
                        mover.update(&mut node.pos);
                    }
                }
                _ => {
                    if let Some(ref mut mover) = node.auto_mover {
                        mover.update(&mut node.pos);
                    }
                }
            }
        }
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
        // Per-receiver congestion: count simultaneous senders in range of each receiver.
        // When multiple nodes transmit at once on the same channel, packets collide.
        // Collect positions upfront to avoid borrow conflicts in the loop below.
        let positions: Vec<Vec2> = self.nodes.iter().map(|n| n.pos).collect();

        for &(sender_idx, ref packet) in all_tx {
            let sender_pos = positions[sender_idx];
            for (receiver_idx, node) in self.nodes.iter_mut().enumerate() {
                if receiver_idx == sender_idx {
                    continue;
                }
                let rssi = self.rf.calc_rssi(sender_pos, node.pos);
                if rssi <= self.rf.noise_floor {
                    continue;
                }
                // Count how many OTHER senders from this tick also reach this receiver.
                let interferers = all_tx
                    .iter()
                    .filter(|&&(sidx, _)| sidx != sender_idx && sidx != receiver_idx)
                    .filter(|&&(sidx, _)| {
                        self.rf.calc_rssi(positions[sidx], node.pos) > self.rf.noise_floor
                    })
                    .count();
                // Drop probability rises linearly: 0% at ≤2 interferers, 100% at ≥6.
                let drop_prob = ((interferers as f32 - 2.0) / 4.0).clamp(0.0, 1.0);
                if drop_prob > 0.0 && gen_range(0.0f32, 1.0) < drop_prob {
                    self.stats.congestion_drops += 1;
                    continue;
                }
                node.inbox.push((*packet, rssi, sender_pos));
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

                if self.nodes[i].ack.handle_ack(&pkt).is_some() {
                    continue;
                }

                let _pre_ttl = pkt.get_ttl();
                match self.nodes[i]
                    .router
                    .process(&mut pkt, self.nodes[i].node_id)
                {
                    RoutingAction::Accept => {
                        if dst == self.nodes[i].node_id && is_data_packet(&pkt) {
                            self.stats.packets_delivered += 1;
                        }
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
                        let relay = match self.mode {
                            RoutingMode::Standard => true,
                            RoutingMode::Improved => match self.nodes[i].role {
                                NodeRole::Relay => true,
                                _ => self.nodes[i].beacon.table().is_reachable(src),
                            },
                        };
                        if relay {
                            self.nodes[i].outbox.push(pkt);
                            self.stats.forward_hops += 1;
                        }
                    }
                    RoutingAction::Drop => {}
                }
            }
        }
    }

    fn inject_data(&mut self) {
        if self.tick_count % 20 != 0 {
            return;
        }
        let src = if (self.tick_count / 20) % 2 == 0 { 0u8 } else { 1u8 };
        let dst = 1 - src;
        let idx = self.nodes.iter().position(|n| n.node_id == src);
        if let Some(i) = idx {
            let seq = self.nodes[i].next_seq;
            self.nodes[i].next_seq = seq.wrapping_add(1);
            let mut payload = [0u8; MESH_PAYLOAD_SIZE];
            payload[0] = 0xDA;
            self.nodes[i].outbox.push(MeshPacket {
                src_node_id: src,
                dst_node_id: dst,
                sequence_num: seq,
                ttl: 10,
                payload,
            });
            self.stats.packets_originated += 1;
        }
    }

    fn update_coverage_map(&mut self) {
        for node in &self.nodes {
            if node.role == NodeRole::Coverage {
                self.coverage_map.mark_radius(node.pos.x, node.pos.y, 30.0);
            }
        }
    }

    pub fn tick(&mut self) {
        self.tick_count += 1;

        self.update_movement();

        for node in &mut self.nodes {
            node.path_router.evict_stale();
        }

        self.inject_data();

        let all_tx = self.collect_transmissions();
        self.stats.bytes_on_air += all_tx.len() as u64 * MESH_FRAME_SIZE as u64;
        self.deliver_transmissions(&all_tx);
        self.process_inbound();

        self.update_coverage_map();
    }
}
