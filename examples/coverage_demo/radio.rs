use macroquad::math::Vec2;
use macroquad::rand::gen_range;

use wfb_rs::mesh::MeshPacket;

use crate::rf::RFModel;

/// Simulated air medium shared by all nodes in the coverage demo.
///
/// To swap in real hardware, replace calls to `SimulatedChannel::deliver` with
/// per-node `WfbNodeRadio::send` / `WfbNodeRadio::try_recv_all`.
pub struct SimulatedChannel {
    pub rf: RFModel,
}

impl SimulatedChannel {
    pub fn new(rf: RFModel) -> Self {
        Self { rf }
    }

    /// Apply interference model and deliver queued transmissions.
    ///
    /// Uses an ALOHA collision model (no CSMA/CA, matching real WFB monitor-mode behaviour):
    ///   drop_prob = 1 − 1/(interferers + 1)
    /// → 1 interferer: 50%, 2: 67%, 5: 83%, 9: 90%
    ///
    /// In flooding mode (~9 simultaneous senders) nearly every packet is collided.
    /// In path-routed mode (2–3 senders) collision probability is manageable and
    /// relay redundancy covers the remainder.
    pub fn deliver(
        &self,
        all_tx: &[(usize, MeshPacket)],
        positions: &[Vec2],
        congestion_drops: &mut u64,
    ) -> Vec<(usize, MeshPacket, i8, Vec2)> {
        let mut deliveries: Vec<(usize, MeshPacket, i8, Vec2)> = Vec::new();

        for &(sender_idx, ref packet) in all_tx {
            let sender_pos = positions[sender_idx];

            for receiver_idx in 0..positions.len() {
                if receiver_idx == sender_idx {
                    continue;
                }
                let rssi = self.rf.calc_rssi(sender_pos, positions[receiver_idx]);
                if rssi <= self.rf.noise_floor {
                    continue;
                }

                let interferers = all_tx
                    .iter()
                    .filter(|&&(si, _)| si != sender_idx && si != receiver_idx)
                    .filter(|&&(si, _)| {
                        self.rf.calc_rssi(positions[si], positions[receiver_idx])
                            > self.rf.noise_floor
                    })
                    .count();

                let drop_prob = if interferers == 0 {
                    0.0
                } else {
                    1.0 - 1.0 / (interferers as f32 + 1.0)
                };

                if drop_prob > 0.0 && gen_range(0.0f32, 1.0) < drop_prob {
                    *congestion_drops += 1;
                    continue;
                }

                deliveries.push((receiver_idx, *packet, rssi, sender_pos));
            }
        }

        deliveries
    }
}

/// Stub for real WFB hardware transport.
///
/// Each physical drone gets one wifi adapter opened in monitor mode.
/// Uncomment and fill in WfbTx / WfbRx (from wfb_rs::tx / wfb_rs::rx) to go live.
///
/// Usage sketch:
///   let radio = WfbNodeRadio::open("wlan0");
///   radio.send(&mesh_packet);
///   let received = radio.try_recv_all();
#[allow(dead_code)]
pub struct WfbNodeRadio {
    // tx: wfb_rs::tx::WfbTx,
    // rx: wfb_rs::rx::WfbRx,
}

#[allow(dead_code)]
impl WfbNodeRadio {
    /// Open a wifi interface in monitor mode and prepare it for WFB mesh traffic.
    pub fn open(_interface: &str) -> Self {
        // let config = WfbTxConfig { mcs_index: 1, bandwidth: 20, short_gi: false, fec: None };
        // let tx = WfbTx::new(interface, MESH_STREAM_ID, config).unwrap();
        // let rx = WfbRx::new(interface, MESH_STREAM_ID).unwrap();
        // Self { tx, rx }
        todo!("open wifi adapter in monitor mode")
    }

    /// Broadcast a MeshPacket over the air.
    pub fn send(&mut self, _packet: &MeshPacket) {
        // Serialize packet bytes, then inject via raw socket:
        // let mut bytes = [0u8; MESH_FRAME_SIZE];
        // packet.write_to(&mut bytes);
        // self.tx.send(&bytes, WFB_FRAME_TYPE_DATA, block_idx, packet_idx).unwrap();
        todo!("serialize MeshPacket → WfbTx::send()")
    }

    /// Non-blocking drain of all packets received since last call.
    pub fn try_recv_all(&mut self) -> Vec<(MeshPacket, i8)> {
        // let mut result = Vec::new();
        // while let Some((bytes, rssi)) = self.rx.try_recv() {
        //     if let Ok(pkt) = MeshPacket::from_bytes(&bytes) {
        //         result.push((pkt, rssi));
        //     }
        // }
        // result
        todo!("WfbRx::try_recv() → deserialize → Vec<(MeshPacket, rssi)>")
    }
}
