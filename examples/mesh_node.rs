use std::io::BufRead;
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

use clap::Parser;
use wfb_rs::{
    mesh::{
        AckManager, BeaconService, MeshPacket, PathRouter, Router, RoutingAction, RoutingService,
        ACK_MAGIC, BEACON_MAGIC, BROADCAST_NODE_ID,
    },
    WfbRx, WfbRxConfig, WfbTx, WfbTxConfig, WFB_FRAME_TYPE_DATA,
};

#[derive(Debug, Parser)]
#[command(
    name = "mesh_node",
    about = "WFB mesh node — multi-hop resilient networking",
    version
)]
struct Args {
    #[arg(short = 'i', long = "iface")]
    iface: String,

    #[arg(short = 'c', long = "stream-id")]
    stream_id: u32,

    #[arg(short = 'n', long = "node-id")]
    node_id: u8,

    #[arg(long = "name", default_value = "")]
    name: String,

    #[arg(long = "print-rssi")]
    print_rssi: bool,

    #[arg(long = "flood")]
    flood: bool,

    #[arg(long = "ignore", value_parser = clap::value_parser!(u8))]
    ignore: Vec<u8>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let node_name = if args.name.is_empty() {
        format!("Node{}", args.node_id)
    } else {
        args.name
    };

    // DEMO: well-known key for ChaCha20-Poly1305 encryption.
    // All nodes in the demo share this same key. Replace with a
    // secure out-of-band exchanged key for production use.
    let demo_key = Some([0xabu8; 32]);

    let tx_cfg = WfbTxConfig {
        iface: args.iface.clone(),
        stream_id: args.stream_id,
        frame_type: WFB_FRAME_TYPE_DATA,
        mcs_index: 7,
        bandwidth: 20,
        key: demo_key,
    };
    let rx_cfg = WfbRxConfig {
        iface: args.iface,
        stream_id: args.stream_id,
        rcv_buf_size: None,
        ignore_self_injected: true,
        ring_size: 256,
        key: demo_key,
    };

    let mut tx = WfbTx::open(&tx_cfg)?;
    let mut rx = WfbRx::open(&rx_cfg)?;

    let router = Router::new();
    let neighbor_table = Arc::new(wfb_rs::mesh::NeighborTable::new());
    let mut beacon_svc = BeaconService::with_table(args.node_id, neighbor_table.clone());
    let mut routing_svc = RoutingService::new(args.node_id);
    let ack_mgr = AckManager::new();
    let path_router = PathRouter::new(neighbor_table);

    let (stdin_tx, stdin_rx) = mpsc::channel::<String>();
    thread::spawn(move || {
        let stdin = std::io::stdin();
        for line in stdin.lock().lines() {
            if stdin_tx.send(line.unwrap_or_default()).is_err() {
                break;
            }
        }
    });

    let mut recv_buf = vec![0u8; 8192];
    let mut wfb_seq: u32 = 1;
    let mut mesh_seq: u32 = 1;
    let mut last_status = Instant::now();
    let status_interval = Duration::from_secs(15);

    eprintln!("[{node_name}] mesh node started, node_id={}", args.node_id);

