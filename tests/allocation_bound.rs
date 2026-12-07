use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use justjp2::marker::*;
use justjp2::stream::VecWriter;
use justjp2::Jp2Error;

struct Counting;

static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static SERIAL: Mutex<()> = Mutex::new(());

fn grow(size: usize) {
    let now = CURRENT.fetch_add(size, Ordering::SeqCst) + size;
    PEAK.fetch_max(now, Ordering::SeqCst);
}

// SAFETY: every call is passed to the system allocator unchanged; only the
// byte counts are recorded.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        grow(layout.size());
        System.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        grow(layout.size());
        System.alloc_zeroed(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        CURRENT.fetch_sub(layout.size(), Ordering::SeqCst);
        System.dealloc(ptr, layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        grow(new_size);
        CURRENT.fetch_sub(layout.size(), Ordering::SeqCst);
        System.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn peak_while(decode: impl FnOnce()) -> usize {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let base = CURRENT.load(Ordering::SeqCst);
    PEAK.store(base, Ordering::SeqCst);
    decode();
    PEAK.load(Ordering::SeqCst) - base
}

const MB: usize = 1 << 20;

fn codestream(size: u32, cblk_exp: u8, precinct_sizes: Vec<u8>) -> Vec<u8> {
    let mut w = VecWriter::new();
    w.write_u16_be(SOC);
    write_siz(
        &mut w,
        &SizMarker {
            profile: 0,
            width: size,
            height: size,
            x_offset: 0,
            y_offset: 0,
            tile_width: size,
            tile_height: size,
            tile_x_offset: 0,
            tile_y_offset: 0,
            num_comps: 1,
            comps: vec![SizComp {
                precision: 7,
                dx: 1,
                dy: 1,
            }],
        },
    );
    write_cod(
        &mut w,
        &CodMarker {
            coding_style: u8::from(!precinct_sizes.is_empty()),
            prog_order: 0,
            num_layers: 1,
            mct: 0,
            num_decomp: 0,
            cblk_width_exp: cblk_exp,
            cblk_height_exp: cblk_exp,
            cblk_style: 0,
            transform: 1,
            precinct_sizes,
        },
    );
    write_qcd(
        &mut w,
        &QcdMarker {
            quant_style: 2 << 5,
            stepsizes: vec![8 << 3],
        },
    );
    let body = [0u8; 4];
    write_sot(
        &mut w,
        &SotMarker {
            tile_index: 0,
            tile_part_len: 14 + body.len() as u32,
            tile_part_no: 0,
            num_tile_parts: 1,
        },
    );
    w.write_u16_be(SOD);
    w.write_bytes(&body);
    w.write_u16_be(EOC);
    w.into_vec()
}

#[test]
fn a_precinct_per_sample_is_refused_before_the_precincts_are_allocated() {
    let data = codestream(2048, 4, vec![0x00]);
    let mut result = None;
    let peak = peak_while(|| result = Some(justjp2::decode(&data)));
    assert!(
        matches!(result, Some(Err(Jp2Error::InvalidData(ref m))) if m.contains("packets")),
        "{result:?}"
    );
    assert!(peak < 32 * MB, "peak {} MB", peak / MB);
}

#[test]
fn a_declared_image_above_the_cap_allocates_nothing_for_it() {
    let data = codestream(60_000, 4, Vec::new());
    let mut result = None;
    let peak = peak_while(|| result = Some(justjp2::decode(&data)));
    assert!(
        matches!(result, Some(Err(Jp2Error::UnsupportedFeature(_)))),
        "{result:?}"
    );
    assert!(peak < MB, "peak {} bytes", peak);
}

#[test]
fn code_blocks_cost_a_bounded_amount_per_sample() {
    let size = 2048u32;
    let data = codestream(size, 0, Vec::new());
    let peak = peak_while(|| {
        let _ = justjp2::decode(&data);
    });
    let per_sample = peak as f64 / f64::from(size * size);
    eprintln!(
        "4x4 code-blocks at {size}x{size}: peak {} MB, {per_sample:.1} bytes per sample",
        peak / MB
    );
    assert!(per_sample < 64.0, "{per_sample} bytes per sample");
}

fn qcc_in_every_tile(tiles: u32) -> Vec<u8> {
    let comps = 16_384u16;
    let mut w = VecWriter::new();
    w.write_u16_be(SOC);
    write_siz(
        &mut w,
        &SizMarker {
            profile: 0,
            width: tiles,
            height: 1,
            x_offset: 0,
            y_offset: 0,
            tile_width: 1,
            tile_height: 1,
            tile_x_offset: 0,
            tile_y_offset: 0,
            num_comps: comps,
            comps: vec![
                SizComp {
                    precision: 7,
                    dx: 255,
                    dy: 255,
                };
                usize::from(comps)
            ],
        },
    );
    write_cod(
        &mut w,
        &CodMarker {
            coding_style: 0,
            prog_order: 0,
            num_layers: 1,
            mct: 0,
            num_decomp: 0,
            cblk_width_exp: 4,
            cblk_height_exp: 4,
            cblk_style: 0,
            transform: 1,
            precinct_sizes: Vec::new(),
        },
    );
    write_qcd(
        &mut w,
        &QcdMarker {
            quant_style: 2 << 5,
            stepsizes: vec![8 << 3],
        },
    );
    let qcc = [0xFF, 0x5D, 0x00, 0x06, 0x00, 0x01, 2 << 5, 8 << 3];
    for tile in 0..tiles {
        write_sot(
            &mut w,
            &SotMarker {
                tile_index: tile as u16,
                tile_part_len: 14 + qcc.len() as u32,
                tile_part_no: 0,
                num_tile_parts: 1,
            },
        );
        w.write_bytes(&qcc);
        w.write_u16_be(SOD);
    }
    w.write_u16_be(EOC);
    w.into_vec()
}

#[test]
fn tile_part_qcc_markers_allocate_in_proportion_to_the_input() {
    let measure = |tiles: u32| {
        let data = qcc_in_every_tile(tiles);
        let mut result = None;
        let peak = peak_while(|| result = Some(justjp2::decode(&data)));
        assert!(
            matches!(result, Some(Err(Jp2Error::InvalidData(ref m))) if m.contains("packets")),
            "{result:?}"
        );
        (data.len(), peak)
    };
    let (small_len, small_peak) = measure(256);
    let (large_len, large_peak) = measure(1024);
    let per_byte = large_peak.saturating_sub(small_peak) as f64 / (large_len - small_len) as f64;
    eprintln!("QCC in every tile-part: {per_byte:.1} bytes allocated per added input byte");
    assert!(per_byte < 64.0, "{per_byte} bytes per input byte");
}
