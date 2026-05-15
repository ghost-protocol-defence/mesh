# Plan: Generate Source Summaries for `src/`

## TL;DR
> **Summary**: Write one `.md` summary file per source file in `src/` (lib.rs, proto.rs, tx.rs, rx.rs, ffi.rs) into `summaries/`.
> **Deliverables**: 5 markdown files in `summaries/`
> **Effort**: Quick
> **Parallel**: YES — all 5 writes independent
> **Critical Path**: None (all tasks parallel)

## Context
### Original Request
Explore the repo and summarize each file in `src/` to a corresponding `.md` file in `summaries/`.

### Pre-Exploration Completed (by Prometheus)
All 5 source files have been fully read and analyzed. Full summaries with structure, constants, type tables, method documentation, test coverage, and cross-references are provided below as reference content for each task.

## Work Objectives
### Deliverables
| Source File | Summary File |
|-------------|-------------|
| `src/lib.rs` | `summaries/lib.rs.md` |
| `src/proto.rs` | `summaries/proto.rs.md` |
| `src/tx.rs` | `summaries/tx.rs.md` |
| `src/rx.rs` | `summaries/rx.rs.md` |
| `src/ffi.rs` | `summaries/ffi.rs.md` |

### Must Have
- Each summary covers: role, key types/structs, constants, public API, internal design notes, test coverage
- Tables for struct fields and constants where present
- Code snippets for non-trivial wire formats or header structures
- Cross-references between files where they depend on each other

### Must NOT Have
- No modifications to `src/` files
- No code generation or refactoring
- No duplication of README.md content — summaries are file-level, not project-level

## TODOs

- [ ] 1. Write `summaries/lib.rs.md`

  **What to do**: Create detailed markdown summary of `src/lib.rs`.

  **Recommended Agent Profile**:
  - Category: `writing` — Reason: documentation/summary task
  - Skills: `[]`
  - Omitted: N/A

  **Parallelization**: Can Parallel: YES | Wave 1 | Blocks: none | Blocked By: none

  **References**:
  - Source: `src/lib.rs` (full content below in Reference Content section)
  - Pattern: `src/lib.rs:1-11` — library root with module declarations and re-exports

  **Acceptance Criteria**:
  - [ ] `summaries/lib.rs.md` exists and is non-empty
  - [ ] Documents all 4 submodules (`ffi`, `proto`, `rx`, `tx`)
  - [ ] Lists all public re-exports
  - [ ] Mentions crate-type (rlib, staticlib, cdylib)

  **QA Scenarios**:
  ```
  Scenario: File exists and covers module structure
    Tool: Bash
    Steps: test -f summaries/lib.rs.md && wc -l summaries/lib.rs.md
    Expected: file exists and has >= 10 lines
    Evidence: .sisyphus/evidence/task-1-lib-summary.txt
  ```

  **Commit**: NO (documentation output, not source code)

- [ ] 2. Write `summaries/proto.rs.md`

  **What to do**: Create detailed markdown summary of `src/proto.rs`.

  **Recommended Agent Profile**:
  - Category: `writing` — Reason: documentation/summary task
  - Skills: `[]`
  - Omitted: N/A

  **Parallelization**: Can Parallel: YES | Wave 1 | Blocks: none | Blocked By: none

  **References**:
  - Source: `src/proto.rs` (full content below in Reference Content section)

  **Acceptance Criteria**:
  - [ ] `summaries/proto.rs.md` exists and is non-empty
  - [ ] Documents all constants (WFB_PROTO_VERSION, WFB_FRAME_TYPE_DATA/RTS, header lengths, WIFI_MTU)
  - [ ] Documents `WfbError` enum variants
  - [ ] Documents `WfbTxConfig`, `WfbRxConfig`, `WfbRxMeta`, `WfbFrameHeader` with field tables
  - [ ] Documents `compute_max_payload()`
  - [ ] Documents `encode()`/`decode()` with wire format diagram
  - [ ] Mentions the two unit tests

  **QA Scenarios**:
  ```
  Scenario: File exists with comprehensive type documentation
    Tool: Bash
    Steps: grep -q "WfbFrameHeader" summaries/proto.rs.md && grep -q "WfbTxConfig" summaries/proto.rs.md && grep -q "WfbRxMeta" summaries/proto.rs.md
    Expected: all three types are documented
    Evidence: .sisyphus/evidence/task-2-proto-summary.txt
  ```

  **Commit**: NO

