# `src/lib.rs` — Library Root Module

**Role:** Crate root; module declarations and public re-exports.

## Module Structure

```
wfb_rs
 ├── ffi  (pub) — C ABI layer
 ├── proto       — Framing codec, types, constants
 ├── rx          — Receiver (pcap-based)
 └── tx          — Transmitter (raw socket)
```

- `ffi` is the only `pub mod` — other modules are private, with their key types selectively re-exported.
- This is typical facade pattern: the crate exposes a clean public API while hiding implementation modules.

## Public Re-exports

From `proto`:
| Symbol | Description |
|--------|-------------|
| `WFB_FRAME_TYPE_DATA` | 802.11 data frame subtype (`0x08`) |
| `WFB_FRAME_TYPE_RTS` | 802.11 RTS frame subtype (`0xb4`) |
| `WFB_PROTO_VERSION` | Wire protocol version (`0`) |
| `WfbFrameHeader` | 8-byte plaintext framing header (encode/decode) |
| `WfbRxConfig` | Receiver configuration struct |
| `WfbRxMeta` | Per-frame RX metadata (RSSI, freq, MCS, ...) |
| `WfbTxConfig` | Transmitter configuration struct |
| `compute_max_payload()` | Maximum payload given MTU / header overhead |

From `rx`:
| Symbol | Description |
|--------|-------------|
| `WfbRx` | Receiver handle — open, recv, close |

From `tx`:
| Symbol | Description |
|--------|-------------|
| `WfbTx` | Transmitter handle — open, send, close |

## Cargo Configuration

`Cargo.toml` specifies three crate types:

- **`rlib`** — Rust native library (for Rust dependencies)
- **`staticlib`** — `libwfb_rs.a` (for C consumers that want static linking)
- **`cdylib`** — `libwfb_rs.so` (for C consumers that want dynamic linking / Python ctypes)

## Cross-references

- Declares the `ffi` module that wraps `WfbTx`/`WfbRx` in C-compatible opaque handles (`src/ffi.rs`).
- Internal modules can reference each other through `crate::proto`, `crate::rx`, `crate::tx`.
