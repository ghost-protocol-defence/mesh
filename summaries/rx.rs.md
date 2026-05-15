# `src/rx.rs` — Receiver (pcap Capture + Radiotap Parsing)

**Role:** Captures 802.11 frames via the `pcap` library, parses radiotap metadata (RSSI, channel, MCS, antenna), decodes the WFB plaintext framing, and delivers payloads through a bounded ring buffer with timeout-based `recv()`.

## Helper Functions

```rust
fn le_u16(x: &[u8]) -> u16;   // Little-endian u16 from raw bytes
fn le_u32(x: &[u8]) -> u32;   // Little-endian u32 from raw bytes
fn align_up(v: usize, align: usize) -> usize;  // Align to radiotap field boundary
```

## Radiotap Parser — `radiotap_meta_from_packet(pkt)`

A full radiotap field iterator that:

1. **Validates v0 radiotap header** — version must be 0.
2. **Parses extended present bitmask chain** — walks linked-list of present words (each word has bit31 = chain continuation).
3. **Iterates present fields in order** — for each set bit, looks up alignment+size from a 26-entry field layout table, aligns the cursor, and extracts field data.

### Supported Radiotap Fields

| Index | Field | Size | Alignment |
|-------|-------|------|-----------|
| 0 | `TSFT` | 8 | 8 |
| 1 | `FLAGS` | 1 | 1 |
| 2 | `RATE` | 1 | 1 |
| 3 | `CHANNEL` | 4 | 2 |
| 4 | `FHSS` | 2 | 2 |
| 5 | `DBM_ANTSIGNAL` | 1 | 1 |
| 6 | `DBM_ANTNOISE` | 1 | 1 |
| 7 | `LOCK_QUALITY` | 2 | 2 |
| 8-10 | TX attenuation fields | 2,2,1 | varies |
| 11 | `ANTENNA` | 1 | 1 |
| 12-13 | DB signal/noise | 1 | 1 |
| 14 | `RX_FLAGS` | 2 | 2 |
| 15 | `TX_FLAGS` | 2 | 2 |
| 16-17 | retry counters | 1 | 1 |
| 19 | `MCS` | 3 | 1 |
| 20 | `AMPDU_STATUS` | 8 | 4 |
| 21 | `VHT` | 12 | 2 |
| 22 | `TIMESTAMP` | 12 | 8 |

### Extracted Metadata (`RadiotapMeta`)

| Field | Description |
|-------|-------------|
| `rt_flags` | Radiotap FLAGS: FCS present (`0x10`), bad FCS (`0x40`) |
| `self_injected` | `true` if TX_FLAGS present (captured our own injection) |
| `freq` | Center frequency in MHz |
| `antenna[4]` | Antenna indices (0xFF = unused) |
| `rssi[4]` | Signal strength in dBm per chain |
| `noise[4]` | Noise floor in dBm per chain |
| `ant_count` | Number of populated antenna entries |
| `mcs_index` | MCS index (0-77) |
| `bandwidth` | 20 or 40 MHz |
| `radiotap_len` | Total radiotap header length |

## Ring Buffer Design

The receiver uses a bounded ring buffer with three parallel storage arrays:

```
ring_payload_store: Vec<u8>    — flat array: ring_size * max_payload bytes
ring_payload_len:   Vec<usize> — per-slot payload length
ring_meta:          Vec<WfbRxMeta> — per-slot metadata
```

- **Size**: Configurable via `WfbRxConfig.ring_size`. Clamped to 2–128. Default 16.
- **Policy**: **Drop-new-frames-when-full** — if the ring is at capacity, newly decoded frames are silently discarded (matches C++ receiver behavior).
- **FIFO order**: `head` points to oldest frame, `tail` points to next insert slot.

## `WfbRx` Struct

| Field | Type | Description |
|-------|------|-------------|
| `fd` | `c_int` | Raw pcap file descriptor (used for `poll()`) |
| `pcap` | `pcap::Capture<pcap::Active>` | pcap capture handle |
| `_iface` | `String` | Interface name (stored but not used after open) |
| `ignore_self_injected` | `bool` | If true, drop frames with TX_FLAGS radiotap field |
| `max_payload` | `usize` | Cached from `compute_max_payload()` |

## Key Methods

### `WfbRx::open(cfg: &WfbRxConfig)` → `Result<Self>`

1. Validates config (non-empty iface, stream_id ≠ 0).
2. Opens the interface with `pcap::Capture::from_device()` in **non-blocking** mode: promiscuous, immediate, snaplen=65535, timeout=0.
3. Installs a **BPF filter** to only receive frames matching the stream_id:

    ```
    ether[0x0a:2] == 0x5742        # "WB" OUI at ethernet header offset 10
    && ether[0x0c:4] == 0x<stream_id_be>  # stream_id at offset 12
    ```

    This filters at the kernel level — non-WFB frames are never copied to userspace.
4. Gets the raw fd from the pcap handle for `poll()` in `recv()`.
5. Allocates the ring buffer.

### `WfbRx::recv(buf, timeout)` → `Result<Option<(usize, WfbRxMeta)>>`

1. **Fast path**: if ring already has data, pops immediately.
2. **Poll loop**: otherwise enters a loop:
   - `poll()` on the pcap fd with the remaining timeout.
   - On `POLLIN`, calls `drain_pcap_nonblock()`.
   - Checks ring for decoded frames.
   - Loops until data arrives or timeout expires.
3. Returns `Err` on I/O error, `Ok(None)` on timeout, `Ok(Some((n, meta)))` on success.

### `drain_pcap_nonblock()` · `parse_and_enqueue_one_packet(pkt)`

**drain** reads packets from pcap in a non-blocking loop until the buffer is empty (pcap returns an error).

**parse_and_enqueue** runs the full decode pipeline on each packet:

```
pkt → parse radiotap → self_injected filter?
  → FCS present? trim 4 bytes → bad FCS? drop
  → length < radiotap + 24? drop
  → remaining < 8 (min WFB header)? drop
  → decode WfbFrameHeader → version != 0? drop
  → payload_len validation → enqueue payload + meta
```

## Tests

| Test | Description |
|------|-------------|
| `radiotap_meta_parses_mcs_and_self_injected_40` | Feeds a TX radiotap template with MCS=3, BW=40; verifies `self_injected=true`, `mcs_index=3`, `bandwidth=40`. |
| `radiotap_meta_parses_mcs_and_self_injected_20` | Feeds a TX radiotap template with MCS=7, BW=20; verifies `self_injected=true`, `mcs_index=7`, `bandwidth=20`. |

## Cross-references

- Uses `WfbRxConfig`, `WfbRxMeta`, `WfbFrameHeader`, `WFB_PROTO_VERSION`, `IEE80211_HEADER_LEN`, `compute_max_payload()` from `crate::proto`.
- The corresponding transmitter is `WfbTx` in `crate::tx`.
- The C ABI wrapper for this module is in `crate::ffi::wfb_rx_open/close/recv`.
