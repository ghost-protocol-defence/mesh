# `src/ffi.rs` — C Foreign Function Interface

**Role:** Exposes the Rust library as a C-callable ABI for consumption from C, C++, Python (via ctypes), and any other language with C FFI support. All functions are `#[unsafe(no_mangle)] pub extern "C"`.

## Error Codes

| Constant | Value | Meaning |
|----------|-------|---------|
| `WFB_RS_OK` | `0` | Success |
| `WFB_RS_ERR_NULL_PTR` | `1` | NULL pointer passed where non-NULL required |
| `WFB_RS_ERR_INVALID_ARGUMENT` | `2` | Invalid configuration or parameters |
| `WFB_RS_ERR_IO` | `3` | OS-level I/O error (socket, ioctl) |
| `WFB_RS_ERR_PCAP` | `4` | pcap library error |
| `WFB_RS_ERR_TIMEOUT` | `5` | RX timed out (no frame available) |
| `WFB_RS_ERR_INTERNAL` | `255` | Rust panic caught by `catch_unwind` |

## Opaque Handle Types

```rust
#[repr(C)] pub struct wfb_tx_handle { _private: [u8; 0] }   // ZST
#[repr(C)] pub struct wfb_rx_handle { _private: [u8; 0] }   // ZST
```

These are zero-sized types. At runtime, the actual `Box<WfbTx>` / `Box<WfbRx>` is stored behind a raw pointer cast:

```
Box<WfbTx>.cast::<wfb_tx_handle>()      // open → Box::into_raw
Box::from_raw(handle.cast::<WfbTx>())    // close → Box::from_raw
```

## C-Compatible Config Structs

### `wfb_tx_config` (mapped to Rust `WfbTxConfig`)

| Field | C Type | Notes |
|-------|--------|-------|
| `iface` | `const char*` | Null-terminated UTF-8 interface name |
| `stream_id` | `uint32_t` | Stream demux tag (0 disallowed) |
| `frame_type` | `uint8_t` | DATA (0x08) or RTS (0xb4) |
| `mcs_index` | `uint8_t` | 0–15 |
| `bandwidth` | `uint8_t` | 20 or 40 |

### `wfb_rx_config` (mapped to Rust `WfbRxConfig`)

| Field | C Type | Notes |
|-------|--------|-------|
| `iface` | `const char*` | Null-terminated UTF-8 interface name |
| `stream_id` | `uint32_t` | Stream demux tag |
| `ignore_self_injected` | `uint8_t` | Boolean (0 or nonzero) |
| `ring_size` | `uint32_t` | Clamped 2–128 in Rust layer |

**Note:** The Rust `WfbRxConfig.rcv_buf_size` field (`Option<i32>`) is **not** exposed via the C ABI — it is always set to `None` in the `cffi::wfb_rx_config`.

### `wfb_rx_meta` (C ← Rust `WfbRxMeta`)

| Field | C Type | Notes |
|-------|--------|-------|
| `seq` | `uint32_t` | Application sequence number |
| `flags` | `uint8_t` | Protocol flags |
| `freq` | `uint16_t` | Center frequency in MHz |
| `mcs_index` | `uint8_t` | MCS index |
| `bandwidth` | `uint8_t` | 20 or 40 |
| `antenna` | `uint8_t[4]` | Antenna indices (0xFF = unused) |
| `rssi` | `int8_t[4]` | Signal strength in dBm |
| `noise` | `int8_t[4]` | Noise floor in dBm |
| `antenna_count` | `uint8_t` | Active antenna count |
| `truncated` | `uint8_t` | Boolean (0/1; `bool` → `u8` on boundary) |

## Helper Functions

### `map_err(err: &WfbError) → i32`
Maps Rust `WfbError` variants to C ABI error codes.

### `run_ffi(f)` → `i32`
Wraps every FFI entry point with `std::panic::catch_unwind(AssertUnwindSafe(f))`. If the Rust code panics (e.g., buffer overflow, unwrap on None), the panic is caught and `WFB_RS_ERR_INTERNAL` is returned instead of aborting.

### `c_iface(ptr: *const c_char) → Result<String, i32>`
Converts a C string pointer to a Rust `String`:
- Returns `WFB_RS_ERR_NULL_PTR` if ptr is null.
- Returns `WFB_RS_ERR_INVALID_ARGUMENT` if the string is not valid UTF-8 or is empty.

### `to_c_meta(meta: WfbRxMeta) → wfb_rx_meta`
Converts a Rust `WfbRxMeta` (with `truncated: bool`) to the C-compatible `wfb_rx_meta` (with `truncated: u8`).

## Exported API Functions

| Function | Signature | Description |
|----------|-----------|-------------|
| `wfb_rs_abi_version` | `() → u32` | Returns `WFB_RS_ABI_VERSION = 1` |
| `wfb_rs_max_payload` | `() → usize` | Returns `compute_max_payload()` |
| `wfb_tx_open` | `(cfg, out_handle) → i32` | Opens a TX handle |
| `wfb_tx_close` | `(handle) → i32` | Closes and frees a TX handle |
| `wfb_tx_send` | `(handle, payload, len, seq) → i32` | Sends a WFB frame |
| `wfb_rx_open` | `(cfg, out_handle) → i32` | Opens an RX handle |
| `wfb_rx_close` | `(handle) → i32` | Closes and frees an RX handle |
| `wfb_rx_recv` | `(handle, buf, buf_len, timeout_ms, out_len, out_meta) → i32` | Receives a WFB frame |

### `wfb_rx_recv` special behavior

- Returns `WFB_RS_OK` with data in `*out_len` and `*out_meta`.
- Returns `WFB_RS_ERR_TIMEOUT` with `*out_len = 0` and zeroed `*out_meta` when no frame arrives within `timeout_ms`.
- Returns error code for null pointers, invalid arguments, or pcap/I/O errors.

## Safety Mechanisms Summary

| Mechanism | Implementation |
|-----------|---------------|
| **Panic safety** | All FFI entries wrapped in `catch_unwind` |
| **NULL checks** | Every pointer parameter checked at function top |
| **String safety** | `CStr::from_ptr` → `to_str()` UTF-8 validation |
| **Type safety** | Opaque ZST handles; Rust structs behind pointer casts |
| **Memory safety** | `Box::into_raw` / `Box::from_raw` match exactly (no manual free) |

## Cross-references

- TX side delegates to `WfbTx` from `crate::tx`.
- RX side delegates to `WfbRx` from `crate::rx`.
- Config/meta types delegate to `WfbTxConfig`, `WfbRxConfig`, `WfbRxMeta` from `crate::proto`.
- The C header declaration lives in `include/wfb_rs.h` (generated by `cbindgen` via `make gen-header`).
- Python ctypes bindings consuming this FFI are in `python/`.
