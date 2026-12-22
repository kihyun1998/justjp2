mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::{Mutex, MutexGuard};

use common::{fixture, fixtures_dir};
use justjp2::bio::BioWriter;
use justjp2::budget::Budget;
use justjp2::marker::*;
use justjp2::stream::VecWriter;
use justjp2::t1::CblkStyle;
use justjp2::t2::{read_packet, PacketSyntax, PrecinctBand};
use justjp2::tgt::TgtTree;
use justjp2::{j2k, jp2, Jp2Error, DEFAULT_LIMIT};

struct Counting;

thread_local! {
    static MEASURED: Cell<Option<Counts>> = const { Cell::new(None) };
}
static SERIAL: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Default)]
struct Counts {
    current: isize,
    peak: isize,
    total: usize,
}

fn record(grown: usize, freed: usize) {
    let _ = MEASURED.try_with(|m| {
        if let Some(mut c) = m.get() {
            c.current += grown as isize - freed as isize;
            c.peak = c.peak.max(c.current);
            c.total += grown;
            m.set(Some(c));
        }
    });
}

// SAFETY: every call is passed to the system allocator unchanged; only the
// byte counts are recorded.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(layout.size(), 0);
        System.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record(layout.size(), 0);
        System.alloc_zeroed(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        record(0, layout.size());
        System.dealloc(ptr, layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new_ptr = System.realloc(ptr, layout, new_size);
        if new_ptr == ptr {
            record(new_size, layout.size());
        } else if !new_ptr.is_null() {
            record(new_size, 0);
            record(0, layout.size());
        }
        new_ptr
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

fn peak_while(decode: impl FnOnce()) -> usize {
    allocated_while(decode).0
}

fn allocated_while(decode: impl FnOnce()) -> (usize, usize) {
    let _serial = serial();
    MEASURED.with(|m| m.set(Some(Counts::default())));
    decode();
    let counts = MEASURED.with(|m| m.take()).unwrap_or_default();
    (counts.peak as usize, counts.total)
}

const MB: usize = 1 << 20;

#[test]
fn a_reallocation_that_moves_its_buffer_counts_the_old_and_the_new_at_once() {
    let mut moved_from = None;
    let peak = peak_while(|| {
        let mut buffer = Vec::<u8>::with_capacity(16);
        while moved_from.is_none() && buffer.capacity() < 256 * MB {
            let (before, at) = (buffer.capacity(), buffer.as_ptr());
            buffer.reserve_exact(2 * before);
            assert_eq!(buffer.capacity(), 2 * before);
            if buffer.as_ptr() != at {
                moved_from = Some(before);
            }
        }
    });
    let before = moved_from.expect("doubling a buffer up to 256 MiB never moved it");
    assert_eq!(peak, before + 2 * before);
}

#[test]
fn a_reallocation_counts_the_old_buffer_beside_the_new_only_when_it_moves() {
    let (old, new) = (64 * 1024, 32 * 1024);
    let mut moved = false;
    let peak = peak_while(|| {
        let mut buffer = Vec::<u8>::with_capacity(old);
        let at = buffer.as_ptr();
        buffer.shrink_to(new);
        assert_eq!(buffer.capacity(), new);
        moved = buffer.as_ptr() != at;
    });
    assert_eq!(peak, if moved { old + new } else { old }, "moved: {moved}");
}

fn codestream(size: u32, cblk_exp: u8, precinct_sizes: Vec<u8>, reversible: bool) -> Vec<u8> {
    codestream_with_body(size, cblk_exp, precinct_sizes, reversible, 4)
}

fn codestream_with_body(
    size: u32,
    cblk_exp: u8,
    precinct_sizes: Vec<u8>,
    reversible: bool,
    body_len: usize,
) -> Vec<u8> {
    codestream_shaped(
        (size, size, 0),
        cblk_exp,
        precinct_sizes,
        reversible,
        &vec![0; body_len],
    )
}

fn codestream_shaped(
    size: (u32, u32, u8),
    cblk_exp: u8,
    precinct_sizes: Vec<u8>,
    reversible: bool,
    body: &[u8],
) -> Vec<u8> {
    let shape = Shape {
        size,
        comps: 1,
        layers: 1,
        cblk_exp,
        precinct_sizes,
        reversible,
    };
    codestream_marked(shape, &[], &[], body)
}

struct Shape {
    size: (u32, u32, u8),
    comps: u16,
    layers: u16,
    cblk_exp: u8,
    precinct_sizes: Vec<u8>,
    reversible: bool,
}

impl Shape {
    fn one_pixel(comps: u16, layers: u16) -> Shape {
        Shape {
            size: (1, 1, 0),
            comps,
            layers,
            cblk_exp: 4,
            precinct_sizes: Vec::new(),
            reversible: true,
        }
    }
}

fn codestream_marked(shape: Shape, main: &[u8], tile_part: &[u8], body: &[u8]) -> Vec<u8> {
    let Shape {
        size: (width, height, num_decomp),
        comps,
        layers,
        cblk_exp,
        precinct_sizes,
        reversible,
    } = shape;
    let bands = 1 + 3 * usize::from(num_decomp);
    let mut w = VecWriter::new();
    w.write_u16_be(SOC);
    write_siz(
        &mut w,
        &SizMarker {
            profile: 0,
            width,
            height,
            x_offset: 0,
            y_offset: 0,
            tile_width: width,
            tile_height: height,
            tile_x_offset: 0,
            tile_y_offset: 0,
            num_comps: comps,
            comps: vec![
                SizComp {
                    precision: 7,
                    dx: 1,
                    dy: 1,
                };
                usize::from(comps)
            ],
        },
    );
    write_cod(
        &mut w,
        &CodMarker {
            coding_style: u8::from(!precinct_sizes.is_empty()),
            prog_order: 0,
            num_layers: layers,
            mct: 0,
            style: ComponentStyle {
                num_decomp,
                cblk_width_exp: cblk_exp,
                cblk_height_exp: cblk_exp,
                cblk_style: 0,
                transform: u8::from(reversible),
                precinct_sizes,
            },
        },
    );
    write_qcd(
        &mut w,
        &if reversible {
            QcdMarker {
                quant_style: 2 << 5,
                stepsizes: vec![8 << 3; bands],
            }
        } else {
            QcdMarker {
                quant_style: 2 << 5 | 2,
                stepsizes: vec![8 << 11; bands],
            }
        },
    );
    w.write_bytes(main);
    write_sot(
        &mut w,
        &SotMarker {
            tile_index: 0,
            tile_part_len: (14 + tile_part.len() + body.len()) as u32,
            tile_part_no: 0,
            num_tile_parts: 1,
        },
    );
    w.write_bytes(tile_part);
    w.write_u16_be(SOD);
    w.write_bytes(body);
    w.write_u16_be(EOC);
    w.into_vec()
}

#[test]
fn a_precinct_per_sample_is_refused_before_the_precincts_are_allocated() {
    let data = codestream(2048, 4, vec![0x00], true);
    let mut result = None;
    let peak = peak_while(|| result = Some(justjp2::decode(&data)));
    assert!(
        matches!(result, Some(Err(Jp2Error::InvalidData(ref m))) if m.contains("packets")),
        "{result:?}"
    );
    assert!(peak < 32 * MB, "peak {} MB", peak / MB);
}

fn precinct_counts_past_u64(comps: u16) -> Vec<u8> {
    let num_decomp = 32u8;
    let mut w = VecWriter::new();
    w.write_u16_be(SOC);
    write_siz(
        &mut w,
        &SizMarker {
            profile: 0,
            width: u32::MAX,
            height: u32::MAX,
            x_offset: 0,
            y_offset: 0,
            tile_width: u32::MAX,
            tile_height: u32::MAX,
            tile_x_offset: 0,
            tile_y_offset: 0,
            num_comps: comps,
            comps: vec![
                SizComp {
                    precision: 7,
                    dx: 1,
                    dy: 1,
                };
                usize::from(comps)
            ],
        },
    );
    write_cod(
        &mut w,
        &CodMarker {
            coding_style: 1,
            prog_order: 0,
            num_layers: 1,
            mct: 0,
            style: ComponentStyle {
                num_decomp,
                cblk_width_exp: 0,
                cblk_height_exp: 0,
                cblk_style: 0,
                transform: 1,
                precinct_sizes: vec![0x11; usize::from(num_decomp) + 1],
            },
        },
    );
    write_qcd(
        &mut w,
        &QcdMarker {
            quant_style: 2 << 5,
            stepsizes: vec![8 << 3; 1 + 3 * usize::from(num_decomp)],
        },
    );
    let body = vec![0u8; 64];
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
fn a_precinct_count_past_the_range_of_u64_is_refused() {
    for comps in [4, 16] {
        let data = precinct_counts_past_u64(comps);
        let result = justjp2::decode_with_reduce(&data, 32);
        assert!(
            matches!(result, Err(Jp2Error::InvalidData(ref m))
                if m.starts_with(&format!("{} packets", u64::MAX))),
            "{comps} components: {result:?}"
        );
    }
}

fn image_bytes(size: u32) -> u64 {
    u64::from(size) * u64::from(size) * 4
}

fn header_bytes(codestream: &[u8]) -> u64 {
    let header = j2k::j2k_read_header(codestream).unwrap();
    assert!(header.qcc.is_empty() && header.coc.is_empty() && header.poc.is_none());
    (header.siz.comps.len() * size_of::<SizComp>()
        + header.cod.style.precinct_sizes.len()
        + header.qcd.stepsizes.len() * size_of::<u16>()) as u64
}

fn assert_limit_exceeded(result: Option<justjp2::Result<justjp2::Image>>, limit: u64) -> u64 {
    match result {
        Some(Err(Jp2Error::LimitExceeded {
            limit: reported,
            needed,
        })) => {
            assert_eq!(reported, limit);
            assert!(needed > limit, "needed {needed} within the limit {limit}");
            needed
        }
        other => panic!("expected LimitExceeded, got {other:?}"),
    }
}

#[test]
fn an_image_above_the_default_limit_is_refused_before_anything_is_allocated_for_it() {
    let data = codestream(60_000, 4, Vec::new(), true);
    let mut result = None;
    let peak = peak_while(|| result = Some(justjp2::decode(&data)));
    let needed = assert_limit_exceeded(result, DEFAULT_LIMIT);
    assert_eq!(needed, header_bytes(&data) + image_bytes(60_000));
    assert!(peak < MB, "peak {} bytes", peak);
}

#[test]
fn an_image_above_the_callers_limit_is_refused_before_it_is_allocated() {
    let data = codestream(2048, 4, Vec::new(), true);
    let limit = MB as u64;
    let mut result = None;
    let peak = peak_while(|| result = Some(justjp2::decode_with_limit(&data, limit)));
    let needed = assert_limit_exceeded(result, limit);
    assert_eq!(needed, header_bytes(&data) + image_bytes(2048));
    assert!(peak < MB / 4, "peak {} bytes", peak);
}

#[test]
fn each_allocation_after_the_image_is_checked_against_what_remains() {
    let data = codestream(2048, 0, Vec::new(), true);
    let limit = image_bytes(2048) + 64 * 1024;
    let mut result = None;
    let peak = peak_while(|| result = Some(justjp2::decode_with_limit(&data, limit)));
    assert_limit_exceeded(result, limit);
    assert!(
        (peak as u64) < limit + MB as u64 / 4,
        "peak {} bytes under a limit of {limit}",
        peak
    );
}

#[test]
fn the_bytes_counted_cover_what_the_decode_allocates_and_holds() {
    for reversible in [true, false] {
        let data = codestream(2048, 0, Vec::new(), reversible);
        let mut budget = Budget::new(u64::MAX);
        let (peak, total) = allocated_while(|| {
            j2k::j2k_decode_with_budget(&data, 0, &mut budget).unwrap();
        });
        eprintln!(
            "4x4 code-blocks at 2048x2048, reversible {reversible}: {} bytes counted, \
             {total} allocated, peak {peak}",
            budget.used(),
        );
        assert!(
            peak as u64 <= budget.used() + UNCOUNTED,
            "peak {peak} more than {UNCOUNTED} above the {} bytes counted",
            budget.used()
        );
        let per_sample = peak as f64 / f64::from(2048 * 2048);
        eprintln!("  {per_sample:.1} bytes per sample at peak");
        assert!(per_sample < 64.0, "{per_sample} bytes per sample");
        assert!(
            total as u64 <= budget.used() + UNCOUNTED,
            "{total} bytes allocated, more than {UNCOUNTED} above the {} counted",
            budget.used()
        );
    }
}

const UNCOUNTED: u64 = 16 * 1024;

const MIN_SEGMENT_LENGTH_BITS: u64 = 3;

fn uncounted_copies(input: u64) -> u64 {
    let most_segments = 8 * input / MIN_SEGMENT_LENGTH_BITS;
    input + 2 * most_segments
}

#[test]
fn the_wavelet_transform_of_a_wide_image_stays_within_the_bytes_counted() {
    for reversible in [true, false] {
        let data = codestream_shaped((1 << 22, 1, 1), 4, Vec::new(), reversible, &[0; 8192]);
        let used = counted(&data, 0);
        let (peak, total) = allocated_while(|| {
            justjp2::decode_with_limit(&data, used).unwrap();
        });
        eprintln!(
            "one level at 4194304x1, reversible {reversible}: {used} bytes counted, {total} allocated, peak {peak}"
        );
        assert!(
            peak as u64 <= used + UNCOUNTED,
            "peak {peak} more than {UNCOUNTED} above the {used} bytes counted"
        );
        assert!(
            total as u64 <= used + UNCOUNTED,
            "{total} bytes allocated, more than {UNCOUNTED} above the {used} counted"
        );
    }
}

#[test]
fn one_sample_code_blocks_count_at_most_a_bounded_amount_per_sample() {
    let _serial = serial();
    let size = 256u32;
    let samples = u64::from(size) * u64::from(size);
    let data = codestream_with_body(size, 0, vec![0x00], false, samples as usize);
    let per_sample = counted(&data, 0) as f64 / samples as f64;
    eprintln!("irreversible, a 1x1 precinct per sample: {per_sample:.2} bytes counted per sample");
    assert!(per_sample < 384.0, "{per_sample} bytes per sample");
}

#[test]
fn the_default_limit_takes_2_to_the_28_samples_at_the_most_counted_per_sample() {
    let _serial = serial();
    let size = 2048u32;
    let samples = u64::from(size) * u64::from(size);
    let used = counted(&codestream(size, 0, Vec::new(), false), 0);
    let per_sample = used as f64 / samples as f64;
    eprintln!("irreversible, 4x4 code-blocks: {per_sample:.2} bytes counted per sample");
    assert!(
        used * ((1 << 28) / samples) <= DEFAULT_LIMIT,
        "{per_sample} bytes per sample"
    );
}

fn counted_jp2(data: &[u8]) -> u64 {
    let mut budget = Budget::new(u64::MAX);
    jp2::jp2_decode_with_budget(data, 0, &mut budget).unwrap();
    budget.used()
}

#[test]
fn the_palette_and_the_channels_it_makes_are_counted() {
    let data = fixture("palette.jp2");
    let index = counted(jp2::jp2_read(&data).unwrap().codestream(), 0);
    let (_, header) = allocated_while(|| {
        jp2::jp2_read(&data).unwrap();
    });
    let samples = 29 * 23;
    let channels = 3 * (std::mem::size_of::<justjp2::Component>() as u64 + 4 * samples);
    let last_use_of_its_component = std::mem::size_of::<usize>() as u64;
    assert!(header > 3 * 1024, "{header} bytes read for the palette");
    assert_eq!(
        counted_jp2(&data),
        index + header as u64 + channels + last_use_of_its_component
    );
}

fn sub_box(kind: &[u8; 4], content: &[u8]) -> Vec<u8> {
    let mut b = ((8 + content.len()) as u32).to_be_bytes().to_vec();
    b.extend_from_slice(kind);
    b.extend_from_slice(content);
    b
}

fn one_pixel_jp2(boxes: &[Vec<u8>]) -> Vec<u8> {
    one_pixel_jp2_coloured(&[1, 0, 0, 0, 0, 0, 17], boxes)
}

fn one_pixel_jp2_coloured(colr: &[u8], boxes: &[Vec<u8>]) -> Vec<u8> {
    jp2_of(colr, boxes, &codestream(1, 4, vec![], true))
}

fn jp2_of(colr: &[u8], boxes: &[Vec<u8>], codestream: &[u8]) -> Vec<u8> {
    let mut jp2h = sub_box(b"ihdr", &[0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 7, 7, 0, 0]);
    jp2h.extend(sub_box(b"colr", colr));
    jp2h.extend(boxes.concat());
    let mut data = sub_box(b"jP  ", &[0x0D, 0x0A, 0x87, 0x0A]);
    data.extend(sub_box(b"ftyp", b"jp2 \0\0\0\0jp2 "));
    data.extend(sub_box(b"jp2h", &jp2h));
    data.extend(sub_box(b"jp2c", codestream));
    data
}

#[test]
fn a_channel_that_uses_its_component_last_takes_its_samples_uncounted() {
    let codestream = codestream(64, 4, vec![], true);
    let index = counted(&codestream, 0);
    let palette = sub_box(b"pclr", &[0, 1, 1, 7, 0]);
    let records = 2 * std::mem::size_of::<justjp2::Component>() + std::mem::size_of::<usize>();
    let samples = 4 * 64 * 64;
    let expected = justjp2::decode(&codestream).unwrap().components[0]
        .data
        .clone();
    for (cmap, direct, copies) in [
        ([0, 0, 1, 0, 0, 0, 0, 0], 1, 1),
        ([0, 0, 0, 0, 0, 0, 1, 0], 0, 2),
    ] {
        let data = jp2_of(
            &[1, 0, 0, 0, 0, 0, 17],
            &[palette.clone(), sub_box(b"cmap", &cmap)],
            &codestream,
        );
        let (_, header) = allocated_while(|| {
            jp2::jp2_read(&data).unwrap();
        });
        assert_eq!(
            counted_jp2(&data),
            index + (header + records + copies * samples) as u64,
            "cmap {cmap:?}"
        );
        let image = justjp2::decode(&data).unwrap();
        assert_eq!(image.components[direct].data, expected, "cmap {cmap:?}");
        assert_eq!(
            image.components[1 - direct].data,
            vec![0; 64 * 64],
            "cmap {cmap:?}"
        );
    }
}

fn assert_held_at_the_size_counted(data: &[u8]) -> justjp2::Image {
    let used = counted_jp2(data);
    let mut decoded = None;
    let (peak, total) = allocated_while(|| decoded = Some(justjp2::decode_with_limit(data, used)));
    eprintln!(
        "{} input bytes: {used} bytes counted, {total} allocated, peak {peak}",
        data.len()
    );
    assert!(
        total as u64 <= used + UNCOUNTED,
        "{total} bytes allocated, more than {UNCOUNTED} above the {used} counted"
    );
    assert_limit_exceeded(Some(justjp2::decode_with_limit(data, used - 1)), used - 1);
    decoded.unwrap().unwrap()
}

#[test]
fn an_icc_profile_is_held_once_beside_the_count() {
    let profile = MB;
    let mut colr = vec![2, 0, 0];
    colr.extend(vec![0x5A; profile]);
    let data = one_pixel_jp2_coloured(&colr, &[]);
    let used = counted_jp2(&data);
    let mut decoded = None;
    let (peak, total) = allocated_while(|| decoded = Some(justjp2::decode_with_limit(&data, used)));
    eprintln!(
        "an ICC profile of {profile} bytes: {used} bytes counted, {total} allocated, peak {peak}"
    );
    let image = decoded.unwrap().unwrap();
    assert_eq!(
        image.color,
        Some(justjp2::ColorSpec::Icc(colr[3..].to_vec()))
    );
    assert!(used < UNCOUNTED, "{used} bytes counted");
    let once = used + profile as u64 + UNCOUNTED;
    assert!(
        peak as u64 <= once,
        "peak {peak}, more than one profile above the {used} counted"
    );
    assert!(
        total as u64 <= once,
        "{total} allocated, more than one profile above the {used} counted"
    );
}

#[test]
fn the_channels_a_mapping_makes_are_held_at_the_size_counted() {
    let channels = (1 << 16) + 1;
    let data = one_pixel_jp2(&[
        sub_box(b"pclr", &[0, 1, 1, 7, 0]),
        sub_box(b"cmap", &vec![0; 4 * channels]),
    ]);
    let image = assert_held_at_the_size_counted(&data);
    assert_eq!(image.components.len(), channels);
}

#[test]
fn a_channel_definition_of_every_channel_is_counted() {
    let channels = 65_535u16;
    let mut cdef = channels.to_be_bytes().to_vec();
    for channel in 0..channels {
        cdef.extend(channel.to_be_bytes());
        cdef.extend([0xFF, 0xFF, 0, 0]);
    }
    let data = one_pixel_jp2(&[
        sub_box(b"pclr", &[0, 1, 1, 7, 0]),
        sub_box(b"cmap", &vec![0; 4 * usize::from(channels)]),
        sub_box(b"cdef", &cdef),
    ]);
    let image = assert_held_at_the_size_counted(&data);
    assert_eq!(image.components.len(), usize::from(channels));
}

#[test]
fn the_palette_and_channel_definitions_a_jp2_header_gives_are_counted() {
    let (entries, columns) = (1024u16, 255u8);
    let mut pclr = entries.to_be_bytes().to_vec();
    pclr.push(columns);
    pclr.extend(vec![7; usize::from(columns)]);
    pclr.extend(vec![0; usize::from(entries) * usize::from(columns)]);
    let descriptions = 65_535u16;
    let mut cdef = descriptions.to_be_bytes().to_vec();
    cdef.extend([0, 0, 0, 0, 0, 1].repeat(usize::from(descriptions)));
    let data = one_pixel_jp2(&[
        sub_box(b"pclr", &pclr),
        sub_box(b"cmap", &[0, 0, 1, 0]),
        sub_box(b"cdef", &cdef),
    ]);
    let image = assert_held_at_the_size_counted(&data);
    assert_eq!(image.components.len(), 1);
}

fn counted(codestream: &[u8], reduce: u32) -> u64 {
    let mut budget = Budget::new(u64::MAX);
    j2k::j2k_decode_with_budget(codestream, reduce, &mut budget).unwrap();
    budget.used()
}

#[test]
fn a_reduced_jp2_decode_counts_its_reduced_buffers_against_the_limit() {
    let _serial = serial();
    let data = fixture("gray_lossless.jp2");
    let codestream = jp2::jp2_read(&data).unwrap().codestream();
    let (full, reduced) = (counted(codestream, 0), counted(codestream, 1));
    assert!(reduced < full, "reduced {reduced}, full {full}");

    let image = justjp2::decode_with_reduce_and_limit(&data, 1, reduced).unwrap();
    let expected = justjp2::decode_with_reduce(&data, 1).unwrap();
    assert_eq!(image.components[0].data, expected.components[0].data);
    let image_bytes = 4 * image.components[0].data.len() as u64;
    let header = header_bytes(codestream);
    let needed = assert_limit_exceeded(
        Some(justjp2::decode_with_reduce_and_limit(&data, 1, header)),
        header,
    );
    assert_eq!(needed, header + image_bytes);
    assert_limit_exceeded(
        Some(justjp2::decode_with_reduce_and_limit(&data, 1, reduced - 1)),
        reduced - 1,
    );
    assert_limit_exceeded(Some(justjp2::decode_with_limit(&data, reduced)), reduced);
}

const STATED_BYTES_PER_SAMPLE: u64 = 96;

#[test]
fn every_fixture_decodes_within_the_stated_limit() {
    let mut names: Vec<_> = std::fs::read_dir(fixtures_dir())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".j2k") || name.ends_with(".jp2"))
        .collect();
    names.sort();
    assert!(names.len() > 30, "{names:?}");
    for name in names {
        let data = fixture(&name);
        let used = if name.ends_with(".jp2") {
            counted_jp2(&data)
        } else {
            counted(&data, 0)
        };
        let image = justjp2::decode(&data).unwrap();
        let samples: u64 = image.components.iter().map(|c| c.data.len() as u64).sum();
        eprintln!(
            "{name}: {used} bytes counted, {:.1} per sample",
            used as f64 / samples as f64
        );
        assert!(
            used <= STATED_BYTES_PER_SAMPLE * samples,
            "{name}: {used} bytes for {samples} samples"
        );
        let mut within = None;
        let (peak, total) =
            allocated_while(|| within = Some(justjp2::decode_with_limit(&data, used).unwrap()));
        let within = within.unwrap();
        eprintln!(
            "  peak {peak}, {total} allocated, from {} bytes of input",
            data.len()
        );
        assert!(
            peak as u64 <= used + UNCOUNTED,
            "{name}: peak {peak} more than {UNCOUNTED} above the {used} bytes counted"
        );
        assert!(
            total as u64 <= used + UNCOUNTED + uncounted_copies(data.len() as u64),
            "{name}: {total} bytes allocated, more than {UNCOUNTED} and the copies of {} input \
             bytes above the {used} counted",
            data.len()
        );
        assert_eq!(
            within.components[0].data, image.components[0].data,
            "{name}"
        );
        assert_limit_exceeded(Some(justjp2::decode_with_limit(&data, used - 1)), used - 1);
    }
}

fn many_components(comps: u16, tiles: u32) -> Vec<u8> {
    let num_decomp = 32u8;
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
            prog_order: 4,
            num_layers: 1,
            mct: 0,
            style: ComponentStyle {
                num_decomp,
                cblk_width_exp: 4,
                cblk_height_exp: 4,
                cblk_style: 0,
                transform: 1,
                precinct_sizes: Vec::new(),
            },
        },
    );
    write_qcd(
        &mut w,
        &QcdMarker {
            quant_style: 2 << 5,
            stepsizes: vec![8 << 3; 1 + 3 * usize::from(num_decomp)],
        },
    );
    for tile in 0..tiles {
        let body = if tile == 0 {
            usize::from(comps) * (usize::from(num_decomp) + 1)
        } else {
            0
        };
        write_sot(
            &mut w,
            &SotMarker {
                tile_index: tile as u16,
                tile_part_len: 14 + body as u32,
                tile_part_no: 0,
                num_tile_parts: 1,
            },
        );
        w.write_u16_be(SOD);
        w.write_bytes(&vec![0u8; body]);
    }
    w.write_u16_be(EOC);
    w.into_vec()
}