- [ ] 3. Write `summaries/tx.rs.md`

  **What to do**: Create detailed markdown summary of `src/tx.rs`.

  **Recommended Agent Profile**:
  - Category: `writing` — Reason: documentation/summary task
  - Skills: `[]`
  - Omitted: N/A

  **Parallelization**: Can Parallel: YES | Wave 1 | Blocks: none | Blocked By: none

  **References**:
  - Source: `src/tx.rs` (full content below in Reference Content section)

  **Acceptance Criteria**:
  - [ ] `summaries/tx.rs.md` exists and is non-empty
  - [ ] Documents radiotap header template format (13 bytes)
  - [ ] Documents 802.11 header template with stream_id embedding
  - [ ] Documents `WfbTx` struct fields
  - [ ] Documents `open()` and `send()` methods
  - [ ] Documents sequence numbering (app seq vs 802.11 seq)
  - [ ] Mentions PACKET_QDISC_BYPASS and iovec-based zero-copy send

  **QA Scenarios**:
  ```
  Scenario: File exists with key technical details
    Tool: Bash
    steps: grep -q "radiotap" summaries/tx.rs.md && grep -q "stream_id" summaries/tx.rs.md && grep -q "sendmsg" summaries/tx.rs.md
    Expected: all three technical details are documented
    Evidence: .sisyphus/evidence/task-3-tx-summary.txt
  ```

  **Commit**: NO

- [ ] 4. Write `summaries/rx.rs.md`

  **What to do**: Create detailed markdown summary of `src/rx.rs`.

  **Recommended Agent Profile**:
  - Category: `writing` — Reason: documentation/summary task
  - Skills: `[]`
  - Omitted: N/A

  **Parallelization**: Can Parallel: YES | Wave 1 | Blocks: none | Blocked By: none

  **References**:
  - Source: `src/rx.rs` (full content below in Reference Content section)

  **Acceptance Criteria**:
  - [ ] `summaries/rx.rs.md` exists and is non-empty
  - [ ] Documents radiotap field parser (27 fields)
  - [ ] Documents `WfbRx` struct and ring buffer design
  - [ ] Documents BPF filter expression
  - [ ] Documents `recv()` poll loop and timeout handling
  - [ ] Documents `parse_and_enqueue_one_packet()` decode pipeline
  - [ ] Mentions FCS trimming and bad-FCS filtering
  - [ ] Mentions the two unit tests

  **QA Scenarios**:
  ```
  Scenario: File exists with key rx details
    Tool: Bash
    Steps: grep -q "radiotap" summaries/rx.rs.md && grep -q "BPF" summaries/rx.rs.md && grep -q "ring" summaries/rx.rs.md
    Expected: all three key details are documented
    Evidence: .sisyphus/evidence/task-4-rx-summary.txt
  ```

  **Commit**: NO

- [ ] 5. Write `summaries/ffi.rs.md`

  **What to do**: Create detailed markdown summary of `src/ffi.rs`.

  **Recommended Agent Profile**:
  - Category: `writing` — Reason: documentation/summary task
  - Skills: `[]`
  - Omitted: N/A

  **Parallelization**: Can Parallel: YES | Wave 1 | Blocks: none | Blocked By: none

  **References**:
  - Source: `src/ffi.rs` (full content below in Reference Content section)

  **Acceptance Criteria**:
  - [ ] `summaries/ffi.rs.md` exists and is non-empty
  - [ ] Documents all error codes (OK=0 through INTERNAL=255)
  - [ ] Documents opaque handle types
  - [ ] Documents all C-compatible config/meta structs with field tables
  - [ ] Documents all 8 API functions with signatures
  - [ ] Documents safety mechanisms (panic catch_unwind, NULL checking, c_iface helper)

  **QA Scenarios**:
  ```
  Scenario: File exists with complete FFI docs
    Tool: Bash
    Steps: grep -q "wfb_tx_open" summaries/ffi.rs.md && grep -q "WFB_RS_ERR_NULL_PTR" summaries/ffi.rs.md && grep -q "catch_unwind" summaries/ffi.rs.md
    Expected: all three are documented
    Evidence: .sisyphus/evidence/task-5-ffi-summary.txt
  ```

  **Commit**: NO

## Reference Content (for implementer use)

