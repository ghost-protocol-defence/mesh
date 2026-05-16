# Ghost Protocol — wfb_rs Mesh Networking Stack

## Mission

Resilient drone mesh networking over commodity Wi-Fi radios. Each node discovers neighbors, routes packets multi-hop, and survives RF jamming and spoofing attacks — all in safe Rust with zero `unsafe` in the mesh routing layer.

## Hardware

Two RTL88xxAU USB radios (driver: `rtl88xxau_wfb`):

| Interface | MAC | Role |
|---|---|---|
| `wlxfc221c400be5` | `fc:22:1c:40:0b:e5` | Radio A |
| `wlxfc221c50099d` | `fc:22:1c:50:09:9d` | Radio B |

Both currently on channel 6 (2.4 GHz, 40 MHz width), monitor mode, 5 dBm TX power.

## Crate Architecture

```
wfb_rs (lib)
├── src/
│   ├── lib.rs          — crate root, re-exports
│   ├── tx.rs           — WfbTx: raw 802.11 frame injection
│   ├── rx.rs           — WfbRx: pcap capture + radiotap parsing
│   ├── proto.rs        — WFB frame header, config structs
│   ├── fec.rs          — Reed-Solomon FEC (8+4)
│   ├── channel.rs      — ChannelManager: auto-hop on noise
│   └── mesh/           — THE MESH LAYER (no I/O, pure data structures)
│       ├── mod.rs
│       ├── protocol.rs — MeshPacket (519B packed), DroneState, deserialize
│       ├── router.rs   — DedupCache (4K window), Router (TTL fwd/drop)
│       ├── neighbor.rs — NeighborTable, BeaconService (1s beacon ticks)
│       ├── path.rs     — PathRouter (neighbor-aware + flood fallback)
│       └── ack.rs      — AckManager (500ms timeout, 3 retries)
├── examples/
│   ├── simple_txrx.rs  — classic chat: raw WFB frames, stdin I/O
│   ├── bandwidth.rs    — throughput test (TX role / RX role)
│   ├── mesh_node.rs    — full mesh node with routing + ACK
│   └── visual_demo/    — INTERACTIVE DEMO (7 modules, 1012 lines)
│       ├── main.rs     — macroquad loop, modes, gamepad/keyboard
│       ├── sim.rs      — SimContext, MeshNode, 4-phase tick
│       ├── rf.rs       — RFModel: path loss, jamming zones
│       ├── viz.rs      — macroquad rendering (grid, links, alerts)
│       ├── events.rs   — EventBus with EventKind
│       ├── spoof.rs    — SpoofDetector: position-based ID theft
│       └── movement.rs — AutoMover: waypoint pseudorandom
```

38 unit tests, zero warnings.

## Mesh Protocol

### MeshPacket (519 bytes, `#[repr(C, packed)]`)
```
[0]      src_node_id: u8
[1]      dst_node_id: u8
[2..6]   sequence_num: u32 (LE)
[6]      ttl: u8
[7..519] payload: [u8; 512]
```

### Routing
- Broadcast (`dst=255`): accepted by everyone, never forwarded
- Unicast: if `dst == me → Accept`, if `ttl > 1 → Forward (decrement)`, else `Drop`
- Dedup: 4096-entry sliding window of `(src, seq)` pairs prevents loops

### Neighbor Discovery
- Beacon packets (payload `[0xBE, ...]`) broadcast every 1s, TTL=1
- Receiving node updates `(node_id, rssi, last_seen)` in `NeighborTable`
- Stale entries evicted after 5s

### ACK + Retry
- Unicast packets trigger an automatic ACK (payload `[0xAC, orig_dst, orig_seq_LE]`)
- Sender retries at 500ms intervals, max 3 retries
- ACK packets have TTL=1 (direct neighbor only)

## Demo Modes (`visual_demo`)

| Key | Mode | Behavior |
|---|---|---|
| `A` | Auto | Moving drones, periodic spoofing, no controller needed |
| `G` | Gamepad | WASD/arrows or USB gamepad controls drone positions |
| `P` | Pause | Freeze sim, toggle jamming zones |
| `1`/`2`/`3` | — | Toggle jamming zone on/off |
| `R` | — | Reset simulation |
| `F1` | — | Toggle attacker on/off |

4 simulated nodes: Hub(fixed), Drone1, Drone2, Attacker(spoofs as 1/2).

Jamming zones add 40dB attenuation to links crossing them. RSSI-colored links: green > yellow > red > dead.

## Commands Quick Reference

```bash
# Build everything
cargo build --examples

# Real radio test (two terminals)
sudo setcap cap_net_raw,cap_net_admin=eip ./target/debug/examples/simple_txrx
sudo ./target/debug/examples/simple_txrx --iface wlxfc221c400be5 --stream-id 1
sudo ./target/debug/examples/simple_txrx --iface wlxfc221c50099d --stream-id 1

# Mesh node with routing/ACK
sudo setcap cap_net_raw,cap_net_admin=eip ./target/debug/examples/mesh_node
sudo ./target/debug/examples/mesh_node --iface wlxfc221c400be5 --stream-id 1 --node-id 1 --name RadioA
sudo ./target/debug/examples/mesh_node --iface wlxfc221c50099d --stream-id 1 --node-id 2 --name RadioB

# Visual demo (no radio, no sudo)
cargo run --example visual_demo

# Set up antennas
sudo ./env-setup.sh

# Tear down antennas
sudo ./down.sh
```

## Test Status

38 unit tests covering:
- Packet serialization roundtrip
- Dedup cache (duplicate rejection, capacity)
- TTL decrement + expiry
- Beacon production and neighbor table updates
- Path routing (direct neighbor, learned path, flood fallback)
- ACK matching and retry timeout
- Radiotap metadata parsing
- FEC encode/decode and recovery
- ChannelManager heartbeat and noise-triggered hopping

## Constraints

- Zero `unsafe` in mesh routing (protocol.rs accessors use `read_unaligned` / `write_unaligned` — necessary for packed struct field access in Rust 2024, standard documented pattern)
- Every logical change includes a `#[test]`
- No `.unwrap()` or `panic!` in processing threads
- Error handling via `Result` and `Option`
