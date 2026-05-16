use std::collections::HashMap;
use std::sync::RwLock;
use std::time::{Duration, Instant};

use crate::mesh::protocol::{MeshPacket, ACK_MAGIC, MESH_PAYLOAD_SIZE};

const ACK_TIMEOUT: Duration = Duration::from_millis(500);
const MAX_RETRIES: u32 = 3;

struct PendingEntry {
    sent_at: Instant,
    retries: u32,
    payload: [u8; MESH_PAYLOAD_SIZE],
}

pub struct AckManager {
    pending: RwLock<HashMap<(u8, u32), PendingEntry>>,
}

impl AckManager {
    pub fn new() -> Self {
        Self {
            pending: RwLock::new(HashMap::new()),
        }
    }

    pub fn register(&self, dst: u8, seq: u32, payload: &[u8; MESH_PAYLOAD_SIZE]) {
        let mut map = self.pending.write().expect("ack lock");
        map.insert(
            (dst, seq),
            PendingEntry {
                sent_at: Instant::now(),
                retries: 0,
                payload: *payload,
            },
        );
    }

    pub fn handle_ack(&self, packet: &MeshPacket) -> Option<(u8, u32)> {
        if packet.payload[0] != ACK_MAGIC {
            return None;
        }
        let src = packet.src_node_id;
        let ack_seq = u32::from_le_bytes([
            packet.payload[2],
            packet.payload[3],
            packet.payload[4],
            packet.payload[5],
        ]);
        let mut map = self.pending.write().expect("ack lock");
        let removed = map.remove(&(src, ack_seq));
        removed.map(|_| (src, ack_seq))
    }

    pub fn build_ack(
        original_dst: u8,
        original_seq: u32,
        ack_sender: u8,
        tx_seq: u32,
    ) -> MeshPacket {
        let mut payload = [0u8; MESH_PAYLOAD_SIZE];
        payload[0] = ACK_MAGIC;
        payload[1] = original_dst;
        payload[2..6].copy_from_slice(&original_seq.to_le_bytes());
        MeshPacket {
            src_node_id: ack_sender,
            dst_node_id: original_dst,
            sequence_num: tx_seq,
            ttl: 1,
            via_node_id: ack_sender,
            payload,
        }
    }

    pub fn tick(&self) -> Vec<([u8; MESH_PAYLOAD_SIZE], u8, u32)> {
        let mut map = self.pending.write().expect("ack lock");
        let now = Instant::now();
        let mut retries = Vec::new();
        map.retain(|&(dst, seq), entry| {
            if entry.retries >= MAX_RETRIES {
                return false;
            }
            if now.duration_since(entry.sent_at) < ACK_TIMEOUT {
                return true;
            }
            retries.push((entry.payload, dst, seq));
            entry.sent_at = now;
            entry.retries += 1;
            true
        });
        retries
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_payload() -> [u8; MESH_PAYLOAD_SIZE] {
        let mut p = [0u8; MESH_PAYLOAD_SIZE];
        p[0] = 0xAA;
        p
    }

    #[test]
    fn register_and_ack_clears_pending() {
        let ack = AckManager::new();
        let payload = test_payload();
        ack.register(3, 42, &payload);
        let ack_pkt = AckManager::build_ack(3, 42, 3, 1);
        let result = ack.handle_ack(&ack_pkt);
        assert_eq!(result, Some((3, 42)));
    }

    #[test]
    fn build_ack_has_magic() {
        let pkt = AckManager::build_ack(5, 100, 2, 1);
        assert_eq!(pkt.payload[0], ACK_MAGIC);
        assert_eq!(pkt.payload[1], 5);
        let seq_bytes = &pkt.payload[2..6];
        assert_eq!(
            u32::from_le_bytes([seq_bytes[0], seq_bytes[1], seq_bytes[2], seq_bytes[3]]),
            100
        );
    }

    #[test]
    fn non_ack_packet_returns_none() {
        let ack = AckManager::new();
        let mut payload = [0u8; MESH_PAYLOAD_SIZE];
        payload[0] = 0xFF;
        let pkt = MeshPacket {
            src_node_id: 3,
            dst_node_id: 7,
            sequence_num: 1,
            ttl: 1,
            via_node_id: 3,
            payload,
        };
        assert!(ack.handle_ack(&pkt).is_none());
    }
}
