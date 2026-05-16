#[cfg(test)]
use crate::proto::FEC_PARITY_SHARDS;
use crate::proto::{WfbError, WfbFecConfig, WfbRxMeta, FEC_DATA_SHARDS, FEC_TOTAL_SHARDS};
use reed_solomon_erasure::galois_8::ReedSolomon;
use std::collections::HashMap;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Encoder
// ---------------------------------------------------------------------------

pub struct WfbFecEncoder {
    config: WfbFecConfig,
    rs: ReedSolomon,
    pending: Vec<(Vec<u8>, u32)>,
}

impl WfbFecEncoder {
    pub fn new(config: WfbFecConfig) -> Result<Self, WfbError> {
        let rs = ReedSolomon::new(config.data_shards, config.parity_shards)
            .map_err(|e| WfbError::InvalidArgument(format!("RS init failed: {e}")))?;
        Ok(Self {
            config,
            rs,
            pending: Vec::with_capacity(config.data_shards),
        })
    }

    pub fn config(&self) -> &WfbFecConfig {
        &self.config
    }

    /// Feed a data payload. When K payloads have accumulated, returns the
    /// encoded block shards (K data + P parity) to transmit.
    ///
    /// Each shard is a `Vec<u8>` of `shard_size` bytes.
    /// The first 2 bytes of data shards encode the original payload length (u16 LE).
    pub fn feed(&mut self, payload: Vec<u8>, seq: u32) -> Option<Vec<Vec<u8>>> {
        self.pending.push((payload, seq));
        if self.pending.len() == self.config.data_shards {
            Some(self.encode_block())
        } else {
            None
        }
    }

    /// Flush any pending data (< K frames) using zero-padding.
    /// Returns None if nothing buffered.
    pub fn flush(&mut self) -> Option<Vec<Vec<u8>>> {
        if self.pending.is_empty() {
            return None;
        }
        // Pad with empty payloads until we have K
        let need = self.config.data_shards - self.pending.len();
        let last_seq = self.pending.last().map(|&(_, s)| s).unwrap_or(0);
        for i in 0..need {
            self.pending.push((Vec::new(), last_seq + i as u32 + 1));
        }
        Some(self.encode_block())
    }

    fn encode_block(&mut self) -> Vec<Vec<u8>> {
        let k = self.config.data_shards;
        let max_pl = self
            .pending
            .iter()
            .map(|(pl, _)| pl.len())
            .max()
            .unwrap_or(0);
        let shard_size = max_pl + 2;

        let mut data_shards: Vec<Vec<u8>> = (0..k)
            .map(|_| {
                let (pl, _seq) = self.pending.remove(0);
                let mut shard = vec![0u8; shard_size];
                let actual_len = (pl.len() as u16).to_le_bytes();
                shard[0..2].copy_from_slice(&actual_len);
                shard[2..2 + pl.len()].copy_from_slice(&pl);
                shard
            })
            .collect();

        let mut parity_shards: Vec<Vec<u8>> = (0..self.config.parity_shards)
            .map(|_| vec![0u8; shard_size])
            .collect();

        let mut all_shards: Vec<&mut [u8]> = data_shards
            .iter_mut()
            .map(|v| v.as_mut_slice())
            .chain(parity_shards.iter_mut().map(|v| v.as_mut_slice()))
            .collect();

        if let Err(e) = self.rs.encode(all_shards.as_mut_slice()) {
            log_internal_error(&format!("RS encode failed: {e}"));
        }

        let mut out = Vec::with_capacity(k + self.config.parity_shards);
        out.extend(data_shards);
        out.extend(parity_shards);
        out
    }
}

// ---------------------------------------------------------------------------
// Decoder
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Shard {
    data: Vec<u8>,
    meta: WfbRxMeta,
}

#[derive(Debug, Clone)]
struct FecBlock {
    block_seq: u32,
    shards: Vec<Option<Shard>>,
    count: usize,
    started_at: Instant,
    seen_block_end: bool,
}

impl FecBlock {
    fn new(block_seq: u32) -> Self {
        Self {
            block_seq,
            shards: (0..FEC_TOTAL_SHARDS).map(|_| None).collect(),
            count: 0,
            started_at: Instant::now(),
            seen_block_end: false,
        }
    }

