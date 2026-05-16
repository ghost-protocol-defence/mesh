pub const MESH_PAYLOAD_SIZE: usize = 512;
pub const BEACON_MAGIC: u8 = 0xBE;
pub const ACK_MAGIC: u8 = 0xAC;
pub const BROADCAST_NODE_ID: u8 = 255;
#[allow(dead_code)]
const MESH_HEADER_SIZE: usize = 8;
pub const MESH_FRAME_SIZE: usize = MESH_HEADER_SIZE + MESH_PAYLOAD_SIZE;

#[derive(Clone, Copy)]
#[repr(C, packed)]
pub struct MeshPacket {
    pub src_node_id: u8,
    pub dst_node_id: u8,
    pub sequence_num: u32,
    pub ttl: u8,
    pub via_node_id: u8,
    pub payload: [u8; MESH_PAYLOAD_SIZE],
}

#[allow(dead_code)]
impl MeshPacket {
    pub fn get_src(&self) -> u8 {
        self.src_node_id
    }
    pub fn get_dst(&self) -> u8 {
        self.dst_node_id
    }
    pub fn get_ttl(&self) -> u8 {
        self.ttl
    }
    pub fn get_seq(&self) -> u32 {
        let ptr = std::ptr::addr_of!(self.sequence_num);
        unsafe { ptr.read_unaligned() }
    }
    pub fn set_seq(&mut self, val: u32) {
        let ptr = std::ptr::addr_of_mut!(self.sequence_num);
        unsafe { ptr.write_unaligned(val) }
    }
}

pub fn deserialize_mesh_packet(bytes: &[u8]) -> Option<MeshPacket> {
    if bytes.len() < MESH_FRAME_SIZE {
        return None;
    }
    let mut payload = [0u8; MESH_PAYLOAD_SIZE];
    payload.copy_from_slice(&bytes[8..]);
    Some(MeshPacket {
        src_node_id: bytes[0],
        dst_node_id: bytes[1],
        sequence_num: u32::from_le_bytes(bytes[2..6].try_into().ok()?),
        ttl: bytes[6],
        via_node_id: bytes[7],
        payload,
    })
}

#[repr(C, packed)]
pub struct DroneState {
    pub lat: f32,
    pub lon: f32,
    pub alt: f32,
    pub battery: u16,
}

pub const DRONE_STATE_SIZE: usize = 14;

impl DroneState {
    pub fn from_payload(payload: &[u8; MESH_PAYLOAD_SIZE]) -> Option<Self> {
        let bytes = payload.get(..DRONE_STATE_SIZE)?;
        Some(Self {
            lat: f32::from_le_bytes(bytes[0..4].try_into().ok()?),
            lon: f32::from_le_bytes(bytes[4..8].try_into().ok()?),
            alt: f32::from_le_bytes(bytes[8..12].try_into().ok()?),
            battery: u16::from_le_bytes(bytes[12..14].try_into().ok()?),
        })
    }

    pub fn write_to_payload(&self, payload: &mut [u8; MESH_PAYLOAD_SIZE]) {
        payload[..4].copy_from_slice(&self.lat.to_le_bytes());
        payload[4..8].copy_from_slice(&self.lon.to_le_bytes());
        payload[8..12].copy_from_slice(&self.alt.to_le_bytes());
        payload[12..14].copy_from_slice(&self.battery.to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use std::mem;

    #[test]
    fn mesh_packet_size_exact() {
        assert_eq!(mem::size_of::<super::MeshPacket>(), super::MESH_FRAME_SIZE);
    }

    #[test]
    fn drone_state_roundtrip() {
        let state = super::DroneState {
            lat: 60.1699,
            lon: 24.9384,
            alt: 100.5,
            battery: 85,
        };
        let mut payload = [0u8; super::MESH_PAYLOAD_SIZE];
        state.write_to_payload(&mut payload);
        let decoded = super::DroneState::from_payload(&payload).unwrap();
        let mut payload2 = [0u8; super::MESH_PAYLOAD_SIZE];
        decoded.write_to_payload(&mut payload2);
        assert_eq!(payload[..], payload2[..]);
    }

    #[test]
    fn drone_state_size() {
        assert_eq!(mem::size_of::<super::DroneState>(), super::DRONE_STATE_SIZE);
    }
}
