# Coverage Demo — State Engine

## 1. High-level overview

The simulation runs a fixed-rate tick loop. Each tick has five sequential phases.

```mermaid
flowchart LR
    A([tick starts]) --> B[Move nodes]
    B --> C[Inject data\nevery 20 ticks]
    C --> D[Collect outboxes\nall_tx]
    D --> E[ALOHA channel\ndeliver]
    E --> F[Step each\nNodeActor]
    F --> G([tick ends])

    style D fill:#2a4,color:#fff
    style E fill:#44a,color:#fff
    style F fill:#a42,color:#fff
```

Three components own the logic — click their sub-diagram for detail:

| Component | Owns | Sub-diagram |
|---|---|---|
| `CoverageSim` | Move, inject, coverage map | §2 Relay positioning |
| `SimulatedChannel` | ALOHA collision model | §3 Channel delivery |
| `NodeActor` | Beacon emit, packet routing | §4 Packet pipeline, §5 Forward policy |

---

## 2. Relay positioning (Improved mode)

Relay nodes (ids 4 and 7) move toward the midpoint of the two ctrl nodes, offset perpendicularly so they are each independently within RF range of both endpoints.

```mermaid
flowchart TD
    A{Improved mode?} -- no --> B[AutoMover wanders]
    A -- yes --> C{Relay node?}
    C -- no --> B
    C -- yes --> D[Compute midpoint\nmid = p0 + p1 / 2]
    D --> E[Compute perp offset\ndir = p1-p0 normalized\nperp = rotate 90°]
    E --> F[id==4 → mid + perp×60\nid==7 → mid − perp×60]
    F --> G[move_toward target\nspeed 2 units/tick]
    G --> H{In bounds?}
    H -- no --> I[Clamp to 20–980 × 20–780]
    H -- yes --> J([done])
    I --> J
```

> RF range ≈ 447 units. Midpoint ± 60 perp puts each relay ~330–400 units from both ctrl nodes — safely inside range.

---

## 3. ALOHA channel delivery

Runs once per tick after outboxes are collected. Models 802.11 monitor-mode: no carrier sense, any simultaneous transmission is an interferer.

```mermaid
flowchart TD
    A([for each sender → receiver pair]) --> B{rssi > noise_floor?}
    B -- no --> Z([skip])
    B -- yes --> C[Count interferers\nother senders in range\nof this receiver]
    C --> D{interferers == 0?}
    D -- yes --> E[drop_prob = 0]
    D -- no --> F[drop_prob = 1 − 1 / interferers+1]
    F --> G{rand < drop_prob?}
    E --> H([deliver packet])
    G -- yes --> Y([congestion drop])
    G -- no --> H
```

| Simultaneous senders | Drop probability |
|---|---|
| 1 (only sender) | 0% |
| 2 | 50% |
| 3 | 67% |
| 10 (full flood) | 90% |

---

## 4. NodeActor — packet processing pipeline

Runs once per tick for each node. Beacon emission happens first, then every packet in the inbox goes through this pipeline in order.

```mermaid
flowchart TD
    T{tick ≥ next_beacon_tick?} -- yes --> TB[Emit beacon\nnext_beacon_tick += 10]
    T -- no --> P
    TB --> P([for each packet in inbox])

    P --> A{payload\ntype?}
    A -- BEACON --> B[neighbors src = tick\ncontinue]
    A -- ACK --> C[skip silently\ncontinue]
    A -- data --> D{Dedup:\nsrc+seq seen?}

    D -- duplicate --> E[dup_dropped++\ncontinue]
    D -- first time --> F{dst == self?}

    F -- yes --> G[delivered.push\ncontinue]
    F -- no --> H{ttl ≤ 1?}

    H -- yes --> I[ttl_dropped++\ncontinue]
    H -- no --> J[Apply ForwardPolicy\nsee §5]

    J -- forward --> K[ttl--\ntransmit.push]
    J -- suppress --> L[suppressed++\ncontinue]

    K --> P
    B --> P
    C --> P
    E --> P
    G --> P
    I --> P
    L --> P
```

---

## 5. ForwardPolicy — routing decision

Applied at the last gate in §4. Policy is determined by node role × routing mode.

```mermaid
flowchart LR
    subgraph Standard mode
        S1([any node]) --> S2[AlwaysForward\nflood everything]
    end

    subgraph Improved mode
        I1([Relay node]) --> I2[AlwaysForward\nrelay backbone]
        I3([Coverage node]) --> I4[NeverForward\nmission zone only]
        I5([Controllable node]) --> I6[NeverForward\nuser-controlled]
    end

    subgraph Effect
        E1[Standard: ~10 senders\nALOHA drop ~90%\ndelivery ~10%]
        E2[Improved: 2 relay senders\nALOHA drop ~50% each\nP at least one delivers = 75%]
    end

    Standard mode --> E1
    Improved mode --> E2
```

> **Why NeverForward beats OnlyIfHeardSource:** Coverage nodes near the source DO hear its beacon, so `OnlyIfHeardSource` still lets them forward — creating 4-5 simultaneous senders. `NeverForward` enforces exactly 2 senders (the two relay nodes), which is the minimum for redundancy.
