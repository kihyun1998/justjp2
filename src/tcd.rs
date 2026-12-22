//! Tile decoder (TCD): from the packets of one tile to its samples.
//!
//! The tile body is read as T.800 packets in the tile's progression order
//! (B.9 to B.12), each code-block is decoded by the block coder (Annex D) and
//! placed in its sub-band, and the inverse wavelet transform (Annex F), the
//! inverse colour transform (G.2, G.3) and the DC level shift (G.1) give the
//! samples. On the irreversible path each sub-band is dequantized (E.1.1)
//! between the block decoder and the inverse 9/7 transform. A reduced decode
//! stops the inverse transform `reduce` levels early and returns the
//! resolution it reaches.
//!
//! Geometry follows the tile-component coordinates of T.800 B.3 to B.7: the
//! tile-component's rectangle on its own grid gives each resolution's and
//! each sub-band's rectangle, precincts partition each resolution, and
//! code-blocks partition each sub-band, both anchored at (0, 0).

use crate::budget::Budget;
use crate::dwt::{self, InverseScratch};
use crate::error::{Jp2Error, Result};
use crate::mct;
use crate::pi::{PacketIndex, PacketOrder, PiComponent, PiResolution, Progression, SharedRaises};
use crate::quantize::{self, StepSize};
use crate::t1::{to_signed, CblkStyle, Orient, MAX_BITPLANES, T1};
use crate::t2::{self, PacketSyntax, PrecinctBand};

/// The precinct size exponent when COD signals no precinct sizes (Scod bit 0
/// clear): PPx = PPy = 15 (T.800 A.6.1).
pub const DEFAULT_PRECINCT_EXP: u32 = 15;

/// The coding parameters of a tile, as its codestream header gives them.
#[derive(Debug, Clone)]
pub struct TileCoding {
    /// Number of quality layers.
    pub num_layers: u32,
    /// The progression order volumes the tile's packets follow, in turn:
    /// its POC's, or one of every packet in COD's progression order.
    pub progressions: Vec<Progression>,
    /// Whether the progressions come from a POC. The last volume of such a
    /// tile may be incomplete (T.800 B.12.3): the packets after the end of
    /// its body are empty.
    pub from_poc: bool,
    /// Scod bit 1: an SOP marker segment may precede each packet.
    pub sop: bool,
    /// Scod bit 2: an EPH marker follows each packet header.
    pub eph: bool,
    /// Whether the inverse colour transform applies to the first three
    /// components: the RCT with the 5/3 transform, the ICT with the 9/7.
    pub use_mct: bool,
    /// The coding of each component of the tile, in component order.
    pub components: Vec<ComponentCoding>,
}

/// The coding of one tile-component: its COC where one applies and its COD
/// otherwise, its QCC or QCD, and its RGN.
#[derive(Debug, Clone)]
pub struct ComponentCoding {
    /// Number of decomposition levels, NL.
    pub num_decomp: u32,
    /// log2 of the nominal code-block width, xcb.
    pub cblk_w_exp: u32,
    /// log2 of the nominal code-block height, ycb.
    pub cblk_h_exp: u32,
    /// The precinct exponents (PPx, PPy) of each resolution level, from the
    /// NL·LL band up: `num_decomp + 1` pairs.
    pub precinct_exps: Vec<(u32, u32)>,
    /// The code-block style.
    pub cblk_style: CblkStyle,
    /// Whether the component uses the reversible 5/3 transform; otherwise
    /// the irreversible 9/7 transform with scalar quantization.
    pub reversible: bool,
    /// Its quantization.
    pub quantization: Quantization,
    /// The Maxshift scaling value `s` of its RGN (T.800 A.6.3), 0 without one.
    pub roi_shift: u32,
}

/// The quantization of one tile-component, as a QCD or QCC gives it.
#[derive(Debug, Clone)]
pub struct Quantization {
    /// Number of guard bits, G.
    pub guard_bits: u32,
    /// The step size (ε_b, μ_b) of each sub-band, in QCD order: the NL·LL
    /// band, then HL, LH and HH of each level from the coarsest. The
    /// reversible transform uses only the exponent.
    pub step_sizes: Vec<StepSize>,
}

