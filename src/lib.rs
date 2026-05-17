pub mod cipher;
mod fec;
#[cfg(feature = "capture")]
pub mod ffi;
pub mod mesh;
mod proto;
#[cfg(feature = "capture")]
mod rx;
#[cfg(feature = "capture")]
mod tx;

pub use cipher::WfbCipher;
pub use fec::WfbFecEncoder;
pub use proto::{
    compute_max_payload, WfbChannelConfig, WfbFecConfig, WfbFrameHeader, WfbRxConfig, WfbRxMeta,
    WfbTxConfig, FEC_DATA_SHARDS, FEC_PARITY_SHARDS, FEC_TOTAL_SHARDS, WFB_FLAG_FEC,
    WFB_FLAG_FEC_BLOCK_END, WFB_FLAG_FEC_PARITY, WFB_FLAG_HEARTBEAT, WFB_FRAME_TYPE_DATA,
    WFB_FRAME_TYPE_RTS, WFB_PROTO_VERSION,
};
#[cfg(feature = "capture")]
pub use rx::WfbRx;
#[cfg(feature = "capture")]
pub use tx::WfbTx;
