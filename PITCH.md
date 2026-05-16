# wfb_rs — Three-Layer Mesh-over-WiFi Stack

*Built during this hackathon. Baseline: commit `c2e1949` — a bare Rust wifibroadcast
plaintext framing library (TX/RX sockets, radiotap, pcap, C ABI, Python bindings).
All mesh networking, simulations, proactive routing, and encryption were added from scratch.*

---

## Layer 1: Wire Link (WFB Protocol)

Safe Rust reimplementation of the wifibroadcast plaintext framing protocol — the only layer present at clone time.

**Pre-existing at baseline (commit `c2e1949`):**
- **Radiotap synthesis + parsing** — HT radiotap TX template (13 bytes, MCS/BW configurable); full IEEE 802.11 radiotap field iterator extracting RSSI, noise, MCS index, bandwidth, antenna count, channel frequency, self-injection flag, FCS/BADFCS status
- **Zero-copy frame headers** — `WfbFrameHeader` with `encode()`/`decode()` for the 8-byte WFB plaintext header (version, 32-bit seq, payload length, flags byte)
- **IEEE 802.11 injection** — Synthetic 802.11 headers with stream-id embedded in addr2/addr3 as `57:42:<stream_id_be>`; PF_PACKET/SOCK_RAW TX with `PACKET_QDISC_BYPASS`
- **pcap capture RX** — BPF filter per stream-id, nonblocking poll-based RX loop, bounded ring buffer with FIFO drop-new semantics
- **C ABI** — Minimal stable v1 API via `cbindgen`, C smoke binaries (shared + static link)
- **Python bindings** — `ctypes` bindings with `Tx`/`Rx` context managers

**Added during hackathon:**
- **FEC (Reed-Solomon 8+4)** — `WfbFecEncoder`/`WfbFecDecoder` using `reed_solomon_erasure` galois-8: encodes K payloads into K+P shards, recovers from any K-of-(K+P) shards, configurable block timeout with best-effort flush of partial blocks
- **ChaCha20-Poly1305 AEAD encryption** — `WfbCipher` wrapping `chacha20poly1305` v0.10: nonce derived from `stream_id || seq || 0x00000000`, encrypt-before-FEC on TX, decrypt-after-FEC-reconstruction on RX. `WFB_FLAG_ENCRYPTED` propagated through RS decoding metadata. `compute_max_payload()` deducts 16-byte AEAD tag. Decryption failures silently drop frames (no panics). 4 unit tests (roundtrip, wrong-key, wrong-seq, stream-id nonce uniqueness)
- **Channel quality monitoring** — `ChannelManager` with periodic noise scanning, configurable bad-noise threshold, channel-hopping on degradation, heartbeat exchange for liveliness detection

## Layer 2: Mesh Network Layer

Entirely new — nothing in this layer existed at clone time. Decentralized mesh routing on top of the WFB link, operating on a flat 8-bit node ID space.

- **MeshPacket wire format** — `#[repr(C, packed)]` frame: src_id(1) + dst_id(1) + seq(4) + ttl(1) + payload(512) = 519 bytes. Field access via `addr_of!`/`read_unaligned` (packed struct safety)
- **DedupCache** — LRU-evicting set of `(src_id, seq)` tuples, 4096-entry capacity, thread-safe via `RwLock`
- **Router** — Packet processing pipeline: dedup check → local/broadcast accept → TTL-decrement forward → drop
- **NeighborTable + BeaconService** — `HashMap<u8, NeighborEntry>` via `RwLock` with stale eviction (5s). Periodic heartbeat generation (1s interval), neighbor discovery via payload magic `0xBE`. Extended with RSSI ring buffer (10-sample moving average), PER tracking via sequence-number gap detection, peak-vs-average degradation detection (10dB threshold → `LinkState::Degraded` → `LinkState::Dead`)
- **PathRouter** — Hop-count-based path learning from inbound packets, fallback-to-flood for unknown destinations
- **AckManager** — Unicast reliability via ACK packets (magic `0xAC`), timeout-based retransmission
- **OGM Proactive Routing** — `RoutingService` + `RoutingTable`: OGM originator announcements piggybacked on beacon payload bytes 1-7 (originator, bottleneck RSSI, hop count, OGM sequence). Bottleneck-RSSI metric computed as `min(path_rssi, local_rssi_to_sender)` per hop. Best-path selection: highest bottleneck RSSI wins, tiebroken by lowest hop count. Multi-hop forwarding up to 15 hops. `expire_nexthop()` immediately invalidates routes through degraded neighbors. 13 unit tests.

## Layer 3: Applications & Simulations

Entirely new — nothing in this layer existed at clone time. Real radio and simulated multi-node demos sharing the same mesh stack.

- **simple_txrx** (extended) — Interactive stdin chat over real Wi-Fi; `-m data`/`-m rts` frame subtype, `--print-rssi` for signal diagnostics
- **bandwidth** (extended) — Separate `--role tx`/`--role rx` processes; configurable payload size, TX interval, and reporting period
- **mesh_node** — Full mesh node over real Wi-Fi combining all mesh layers: BeaconService, PathRouter, AckManager, Router, RoutingService in one event loop. stdin-driven unicast (`/dst msg`) and broadcast messaging, ACK-based retransmission, OGM-based route learning/forwarding, route table and neighbor list in 5s status output
- **visual_demo** — 4-node GUI simulation (`minifb`): 900×600 window, links color-coded by RSSI (green→yellow→red), each node runs full mesh stack (beacons, routing, dedup, ack, retry, OGM forwarding), packets as flying dots with collision detection, keyboard-driven messaging
- **coverage_demo** — 10-drone coverage mission simulation: waypoint grid patterns, DroneState telemetry (lat/lon/alt/battery via packed `f32` layout) broadcast through mesh, coverage heatmap overlay
- **relay_demo** — Base + 2 relay drones through a jamming zone: multi-hop relay under configurable interference, real-time per-peer stats panel (RX/FWD/DROP), jammer-affected link highlighting
- **path_demo** — 6-node OGM-based route visualization: Beta→Alpha→Hop1→Hop2→Base with an AltRelay bypass path. Each node runs the full mesh stack (BeaconService, Router, RoutingService, AckManager, NeighborTable) in a fixed topology with a link-quality matrix. Keyboard foil toggles (keys 1-6) add 30 dB penalty to simulate link degradation — route self-heals by rerouting via AltRelay when Alpha is foiled. Animated yellow packet dots track burst paths every 5 seconds.