/// One component of a tile: its rectangle on the component's own sample grid
/// (`tcx0..tcx1` × `tcy0..tcy1`, T.800 Equation B-12) and its sample format.
#[derive(Debug, Clone)]
pub struct TileComponent {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
    pub precision: u32,
    pub signed: bool,
    /// XRsiz.
    pub dx: u32,
    /// YRsiz.
    pub dy: u32,
}

impl TileComponent {
    pub fn width(&self) -> u32 {
        self.x1 - self.x0
    }

    pub fn height(&self) -> u32 {
        self.y1 - self.y0
    }

    pub(crate) fn rect(&self) -> Rect {
        Rect {
            x0: self.x0,
            y0: self.y0,
            x1: self.x1,
            y1: self.y1,
        }
    }
}

// ---------------------------------------------------------------------------
// ---------------------------------------------------------------------------

fn shl_sat(v: u32, k: u32) -> u32 {
    (u64::from(v) << k).min(u64::from(u32::MAX)) as u32
}

fn ceil_div_pow2(v: i64, k: u32) -> i64 {
    -((-v) >> k.min(i64::BITS - 1))
}

/// A rectangle `x0..x1` × `y0..y1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
}

impl Rect {
    pub(crate) fn width(&self) -> u32 {
        self.x1 - self.x0
    }

    pub(crate) fn height(&self) -> u32 {
        self.y1 - self.y0
    }

    fn is_empty(&self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }

    fn intersect(&self, other: &Rect) -> Rect {
        let x0 = self.x0.max(other.x0);
        let y0 = self.y0.max(other.y0);
        Rect {
            x0,
            y0,
            x1: self.x1.min(other.x1).max(x0),
            y1: self.y1.min(other.y1).max(y0),
        }
    }
}

/// The rectangle of resolution level `r` of a tile-component with `num_decomp`
/// levels (T.800 Equation B-14).
pub fn resolution_rect(tile_comp: Rect, num_decomp: u32, r: u32) -> Rect {
    let k = num_decomp - r;
    let c = |v: u32| ceil_div_pow2(i64::from(v), k) as u32;
    Rect {
        x0: c(tile_comp.x0),
        y0: c(tile_comp.y0),
        x1: c(tile_comp.x1),
        y1: c(tile_comp.y1),
    }
}

/// The rectangle of a sub-band at decomposition level `nb >= 1` with offsets
/// (`xob`, `yob`) from Table B.1, in the sub-band's own coordinates (T.800
/// Equation B-15). For the NL·LL band use [`resolution_rect`] at level 0.
pub fn band_rect(tile_comp: Rect, nb: u32, xob: u32, yob: u32) -> Rect {
    let c = |v: u32, ob: u32| {
        let shifted = i64::from(v) - (i64::from(ob) << (nb - 1));
        ceil_div_pow2(shifted, nb).max(0) as u32
    };
    Rect {
        x0: c(tile_comp.x0, xob),
        y0: c(tile_comp.y0, yob),
        x1: c(tile_comp.x1, xob),
        y1: c(tile_comp.y1, yob),
    }
}

/// The number of precincts across and down a resolution `res` partitioned
/// into `2^ppx` × `2^ppy` precincts anchored at (0, 0) (T.800 Equation B-16).
pub fn precinct_count(res: Rect, ppx: u32, ppy: u32) -> (u32, u32) {
    if res.is_empty() {
        return (0, 0);
    }
    let across = res.x1.div_ceil(1 << ppx) - (res.x0 >> ppx);
    let down = res.y1.div_ceil(1 << ppy) - (res.y0 >> ppy);
    (across, down)
}

#[derive(Debug, Clone)]
struct Band {
    orient: Orient,
    rect: Rect,
    buf_x: u32,
    buf_y: u32,
    step: StepSize,
    max_bitplanes: u32,
}

#[derive(Debug)]
struct PrecinctBandGeometry {
    first_x: u32,
    first_y: u32,
}

#[derive(Debug)]
struct Resolution {
    bands: Vec<Band>,
    cblk_w_exp: u32,
    cblk_h_exp: u32,
    precincts: Vec<Vec<PrecinctBand>>,
    geometry: Vec<Vec<PrecinctBandGeometry>>,
}

