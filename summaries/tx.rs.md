# `src/tx.rs` — Transmitter (Raw Packet Injection)

**Role:** Builds complete 802.11 frames with radiotap headers and injects them via an `AF_PACKET` raw socket. Uses `sendmsg()` with a 4-element scatter-gather iovec for zero-copy transmission.

## Radiotap Header (13 bytes, HT-only)

A static template is patched per-configuration:

```
Offset  Bytes  Field
------  -----  -----------------------------------------
  0-1     2    radiotap version + pad (0x0000)
  2-3     2    header length = 13 (0x000d LE)
  4-7     4    present flags: TX_FLAGS(bit15) + MCS(bit19)
  8-9     2    TX_FLAGS: F_TX_NOACK (0x0008)
 10       1    MCS_KNOWN: 0x37  (bits 0,1,2,4,5)
 11       1    **patched**: MCS_FLAGS (bandwidth bit: 0=20MHz, 1=40MHz)
 12       1    **patched**: MCS index (0–15)
```

## IEEE802.11 Header Template (24 bytes)

```
Offset  Bytes  Field
------  -----  ---------------------------------------------------
  0       1    **patched**: frame control byte (DATA=0x08 or RTS=0xb4)
  1       1    duration (0x00)
  2-3     2    duration (0x0000)
  4-9     6    receiver addr = broadcast (ff:ff:ff:ff:ff:ff)
 10-11    2    WFB OUI prefix: 0x57, 0x42 (= "WB" in ASCII)
 12-15    4    **patched**: dst MAC last 4 bytes = stream_id (big-endian)
 16-17    2    WFB OUI prefix: 0x57, 0x42
 18-21    4    **patched**: src MAC last 4 bytes = stream_id (big-endian)
 22-23    2    **patched per send**: 802.11 sequence number
```

The `57:42` OUI at bytes 10-11 and 16-17 acts as a magic marker for WFB frames. The remaining 4 bytes encode the `stream_id` as a big-endian `u32`.

### Field Offsets for Patching

| Constant | Offset | Description |
|----------|--------|-------------|
| `SRC_MAC_THIRD_BYTE` | 12 | Start of stream_id in dst MAC |
| `DST_MAC_THIRD_BYTE` | 18 | Start of stream_id in src MAC |
| `FRAME_SEQ_LB` | 22 | Low byte of 802.11 seq |
| `FRAME_SEQ_HB` | 23 | High byte of 802.11 seq |

## `WfbTx` Struct

| Field | Type | Description |
|-------|------|-------------|
| `fd` | `c_int` | Raw PF_PACKET socket file descriptor |
| `stream_id` | `u32` | Logical stream identifier |
| `frame_type` | `u8` | DATA (0x08) or RTS (0xb4) |
| `ieee80211_seq` | `u16` | Monotonic 802.11 sequence (increments by 16 per frame) |
| `ieee_hdr` | `[u8; 24]` | Pre-built 802.11 header (seq patched per `send()` call) |
| `radiotap_ht` | `[u8; 13]` | Pre-built radiotap header (MCS/bandwidth patched at open) |

## Key Methods

### `WfbTx::open(cfg: &WfbTxConfig)` → `Result<Self>`

1. **Validates config**: non-empty iface, stream_id ≠ 0, frame_type must be DATA or RTS.
2. **Applies defaults**: `mcs_index=0` → `1`, `bandwidth=0` → `20`.
3. **Creates raw socket**: `libc::socket(AF_PACKET, SOCK_RAW, 0)`.
4. **Sets QDISC_BYPASS** (best-effort; silently ignored if unsupported).
5. **Resolves interface index** via `SIOCGIFINDEX` ioctl.
6. **Binds** the socket to the interface with `sockaddr_ll`.
7. **Patches headers**: frame control byte, stream_id into both MAC addresses, MCS/bandwidth into radiotap.

### `WfbTx::send(payload: &[u8], seq: u32)` → `Result<()>`

1. Validates payload ≤ `compute_max_payload()`.
2. Builds a `WfbFrameHeader` (version=0, seq, payload_len, flags=0) and encodes it.
3. Patches the 802.11 sequence number into `ieee_hdr[22..23]`.
4. Advances `ieee80211_seq += 16` (wrapping, per 802.11 fragment numbering convention).
5. Assembles a 4-element `iovec`:

    ```
    [0] radiotap_ht    → 13 bytes
    [1] ieee_hdr       → 24 bytes
    [2] wfb_frame_hdr  →  8 bytes
    [3] payload        → N bytes
    ```

6. Calls `libc::sendmsg(fd, &msghdr, 0)` — single system call, zero copy of the payload.

### `WfbTx::close(self)` and `Drop`

- Calls `libc::close(fd)` manually in `close()`, and also in `Drop` as a safety net.

## Sequence Numbering

Two independent sequence domains:
- **Application `seq`** (32-bit): Embedded in the WFB plaintext header. Used by the receiver for de-duplication and ordering. Set explicitly on every `send()` call.
- **802.11 `seq`** (12-bit): In the MAC header. Incremented by 16 per frame (standard 802.11 fragment sequence gap). This helps the WiFi hardware/receiver handle reordering.

## Cross-references

- Uses `WfbTxConfig`, `WfbFrameHeader`, `WFB_PROTO_VERSION`, `compute_max_payload()` from `crate::proto`.
- The corresponding receiver is `WfbRx` in `crate::rx`.
- The C ABI wrapper for this module is in `crate::ffi::wfb_tx_open/close/send`.