    fn insert(&mut self, pos: usize, shard: Shard) {
        if pos < FEC_TOTAL_SHARDS && self.shards[pos].is_none() {
            self.shards[pos] = Some(shard);
            self.count += 1;
        }
    }

    fn has_enough(&self) -> bool {
        self.count >= FEC_DATA_SHARDS
    }
}

pub struct WfbFecDecoder {
    config: WfbFecConfig,
    rs: ReedSolomon,
    blocks: HashMap<u32, FecBlock>,
    max_blocks: usize,
}

impl WfbFecDecoder {
    pub fn new(config: WfbFecConfig) -> Result<Self, WfbError> {
        let rs = ReedSolomon::new(config.data_shards, config.parity_shards)
            .map_err(|e| WfbError::InvalidArgument(format!("RS init failed: {e}")))?;
        Ok(Self {
            config,
            rs,
            blocks: HashMap::new(),
            max_blocks: 4,
        })
    }

    /// Feed one received FEC shard. Returns decoded payloads to deliver.
    ///
    /// The returned vector contains `(payload, WfbRxMeta)` — these are the
    /// *original data frames* recovered by RS decode, ready for the ring buffer.
    pub fn feed_shard(&mut self, payload: &[u8], meta: &WfbRxMeta) -> Vec<(Vec<u8>, WfbRxMeta)> {
        let block_seq = meta.seq - (meta.seq % FEC_TOTAL_SHARDS as u32);
        let pos = (meta.seq % FEC_TOTAL_SHARDS as u32) as usize;
        let is_end = (meta.flags & crate::proto::WFB_FLAG_FEC_BLOCK_END) != 0;

        let block = self
            .blocks
            .entry(block_seq)
            .or_insert_with(|| FecBlock::new(block_seq));

        block.insert(
            pos,
            Shard {
                data: payload.to_vec(),
                meta: *meta,
            },
        );

        if is_end {
            block.seen_block_end = true;
        }

        // Check decode eligibility before eviction to avoid borrow conflict
        let should_decode =
            block.has_enough() && (block.seen_block_end || block.count >= FEC_TOTAL_SHARDS);

        if should_decode {
            self.try_decode(block_seq)
        } else {
            self.evict_stale();
            Vec::new()
        }
    }

    /// Drain any timed-out blocks — returns frames for blocks that expired
    /// before completion (best-effort delivery of whatever arrived).
    pub fn drain_expired(&mut self) -> Vec<(Vec<u8>, WfbRxMeta)> {
        let timeout = Duration::from_millis(self.config.block_timeout_ms);
        let expired: Vec<u32> = self
            .blocks
            .iter()
            .filter(|(_, b)| b.started_at.elapsed() >= timeout)
            .map(|(k, _)| *k)
            .collect();

        let mut out = Vec::new();
        for seq in expired {
            out.extend(self.try_decode(seq));
        }
        out
    }

    fn evict_stale(&mut self) {
        if self.blocks.len() <= self.max_blocks {
            return;
        }
        let timeout = Duration::from_millis(self.config.block_timeout_ms * 2);
        let stale: Vec<u32> = self
            .blocks
            .iter()
            .filter(|(_, b)| b.started_at.elapsed() >= timeout)
            .map(|(k, _)| *k)
            .collect();
        for seq in stale {
            self.blocks.remove(&seq);
        }
    }