fn resolution_pi(tile_comp: Rect, coding: &ComponentCoding, r: u32) -> Result<PiResolution> {
    let res_rect = resolution_rect(tile_comp, coding.num_decomp, r);
    let (ppx, ppy) = *coding
        .precinct_exps
        .get(r as usize)
        .ok_or_else(|| Jp2Error::InvalidData(format!("no precinct size for resolution {r}")))?;
    let (precincts_across, precincts_down) = precinct_count(res_rect, ppx, ppy);
    Ok(PiResolution {
        x0: res_rect.x0,
        y0: res_rect.y0,
        ppx,
        ppy,
        precincts_across,
        precincts_down,
    })
}

fn build_resolution(
    tile_comp: Rect,
    coding: &ComponentCoding,
    r: u32,
    pi: &PiResolution,
    budget: &mut Budget,
) -> Result<Resolution> {
    let nl = coding.num_decomp;
    let res_rect = resolution_rect(tile_comp, nl, r);
    let (ppx, ppy) = (pi.ppx, pi.ppy);

    let (band_ppx, band_ppy) = if r == 0 {
        (ppx, ppy)
    } else {
        (ppx.saturating_sub(1), ppy.saturating_sub(1))
    };
    let cblk_w_exp = coding.cblk_w_exp.min(band_ppx);
    let cblk_h_exp = coding.cblk_h_exp.min(band_ppy);

    let quantization = &coding.quantization;
    let step_and_bitplanes = |index: usize| -> Result<(StepSize, u32)> {
        let step = *quantization.step_sizes.get(index).ok_or_else(|| {
            Jp2Error::InvalidData(format!("QCD has no step size for sub-band {index}"))
        })?;
        let max_bitplanes = (quantization.guard_bits + u32::from(step.exponent))
            .checked_sub(1)
            .ok_or_else(|| {
                Jp2Error::InvalidData("sub-band with no bit-planes (G + exponent = 0)".to_string())
            })?;
        Ok((step, max_bitplanes))
    };

    budget.charge::<Band>(if r == 0 { 1 } else { 3 })?;
    let bands = if r == 0 {
        let (step, max_bitplanes) = step_and_bitplanes(0)?;
        vec![Band {
            orient: Orient::LL,
            rect: res_rect,
            buf_x: 0,
            buf_y: 0,
            step,
            max_bitplanes,
        }]
    } else {
        let lower = resolution_rect(tile_comp, nl, r - 1);
        let nb = nl - r + 1;
        let mut bands = Vec::with_capacity(3);
        for (j, (orient, xob, yob)) in [(Orient::HL, 1, 0), (Orient::LH, 0, 1), (Orient::HH, 1, 1)]
            .into_iter()
            .enumerate()
        {
            let (step, max_bitplanes) = step_and_bitplanes(1 + 3 * (r as usize - 1) + j)?;
            bands.push(Band {
                orient,
                rect: band_rect(tile_comp, nb, xob, yob),
                buf_x: xob * lower.width(),
                buf_y: yob * lower.height(),
                step,
                max_bitplanes,
            });
        }
        bands
    };

    let first_px = res_rect.x0 >> ppx;
    let first_py = res_rect.y0 >> ppy;

    let count = u64::from(pi.precincts_across) * u64::from(pi.precincts_down);
    budget.charge_nested::<PrecinctBand>(count, bands.len() as u64)?;
    budget.charge_nested::<PrecinctBandGeometry>(count, bands.len() as u64)?;
    let mut precincts = Vec::with_capacity(count as usize);
    let mut geometry = Vec::with_capacity(count as usize);
    for py in 0..pi.precincts_down {
        for px in 0..pi.precincts_across {
            let mut bands_here = Vec::with_capacity(bands.len());
            let mut geometry_here = Vec::with_capacity(bands.len());
            for band in &bands {
                let precinct = Rect {
                    x0: shl_sat(first_px + px, band_ppx),
                    y0: shl_sat(first_py + py, band_ppy),
                    x1: shl_sat(first_px + px + 1, band_ppx),
                    y1: shl_sat(first_py + py + 1, band_ppy),
                }
                .intersect(&band.rect);
                if precinct.is_empty() {
                    bands_here.push(PrecinctBand::new(0, 0, budget)?);
                    geometry_here.push(PrecinctBandGeometry {
                        first_x: 0,
                        first_y: 0,
                    });
                    continue;
                }
                let first_x = precinct.x0 >> cblk_w_exp;
                let first_y = precinct.y0 >> cblk_h_exp;
                let across = precinct.x1.div_ceil(1 << cblk_w_exp) - first_x;
                let down = precinct.y1.div_ceil(1 << cblk_h_exp) - first_y;
                bands_here.push(PrecinctBand::new(across, down, budget)?);
                geometry_here.push(PrecinctBandGeometry { first_x, first_y });
            }
            precincts.push(bands_here);
            geometry.push(geometry_here);
        }
    }

    Ok(Resolution {
        bands,
        cblk_w_exp,
        cblk_h_exp,
        precincts,
        geometry,
    })
}