    loop {
        match rx.recv(&mut recv_buf, Duration::from_millis(100)) {
            Ok(Some((n, meta))) => {
                if let Some(mut pkt) = wfb_rs::mesh::deserialize_mesh_packet(&recv_buf[..n]) {
                    let src = pkt.get_src();
                    let dst = pkt.get_dst();
                    let pkt_seq = pkt.get_seq();

                    if args.ignore.contains(&src) && pkt.via_node_id == src {
                        if pkt.payload[0] != ACK_MAGIC {
                            continue;
                        }
                    }
                    beacon_svc.handle_inbound(&pkt, meta.rssi[0]);
                    path_router.learn_from_packet(src);
                    if let Some(ogm_fwd) = routing_svc.handle_ogm(&pkt, meta.rssi[0]) {
                        let mut fwd = ogm_fwd;
                        fwd.set_seq(mesh_seq);
                        mesh_seq = mesh_seq.wrapping_add(1);
                        let bytes = router.serialize(&fwd);
                        tx.send(&bytes, wfb_seq)?;
                        wfb_seq = wfb_seq.wrapping_add(1);
                    }

                    if let Some(_) = ack_mgr.handle_ack(&pkt) {
                        continue;
                    }

                    let is_protocol_frame =
                        pkt.payload[0] == BEACON_MAGIC || pkt.payload[0] == ACK_MAGIC;

                    match router.process(&mut pkt, args.node_id) {
                        RoutingAction::Accept => {
                            if !is_protocol_frame {
                                let payload_text = String::from_utf8_lossy(&pkt.payload)
                                    .trim_end_matches('\0')
                                    .to_string();
                                let display_text = if payload_text.is_empty() {
                                    "(empty)".to_string()
                                } else {
                                    payload_text
                                };
                                let via = pkt.via_node_id;
                                let via_str = if via != src {
                                    format!(" via={via}")
                                } else {
                                    String::new()
                                };
                                if args.print_rssi {
                                    println!(
                                        "[{node_name}] RX from={src}{via_str} seq={pkt_seq} rssi={} payload=\"{display_text}\"",
                                        meta.rssi[0]
                                    );
                                } else {
                                    println!(
                                        "[{node_name}] RX from={src}{via_str} seq={pkt_seq} payload=\"{display_text}\""
                                    );
                                }
                            }

                            if dst == args.node_id {
                                let ack_pkt =
                                    AckManager::build_ack(src, pkt_seq, args.node_id, mesh_seq);
                                mesh_seq = mesh_seq.wrapping_add(1);
                                let bytes = router.serialize(&ack_pkt);
                                tx.send(&bytes, wfb_seq)?;
                                wfb_seq = wfb_seq.wrapping_add(1);
                            }
                        }
                        RoutingAction::Forward => {
                            let should_fwd = args.flood
                                || matches!(
                                    path_router.route(pkt.get_dst(), args.node_id, pkt.get_ttl()),
                                    RoutingAction::Forward
                                );
                            if should_fwd {
                                let bytes = router.serialize(&pkt);
                                tx.send(&bytes, wfb_seq)?;
                                wfb_seq = wfb_seq.wrapping_add(1);
                                if args.print_rssi {
                                    let hint = if args.flood { " flood" } else { " routed" };
                                    eprintln!(
                                        "[{node_name}] FWD from={src} dst={dst} via={} seq={pkt_seq} ttl={}{}",
                                        pkt.via_node_id, pkt.get_ttl(), hint,
                                    );
                                }
                            }
                        }
                        RoutingAction::Drop => {}
                    }
                }
            }
            Ok(None) => {}
            Err(e) => eprintln!("[{node_name}] RX error: {e}"),
        }

        if let Some(mut beacon) = beacon_svc.tick() {
            routing_svc.embed_ogm(&mut beacon.payload);
            beacon.set_seq(mesh_seq);
            mesh_seq = mesh_seq.wrapping_add(1);
            let bytes = router.serialize(&beacon);
            tx.send(&bytes, wfb_seq)?;
            wfb_seq = wfb_seq.wrapping_add(1);
        }

        for (payload, dst, ack_seq) in ack_mgr.tick() {
            let mut retry = MeshPacket {
                src_node_id: args.node_id,
                dst_node_id: dst,
                sequence_num: ack_seq,
                ttl: 10,
                via_node_id: args.node_id,
                payload,
            };
            retry.set_seq(ack_seq);
            let bytes = router.serialize(&retry);
            tx.send(&bytes, wfb_seq)?;
            wfb_seq = wfb_seq.wrapping_add(1);
            eprintln!("[{node_name}] RETRY dst={dst} seq={ack_seq}");
        }

        if let Ok(line) = stdin_rx.try_recv() {
            let line = line.trim().to_string();
            if line.is_empty() {
                continue;
            }
            let mut payload = [0u8; 512];

            let dst: u8 = if let Some(rest) = line.strip_prefix('/') {
                if let Some((dst_str, msg)) = rest.split_once(' ') {
                    if let Ok(d) = dst_str.parse() {
                        let msg_bytes = msg.as_bytes();
                        let ml = msg_bytes.len().min(511);
                        payload[..ml].copy_from_slice(&msg_bytes[..ml]);
                        d
                    } else {
                        eprintln!("[{node_name}] usage: /<dst_id> <message>");
                        continue;
                    }
                } else {
                    eprintln!("[{node_name}] usage: /<dst_id> <message>");
                    continue;
                }
            } else {
                let text_bytes = line.as_bytes();
                let copy_len = text_bytes.len().min(511);
                payload[..copy_len].copy_from_slice(&text_bytes[..copy_len]);
                BROADCAST_NODE_ID
            };

            let pkt = MeshPacket {
                src_node_id: args.node_id,
                dst_node_id: dst,
                sequence_num: mesh_seq,
                ttl: 10,
                via_node_id: args.node_id,
                payload,
            };
            mesh_seq = mesh_seq.wrapping_add(1);
            let bytes = router.serialize(&pkt);
            tx.send(&bytes, wfb_seq)?;
            wfb_seq = wfb_seq.wrapping_add(1);

            if dst != BROADCAST_NODE_ID {
                ack_mgr.register(dst, pkt.get_seq(), &payload);
            }

            if dst == BROADCAST_NODE_ID {
                println!("[{node_name}] TX broadcast: \"{line}\"");
            } else {
                println!("[{node_name}] TX to={dst}: \"{line}\"");
            }
        }

        path_router.evict_stale();
        routing_svc.evict_stale();

        if last_status.elapsed() >= status_interval {
            let neighbors = beacon_svc.table().snapshot();
            if neighbors.is_empty() {
                eprintln!("[{node_name}] status: no neighbors");
            } else {
                let desc: Vec<String> = neighbors
                    .iter()
                    .map(|n| format!("Node{}({}dBm)", n.node_id, n.rssi))
                    .collect();
                eprintln!("[{node_name}] status: neighbors=[{}]", desc.join(", "));
            }
            let routes = routing_svc
                .table()
                .read()
                .map(|t| t.snapshot())
                .unwrap_or_default();
            if !routes.is_empty() {
                let route_desc: Vec<String> = routes
                    .iter()
                    .map(|r| {
                        format!(
                            "dst={} via={} metric={}dBm hops={}",
                            r.destination, r.nexthop, r.metric, r.hop_count
                        )
                    })
                    .collect();
                eprintln!("[{node_name}] routes=[{}]", route_desc.join(", "));
            }
            last_status = Instant::now();
        }
    }
}