#[test]
fn the_records_of_every_component_resolution_and_precinct_are_counted() {
    let data = many_components(1024, 16);
    let mut budget = Budget::new(u64::MAX);
    let (peak, total) = allocated_while(|| {
        j2k::j2k_decode_with_budget(&data, 32, &mut budget).unwrap();
    });
    eprintln!(
        "1024 components of 33 resolutions, a precinct each, in 16 tiles at reduce 32: {} input bytes, \
         {} bytes counted, {total} allocated, peak {peak}",
        data.len(),
        budget.used(),
    );
    let slack = 1024;
    assert!(
        total as u64 <= budget.used() + slack,
        "{total} bytes allocated, more than {slack} above the {} counted",
        budget.used()
    );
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
            style: ComponentStyle {
                num_decomp: 0,
                cblk_width_exp: 4,
                cblk_height_exp: 4,
                cblk_style: 0,
                transform: 1,
                precinct_sizes: Vec::new(),
            },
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
fn tile_part_qcc_markers_are_counted() {
    let measure = |tiles: u32| {
        let data = qcc_in_every_tile(tiles);
        let mut budget = Budget::new(u64::MAX);
        let mut result = None;
        let (_, total) =
            allocated_while(|| result = Some(j2k::j2k_decode_with_budget(&data, 0, &mut budget)));
        assert!(
            matches!(result, Some(Err(Jp2Error::InvalidData(ref m))) if m.contains("packets")),
            "{result:?}"
        );
        (data.len(), total as f64 - budget.used() as f64)
    };
    let (small_len, small_uncounted) = measure(256);
    let (large_len, large_uncounted) = measure(1024);
    let per_byte = (large_uncounted - small_uncounted) / (large_len - small_len) as f64;
    eprintln!(
        "QCC in every tile-part: {per_byte:.2} bytes allocated past the count per added input byte"
    );
    assert!(per_byte < 0.1, "{per_byte} bytes per input byte");
}

fn per_component_markers(comps: u16) -> Vec<u8> {
    let mut markers = Vec::new();
    for comp in 0..comps {
        let [hi, lo] = comp.to_be_bytes();
        markers.extend_from_slice(&[0xFF, 0x5D, 0, 6, hi, lo, 2 << 5, 8 << 3]);
        markers.extend_from_slice(&[0xFF, 0x53, 0, 11, hi, lo, 1, 0, 4, 4, 0, 1, 0xFF]);
        markers.extend_from_slice(&[0xFF, 0x5E, 0, 6, hi, lo, 0, 0]);
    }
    markers
}

fn with_header_markers(comps: u16, main: &[u8], tile_part: &[u8]) -> Vec<u8> {
    let body = vec![0; usize::from(comps)];
    codestream_marked(Shape::one_pixel(comps, 1), main, tile_part, &body)
}

#[test]
fn the_marker_segments_of_every_header_are_counted() {
    let comps = 16_384;
    let markers = per_component_markers(comps);
    let comments = [0xFF, 0x64, 0, 4, 0, 1].repeat(16_384);
    let mut poc = vec![0xFF, 0x5F, 0, 2 + 9 * 7];
    poc.extend([0, 0, 0, 0, 1, 1, 0x40, 0, 0].repeat(7));
    let data = with_header_markers(comps, &[&markers[..], &comments, &poc].concat(), &markers);
    let mut budget = Budget::new(u64::MAX);
    let (peak, total) = allocated_while(|| {
        j2k::j2k_decode_with_budget(&data, 0, &mut budget).unwrap();
    });
    let used = budget.used();
    eprintln!(
        "QCC, COC and RGN for {comps} components in the main and the tile-part header, \
         {} input bytes: {used} bytes counted, {total} allocated, peak {peak}",
        data.len()
    );
    assert!(
        total as u64 <= used + UNCOUNTED,
        "{total} bytes allocated, more than {UNCOUNTED} above the {used} counted"
    );
    assert_limit_exceeded(
        Some(j2k::j2k_decode_with_budget(
            &data,
            0,
            &mut Budget::new(used - 1),
        )),
        used - 1,
    );
}

fn packed_headers(layers: u16, segments: usize, ppm: bool) -> Vec<u8> {
    let mut headers = vec![0; usize::from(layers)];
    if ppm {
        headers.splice(0..0, u32::from(layers).to_be_bytes());
    }
    let size = headers.len().div_ceil(segments);
    let marker = if ppm { PPM } else { PPT };
    let mut packed = VecWriter::new();
    for (index, chunk) in headers.chunks(size).enumerate() {
        packed.write_u16_be(marker);
        packed.write_u16_be(3 + chunk.len() as u16);
        packed.write_u8(index as u8);
        packed.write_bytes(chunk);
    }
    let packed = packed.into_vec();
    let (main, tile_part) = if ppm {
        (&packed[..], &[][..])
    } else {
        (&[][..], &packed[..])
    };
    codestream_marked(Shape::one_pixel(1, layers), main, tile_part, &[])
}

#[test]
fn packed_header_segments_and_their_copies_are_counted() {
    for ppm in [true, false] {
        let measure = |segments: usize| {
            let data = packed_headers(1020, segments, ppm);
            let mut budget = Budget::new(u64::MAX);
            let (_, total) = allocated_while(|| {
                j2k::j2k_decode_with_budget(&data, 0, &mut budget).unwrap();
            });
            total as i64 - budget.used() as i64
        };
        let (one, many) = (measure(1), measure(255));
        eprintln!(
            "packed headers in PPM {ppm}: {one} bytes allocated past the count in one segment, \
             {many} in 255"
        );
        assert!(many - one <= 64, "{} bytes more", many - one);
        let series = if ppm { 4 + 1020 } else { 0 };
        assert!(many <= series + 64, "{many} bytes");
    }
}

fn poc_of(changes: usize) -> Vec<u8> {
    let mut poc = vec![0xFF, 0x5F];
    poc.extend_from_slice(&(2 + 7 * changes as u16).to_be_bytes());
    for _ in 0..changes {
        poc.extend_from_slice(&[0, 0, 0, 1, 33, 0, 0]);
    }
    poc
}

fn sots(data: &[u8]) -> Vec<usize> {
    data.windows(2)
        .enumerate()
        .filter(|(_, w)| *w == [0xFF, 0x90])
        .map(|(i, _)| i)
        .collect()
}

fn with_main_poc(data: &[u8], changes: usize) -> Vec<u8> {
    let sot = sots(data)[0];
    [&data[..sot], &poc_of(changes), &data[sot..]].concat()
}

fn with_tile_part_poc(data: &[u8], tile_part: usize, changes: usize) -> Vec<u8> {
    let sot = sots(data)[tile_part];
    let poc = poc_of(changes);
    let mut patched = [&data[..sot + 12], &poc, &data[sot + 12..]].concat();
    let psot = u32::from_be_bytes(patched[sot + 6..sot + 10].try_into().unwrap());
    patched[sot + 6..sot + 10].copy_from_slice(&(psot + poc.len() as u32).to_be_bytes());
    patched
}

fn allocated_past_the_count(plain: &[u8], with_poc: &[u8]) -> u64 {
    let measure = |data: &[u8]| {
        let mut budget = Budget::new(u64::MAX);
        let (_, total) = allocated_while(|| {
            j2k::j2k_decode_with_budget(data, 0, &mut budget).unwrap();
        });
        (total as u64, budget.used())
    };
    let (plain_total, plain_counted) = measure(plain);
    let (total, counted) = measure(with_poc);
    (total - plain_total).saturating_sub(counted - plain_counted)
}

#[test]
fn tile_part_pocs_are_counted_in_proportion_to_their_changes() {
    let counted_past = |parts: usize| {
        let mut bodies = vec![0; parts];
        bodies[0] = 4;
        let plain = tile_parts(&bodies);
        let poc = (0..parts).fold(plain.clone(), |data, part| {
            with_tile_part_poc(&data, part, 1)
        });
        counted(&poc, 0) - counted(&plain, 0)
    };
    let (few, many) = (counted_past(16), counted_past(255));
    eprintln!(
        "a POC of one change in each of 16 and 255 tile-parts: {few} and {many} bytes counted"
    );
    assert!(
        many * 16 <= few * 255 * 2,
        "{many} bytes counted for 255 changes, {few} for 16"
    );
}

#[test]
fn a_poc_allocates_its_changes_and_volumes_at_the_size_counted() {
    let data = fixture("rgb_lossless.j2k");
    let changes = 1025;
    let uncounted = allocated_past_the_count(&data, &with_main_poc(&data, changes));
    eprintln!("main POC of {changes} changes: {uncounted} bytes allocated past the count");
    assert!(uncounted <= 256, "{uncounted} bytes");

    let data = fixture("tile_parts.j2k");
    let (first, second) = (1000, 100);
    let poc = with_tile_part_poc(&with_tile_part_poc(&data, 1, second), 0, first);
    let uncounted = allocated_past_the_count(&data, &poc);
    eprintln!(
        "tile POC of {first} and {second} changes: {uncounted} bytes allocated past the count"
    );
    assert!(uncounted <= 256, "{uncounted} bytes");
}

fn zero_length_segments(layers: u32) -> Vec<Vec<u8>> {
    (0..layers)
        .map(|layer| {
            let mut w = BioWriter::new();
            w.write(1, 1);
            w.write(1, 1);
            if layer == 0 {
                w.write(1, 1);
            }
            w.write(0b1111_1111_1111_1111, 16);
            w.write(0, 1);
            for _ in 0..164 {
                w.write(0, 3);
            }
            w.flush().unwrap();
            w.into_vec()
        })
        .collect()
}

#[test]
fn segment_lengths_are_counted_when_their_segments_are_empty() {
    let packets = zero_length_segments(64);
    let input: usize = packets.iter().map(Vec::len).sum();
    let syntax = PacketSyntax {
        cblk_style: CblkStyle::TERMALL,
        ..PacketSyntax::default()
    };
    let band = || PrecinctBand::new(1, 1, &mut Budget::new(u64::MAX)).unwrap();
    let read = |bands: &mut [PrecinctBand], budget: &mut Budget| -> justjp2::Result<()> {
        for (layer, packet) in (0..).zip(&packets) {
            assert_eq!(
                read_packet(packet, layer, bands, syntax, budget)?,
                packet.len()
            );
        }
        Ok(())
    };

    let mut budget = Budget::new(u64::MAX);
    let mut bands = [band()];
    let (peak, total) = allocated_while(|| read(&mut bands, &mut budget).unwrap());
    let segments = bands[0].blocks[0].segments.len();
    let used = budget.used();
    eprintln!(
        "{segments} empty segments from {input} bytes: {used} bytes counted, peak {peak}, \
         {total} allocated"
    );
    assert_eq!(segments, 64 * 164);
    assert_eq!(
        used,
        (164 * 127 * size_of::<usize>()) as u64,
        "the capacities 164, 328, ..., 10 496 that doubling reaches, each counted whole"
    );
    assert!(
        total as u64 <= used + UNCOUNTED,
        "{total} bytes allocated, more than {UNCOUNTED} above the {used} counted"
    );
    match read(&mut [band()], &mut Budget::new(used - 1)) {
        Err(Jp2Error::LimitExceeded { limit, needed }) => {
            assert_eq!(limit, used - 1);
            assert!(needed > limit, "{needed}");
        }
        other => panic!("expected LimitExceeded, got {other:?}"),
    }
}

fn one_byte_per_block(width: u32, height: u32, layers: u32) -> Vec<Vec<u8>> {
    let mut inclusion = TgtTree::create(width, height);
    let mut zero_bitplanes = TgtTree::create(width, height);
    for y in 0..height {
        for x in 0..width {
            inclusion.setvalue(x, y, 0);
            zero_bitplanes.setvalue(x, y, 0);
        }
    }
    (0..layers)
        .map(|layer| {
            let mut w = BioWriter::new();
            w.write(1, 1);
            for y in 0..height {
                for x in 0..width {
                    if layer == 0 {
                        inclusion.encode(&mut w, x, y, 1);
                        zero_bitplanes.encode(&mut w, x, y, 1);
                    } else {
                        w.write(1, 1);
                    }
                    w.write(0, 1);
                    w.write(0, 1);
                    w.write(1, 3);
                }
            }
            w.flush().unwrap();
            let mut packet = w.into_vec();
            packet.extend(vec![0x11; (width * height) as usize]);
            packet
        })
        .collect()
}

fn one_long_code_block(length: u32) -> Vec<u8> {
    let mut inclusion = TgtTree::create(1, 1);
    let mut zero_bitplanes = TgtTree::create(1, 1);
    inclusion.setvalue(0, 0, 0);
    zero_bitplanes.setvalue(0, 0, 0);
    let bits = 32 - length.leading_zeros();
    let mut w = BioWriter::new();
    w.write(1, 1);
    inclusion.encode(&mut w, 0, 0, 1);
    zero_bitplanes.encode(&mut w, 0, 0, 1);
    w.write(0, 1);
    for _ in 3..bits {
        w.write(1, 1);
    }
    w.write(0, 1);
    w.write(length, bits);
    w.flush().unwrap();
    let mut body = w.into_vec();
    body.extend(vec![0x11; length as usize]);
    codestream_shaped((1, 1, 0), 4, Vec::new(), true, &body)
}

#[test]
fn a_long_code_block_is_held_once_beside_the_count() {
    let length = 1 << 20;
    let data = one_long_code_block(length);
    let used = counted(&data, 0);
    let (peak, total) = allocated_while(|| {
        justjp2::decode_with_limit(&data, used).unwrap();
    });
    eprintln!(
        "one code-block of {length} coded bytes: {used} bytes counted, {total} allocated, peak {peak}"
    );
    assert!(used >= 2 * length as u64, "{used} bytes counted");
    let once = used + u64::from(length) + UNCOUNTED;
    assert!(
        peak as u64 <= once,
        "peak {peak}, more than one block above the {used} counted"
    );
    assert!(
        total as u64 <= once,
        "{total} allocated, more than one block above the {used} counted"
    );
}

#[test]
fn coded_bytes_are_held_at_the_size_counted() {
    for layers in [1, 9] {
        let packets = one_byte_per_block(64, 64, layers);
        let input: usize = packets.iter().map(Vec::len).sum();
        let mut bands = [PrecinctBand::new(64, 64, &mut Budget::new(u64::MAX)).unwrap()];
        let mut budget = Budget::new(u64::MAX);
        let (peak, _) = allocated_while(|| {
            for (layer, packet) in (0..).zip(&packets) {
                let read = read_packet(
                    packet,
                    layer,
                    &mut bands,
                    PacketSyntax::default(),
                    &mut budget,
                );
                assert_eq!(read.unwrap(), packet.len());
            }
        });
        let bytes: usize = bands[0].blocks.iter().map(|b| b.data.len()).sum();
        let used = budget.used();
        eprintln!(
            "{bytes} coded bytes in {layers} layers from {input} input bytes: {used} bytes counted, \
             peak {peak}"
        );
        assert_eq!(bytes, 64 * 64 * layers as usize);
        assert!(
            peak as u64 <= used + UNCOUNTED,
            "peak {peak} more than {UNCOUNTED} above the {used} counted"
        );
    }
}

#[test]
fn the_code_blocks_a_header_first_reaches_are_counted() {
    let (width, height) = (1 << 14, 2);
    let packet = one_byte_per_block(width, height, 1).concat();
    let mut bands = [PrecinctBand::new(width, height, &mut Budget::new(u64::MAX)).unwrap()];
    let mut budget = Budget::new(u64::MAX);
    let (_, total) = allocated_while(|| {
        let read = read_packet(&packet, 0, &mut bands, PacketSyntax::default(), &mut budget);
        assert_eq!(read.unwrap(), packet.len());
    });
    let used = budget.used();
    eprintln!("{width}x{height} code-blocks first reached in one header: {used} bytes counted, {total} allocated");
    assert!(
        total as u64 <= used,
        "{total} bytes allocated, more than the {used} counted"
    );
}

#[test]
fn the_sub_bands_of_a_packet_share_one_list_of_first_reached_code_blocks() {
    let counted = |packet: &[u8], sub_bands: usize| {
        let mut bands: Vec<_> = (0..sub_bands)
            .map(|_| PrecinctBand::new(2, 2, &mut Budget::new(u64::MAX)).unwrap())
            .collect();
        let mut budget = Budget::new(u64::MAX);
        let read = read_packet(packet, 0, &mut bands, PacketSyntax::default(), &mut budget);
        assert_eq!(read.unwrap(), packet.len());
        budget.used()
    };
    let one = counted(&[0b1100_0000], 1);
    assert!(one > 0);
    assert_eq!(counted(&[0b1100_0010, 0b0001_0000], 3), one);
}

#[test]
fn a_stream_of_one_coded_byte_per_code_block_allocates_within_the_bytes_counted() {
    let side = 128;
    let blocks = u64::from(side * side);
    let packet = one_byte_per_block(side, side, 1).concat();
    let data = codestream_shaped((4 * side, 4 * side, 0), 0, Vec::new(), true, &packet);
    let used = counted(&data, 0);
    let mut decoded = None;
    let (peak, total) = allocated_while(|| decoded = Some(justjp2::decode_with_limit(&data, used)));
    eprintln!(
        "{0}x{0}, a coded byte for each of {blocks} code-blocks, {1} input bytes: {used} bytes \
         counted, {total} allocated, peak {peak}",
        4 * side,
        data.len()
    );
    decoded.unwrap().unwrap();
    assert!(
        peak as u64 <= used + UNCOUNTED,
        "peak {peak} more than {UNCOUNTED} above the {used} counted"
    );
    let segment_copies = blocks * (1 + 2);
    assert!(
        total as u64 <= used + UNCOUNTED + segment_copies,
        "{total} bytes allocated, more than {UNCOUNTED} and the {segment_copies} of the segment \
         copies above the {used} counted"
    );
    assert!(segment_copies > UNCOUNTED, "{segment_copies}");
    let derived = uncounted_copies(data.len() as u64);
    assert!(
        total as u64 <= used + UNCOUNTED + derived,
        "{total} bytes allocated, more than {UNCOUNTED} and the {derived} of the copies derived \
         from the input above the {used} counted"
    );
}

fn tile_parts(bodies: &[usize]) -> Vec<u8> {
    let data = codestream(1, 4, Vec::new(), true);
    let sot = sots(&data)[0];
    let mut w = VecWriter::new();
    w.write_bytes(&data[..sot]);
    for (part, &body) in bodies.iter().enumerate() {
        write_sot(
            &mut w,
            &SotMarker {
                tile_index: 0,
                tile_part_len: 14 + body as u32,
                tile_part_no: part as u8,
                num_tile_parts: bodies.len() as u8,
            },
        );
        w.write_u16_be(SOD);
        w.write_bytes(&vec![0; body]);
    }
    w.write_u16_be(EOC);
    w.into_vec()
}

#[test]
fn a_tile_body_grown_by_a_later_tile_part_is_counted() {
    let data = tile_parts(&[1 << 16, 1]);
    let used = counted(&data, 0);
    let (peak, total) = allocated_while(|| {
        justjp2::decode_with_limit(&data, used).unwrap();
    });
    eprintln!(
        "a tile body of 65 536 and 1 bytes: {used} bytes counted, {total} allocated, peak {peak}"
    );
    assert!(used >= 3 << 16, "{used} bytes counted");
    assert!(
        peak as u64 <= used + UNCOUNTED,
        "peak {peak} more than {UNCOUNTED} above the {used} counted"
    );
    assert!(
        total as u64 <= used + UNCOUNTED,
        "{total} bytes allocated, more than {UNCOUNTED} above the {used} counted"
    );
}