// ---------------------------------------------------------------------------
// Decode
// ---------------------------------------------------------------------------

/// A tile's packet data: the bodies of its tile-parts, in order, and its
/// packet headers where PPM or PPT carry them (T.800 A.7.4, A.7.5).
#[derive(Debug, Clone, Copy)]
pub struct TilePackets<'a> {
    /// The packets, or their bodies alone where `headers` is given.
    pub body: &'a [u8],
    /// The packet headers, in packet order, where PPM or PPT carry them.
    pub headers: Option<&'a [u8]>,
}

/// Decode one tile: `packets` is the tile's packet data, `tile` its
/// rectangle on the reference grid,
/// `components` the tile's components on their own grids, and `reduce` the
/// number of finest resolution levels to discard, at most the `num_decomp`
/// of every component's coding.
/// What [`decode_with_limit`](crate::decode_with_limit) counts for a tile is
/// charged to `budget` before it is allocated. `blocks` is the block
/// decoder's workspace, kept from tile to tile.
///
/// Returns each component's samples, row-major: the rectangle of resolution
/// `num_decomp − reduce` of the tile-component (T.800 B-14).
///
/// # Errors
/// `InvalidData` when `reduce` exceeds a component's decomposition levels,
/// when `coding` does not hold one coding per component, or when the colour
/// transform is over components of differing wavelet transforms (T.800
/// Table A.17), or when `headers` end before the packets of a tile without
/// POC do, besides what the packets and code-blocks hold.
pub fn decode_tile(
    packets: TilePackets,
    tile: Rect,
    components: &[TileComponent],
    coding: &TileCoding,
    reduce: u32,
    budget: &mut Budget,
    blocks: &mut T1,
) -> Result<Vec<Vec<i32>>> {
    decode_tile_sharing(
        packets,
        tile,
        components,
        (coding, None),
        reduce,
        budget,
        blocks,
    )
}

pub(crate) fn decode_tile_sharing(
    packets: TilePackets,
    tile: Rect,
    components: &[TileComponent],
    (coding, shared): (&TileCoding, Option<&mut SharedRaises>),
    reduce: u32,
    budget: &mut Budget,
    blocks: &mut T1,
) -> Result<Vec<Vec<i32>>> {
    check_tile_coding(components, coding, reduce)?;
    let pi_comps = pi_components(components, coding, budget)?;
    let order = PacketOrder::sharing(
        shared,
        &coding.progressions,
        coding.num_layers,
        &pi_comps,
        budget,
    )?;
    if !coding.from_poc {
        check_packet_count(order.count(), packets)?;
    }
    let mut resolutions = build_resolutions(components, coding, &pi_comps, budget)?;
    let packet_list = order.list(tile.x0, tile.y0, budget)?;
    read_packets(packets, packet_list, coding, &mut resolutions, budget)?;

    budget.charge::<Decoded>(components.len() as u64)?;
    let mut decoded = Vec::with_capacity(components.len());
    for ((comp, comp_resolutions), comp_coding) in
        components.iter().zip(&resolutions).zip(&coding.components)
    {
        decoded.push(decode_component(
            comp,
            comp_resolutions,
            comp_coding,
            reduce,
            budget,
            blocks,
        )?);
    }
    if coding.use_mct {
        inverse_colour_transform(&mut decoded)?;
    }
    samples(components, decoded, budget)
}

