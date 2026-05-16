use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use crate::mesh::neighbor::NeighborTable;
use crate::mesh::router::RoutingAction;

const PATH_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone)]
pub struct PathEntry {
    pub hop_count: u8,
    last_seen: Instant,
}

impl PathEntry {
    fn new(hop_count: u8) -> Self {
        Self {
            hop_count,
            last_seen: Instant::now(),
        }
    }
}

pub struct PathRouter {
    neighbor_table: Arc<NeighborTable>,
    paths: RwLock<HashMap<u8, PathEntry>>,
}

impl PathRouter {
    pub fn new(neighbor_table: Arc<NeighborTable>) -> Self {
        Self {
            neighbor_table,
            paths: RwLock::new(HashMap::new()),
        }
    }

    pub fn learn(&self, dst_node_id: u8, hop_count: u8) {
        let mut map = self.paths.write().expect("path lock");
        if let Some(entry) = map.get_mut(&dst_node_id) {
            if hop_count < entry.hop_count {
                entry.hop_count = hop_count;
            }
            entry.last_seen = Instant::now();
        } else {
            map.insert(dst_node_id, PathEntry::new(hop_count));
        }
    }

    pub fn learn_from_packet(&self, src_node_id: u8) {
        if self.neighbor_table.is_reachable(src_node_id) {
            self.learn(src_node_id, 1);
        }
    }

    pub fn route(&self, dst_node_id: u8, local_node_id: u8, ttl: u8) -> RoutingAction {
        if dst_node_id == local_node_id {
            return RoutingAction::Accept;
        }

        if self.neighbor_table.is_reachable(dst_node_id) {
            return RoutingAction::Forward;
        }

        let map = self.paths.read().expect("path lock");
        let known = map.get(&dst_node_id);

        match known {
            Some(entry) if entry.hop_count <= ttl => RoutingAction::Forward,
            None => RoutingAction::Forward,
            _ => RoutingAction::Drop,
        }
    }

    pub fn evict_stale(&self) {
        let mut map = self.paths.write().expect("path lock");
        let now = Instant::now();
        map.retain(|_, e| now.duration_since(e.last_seen) < PATH_TIMEOUT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path_router_with_neighbors(neighbor_ids: &[u8]) -> PathRouter {
        let table = Arc::new(NeighborTable::new());
        for &id in neighbor_ids {
            table.upsert(id, -70, 1);
        }
        PathRouter::new(table)
    }

    #[test]
    fn route_accepts_local() {
        let pr = path_router_with_neighbors(&[]);
        assert_eq!(pr.route(5, 5, 4), RoutingAction::Accept);
    }

    #[test]
    fn route_forward_to_direct_neighbor() {
        let pr = path_router_with_neighbors(&[3]);
        assert_eq!(pr.route(3, 5, 4), RoutingAction::Forward);
    }

    #[test]
    fn route_forwards_unknown_as_flood_fallback() {
        let pr = path_router_with_neighbors(&[]);
        assert_eq!(pr.route(99, 5, 4), RoutingAction::Forward);
    }

    #[test]
    fn route_forward_via_learned_path() {
        let pr = path_router_with_neighbors(&[]);
        pr.learn(42, 2);
        assert_eq!(pr.route(42, 5, 3), RoutingAction::Forward);
    }

    #[test]
    fn route_drops_when_ttl_insufficient() {
        let pr = path_router_with_neighbors(&[]);
        pr.learn(42, 3);
        assert_eq!(pr.route(42, 5, 2), RoutingAction::Drop);
    }

    #[test]
    fn learn_from_packet_uses_direct_neighbor() {
        let table = Arc::new(NeighborTable::new());
        table.upsert(8, -65, 1);
        let pr = PathRouter::new(table);
        pr.learn_from_packet(8);
        assert_eq!(pr.route(8, 5, 1), RoutingAction::Forward);
    }
}
