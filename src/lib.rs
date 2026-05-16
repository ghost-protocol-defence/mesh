mod channel;
pub mod cipher;
mod fec;
pub mod ffi;
pub mod mesh;
mod proto;
mod rx;
mod tx;

pub use channel::ChannelManager;
pub use cipher::WfbCipher;
pub use fec::WfbFecEncoder;
pub use proto::{
    compute_max_payload, WfbChannelConfig, WfbFecConfig, WfbFrameHeader, WfbRxConfig, WfbRxMeta,
    WfbTxConfig, FEC_DATA_SHARDS, FEC_PARITY_SHARDS, FEC_TOTAL_SHARDS, WFB_FLAG_FEC,
    WFB_FLAG_FEC_BLOCK_END, WFB_FLAG_FEC_PARITY, WFB_FLAG_HEARTBEAT, WFB_FRAME_TYPE_DATA,
    WFB_FRAME_TYPE_RTS, WFB_PROTO_VERSION,
};
pub use rx::WfbRx;
pub use tx::WfbTx;