fn check_tile_coding(components: &[TileComponent], coding: &TileCoding, reduce: u32) -> Result<()> {
    if coding.components.len() != components.len() {
        return Err(Jp2Error::InvalidData(format!(
            "coding for {} components in a tile of {}",
            coding.components.len(),
            components.len()
        )));
    }
    for (c, comp_coding) in coding.components.iter().enumerate() {
        let nl = comp_coding.num_decomp;
        if reduce > nl {
            return Err(Jp2Error::InvalidData(format!(
                "reduce {reduce} is more than the {nl} decomposition levels of component {c} \
                 in a tile"
            )));
        }
    }
    Ok(())
}

fn levels(coding: &TileCoding) -> u64 {
    coding
        .components
        .iter()
        .map(|c| u64::from(c.num_decomp) + 1)
        .sum()
}

fn pi_components(
    components: &[TileComponent],
    coding: &TileCoding,
    budget: &mut Budget,
) -> Result<Vec<PiComponent>> {
    budget.charge::<PiComponent>(components.len() as u64)?;
    budget.charge::<PiResolution>(levels(coding))?;
    let mut pi_comps = Vec::with_capacity(components.len());
    for (comp, comp_coding) in components.iter().zip(&coding.components) {
        let mut resolutions = Vec::with_capacity(comp_coding.num_decomp as usize + 1);
        for r in 0..=comp_coding.num_decomp {
            resolutions.push(resolution_pi(comp.rect(), comp_coding, r)?);
        }
        pi_comps.push(PiComponent {
            dx: comp.dx,
            dy: comp.dy,
            resolutions,
        });
    }
    Ok(pi_comps)
}

fn check_packet_count(count: u64, packets: TilePackets) -> Result<()> {
    let (bytes, what) = match packets.headers {
        Some(headers) => (headers.len(), "packet headers"),
        None => (packets.body.len(), "a tile body"),
    };
    if count > bytes as u64 {
        return Err(Jp2Error::InvalidData(format!(
            "{count} packets cannot fit in {what} of {bytes} bytes"
        )));
    }
    Ok(())
}

fn build_resolutions(
    components: &[TileComponent],
    coding: &TileCoding,
    pi_comps: &[PiComponent],
    budget: &mut Budget,
) -> Result<Vec<Vec<Resolution>>> {
    budget.charge::<Resolution>(levels(coding))?;
    budget.charge::<Vec<Resolution>>(components.len() as u64)?;
    let mut resolutions = Vec::with_capacity(components.len());
    for ((comp, pi_comp), comp_coding) in components.iter().zip(pi_comps).zip(&coding.components) {
        let mut comp_resolutions = Vec::with_capacity(pi_comp.resolutions.len());
        for (pi, r) in pi_comp.resolutions.iter().zip(0..) {
            comp_resolutions.push(build_resolution(comp.rect(), comp_coding, r, pi, budget)?);
        }
        resolutions.push(comp_resolutions);
    }
    Ok(resolutions)
}

fn decode_component(
    comp: &TileComponent,
    resolutions: &[Resolution],
    coding: &ComponentCoding,
    reduce: u32,
    budget: &mut Budget,
    blocks: &mut T1,
) -> Result<Decoded> {
    let keep = coding.num_decomp - reduce;
    let out = resolution_rect(comp.rect(), coding.num_decomp, keep);
    let kept = &resolutions[..=keep as usize];
    let coefficients = decode_code_blocks(out, kept, coding, budget, blocks)?;
    Ok(if coding.reversible {
        let mut buf = coefficients;
        let mut scratch = InverseScratch::charged(out, keep, budget)?;
        dwt::dwt53_inverse_2d_at(&mut buf, out, keep, &mut scratch);
        Decoded::Exact(buf)
    } else {
        let mut buf = dequantize(comp.precision, out, kept, &coefficients, budget)?;
        let mut scratch = InverseScratch::charged(out, keep, budget)?;
        dwt::dwt97_inverse_2d_at(&mut buf, out, keep, &mut scratch);
        Decoded::Real(buf)
    })
}

