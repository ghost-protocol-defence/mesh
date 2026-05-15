pub const MESH_PAYLOAD_SIZE: usize = 512;
#[allow(dead_code)]
const MESH_HEADER_SIZE: usize = 7;
#[allow(dead_code)]
pub const MESH_FRAME_SIZE: usize = MESH_HEADER_SIZE + MESH_PAYLOAD_SIZE;

#[repr(C, packed)]
pub struct MeshPacket {
    pub src_node_id: u8,
    pub dst_node_id: u8,
    pub sequence_num: u32,
    pub ttl: u8,
    pub payload: [u8; MESH_PAYLOAD_SIZE],
}

#[cfg(test)]
mod tests {
    use std::mem;

    #[test]
    fn mesh_packet_size_exact() {
        assert_eq!(mem::size_of::<super::MeshPacket>(), super::MESH_FRAME_SIZE);
    }
}
