use std::sync::Arc;

use macroquad::math::Vec2;
use macroquad::rand::gen_range;

use wfb_rs::mesh::{
    AckManager, BeaconService, MeshPacket, NeighborTable, PathRouter, Router, RoutingAction,
};

use crate::coverage::{CoverageMap, ZONES};
use crate::movement::{AutoMover, CoverageMover};
use crate::rf::RFModel;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NodeRole {
    Controllable,
    Coverage,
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
    pub coverage_mover: Option<CoverageMover>,
    pub auto_mover: Option<AutoMover>,
}

impl MeshNode {
    fn new(
        node_id: u8,
        role: NodeRole,
        pos: Vec2,
        zone: Option<(f32, f32, f32, f32)>,
        bounds: (f32, f32, f32, f32),
    ) -> Self {
        let table = Arc::new(NeighborTable::new());
        let beacon = BeaconService::with_table(node_id, table.clone());
        let path_router = PathRouter::new(table);
        let (coverage_mover, auto_mover) = match role {
            NodeRole::Coverage => {
                let (x_min, x_max, y_min, y_max) = zone.unwrap_or(bounds);
                (Some(CoverageMover::new(x_min, x_max, y_min, y_max)), None)
            }
            NodeRole::Controllable => (
                None,
                Some(AutoMover::new(bounds.0, bounds.1, bounds.2, bounds.3)),
            ),
        };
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
            coverage_mover,
            auto_mover,
        }
    }
}

pub struct CoverageSim {
    pub nodes: Vec<MeshNode>,
    pub rf: RFModel,
    pub coverage_map: CoverageMap,
    pub tick_count: u64,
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
        };

        sim.nodes.push(MeshNode::new(
            0,
            NodeRole::Controllable,
            Vec2::new(200.0, 200.0),
            None,
            bounds,
        ));
        sim.nodes.push(MeshNode::new(
            1,
            NodeRole::Controllable,
            Vec2::new(800.0, 600.0),
            None,
            bounds,
        ));

        for (i, zone) in ZONES.iter().enumerate() {
            let zone_center_x = (zone.0 + zone.1) / 2.0 + gen_range(-40.0, 40.0);
            let zone_center_y = (zone.2 + zone.3) / 2.0 + gen_range(-40.0, 40.0);
            sim.nodes.push(MeshNode::new(
                (i + 2) as u8,
                NodeRole::Coverage,
                Vec2::new(zone_center_x, zone_center_y),
                Some(*zone),
                bounds,
            ));
        }

        sim
    }

    pub fn get_node_mut(&mut self, id: u8) -> Option<&mut MeshNode> {
        self.nodes.iter_mut().find(|n| n.node_id == id)
    }

    fn update_movement(&mut self) {
        for node in &mut self.nodes {
            match node.role {
                NodeRole::Coverage => {
                    if let Some(ref mut mover) = node.coverage_mover {
                        mover.update(&mut node.pos);
                    }
                }
                NodeRole::Controllable => {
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
                        let remaining_ttl = pkt.get_ttl();
                        match self.nodes[i].path_router.route(
                            dst,
                            self.nodes[i].node_id,
                            remaining_ttl,
                        ) {
                            RoutingAction::Forward => {
                                self.nodes[i].outbox.push(pkt);
                            }
                            _ => {}
                        }
                    }
                    RoutingAction::Drop => {}
                }
            }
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

        let all_tx = self.collect_transmissions();
        self.deliver_transmissions(&all_tx);
        self.process_inbound();

        self.update_coverage_map();
    }
}