fn inverse_colour_transform(decoded: &mut [Decoded]) -> Result<()> {
    if let [first, second, third, ..] = decoded {
        match (first, second, third) {
            (Decoded::Exact(c0), Decoded::Exact(c1), Decoded::Exact(c2)) => {
                mct::rct_inverse(c0, c1, c2)
            }
            (Decoded::Real(c0), Decoded::Real(c1), Decoded::Real(c2)) => {
                mct::ict_inverse(c0, c1, c2)
            }
            _ => {
                return Err(Jp2Error::InvalidData(
                    "the colour transform over components of differing wavelet transforms"
                        .to_string(),
                ))
            }
        }
    }
    Ok(())
}

fn samples(
    components: &[TileComponent],
    decoded: Vec<Decoded>,
    budget: &mut Budget,
) -> Result<Vec<Vec<i32>>> {
    budget.charge::<Vec<i32>>(components.len() as u64)?;
    let mut samples = Vec::with_capacity(components.len());
    for (comp, decoded) in components.iter().zip(decoded) {
        let mut data = match decoded {
            Decoded::Exact(data) => data,
            Decoded::Real(real) => {
                budget.charge::<i32>(real.len() as u64)?;
                real.into_iter()
                    .map(|v| v.round_ties_even() as i32)
                    .collect()
            }
        };
        level_shift_and_clip(&mut data, comp.precision, comp.signed);
        samples.push(data);
    }
    Ok(samples)
}

enum Decoded {
    Exact(Vec<i32>),
    Real(Vec<f64>),
}

fn read_packets(
    TilePackets { body, headers }: TilePackets,
    order: Vec<PacketIndex>,
    coding: &TileCoding,
    resolutions: &mut [Vec<Resolution>],
    budget: &mut Budget,
) -> Result<()> {
    let mut pos = 0usize;
    let mut header_pos = 0usize;
    for (index, packet) in order.into_iter().enumerate() {
        let syntax = PacketSyntax {
            sop: coding.sop,
            eph: coding.eph,
            cblk_style: coding.components[packet.comp as usize].cblk_style,
        };
        let res = &mut resolutions[packet.comp as usize][packet.res as usize];
        let bands = &mut res.precincts[packet.precinct as usize];
        match headers {
            Some(headers) => {
                if header_pos == headers.len() {
                    if coding.from_poc {
                        break;
                    }
                    return Err(Jp2Error::InvalidData(format!(
                        "the packet headers end before packet {index} of the tile"
                    )));
                }
                let (header_len, body_len) = t2::read_packed_packet(
                    &headers[header_pos..],
                    &body[pos..],
                    packet.layer,
                    bands,
                    syntax,
                    budget,
                )?;
                header_pos += header_len;
                pos += body_len;
            }
            None => {
                if pos == body.len() && coding.from_poc {
                    break;
                }
                pos += t2::read_packet(&body[pos..], packet.layer, bands, syntax, budget)?;
            }
        }
    }
    Ok(())
}

fn decode_code_blocks(
    out: Rect,
    resolutions: &[Resolution],
    coding: &ComponentCoding,
    budget: &mut Budget,
    blocks: &mut T1,
) -> Result<Vec<i32>> {
    budget.charge::<i32>(u64::from(out.width()) * u64::from(out.height()))?;
    let width = out.width() as usize;
    let mut buf = vec![0i32; width * out.height() as usize];

    for res in resolutions {
        for (bands, geometry) in res.precincts.iter().zip(&res.geometry) {
            for ((precinct_band, place), band) in bands.iter().zip(geometry).zip(&res.bands) {
                decode_precinct_band(
                    &mut buf,
                    width,
                    (res, band, precinct_band, place),
                    coding,
                    budget,
                    blocks,
                )?;
            }
        }
    }
    Ok(buf)
}

fn dequantize(
    precision: u32,
    out_rect: Rect,
    resolutions: &[Resolution],
    doubled: &[i32],
    budget: &mut Budget,
) -> Result<Vec<f64>> {
    budget.charge::<f64>(doubled.len() as u64)?;
    let stride = out_rect.width() as usize;
    let mut out = vec![0.0; doubled.len()];
    for band in resolutions.iter().flat_map(|res| &res.bands) {
        let delta = band
            .step
            .delta(quantize::nominal_range(precision, band.orient));
        let w = band.rect.width() as usize;
        for y in 0..band.rect.height() as usize {
            let start = (band.buf_y as usize + y) * stride + band.buf_x as usize;
            quantize::dequantize_band(
                &doubled[start..start + w],
                delta,
                &mut out[start..start + w],
            );
        }
    }
    Ok(out)
}