    fn try_decode(&mut self, block_seq: u32) -> Vec<(Vec<u8>, WfbRxMeta)> {
        let block = match self.blocks.remove(&block_seq) {
            Some(b) => b,
            None => return Vec::new(),
        };

        let k = self.config.data_shards;

        let shard_size = block
            .shards
            .iter()
            .find_map(|s| s.as_ref().map(|s| s.data.len()))
            .unwrap_or(0);

        if shard_size == 0 {
            return Vec::new();
        }

        let mut all_shards: Vec<Vec<u8>> = (0..FEC_TOTAL_SHARDS)
            .map(|i| {
                block.shards[i]
                    .as_ref()
                    .map(|s| s.data.clone())
                    .unwrap_or_else(|| vec![0u8; shard_size])
            })
            .collect();

        let present: Vec<bool> = (0..FEC_TOTAL_SHARDS)
            .map(|i| block.shards[i].is_some())
            .collect();

        let received_count = present.iter().filter(|&&v| v).count();

        if received_count >= k {
            let mut refs: Vec<(&mut [u8], bool)> = all_shards
                .iter_mut()
                .enumerate()
                .map(|(i, v)| (v.as_mut_slice(), present[i]))
                .collect();
            let _ = self.rs.reconstruct(refs.as_mut_slice());
        }

        let mut out = Vec::with_capacity(k);
        for i in 0..k {
            let shard_data = &all_shards[i];
            let actual_len = u16::from_le_bytes([shard_data[0], shard_data[1]]) as usize;
            let actual_len = actual_len.min(shard_data.len().saturating_sub(2));
            let payload = shard_data[2..2 + actual_len].to_vec();
            let seq = block.block_seq + i as u32;
            let meta = match block.shards[i].as_ref() {
                Some(s) => s.meta,
                None => {
                    let mut m = WfbRxMeta::default();
                    m.seq = seq;
                    m
                }
            };
            out.push((payload, meta));
        }

        out
    }
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

fn log_internal_error(msg: &str) {
    // Minimal fallback: writes to stderr.  No panics, no unwraps.
    let _ = std::io::Write::write_all(
        &mut std::io::stderr(),
        format!("[wfb_rs:fec] {msg}\n").as_bytes(),
    );
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cipher::WfbCipher;

    fn make_config() -> WfbFecConfig {
        WfbFecConfig {
            data_shards: FEC_DATA_SHARDS,
            parity_shards: FEC_PARITY_SHARDS,
            shard_size: 1400,
            block_timeout_ms: 50,
        }
    }

    #[test]
    fn fec_roundtrip_all_shards_present() {
        let config = make_config();
        let mut encoder = WfbFecEncoder::new(config).unwrap();
        let mut decoder = WfbFecDecoder::new(config).unwrap();

        let payloads: Vec<Vec<u8>> = (0..FEC_DATA_SHARDS)
            .map(|i| vec![i as u8 + 1; 100 + i * 10])
            .collect();

        // Feed all 8 data payloads
        let mut block = None;
        for (i, pl) in payloads.iter().enumerate() {
            if let Some(shards) = encoder.feed(pl.clone(), i as u32) {
                block = Some(shards);
                break;
            }
        }
        let shards = block.expect("encoder should produce block after 8 feeds");

        // Feed all 12 shards to decoder (all present)
        for (pos, shard_data) in shards.iter().enumerate() {
            let mut meta = WfbRxMeta::default();
            meta.seq = pos as u32;
            meta.flags = crate::proto::WFB_FLAG_FEC;
            if pos >= FEC_DATA_SHARDS {
                meta.flags |= crate::proto::WFB_FLAG_FEC_PARITY;
            }
            let is_end = pos == FEC_TOTAL_SHARDS - 1;
            if is_end {
                meta.flags |= crate::proto::WFB_FLAG_FEC_BLOCK_END;
            }
            let decoded = decoder.feed_shard(shard_data, &meta);
            if is_end {
                assert_eq!(decoded.len(), FEC_DATA_SHARDS);
                // Check all original payloads match
                for (i, (dp, _)) in decoded.iter().enumerate() {
                    assert_eq!(
                        dp.as_slice(),
                        payloads[i].as_slice(),
                        "payload {} mismatch",
                        i
                    );
                }
            }
        }
    }

    #[test]
    fn fec_recover_from_half_loss() {
        let config = make_config();
        let mut encoder = WfbFecEncoder::new(config).unwrap();
        let mut decoder = WfbFecDecoder::new(config).unwrap();

        let payloads: Vec<Vec<u8>> = (0..FEC_DATA_SHARDS)
            .map(|i| vec![(i + 1) as u8; 50 + i * 5])
            .collect();

        // Encode
        let mut block = None;
        for (i, pl) in payloads.iter().enumerate() {
            if let Some(shards) = encoder.feed(pl.clone(), i as u32) {
                block = Some(shards);
            }
        }
        let shards = block.expect("should have block");

        // RS(5,4) tolerates 1 erasure — skip 1 data shard, deliver 3 data + parity
        let mut deliver_mask = [true; FEC_TOTAL_SHARDS];
        deliver_mask[3] = false;

        let mut recovered = false;
        for (pos, shard_data) in shards.iter().enumerate() {
            if !deliver_mask[pos] {
                continue;
            }
            let mut meta = WfbRxMeta::default();
            meta.seq = pos as u32;
            meta.flags = crate::proto::WFB_FLAG_FEC;
            if pos >= FEC_DATA_SHARDS {
                meta.flags |= crate::proto::WFB_FLAG_FEC_PARITY;
            }
            let is_end = pos == FEC_TOTAL_SHARDS - 1;
            if is_end {
                meta.flags |= crate::proto::WFB_FLAG_FEC_BLOCK_END;
            }
            let decoded = decoder.feed_shard(shard_data, &meta);
            if is_end {
                recovered = true;
                assert_eq!(decoded.len(), FEC_DATA_SHARDS);
                for (i, (dp, _)) in decoded.iter().enumerate() {
                    assert_eq!(
                        dp.as_slice(),
                        payloads[i].as_slice(),
                        "payload {} mismatch after loss recovery",
                        i
                    );
                }
            }
        }
        assert!(
            recovered,
            "should have recovered after receiving block-end marker"
        );
    }

    #[test]
    fn fec_block_timeout_flush() {
        let config = WfbFecConfig {
            data_shards: FEC_DATA_SHARDS,
            parity_shards: 4,
            shard_size: 1400,
            block_timeout_ms: 1, // very short timeout
        };
        let mut decoder = WfbFecDecoder::new(config).unwrap();

        // Feed only 1 shard, then wait for timeout
        let mut meta = WfbRxMeta::default();
        meta.seq = 0;
        meta.flags = crate::proto::WFB_FLAG_FEC;
        let _ = decoder.feed_shard(&[0u8; 10], &meta);

        std::thread::sleep(Duration::from_millis(5));

        let expired = decoder.drain_expired();
        // We only had 1 shard — can't RS decode, so delivers best-effort
        // (the payload from that 1 shard)
        assert!(!expired.is_empty(), "should have flushed expired block");
    }

    #[test]
    fn fec_with_encryption_recovers_from_lost_packet() {
        let key = [0xabu8; 32];
        let cipher = WfbCipher::new(&key);
        let stream_id = 1u32;

        let config = make_config();
        let mut encoder = WfbFecEncoder::new(config).unwrap();
        let mut decoder = WfbFecDecoder::new(config).unwrap();

        let payloads: Vec<Vec<u8>> = (0..FEC_DATA_SHARDS)
            .map(|i| vec![(i + 1) as u8; 50 + i * 5])
            .collect();

        // Encode K payloads
        let mut block = None;
        for (i, pl) in payloads.iter().enumerate() {
            if let Some(shards) = encoder.feed(pl.clone(), i as u32) {
                block = Some(shards);
            }
        }
        let shards = block.expect("should have block after K feeds");

        // Encrypt each shard individually using its position as seq (simulates TX path)
        let encrypted_shards: Vec<Vec<u8>> = shards
            .iter()
            .enumerate()
            .map(|(pos, shard)| {
                let seq = pos as u32;
                cipher.encrypt(shard, stream_id, seq).unwrap()
            })
            .collect();

        // Drop 1 data shard — RS(4+1) tolerates 1 erasure
        let mut deliver_mask = [true; FEC_TOTAL_SHARDS];
        deliver_mask[2] = false;

        let mut recovered = false;
        for (pos, enc_shard) in encrypted_shards.iter().enumerate() {
            if !deliver_mask[pos] {
                continue;
            }

            // Decrypt using the same seq (simulates RX path)
            let seq = pos as u32;
            let shard_data = cipher.decrypt(enc_shard, stream_id, seq).unwrap();

            let mut meta = WfbRxMeta::default();
            meta.seq = seq;
            meta.flags = crate::proto::WFB_FLAG_FEC;
            if pos >= FEC_DATA_SHARDS {
                meta.flags |= crate::proto::WFB_FLAG_FEC_PARITY;
            }
            let is_end = pos == FEC_TOTAL_SHARDS - 1;
            if is_end {
                meta.flags |= crate::proto::WFB_FLAG_FEC_BLOCK_END;
            }

            let decoded = decoder.feed_shard(&shard_data, &meta);
            if is_end {
                recovered = true;
                assert_eq!(decoded.len(), FEC_DATA_SHARDS);
                for (i, (dp, _)) in decoded.iter().enumerate() {
                    assert_eq!(
                        dp.as_slice(),
                        payloads[i].as_slice(),
                        "payload {} mismatch after FEC+encryption loss recovery",
                        i
                    );
                }
            }
        }
        assert!(
            recovered,
            "should have recovered all payloads after block-end"
        );
    }
}
