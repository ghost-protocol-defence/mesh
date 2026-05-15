# `src/proto.rs` — Protocol Codec & Shared Types

**Role:** Wire format encoding and decoding, configuration structs, error types, and shared constants used by both TX and RX sides.

## Constants

| Name | Value | Description |
|------|-------|-------------|
| `WFB_PROTO_VERSION` | `0` | Current plaintext framing version |
| `WFB_FRAME_TYPE_DATA` | `0x08` | Data frame subtype (standard 802.11) |
| `WFB_FRAME_TYPE_RTS` | `0xb4` | RTS frame subtype |
| `WFB_PLAINTEXT_HDR_LEN` | `8` | Size of the wire-format WFB header (1+4+2+1) |
| `IEE80211_HEADER_LEN` | `24` | Synthetic 802.11 MAC header length |
| `WIFI_MTU` | `4045` | Maximum WiFi frame body size (excl. radiotap) |

### `compute_max_payload()` → `usize`

```
WIFI_MTU - IEE80211_HEADER_LEN - WFB_PLAINTEXT_HDR_LEN
  = 4045 - 24 - 8
  = 4013
```

This is the largest application payload that can fit in a single WFB frame.

## Error Handling

```rust
pub enum WfbError {
    InvalidArgument(String),  // Bad configuration or parameters
    Io(io::Error),            // OS-level I/O error (socket, ioctl, etc.)
    Pcap(String),             // pcap library error
}
```

A crate-wide alias is defined: `pub type Result<T> = std::result::Result<T, WfbError>`.

## Configuration Structs

### `WfbTxConfig`

| Field | Type | Description |
|-------|------|-------------|
| `iface` | `String` | Network interface name (wlan0, wlan1, ...) |
| `stream_id` | `u32` | Logical stream demux tag (0 is disallowed) |
| `frame_type` | `u8` | `WFB_FRAME_TYPE_DATA` or `WFB_FRAME_TYPE_RTS` |
| `mcs_index` | `u8` | 0–15; 0 gets defaulted to 1 at open time |
| `bandwidth` | `u8` | 20 or 40 MHz |

### `WfbRxConfig`

| Field | Type | Description |
|-------|------|-------------|
| `iface` | `String` | Network interface name |
| `stream_id` | `u32` | Stream demux tag (0 is disallowed) |
| `rcv_buf_size` | `Option<i32>` | Optional pcap receive buffer override |
| `ignore_self_injected` | `bool` | Whether to filter frames this host injected |
| `ring_size` | `usize` | Ring buffer capacity (clamped 2–128, defaults to 16) |

## Metadata Struct

### `WfbRxMeta` — Per-Frame RX Metadata

| Field | Type | Description |
|-------|------|-------------|
| `seq` | `u32` | Application-layer sequence number from WFB header |
| `flags` | `u8` | Protocol flags from WFB header |
| `freq` | `u16` | Center frequency in MHz (from radiotap CHANNEL) |
| `mcs_index` | `u8` | MCS index 0–77 (from radiotap MCS) |
| `bandwidth` | `u8` | 20 or 40 MHz |
| `antenna` | `[u8; 4]` | Antenna index per chain (`0xff` = unused) |
| `rssi` | `[i8; 4]` | Signal strength in dBm per antenna |
| `noise` | `[i8; 4]` | Noise floor in dBm per antenna |
| `antenna_count` | `u8` | Number of populated antenna paths |
| `truncated` | `bool` | True if the payload was larger than the recv buffer |

## Wire Header — `WfbFrameHeader`

All multi-byte integers are **big-endian (network byte order)** on the wire.

### Wire Format (8 bytes)

```
Offset  Size  Field
------  ----  -----------------
  0       1   version   (u8)
  1       4   seq       (u32, big-endian)
  5       2   payload_len (u16, big-endian)
  7       1   flags     (u8)
```

### Methods

- **`encode()` → `[u8; 8]`** — produces the on-wire representation from the struct fields.
- **`decode(buf: &[u8])` → `Result<(WfbFrameHeader, usize)>`** — parses from a byte slice. Returns an `InvalidArgument` error if the buffer is shorter than 8 bytes.

```rust
// Encode example
let hdr = WfbFrameHeader { version: 0, seq: 0x12345678, payload_len: 42, flags: 0 };
let bytes = hdr.encode();

// Decode example
let (decoded, consumed) = WfbFrameHeader::decode(&bytes).unwrap();
assert_eq!(consumed, 8);
```

## Tests

| Test | Description |
|------|-------------|
| `frame_hdr_roundtrip` | Encode a header, decode the bytes, verify all fields match. |
| `frame_hdr_decode_too_small` | Pass a 3-byte buffer — verify it returns `Err`. |
