# Project Constraints & Architecture (Rust Edition)

## Core Beliefs
- We prioritize memory safety and thread safety via Rust's strict ownership model, compile-time borrowing rules, and explicit lifetimes.
- Low-level network interaction is driven by the `wfb_rs` foundation, decoupling raw 802.11 monitor-mode frame pipelines from the concurrent routing logic.
- Every logical change MUST include a corresponding unit test (`#[test]`).

## Technical Guardrails
- **Safe Code Only:** Zero `unsafe` blocks allowed in the mesh routing application. Rely purely on safe references, standard smart pointers (`Arc`, `Box`), and thread-safe synchronization (`Mutex`, `RwLock`).
- **Zero-Copy Parsing:** Use byte slices (`&[u8]`) and memory-aligned, bit-stable packet frames utilizing `#[repr(C, packed)]` to overlay headers directly onto inbound buffers.
- **Idiomatic Rust:** Enforce strict error handling via `Result` and `Option` wrappers. Explicitly ban `.unwrap()` or `panic!` macros in processing threads to guarantee high-availability mesh uptime.

## Workflow Harness
1. **Plan Phase:** Analyze local crates, traits, and logical layouts. Do not edit yet.
2. **Build Phase:** Implement functional logic in small, iterative changes.
3. **Verify Phase:** Validate compile-time safety and contract adherence immediately using `cargo check` and `cargo test`.
4. **Privilege & Capability Phase:** Apply necessary Linux networking capabilities to the built artifact before execution to test raw frames without building as root:
   ```bash
   cargo build --examples
   sudo setcap cap_net_raw,cap_net_admin=eip ./target/debug/examples/simple_txrx
    ```
5. **Sanity Check:** Execute the binary via the designated interface link (wlxfc221c50099d) and closely evaluate for memory leaks, socket bounds issues, or frame drop storms.