fn decode_precinct_band(
    buf: &mut [i32],
    stride: usize,
    (res, band, precinct_band, place): (&Resolution, &Band, &PrecinctBand, &PrecinctBandGeometry),
    coding: &ComponentCoding,
    budget: &mut Budget,
    t1: &mut T1,
) -> Result<()> {
    let decode = if coding.reversible {
        T1::decode_cblk
    } else {
        T1::decode_cblk_doubled
    };
    for y in 0..precinct_band.height {
        for x in 0..precinct_band.width {
            let block = &precinct_band.blocks[(y * precinct_band.width + x) as usize];
            if block.num_passes == 0 {
                continue;
            }
            let cbx = place.first_x + x;
            let cby = place.first_y + y;
            let area = Rect {
                x0: shl_sat(cbx, res.cblk_w_exp),
                y0: shl_sat(cby, res.cblk_h_exp),
                x1: shl_sat(cbx + 1, res.cblk_w_exp),
                y1: shl_sat(cby + 1, res.cblk_h_exp),
            }
            .intersect(&band.rect);

            let numbps = (band.max_bitplanes + coding.roi_shift)
                .checked_sub(block.zero_bitplanes)
                .ok_or_else(|| {
                    Jp2Error::InvalidData(format!(
                        "code-block with {} zero bit-planes in a sub-band of {}",
                        block.zero_bitplanes,
                        band.max_bitplanes + coding.roi_shift
                    ))
                })?;
            if numbps > MAX_BITPLANES {
                return Err(Jp2Error::UnsupportedFeature(format!(
                    "code-block with {numbps} bit-planes; at most {MAX_BITPLANES} are decoded"
                )));
            }

            t1.reset_for(area.width(), area.height(), budget)?;
            decode(
                t1,
                &block.data,
                block.num_passes,
                band.orient,
                coding.roi_shift,
                numbps,
                coding.cblk_style,
                &block.segments,
            )?;
            let w = area.width() as usize;
            let left = (band.buf_x + area.x0 - band.rect.x0) as usize;
            let top = (band.buf_y + area.y0 - band.rect.y0) as usize;
            for (row, chunk) in t1.data.chunks(w.max(1)).enumerate() {
                let start = (top + row) * stride + left;
                for (d, &v) in buf[start..start + chunk.len()].iter_mut().zip(chunk) {
                    *d = to_signed(v);
                }
            }
        }
    }
    Ok(())
}

fn level_shift_and_clip(data: &mut [i32], precision: u32, signed: bool) {
    let half = 1i64 << (precision - 1);
    let (shift, min, max) = if signed {
        (0, -half, half - 1)
    } else {
        (half, 0, 2 * half - 1)
    };
    for v in data {
        *v = (i64::from(*v) + shift).clamp(min, max) as i32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolution_origin_and_precinct_counts_follow_b_14_and_b_16() {
        let coding = ComponentCoding {
            num_decomp: 2,
            cblk_w_exp: 6,
            cblk_h_exp: 6,
            precinct_exps: vec![(3, 3), (3, 4), (4, 3)],
            cblk_style: CblkStyle::empty(),
            reversible: true,
            quantization: Quantization {
                guard_bits: 2,
                step_sizes: vec![
                    StepSize {
                        exponent: 8,
                        mantissa: 0
                    };
                    7
                ],
            },
            roi_shift: 0,
        };
        let tile_comp = Rect {
            x0: 13,
            y0: 11,
            x1: 26,
            y1: 22,
        };
        let found: Vec<_> = (0..=2)
            .map(|r| {
                let pi = resolution_pi(tile_comp, &coding, r).unwrap();
                (
                    pi.x0,
                    pi.y0,
                    pi.ppx,
                    pi.ppy,
                    pi.precincts_across,
                    pi.precincts_down,
                )
            })
            .collect();
        assert_eq!(
            found,
            [(4, 3, 3, 3, 1, 1), (7, 6, 3, 4, 2, 1), (13, 11, 4, 3, 2, 2)]
        );
    }
}
