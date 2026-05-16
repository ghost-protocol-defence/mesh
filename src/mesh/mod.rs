mod ack;
pub mod engine;
mod neighbor;
mod path;
mod protocol;
mod router;
mod routing;

pub use ack::AckManager;
pub use neighbor::{BeaconService, LinkState, NeighborEntry, NeighborTable};
pub use path::PathRouter;
pub use protocol::{
    deserialize_mesh_packet, DroneState, MeshPacket, ACK_MAGIC, BEACON_MAGIC, BROADCAST_NODE_ID,
    MESH_FRAME_SIZE, MESH_PAYLOAD_SIZE,
};
pub use router::{DedupCache, Router, RoutingAction};
pub use routing::{RouteEntry, RoutingService, RoutingTable};
pub use engine::{
    NodeActor, ForwardPolicy, StepOutput,
    BEACON_INTERVAL_TICKS, NEIGHBOR_STALE_TICKS,
    aloha_deliver, node_distance, rssi_at_distance,
};
