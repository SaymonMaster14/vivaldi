# Vivaldi

A fork of [VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA)
(built on [foxhound](https://github.com/readmet3xt-lab/foxhound) and
[VIctory](https://github.com/Marvisak/VIctory)), a compatibility layer that
runs an Xbox Series title natively on Windows from files **you** supply —
specifically engineered and tuned for **8 GB NVIDIA GeForce RTX GPUs** and
**16 GB RAM** systems.

> **This repository contains no game files, code or assets.** You need your
> own legally obtained dump of the title's Xbox Series build v1.0.2.1. It is
> not affiliated with or endorsed by the title's developer or publisher, nor by
> NVIDIA. See [docs/asset-policy.md](docs/asset-policy.md).

## Test system

All measurements, profiling and visual verification in this repository were
conducted on one mid-range PC:

| Component | Specification |
|---|---|
| **GPU** | NVIDIA GeForce RTX 4060 8 GB GDDR6 (PCIe 4.0 x8, Resizable BAR 8 GiB, 272 GB/s, Driver 610.47) |
| **CPU** | AMD Ryzen 7 5700X (8 cores / 16 threads) |
| **RAM** | 16 GB DDR4 |
| **OS** | Windows 11 x64 (Hardware-Accelerated GPU Scheduling enabled) |
| **Storage** | NVMe SSD |
| **Target build** | Xbox Series build v1.0.2.1 (Series S & Series X profiles) |

## Milestones & what Vivaldi achieves

Running a next-generation Xbox Series build inside **8 GB VRAM** and **16 GB
system RAM** over a **PCIe 4.0 x8** link exposes bottlenecks that 12–24 GB GPUs
and 32–64 GB workstations rarely hit: VRAM budget exhaustion, texture eviction
thrashing, PCIe bus stalls when buffers are placed in system memory, and
descriptor-slot lock stalls on high-draw scenes.

Vivaldi tackles these directly, measuring every change on real gameplay frames
and verifying visual fidelity pixel-by-pixel with diagnostic frame captures:

### 1. Native NVIDIA 1M-heap Zero-Copy Raw CBV (`VICTORY_PORT_CBV=1`)
- **Problem:** The console allows 16-byte-aligned constant buffers; D3D12 CBVs
  require 256-byte alignment. By default, the layer copies ~25,000–29,000
  constant buffers (~11.5–13.5 MB) per frame into scratch upload buffers and
  plans thousands of card-copy steps on the submitting thread (`6–10 ms`
  planning + `6–7 ms` card copies). Furthermore, upstream Renderer Port 5
  relied on 4M-slot raw-twin descriptor heaps (`raw_twins=true`, AMD only) and
  system-RAM in-place heaps (`VICTORY_PORT_CONSTANTS=1`), which stall PCIe 4.0
  x8 NVIDIA GPUs by ~50 ms/frame when skinning reads cross the bus.
- **Solution (`VICTORY_PORT_CBV=1` + `VICTORY_PORT_CBV_CARD=1`):**
  - Extended shader lowering (`victory-shader`) and descriptor creation
    (`descriptor/host.rs`) to emit and bind 16-byte-aligned **raw SRVs
    directly in-slot** when `raw_views() == 0` (NVIDIA's 1,000,000-view D3D12
    heap cap), while preserving full twin-heap compatibility on AMD.
  - Bound constant buffers directly into existing **272 GB/s GDDR6 card shadow
    buffers** with **4 KiB page-coalesced write-watch refreshes** — zero CPU
    constant fills, zero scratch allocations, and zero PCIe x8 skinning stalls.
- **Measured result:** `24,800–29,100` constant buffers/frame (`11.4–13.5 MB`)
  bound directly in GDDR6 VRAM (`0` not-in-shadow fallbacks), cutting
  card-step planning from **`6.3–9.9 ms` down to `0.1–0.2 ms`**, dropping
  clean submitting-thread preparation from **`50–54 ms` down to `41.1 ms`**,
  and keeping GPU busyness up to **96–100%**.

### 2. Upstream Sync, Stall Elimination & Parallel Refresh Planning
- **Submission-lock stall fix (`VICTORY_DYNAMIC_WAIT`, default ON — ported from `fxceless/victory-fork`):** When high-draw outdoor scenes (11k–13k draws/frame) run low on dynamic descriptor slots, draws wait on the landing condvar without taking the submission lock, dropping submission-lock stalls from `12–20 ms` to **`0.0 ms`**.
- **Parallel `nothing_new` refresh planning (`VICTORY_WIDE_PLAN`, default ON):** Offloads `nothing_new` checks in `refresh_front` and `flush_all` to the worker pool starting at 4 spans (instead of 256), parallelizing **99.9%** of buffer refreshes (`9,319 of 9,330` on worker threads) and cutting refresh overhead down to **`9.6–12.6 ms`**.
- **Background 64 KiB buffer pool (`ahead.rs`, `VICTORY_BUFFERS_AHEAD=4096` — ported from `foxhound v0.2.0-pre.2`):** Pre-allocates 4,096 × 64 KiB shared + card buffers on a background thread, removing 2.8 s scene-cut stalls and streaming hitches.
- **Placed-copy read redirection (`VICTORY_PLACED_READS`, default ON — ported from `foxhound v0.2.0-pre.2`):** Eliminates `BEHIND_PLACED` refused card-step waits (`0.00` refused submissions/frame).
- **Deterministic static sampler order (`pipeline/samplers.rs` — ported from `foxhound v0.2.0-pre.2`):** Primes static samplers before Streamline/DLSS initialization so NVIDIA driver pipeline caches hit reliably without black-material regressions.
- **Shader & rendering fixes:** Merged `VIctory-NVIDIA` PR #30 (NVIDIA wave32 2-D compute thread ticket `VICTORY_THREAD_TICKET`), ported `foxhound` cloud tile sort (`LdsOrder::looped`) and LDS bounds clamping (`VICTORY_LDS_BOUNDS`), plus `VICTORY_VRAM_BUDGET_MB` for strict 8 GB VRAM ceilings.

### 3. Dual-Target Visual & Performance Profiles on 8 GB VRAM
- **Series S Playable Profile (`1080p`, DLSS Quality/Balanced Preset K + DLSS 3 FG 2×):**
  - **15.4–21.2 real FPS** (~**31–42+ FPS** with DLSS 3 Frame Generation 2×) at **DLSS Quality Preset K** and **16.5–22.1 real FPS** (~**33–44+ FPS** with FG 2×) at **DLSS Balanced Preset K** — crisp shadows (`VICTORY_SHADOW_RATE=1`), specular reflections (`VICTORY_AMBIENT_SPECULAR=1`), ambient occlusion (`VICTORY_AMBIENT_SHADE=0.8,0.5`), and zero dark-room crush (`VICTORY_AMBIENT_FLOOR=1.5`), verified pixel-by-pixel.
  - Eliminated **22 GB/7 min texture-eviction thrashing** by preserving smart VRAM-budget eviction (`VICTORY_TEXTURE_CATCHUP=0`, `VICTORY_TEXTURE_ROOM_PERCENT=87`, `VICTORY_CARD_ROOM_FOR_TARGETS_MB=1100`, `VICTORY_CARD_BUFFERS_MB=1280`), keeping Peak VRAM safely around **6.7–6.9 GB** on an 8 GB card.
- **Xbox Series X Full-Fidelity Profile (`2560×1440`, DLSS Quality Preset K + Real BVH RTGI):**
  - Ported `VICTORY_AMBIENT_RT=<least>,<most>[,<level>]` (from `VIctory-7900XTX`) and added `VICTORY_AMBIENT_FLOOR` to stabilize real hardware-accelerated BVH Ray-Traced Global Illumination (`VICTORY_BVH_BUILDER=1`) indoors and outdoors on 8 GB VRAM without pitch-black rooms or dark water tiles (`VICTORY_WATER_LIGHT=0`).

### 4. 8 GB / 16 GB Stability & CPU Scaling Improvements
- **`VICTORY_WIDE_THREADS=<2..=14>`:** Configurable refresh worker pool to match 8C/16T Ryzen CPUs (`VICTORY_THIN_THREADS=12`, `VICTORY_UNDER_THREADS=8`, `VICTORY_LAND_THREADS=6`, `VICTORY_WIDE_THREADS=6`).
- **Views-lock stall cap (`draw.rs`):** Reduced `!room` descriptor refusal cap from `1024/256` to `64/32`, eliminating 43-second lock stalls under heavy streaming.
- **`VICTORY_TEXTURE_MAX_DIM`:** Optional maximum texture dimension clamp for tight-VRAM experiments (`resource.rs`, `texture.rs`).
- **Thin LTO (`lto = "thin"`):** Enabled in `[profile.release]` for faster hot CPU loops across crate boundaries.
- **Strict visual safety:** Verified and documented regressions to avoid on RTX 4060 (`VICTORY_SMART_BARRIERS=0`, `VICTORY_WATER_LIGHT=0`, `VICTORY_SHADOW_RATE=1`, no `ultraperformance` DLSS NaN blotches, no system-RAM `PORT_CONSTANTS=1` / `INPLACE=1` PCIe x8 stalls).

### 5. Wave 4 — Zero-Recompile Launch, Tier-0 Cold Compile, Resizable BAR & Lock-Free Dirty Checks
- **Static-sampler `pipelines.bin` caching (default ON when `samplers::on()`):** Because `pipeline/samplers.rs` primes all 24 static samplers in fixed deterministic order before Streamline/DLSS and any PSO creation, static-sampler pipelines are now cached in `pipelines.bin` without LUT/sampler mismatch. Cuts warm-launch compiles from **`made=1,600–1,766` down to `made=0, loaded=3,310`** in ~4 s wall time (verified in full 1080p diagnostic captures).
- **Memory-gated, affinity-pinned, gameplay-throttled pipeline scheduler (`pipeline/make.rs`):** Pins non-screen compiler workers to upper logical cores (`VICTORY_PIPELINE_AFFINITY=1`, mask `0xFFF0` on 16T CPUs), caps background Tier-1 concurrency during 3D gameplay (`VICTORY_PIPELINE_GAMEPLAY_WORKERS=2`), and gates Tier-1 compiles on available physical RAM (`VICTORY_PIPELINE_MIN_FREE_MB=500`) to prevent 16 GB page-file thrashing.
- **DXIL `DisableOptimizations` (`0x1`) Tier-0 + Tier-1 hot-swap (`VICTORY_TIER0=1`):** Empirically measured on the 8 slowest p99 cold PSOs on RTX 4060 (`nvwgf2umx.dll`): setting `ShaderFlags::DISABLE_OPTIMIZATIONS = 0x1` cuts cold compile wall time from **`37.2 s` (`35,118 ms`) down to `3.0 s` (`2,019 ms`, `8/8 OK`)**, reducing individual 2–5 s shaders to **`12–42 ms` (118×–162× faster)**. Enabling `VICTORY_SHADER_OPT=127` (4-dword vectorized loads) also cuts full-opt compile time by **-18% total (-46% on the 11.5 s worst PSO)**.
- **Resizable BAR write-combined buffers (`VICTORY_WC_BAR=1`):** Places write-combined shadow buffers directly in `D3D12_HEAP_TYPE_GPU_UPLOAD` (8 GiB BAR1 on RTX 4060), cutting GPU compare passes by **-94% (`393 → 25/frame`)**, reducing GPU-to-CPU readback wait from `15–25 ms` to **`6.3–9.5 ms`**, and reclaiming **+200 MB** of 16 GB host RAM.
- **Lock-free dirty-page `AheadSnapshot` (`VICTORY_DIRTY_FAST=1`, default ON):** Snapshots `Journal::ahead` and recent dirty pages once per flush (`watch.rs`) and adds lock-free `Shadow::clean_whole` + `Shadow::pending_count` (`shadow.rs`), eliminating thousands of per-span mutex/RwLock acquisitions and `BTreeMap` walks.
- **Full-resolution 1080p diagnostic captures (`VICTORY_CAPTURE_FULL=1`) & calibrated lighting:** Captures native 1920×1080 PNGs (`capture.rs`) and pairs `VICTORY_AMBIENT_ONCE=1` + `VICTORY_AMBIENT=0.65–0.75` + `VICTORY_AMBIENT_SPECULAR=0.30–0.35` + `VICTORY_AMBIENT_SPECULAR_ALPHA=1` (no artificial `AMBIENT_FLOOR=1.5` washout).

## Where it stands (measured on RTX 4060 8 GB / Ryzen 7 5700X / 16 GB RAM)

| Milestone / Scenario | Real FPS (rendered) | Displayed FPS (DLSS 3 FG 2×) | Peak VRAM | Notes |
|---|---|---|---|---|
| **Series S 1080p — DLSS Quality Preset K (Wave 4)** | **16.5–21.2 fps** (steady ~17–19) | **33–42+ fps** | ~6.8–7.0 GB | **`made=0, loaded=3,310`**, GPU **98.2–99.5% busy**, `copying back 6.3–7.5 ms`, `MinFreeRAM 273 MB` |
| **Series S 1080p — DLSS Balanced Preset K (Wave 4)** | **16.9–22.1 fps** | **34–44+ fps** | ~6.8–6.98 GB | **`AvgGPUUtil 97.7%`**, `MinFreeRAM 330 MB`, `-94%` GPU compare passes via Resizable BAR |
| **Series X 2560×1440 (DLSS Quality K + Real BVH RTGI)** | Fidelity showcase | Off (native RTGI) | ~7.5 GB | Pixel-verified Series X lighting, reflections & shadows |
| **Baseline before Vivaldi (Series S 1080p)** | ~13–16 fps | ~26–32 fps | ~7.0 GB | Submitting thread `50–54 ms`, `6–10 ms` card planning, `12–20 ms` lock stalls, ~1,700 compiles/boot |

### Active roadmap (next milestones)
- Eliminate double-translation in `VICTORY_TIER0=1` (emit Tier-0 + Tier-1 DXIL from a single IR pass) so 100% cold launches reach playable gameplay in seconds with zero warmup.
- Translator IR shrink (if-conversion of small side-effect-free hammocks, typed `float` phis, `VICTORY_SHADER_OPT=127` default) to cut both cold compile time and GPU shader execution time.
- Porting full `VICTORY_PORT_GUARD` shared read/write page-guard locking and selective sub-buffer zero-copy for the 174 MB unified buffer.

## How to run it

### Requirements
- Windows 10 or 11 (x64) with Hardware-Accelerated GPU Scheduling (HAGS) on
- CPU with AVX2 (8+ threads recommended), 16 GB+ RAM, NVMe SSD
- NVIDIA GeForce RTX GPU (RTX 40 series or newer for DLSS 3 Frame Generation)
- [Rust](https://rustup.rs) and Visual Studio Build Tools ("Desktop development
  with C++")
- **Your own dump** of the title's Xbox Series build v1.0.2.1 (folder containing
  `game_scarlett_master.exe`)

### Build & warm up

```powershell
git clone https://github.com/SaymonMaster14/vivaldi
cd vivaldi
.\Get-NVIDIA-DLSS.cmd
cargo xtask policy
cargo build --release --bin victory
```

Pre-warm the shader and pipeline cache once before your first play session
(use the same switches you play with, e.g. `VICTORY_EARLY_DEPTH=1` and
`VICTORY_PORT_CBV=1`):

```powershell
$env:VICTORY_GAME_DIR = "C:/Path/To/YourDump"
$env:VICTORY_EARLY_DEPTH = "1"
$env:VICTORY_PORT_CBV = "1"
.\target\release\victory.exe warm --used --jobs 8
```

Then launch via `scripts\play-nvidia.ps1`:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\play-nvidia.ps1 -Exe 'C:\Path\To\YourDump\game_scarlett_master.exe' -SeriesS -FrameGen -More @{ VICTORY_PORT_CBV = '1' }
```

### In-game keys
- **F1** — live settings menu (DLSS mode, Frame Generation, console profile,
  lighting & speed switches).
- **F3** — live stats overlay (real FPS, Frame Generation FPS, draws, GPU/CPU
  timings, VRAM & RAM).

## Documentation

- [docs/README-foxhound.md](docs/README-foxhound.md) — foxhound base guide &
  switches.
- [docs/architecture.md](docs/architecture.md) — layer architecture.
- [docs/findings.md](docs/findings.md) — measured engineering notes.
- [docs/dlss.md](docs/dlss.md) — NVIDIA Streamline DLSS & Frame Generation.
- [docs/fork-ray-tracing.md](docs/fork-ray-tracing.md) — BVH ray tracing &
  ambient light estimation.
- [docs/asset-policy.md](docs/asset-policy.md) — strict zero-asset repository
  policy (`cargo xtask policy`).

## Credits

Vivaldi stands on the shoulders of an extraordinary open-source community; full
git history is preserved:

- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and
  contributors — the core loader, HLE services, D3D12 backend and shader
  recompiler.
- **[foxhound](https://github.com/readmet3xt-lab/foxhound)** by readmet3xt-lab
  — the high-performance base renderer, Series X 1440p path, Streamline DLSS
  and card-side compare pipeline.
- **[VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA)** by
  trustno1-coder and contributors — NVIDIA RTX tuning, live F1 menu, F3 stats
  panel, Frame Generation controls and water-light switch.
- **[VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX)** by
  avatarmanz — Renderer Port 5 (`VICTORY_PORT_CBV`) architecture, RTGI ambient
  clamp (`VICTORY_AMBIENT_RT`) and zero-copy research.
- **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)**,
  **[Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD)**,
  **[DexNom/VIctory](https://github.com/DexNom/VIctory)**,
  **[codec-d/cool_fox](https://github.com/codec-d/cool_fox)** and the broader
  community.
- NVIDIA Streamline, DLSS and Reflex belong to NVIDIA and are loaded at run
  time from user-supplied files.

## License

GPL-3.0-or-later, matching VIctory, foxhound and VIctory-NVIDIA. See
[LICENSE](LICENSE) and [docs/asset-policy.md](docs/asset-policy.md).
