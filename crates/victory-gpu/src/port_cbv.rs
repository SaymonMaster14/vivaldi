//! Renderer port #5: the title's constant buffers read by the card where the
//! title has them (`VICTORY_PORT_CBV=1`, off by default; read in [`on`]).
//!
//! What the console allows: a constant buffer anywhere on 16 bytes. What
//! D3D12 asks: a constant buffer view on 256. So the layer made every
//! constant buffer a draw's tables name afresh at each submission: a copy of
//! its bytes (out of title memory, on the CPU) into upload memory of its own
//! on 256, and a view of that ([`crate::draw`]'s tables, `defer_constants`):
//! ~25,000 a frame of the city, ~10 MB, plus GPU card-copy steps on the
//! submitting thread.
//!
//! What is done here instead: shaders are translated to read constant buffers
//! as raw bytes (`victory_shader::emit::constants_raw`): a table's through
//! the raw twin of its slot, a root one as a root SRV. A raw view starts on 16
//! bytes, a root SRV on 4. So a constant buffer of a table in a title buffer's
//! host copy (either in place via `VICTORY_PORT_CONSTANTS=1`, or in a fast
//! card-VRAM shadow via `VICTORY_PORT_CBV_CARD=1`, default on) is bound as a
//! raw view of that buffer directly, eliminating all per-draw scratch fills
//! and card copy steps while keeping discrete-GPU reads in fast GDDR6 VRAM.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Whether renderer port #5 is on: the shaders' side
/// (`victory_shader::emit::constants_raw`) and the host's views follow the
/// same switch.
pub(crate) fn on() -> bool {
    victory_shader::emit::constants_raw()
}

/// Whether a table's constant buffer in title memory is given to the card
/// directly via raw view (on with the port; `VICTORY_PORT_CBV_PLACE=0`: copied
/// as before, and read through the raw twin all the same).
pub(crate) fn in_place_on() -> bool {
    on() && crate::toggled!("VICTORY_PORT_CBV_PLACE")
}

/// Whether non-in-place shadow buffers (e.g. fast discrete-GPU VRAM copies)
/// also bind constant buffers directly as raw views with page-coalesced
/// refreshes (`VICTORY_PORT_CBV_CARD=0` restricts direct binding to in-place
/// shadows only).
pub(crate) fn card_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    on() && *ON.get_or_init(|| std::env::var_os("VICTORY_PORT_CBV_CARD").is_none_or(|v| v != "0"))
}

/// Since the last line:
/// 0: tables' constant buffers in place, 1: their bytes;
/// 2: tables' constant buffers in card/shadow copies, 3: their bytes;
/// 4: copied as before because not in a shadow, 5: because not on 16 bytes;
/// 6: title slots' constant buffers whose twin is a raw view.
static STATS: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];

/// A table's constant buffer of `size` bytes was given in place.
pub(crate) fn in_place(size: u32) {
    STATS[0].fetch_add(1, Relaxed);
    STATS[1].fetch_add(u64::from(size), Relaxed);
}

/// A table's constant buffer of `size` bytes was bound directly into its shadow
/// buffer (e.g. fast GDDR6 VRAM copy) with page-coalesced refresh.
pub(crate) fn in_card(size: u32) {
    STATS[2].fetch_add(1, Relaxed);
    STATS[3].fetch_add(u64::from(size), Relaxed);
}

/// A table's constant buffer was copied as before: `aligned` false when it
/// is in a shadow but not on 16 bytes.
pub(crate) fn copied(aligned: bool) {
    STATS[if aligned { 4 } else { 5 }].fetch_add(1, Relaxed);
}

/// A title slot's constant buffer view got a raw twin.
pub(crate) fn twinned() {
    STATS[6].fetch_add(1, Relaxed);
}

/// Whether a constant buffer at host address `gpu` can be a raw view of
/// those bytes: on 16 bytes.
pub(crate) fn raw_ok(gpu: u64) -> bool {
    gpu.is_multiple_of(16)
}

/// For the frame-rate line.
pub(crate) fn log(frames: f64) {
    if !on() {
        return;
    }
    let s: Vec<f64> = STATS.iter().map(|s| s.swap(0, Relaxed) as f64 / frames.max(1e-9)).collect();
    tracing::info!(
        "renderer port 5 (VICTORY_PORT_CBV=1) per frame: {:.0} in place ({:.1} KB), {:.0} in card shadow ({:.1} KB, zero fill/copy); \
         copied as before: {:.0} not in shadow, {:.0} not on 16 bytes; {:.0} title slots' constant buffers with a raw twin",
        s[0],
        s[1] / 1024.0,
        s[2],
        s[3] / 1024.0,
        s[4],
        s[5],
        s[6],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_views_need_sixteen_bytes() {
        assert!(raw_ok(0x3500_0010));
        assert!(raw_ok(0x3500_0100));
        assert!(!raw_ok(0x3500_0008));
        assert!(!raw_ok(0x3500_0004));
    }
}
