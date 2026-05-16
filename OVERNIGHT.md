@sisyphus You are our autonomous overnight Lead Systems Engineer. Your mission is to autonomously design, implement, test, and commit our entire multi-hop Mesh Layer backlog on top of `wfb_rs`. 

You have full authority to execute bash commands, create branches, run compiler checks, and self-correct errors. Follow the structural requirements in `AGENTS.md` (Safe Rust only, zero-copy, packed memory layouts, no raw unwrap panics).

### Your Core State Machine Loop:
For each feature in the backlog below, you must strictly follow this lifecycle:
1. Create and checkout a dedicated feature branch (`git checkout -b feature/<name>`).
2. Implement the requested logic cleanly.
3. Run `cargo check` and `cargo test`.
4. If compilation or tests fail, analyze the error output, self-correct the source code, and re-test until it passes. (Limit self-repair cycles to 3 attempts per feature).
5. Once passing, commit the feature (`git add . && git commit -m "feat: <description>"`).
6. Checkout our baseline branch (`git checkout sprint/overnight-master`), merge the feature branch cleanly, and delete the feature branch.
7. Move immediately to the next feature in the list. If a feature completely fails its repair cycles, run `git add . && git stash`, return to the baseline branch, and log the failure before skipping to the next feature.

### The Feature Backlog:

#### Feature 1: `mesh-protocol`
- Target file: `src/mesh/protocol.rs`
- Task: Define a packed binary mesh packet layout using `#[repr(C, packed)]`. It must contain: `src_node_id` (u8), `dst_node_id` (u8), `sequence_num` (u32), `ttl` (u8), and a fixed-size `payload` buffer (`[u8; 512]`). 
- Verification: Write a unit test verifying that the memory size of the struct matches the exact expected byte width perfectly.

#### Feature 2: `deduplication-cache`
- Target file: `src/mesh/router.rs`
- Task: Build a thread-safe sliding history window cache. Use a `HashSet` wrapped in an `Arc<Mutex<>>` or `RwLock`. 
- Logic: When a packet is parsed, extract the `(src_node_id, sequence_num)` tuple. If it exists in the cache, drop the packet instantly to prevent network flood routing storms. If new, insert it.
- Verification: Include a unit test initializing the cache and passing an identical packet footprint twice, proving the second attempt returns a drop/skip status.

#### Feature 3: `forwarding-engine`
- Target file: `src/mesh/router.rs`
- Task: Implement the multi-hop routing logic inside your receiving loop block.
- Logic: If an inbound frame's `dst_node_id` is not equal to our local node ID and `dst_node_id` is not 255 (broadcast), check the `ttl`. If `ttl > 1`, decrement the `ttl` field directly inside the packed header, re-serialize, and pass the updated buffer back out of the `wfb_rs` Tx handle to forward it.
- Verification: Write a unit test that feeds a packet with `dst_node_id = 99` and `ttl = 4` into the router logic, verifying that the emitted forwarding frame leaves with `ttl = 3`.

#### Feature 4: `telemetry-payload`
- Target file: `src/mesh/protocol.rs`
- Task: Define a 12-byte application payload layout named `DroneState`. It must contain `lat` (f32), `lon` (f32), `alt` (f32), and a `battery` status bitmask (u16) packed safely. 
- Logic: Provide a clean helper method to cast or safely map this struct directly into and out of the primary 512-byte mesh frame payload buffer.

### Critical Execution Rule:
Satisfy our OmO Comment Policy Hook: Do NOT generate verbose block comments, obvious inline explanations, or unnecessary docstrings. Keep the codebase completely clean, professional, and self-documenting.

Initialize the baseline branch `sprint/overnight-master` right now from your current state, and begin executing Feature 1. Do not stop until the entire backlog is processed or an unrecoverable Git state is reached. Run completely autonomously. If you reach the end of the feature list, read REQUIREMENTS.md, and plan out 3 further features based on the requirements, together with the knowledge that we're building a resilient drone mesh networking stack.