### src/lib.rs
```rust
pub mod ffi;
mod proto;
mod rx;
mod tx;

pub use proto::{
    WFB_FRAME_TYPE_DATA, WFB_FRAME_TYPE_RTS, WFB_PROTO_VERSION, WfbFrameHeader, WfbRxConfig,
    WfbRxMeta, WfbTxConfig, compute_max_payload,
};
pub use rx::WfbRx;
pub use tx::WfbTx;
```

### src/proto.rs — Key elements
- Constants: WFB_PROTO_VERSION=0, WFB_FRAME_TYPE_DATA=0x08, WFB_FRAME_TYPE_RTS=0xb4, WFB_PLAINTEXT_HDR_LEN=8, IEE80211_HEADER_LEN=24, WIFI_MTU=4045
- `compute_max_payload()` → 4045 - 24 - 8 = 4013
- `WfbError`: InvalidArgument(String), Io(io::Error), Pcap(String)
- `WfbTxConfig`: iface, stream_id, frame_type, mcs_index, bandwidth
- `WfbRxConfig`: iface, stream_id, rcv_buf_size(Option), ignore_self_injected, ring_size
- `WfbRxMeta`: seq, flags, freq, mcs_index, bandwidth, antenna[4], rssi[4], noise[4], antenna_count, truncated
- `WfbFrameHeader`: version(u8), seq(u32), payload_len(u16), flags(u8) — wire format 8 bytes big-endian
- Tests: frame_hdr_roundtrip, frame_hdr_decode_too_small

### src/tx.rs — Key elements
- RADIOTAP_HT_TEMPLATE: 13 bytes, TX_FLAGS + MCS present, patched at offsets 11(MCS_FLAGS), 12(MCS_IDX)
- IEEE80211_HEADER_TEMPLATE: 24 bytes, broadcast rx, stream_id in bytes 12-15(dst) and 18-21(src) as `57:42:<be>`
- WfbTx struct: fd(c_int), stream_id(u32), frame_type(u8), ieee80211_seq(u16), ieee_hdr([u8;24]), radiotap_ht([u8;13])
- open(): validates config, creates raw socket, sets PACKET_QDISC_BYPASS, SIOCGIFINDEX, bind, patch headers
- send(): 4-element iovec via sendmsg, 802.11 seq increments by 16
- Drop closes fd

### src/rx.rs — Key elements
- radiotap_meta_from_packet(): iterates present words, handles extended bit31 chain, 27 field types
- RadiotapMeta struct: rt_flags, self_injected, freq, antenna[4], rssi[4], noise[4], ant_count, mcs_index, bandwidth, radiotap_len
- BPF filter: `ether[0x0a:2]==0x5742 && ether[0x0c:4]==<stream_id>`
- WfbRx struct: fd, pcap::Capture, ignore_self_injected, max_payload, ring buffer (size, count, head, tail, payload_store, payload_len, meta)
- ring buffer: drop-new-frames-when-full, clamped 2-128, default 16
- recv(): poll loop with Duration timeout, drains pcap nonblock
- parse_and_enqueue_one_packet(): radiotap→self-inject filter→FCS strip→bad-FCS drop→length checks→decode header→version check→enqueue
- Tests: radiotap_meta_parses_mcs_and_self_injected for 20/40 MHz

### src/ffi.rs — Key elements
- Error codes: OK=0, NULL_PTR=1, INVALID_ARG=2, IO=3, PCAP=4, TIMEOUT=5, INTERNAL=255
- ABI_VERSION=1
- Opaque handles: wfb_tx_handle, wfb_rx_handle (ZST)
- Configs: wfb_tx_config (c_char* iface), wfb_rx_config (no rcv_buf_size)
- Meta: wfb_rx_meta (truncated: u8 not bool)
- Functions: wfb_rs_abi_version, wfb_rs_max_payload, wfb_tx_open/close/send, wfb_rx_open/close/recv
- Safety: catch_unwind guard, NULL checks in every function, c_iface() helper

## Verification Strategy
- All tasks are independent and run in Wave 1
- Verify each file exists and contains expected content via grep checks

## Final Verification Wave
- [ ] F1. All 5 summary files exist: `ls summaries/*.rs.md | wc -l` == 5
- [ ] F2. Each file has minimum content depth (≥30 lines each)
- [ ] F3. No markdown syntax errors (headings, tables, code blocks balanced)

## Commit Strategy
No commits — these are documentation artifacts, not source code changes.
