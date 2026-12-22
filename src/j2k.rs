//! J2K codestream decoding (ITU-T T.800 Annex A).
//!
//! Reads the main header, checks that the codestream uses only what the tile
//! decoder reads, gathers each tile's tile-parts, decodes every tile as
//! [`tcd::decode_tile`] does and places it in the image.
//!
//! What is read: any number of tiles, each in any number of tile-parts,
//! with COD, COC, QCD, QCC and RGN in the main header or in a tile's first
//! tile-part header, each component coded and quantized as its own COC and
//! QCC say where it has them; the reversible 5/3 transform without
//! quantization, with or without
//! the reversible colour transform, or the irreversible 9/7 transform with
//! derived or expounded scalar quantization, with or without the irreversible
//! colour transform; all five progression orders, changed by POC in the main
//! header or in tile-part headers, any precinct sizes, SOP and
//! EPH markers, any number of layers and every code-block style flag of
//! Part 1; packet headers in the tile data or packed in PPM or PPT marker
//! segments; any sub-sampling of components and any image and tile offsets;
//! a region of interest by the Maxshift method.
//! Anything else T.800 allows is refused with
//! [`Jp2Error::UnsupportedFeature`]; what it does not allow, such as a
//! quantization style the transform does not take, is
//! [`Jp2Error::InvalidData`].

use std::collections::BTreeMap;

use crate::budget::{grow, Budget};
use crate::error::{Jp2Error, Result};
use crate::marker::*;
use crate::pi::{Progression, SharedRaises};
use crate::quantize::{self, StepSize};
use crate::stream::SliceReader;
use crate::t1::{CblkStyle, T1};
use crate::tcd::{
    self, ComponentCoding, Quantization, Rect, TileCoding, TileComponent, TilePackets,
    DEFAULT_PRECINCT_EXP,
};
use crate::types::ProgOrder;
use crate::{ChannelType, Component, Image, DEFAULT_LIMIT};

/// J2K codestream header information (parsed from SIZ, COD, COC, QCD, QCC
/// and RGN).
#[derive(Debug, Clone)]
pub struct J2kHeader {
    pub siz: SizMarker,
    pub cod: CodMarker,
    pub qcd: QcdMarker,
    /// The main header's QCC markers, by the index of the component each
    /// one is for.
    pub qcc: BTreeMap<u16, QcdMarker>,
    /// The main header's COC markers, by the index of the component each
    /// one is for.
    pub coc: BTreeMap<u16, CocMarker>,
    /// The main header's RGN markers, by the index of the component each
    /// one is for.
    pub rgn: BTreeMap<u16, RgnMarker>,
    /// The main header's POC marker.
    pub poc: Option<PocMarker>,
}

pub(crate) const MAX_PRECISION: u32 = 30;

/// Decode a J2K codestream.
pub fn j2k_decode(data: &[u8]) -> Result<Image> {
    j2k_decode_with_reduce(data, 0)
}

/// Decode a J2K codestream at a reduced resolution: the finest `reduce`
/// resolution levels of every tile-component are discarded, and each
/// component is the image of its resolution `NL − reduce`, of size
/// `ceil(width / 2^reduce)` × `ceil(height / 2^reduce)` on its grid.
///
/// # Errors
/// `InvalidData` when `reduce` exceeds the decomposition levels of a
/// tile-component;
/// `LimitExceeded` when the decode would allocate more than
/// [`DEFAULT_LIMIT`] bytes, counted as
/// [`decode_with_limit`](crate::decode_with_limit) counts them.
pub fn j2k_decode_with_reduce(data: &[u8], reduce: u32) -> Result<Image> {
    j2k_decode_with_budget(data, reduce, &mut Budget::new(DEFAULT_LIMIT))
}

/// Decode a J2K codestream as [`j2k_decode_with_reduce`] does, charging to
/// `budget` each buffer [`decode_with_limit`](crate::decode_with_limit)
/// counts before allocating it.
///
/// # Errors
/// As [`j2k_decode_with_reduce`], with `LimitExceeded` at `budget`'s limit.
pub fn j2k_decode_with_budget(data: &[u8], reduce: u32, budget: &mut Budget) -> Result<Image> {
    let mut reader = SliceReader::new(data);
    let header = read_main_header(&mut reader, budget)?;
    let not_power_of_two = first_factor_not_a_power_of_two(&header.siz.comps, budget);
    check_main_header(&header, not_power_of_two)?;
    if header.stop != SOT {
        return Err(Jp2Error::InvalidData(
            "codestream has no tile-part".to_string(),
        ));
    }

    let siz = &header.siz;
    let image_rect = image_rect(siz);
    let origin = |c: &SizComp| reduced(component_rect(image_rect, c), reduce);
    budget.charge::<i32>(siz.comps.iter().map(origin).fold(0u64, |sum, r| {
        sum.saturating_add(u64::from(r.width()) * u64::from(r.height()))
    }))?;
    let num_comps = siz.comps.len() as u64;
    budget.charge::<Rect>(num_comps)?;
    budget.charge::<Vec<i32>>(num_comps)?;
    budget.charge::<Component>(num_comps)?;
    let origins: Vec<Rect> = siz.comps.iter().map(origin).collect();

    let (across, down) = tile_grid(siz);
    let ppm = if header.ppm.is_empty() {
        None
    } else {
        Some(ppm_series(&header.ppm, budget)?)
    };
    let tiles = read_tile_parts(
        data,
        &mut reader,
        siz,
        not_power_of_two,
        across * down,
        ppm.as_deref(),
        budget,
    )?;
    let mut main: Option<(TileCoding, SharedRaises)> = None;
    let mut blocks = T1::new(0, 0);

    let mut samples: Vec<Vec<i32>> = origins
        .iter()
        .map(|r| vec![0; r.width() as usize * r.height() as usize])
        .collect();

    for (index, tile) in tiles.iter().enumerate() {
        let rect = tile_rect(siz, index as u32);
        budget.charge::<TileComponent>(num_comps)?;
        let components: Vec<TileComponent> = siz
            .comps
            .iter()
            .map(|c| {
                let r = component_rect(rect, c);
                TileComponent {
                    x0: r.x0,
                    y0: r.y0,
                    x1: r.x1,
                    y1: r.y1,
                    precision: c.bit_depth(),
                    signed: c.is_signed(),
                    dx: u32::from(c.dx),
                    dy: u32::from(c.dy),
                }
            })
            .collect();
        let own = tile.cod.is_some()
            || tile.poc.is_some()
            || tile.qcd.is_some()
            || !tile.per_component.is_empty();
        let tile_own;
        let coding = if own {
            tile_own = tile_coding(&header, Some(tile), budget)?;
            (&tile_own, None)
        } else {
            let (coding, raises) = match &mut main {
                Some(main) => main,
                None => main.insert((tile_coding(&header, None, budget)?, SharedRaises::default())),
            };
            (&*coding, Some(raises))
        };
        let packets = TilePackets {
            body: &tile.body,
            headers: tile.headers.as_deref(),
        };
        let decoded = tcd::decode_tile_sharing(
            packets,
            rect,
            &components,
            coding,
            reduce,
            budget,
            &mut blocks,
        )?;

        for (((comp, origin), out), image) in components
            .iter()
            .zip(&origins)
            .zip(decoded)
            .zip(samples.iter_mut())
        {
            let place = reduced(comp.rect(), reduce);
            let stride = (origin.x1 - origin.x0) as usize;
            let width = (place.x1 - place.x0) as usize;
            for (row, chunk) in out.chunks(width.max(1)).enumerate() {
                let y = (place.y0 - origin.y0) as usize + row;
                let start = y * stride + (place.x0 - origin.x0) as usize;
                image[start..start + chunk.len()].copy_from_slice(chunk);
            }
        }
    }

    let area = reduced(image_rect, reduce);
    let components = siz
        .comps
        .iter()
        .zip(origins)
        .zip(samples)
        .map(|((c, rect), data)| Component {
            data,
            x0: rect.x0,
            y0: rect.y0,
            width: rect.width(),
            height: rect.height(),
            precision: c.bit_depth(),
            signed: c.is_signed(),
            dx: u32::from(c.dx),
            dy: u32::from(c.dy),
            channel_type: ChannelType::Unspecified,
        })
        .collect();
    Ok(Image {
        x0: area.x0,
        y0: area.y0,
        width: area.width(),
        height: area.height(),
        components,
        color: None,
    })
}

/// Read just the J2K main header (SIZ, COD, COC, QCD, QCC and RGN) without
/// decoding tile data. The segments are read, not checked: a COD, COC or RGN
/// that `j2k_decode` refuses is returned as it is. The POC and PPM segments are
/// read too, though not returned: one that cannot be read, a second POC, or a
/// second PPM of one Zppm is `InvalidData` here as in `j2k_decode`.
pub fn j2k_read_header(data: &[u8]) -> Result<J2kHeader> {
    let mut reader = SliceReader::new(data);
    let main = read_main_header(&mut reader, &mut Budget::new(u64::MAX))?;
    Ok(J2kHeader {
        siz: main.siz,
        cod: main.cod,
        qcd: main.qcd,
        qcc: main.per_component.qcc.entries.into_iter().collect(),
        coc: main.per_component.coc.entries.into_iter().collect(),
        rgn: main.per_component.rgn.entries.into_iter().collect(),
        poc: main.poc,
    })
}

fn image_rect(siz: &SizMarker) -> Rect {
    Rect {
        x0: siz.x_offset,
        y0: siz.y_offset,
        x1: siz.width,
        y1: siz.height,
    }
}

fn tile_grid(siz: &SizMarker) -> (u32, u32) {
    (
        (siz.width - siz.tile_x_offset).div_ceil(siz.tile_width),
        (siz.height - siz.tile_y_offset).div_ceil(siz.tile_height),
    )
}

fn tile_rect(siz: &SizMarker, index: u32) -> Rect {
    let (across, _) = tile_grid(siz);
    let (p, q) = (index % across, index / across);
    let edge = |offset: u32, size: u32, n: u32| {
        (u64::from(offset) + u64::from(size) * u64::from(n)).min(u64::from(u32::MAX)) as u32
    };
    Rect {
        x0: edge(siz.tile_x_offset, siz.tile_width, p).max(siz.x_offset),
        y0: edge(siz.tile_y_offset, siz.tile_height, q).max(siz.y_offset),
        x1: edge(siz.tile_x_offset, siz.tile_width, p + 1).min(siz.width),
        y1: edge(siz.tile_y_offset, siz.tile_height, q + 1).min(siz.height),
    }
}

fn component_rect(rect: Rect, comp: &SizComp) -> Rect {
    let (dx, dy) = (u32::from(comp.dx), u32::from(comp.dy));
    Rect {
        x0: rect.x0.div_ceil(dx),
        y0: rect.y0.div_ceil(dy),
        x1: rect.x1.div_ceil(dx),
        y1: rect.y1.div_ceil(dy),
    }
}

fn reduced(rect: Rect, reduce: u32) -> Rect {
    tcd::resolution_rect(rect, reduce, 0)
}

fn tile_coding(
    header: &MainHeader,
    tile: Option<&TileData>,
    budget: &mut Budget,
) -> Result<TileCoding> {
    let tile_cod = tile.and_then(|t| t.cod.as_ref());
    let cod = tile_cod.unwrap_or(&header.cod);
    let none = TileData::default();
    let tile = tile.unwrap_or(&none);

    let num_comps = header.siz.num_comps;
    budget.charge::<ComponentCoding>(u64::from(num_comps))?;
    let mut components = Vec::with_capacity(usize::from(num_comps));
    for i in 0..num_comps {
        let style = tile
            .per_component
            .coc
            .get(i)
            .map(|coc| &coc.style)
            .or(tile_cod.map(|cod| &cod.style))
            .or(header.per_component.coc.get(i).map(|coc| &coc.style))
            .unwrap_or(&header.cod.style);
        let qcd = tile
            .per_component
            .qcc
            .get(i)
            .or(tile.qcd.as_ref())
            .or(header.per_component.qcc.get(i))
            .unwrap_or(&header.qcd);
        let shift = tile
            .per_component
            .rgn
            .get(i)
            .or(header.per_component.rgn.get(i))
            .map_or(0, |rgn| rgn.shift);
        components.push(component_coding(style, qcd, shift, budget)?);
    }
    let poc = tile.poc.as_ref().or(header.poc.as_ref());
    let progressions = match poc {
        Some(poc) => {
            budget.charge::<Progression>(poc.changes.len() as u64)?;
            let mut progressions = Vec::with_capacity(poc.changes.len());
            for change in &poc.changes {
                progressions.push(Progression {
                    order: progression_order(change.order, "POC")?,
                    layer_end: u32::from(change.layer_end),
                    res_start: u32::from(change.res_start),
                    res_end: u32::from(change.res_end),
                    comp_start: u32::from(change.comp_start),
                    comp_end: u32::from(change.comp_end),
                });
            }
            progressions
        }
        None => {
            budget.charge::<Progression>(1)?;
            vec![Progression::whole(progression_order(
                cod.prog_order,
                "COD",
            )?)]
        }
    };
    Ok(TileCoding {
        num_layers: u32::from(cod.num_layers),
        progressions,
        from_poc: poc.is_some(),
        sop: cod.coding_style & 0x02 != 0,
        eph: cod.coding_style & 0x04 != 0,
        use_mct: cod.mct == 1,
        components,
    })
}

fn component_coding(
    style: &ComponentStyle,
    qcd: &QcdMarker,
    roi_shift: u8,
    budget: &mut Budget,
) -> Result<ComponentCoding> {
    let num_decomp = u32::from(style.num_decomp);
    budget.charge::<(u32, u32)>(u64::from(num_decomp) + 1)?;
    let precinct_exps = if style.precinct_sizes.is_empty() {
        vec![(DEFAULT_PRECINCT_EXP, DEFAULT_PRECINCT_EXP); num_decomp as usize + 1]
    } else {
        style
            .precinct_sizes
            .iter()
            .map(|&b| (u32::from(b & 0x0F), u32::from(b >> 4)))
            .collect()
    };
    check_quantization(style.transform, qcd)?;
    Ok(ComponentCoding {
        num_decomp,
        cblk_w_exp: u32::from(style.cblk_width_exp) + 2,
        cblk_h_exp: u32::from(style.cblk_height_exp) + 2,
        precinct_exps,
        cblk_style: CblkStyle::from_bits_truncate(style.cblk_style),
        reversible: style.transform == 1,
        quantization: Quantization {
            guard_bits: u32::from(qcd.quant_style >> 5),
            step_sizes: step_sizes(qcd, num_decomp, budget)?,
        },
        roi_shift: u32::from(roi_shift),
    })
}

fn step_sizes(qcd: &QcdMarker, num_decomp: u32, budget: &mut Budget) -> Result<Vec<StepSize>> {
    let style = qcd.quant_style & 0x1F;
    let bands = 1 + 3 * u64::from(num_decomp);
    let signalled = qcd.stepsizes.len() as u64;
    let (needed, built) = if style == 1 {
        (1, bands)
    } else {
        (bands, signalled)
    };
    if signalled < needed {
        return Err(Jp2Error::InvalidData(format!(
            "QCD: {signalled} exponents for {needed} sub-bands"
        )));
    }
    budget.charge::<StepSize>(built)?;
    match style {
        0 => Ok(qcd
            .stepsizes
            .iter()
            .map(|&s| StepSize {
                exponent: (s >> 3) as u8,
                mantissa: 0,
            })
            .collect()),
        1 => quantize::derive_step_sizes(StepSize::from_u16(qcd.stepsizes[0]), num_decomp)
            .ok_or_else(|| {
                Jp2Error::InvalidData("QCD: a derived step size exponent falls below 0".to_string())
            }),
        _ => Ok(qcd
            .stepsizes
            .iter()
            .map(|&s| StepSize::from_u16(s))
            .collect()),
    }
}

struct MainHeader<'a> {
    siz: SizMarker,
    cod: CodMarker,
    qcd: QcdMarker,
    per_component: PerComponent,
    poc: Option<PocMarker>,
    ppm: ByIndex<u8, &'a [u8]>,
    unsupported: Option<u16>,
    stop: u16,
}

struct ByIndex<K, V> {
    entries: Vec<(K, V)>,
}

impl<K, V> Default for ByIndex<K, V> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

impl<K: Ord + Copy, V> ByIndex<K, V> {
    fn push(&mut self, index: K, value: V, budget: &mut Budget) -> Result<()> {
        grow(&mut self.entries, 1, budget)?;
        self.entries.push((index, value));
        Ok(())
    }

    fn sort(&mut self, second: impl Fn(K) -> Jp2Error) -> Result<()> {
        self.entries.sort_unstable_by_key(|&(index, _)| index);
        match self.entries.windows(2).find(|pair| pair[0].0 == pair[1].0) {
            Some(pair) => Err(second(pair[0].0)),
            None => Ok(()),
        }
    }

    fn get(&self, index: K) -> Option<&V> {
        self.entries
            .binary_search_by_key(&index, |&(at, _)| at)
            .ok()
            .map(|at| &self.entries[at].1)
    }

    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn values(&self) -> impl Iterator<Item = &V> {
        self.entries.iter().map(|(_, value)| value)
    }
}

fn read_main_header<'a>(
    reader: &mut SliceReader<'a>,
    budget: &mut Budget,
) -> Result<MainHeader<'a>> {
    let soc = read_marker(reader)?;
    if soc != SOC {
        return Err(Jp2Error::InvalidData(format!(
            "expected SOC (0xFF4F), got 0x{soc:04X}"
        )));
    }

    let mut siz: Option<SizMarker> = None;
    let mut cod: Option<CodMarker> = None;
    let mut qcd: Option<QcdMarker> = None;
    let mut per_component = PerComponent::default();
    let mut poc: Option<PocMarker> = None;
    let mut ppm = ByIndex::default();
    let mut unsupported = None;
    let mut stop = 0;

    while reader.remaining() >= 2 {
        let marker = read_marker(reader)?;
        match marker {
            SIZ => siz = Some(read_siz_with_budget(reader, budget)?),
            COD => cod = Some(read_cod_with_budget(reader, budget)?),
            QCD => qcd = Some(read_qcd_with_budget(reader, budget)?),
            QCC | COC | RGN => {
                let siz = siz.as_ref().ok_or_else(|| {
                    Jp2Error::InvalidData(format!("marker 0x{marker:04X} before SIZ"))
                })?;
                per_component.read(reader, marker, siz, budget)?;
            }
            POC => {
                let siz = siz
                    .as_ref()
                    .ok_or_else(|| Jp2Error::InvalidData("POC before SIZ".to_string()))?;
                if poc.is_some() {
                    return Err(Jp2Error::InvalidData(
                        "a second POC in the main header".to_string(),
                    ));
                }
                poc = Some(read_poc_with_budget(reader, siz.num_comps, budget)?);
            }
            PPM => {
                let (index, headers) = read_packed_headers(reader, "PPM")?;
                ppm.push(index, headers, budget)?;
            }
            SOT | SOD | EOC => {
                stop = marker;
                break;
            }
            _ => {
                if !matches!(marker, TLM | PLM | CRG | COM) {
                    unsupported.get_or_insert(marker);
                }
                skip_segment(reader)?;
            }
        }
    }

    let siz = siz.ok_or_else(|| Jp2Error::InvalidData("missing SIZ marker".to_string()))?;
    let cod = cod.ok_or_else(|| Jp2Error::InvalidData("missing COD marker".to_string()))?;
    let qcd = qcd.ok_or_else(|| Jp2Error::InvalidData("missing QCD marker".to_string()))?;
    per_component.sort()?;
    ppm.sort(|index| Jp2Error::InvalidData(format!("a second PPM with Zppm {index}")))?;

    Ok(MainHeader {
        siz,
        cod,
        qcd,
        per_component,
        poc,
        ppm,
        unsupported,
        stop,
    })
}

#[derive(Default)]
struct PerComponent {
    qcc: ByIndex<u16, QcdMarker>,
    coc: ByIndex<u16, CocMarker>,
    rgn: ByIndex<u16, RgnMarker>,
}

impl PerComponent {
    fn read(
        &mut self,
        reader: &mut SliceReader,
        marker: u16,
        siz: &SizMarker,
        budget: &mut Budget,
    ) -> Result<()> {
        match marker {
            QCC => {
                let (comp, read) = read_qcc_with_budget(reader, siz.num_comps, budget)?;
                keep_for_component(&mut self.qcc, comp, read, siz, "QCC", budget)
            }
            COC => {
                let (comp, read) = read_coc_with_budget(reader, siz.num_comps, budget)?;
                keep_for_component(&mut self.coc, comp, read, siz, "COC", budget)
            }
            _ => {
                let (comp, read) = read_rgn(reader, siz.num_comps)?;
                keep_for_component(&mut self.rgn, comp, read, siz, "RGN", budget)
            }
        }
    }

    fn sort(&mut self) -> Result<()> {
        let second = |name: &'static str| {
            move |comp| {
                Jp2Error::InvalidData(format!(
                    "a second {name} for component {comp} in one header"
                ))
            }
        };
        self.qcc.sort(second("QCC"))?;
        self.coc.sort(second("COC"))?;
        self.rgn.sort(second("RGN"))
    }

    fn is_empty(&self) -> bool {
        self.qcc.is_empty() && self.coc.is_empty() && self.rgn.is_empty()
    }
}

fn keep_for_component<T>(
    kept: &mut ByIndex<u16, T>,
    comp: u16,
    marker: T,
    siz: &SizMarker,
    name: &str,
    budget: &mut Budget,
) -> Result<()> {
    if usize::from(comp) >= siz.comps.len() {
        return Err(Jp2Error::InvalidData(format!(
            "{name} for component {comp} of {}",
            siz.comps.len()
        )));
    }
    kept.push(comp, marker, budget)
}

fn skip_segment(reader: &mut SliceReader) -> Result<()> {
    let len = reader.read_u16_be()? as usize;
    if len < 2 {
        return Err(Jp2Error::InvalidData(format!(
            "marker segment length {len}"
        )));
    }
    reader.skip(len - 2)
}

fn unsupported(what: impl Into<String>) -> Jp2Error {
    Jp2Error::UnsupportedFeature(what.into())
}

fn check_main_header(header: &MainHeader, not_power_of_two: Option<usize>) -> Result<()> {
    if let Some(marker) = header.unsupported {
        return Err(unsupported(format!(
            "marker 0x{marker:04X} in the main header"
        )));
    }

    let siz = &header.siz;
    if siz.x_offset >= siz.width || siz.y_offset >= siz.height {
        return Err(Jp2Error::InvalidData("SIZ: empty image area".to_string()));
    }
    if siz.tile_width == 0 || siz.tile_height == 0 {
        return Err(Jp2Error::InvalidData("SIZ: zero tile size".to_string()));
    }
    if siz.tile_x_offset > siz.x_offset || siz.tile_y_offset > siz.y_offset {
        return Err(Jp2Error::InvalidData(
            "SIZ: tile offset beyond the image offset".to_string(),
        ));
    }
    if u64::from(siz.tile_x_offset) + u64::from(siz.tile_width) <= u64::from(siz.x_offset)
        || u64::from(siz.tile_y_offset) + u64::from(siz.tile_height) <= u64::from(siz.y_offset)
    {
        return Err(Jp2Error::InvalidData(
            "SIZ: the first tile ends before the image offset".to_string(),
        ));
    }
    if siz.comps.len() > 16_384 {
        return Err(Jp2Error::InvalidData(format!(
            "SIZ: {} components",
            siz.comps.len()
        )));
    }
    let (across, down) = tile_grid(siz);
    if u64::from(across) * u64::from(down) > 65_535 {
        return Err(Jp2Error::InvalidData(format!(
            "SIZ: {across}x{down} tiles, more than a tile index can name"
        )));
    }
    for (i, c) in siz.comps.iter().enumerate() {
        if c.dx == 0 || c.dy == 0 {
            return Err(Jp2Error::InvalidData(format!(
                "SIZ: component {i} has a sub-sampling factor of 0"
            )));
        }
        let precision = c.bit_depth();
        if precision > 38 {
            return Err(Jp2Error::InvalidData(format!(
                "SIZ: component {i} precision {precision}"
            )));
        }
        if precision > MAX_PRECISION {
            return Err(unsupported(format!(
                "component {i} precision {precision}; at most {MAX_PRECISION} is decoded"
            )));
        }
    }
    check_coding(&siz.comps, &header.cod, not_power_of_two)?;
    if let Some(poc) = &header.poc {
        check_poc(poc, not_power_of_two)?;
    }
    check_per_component(&header.per_component)
}

fn check_poc(poc: &PocMarker, not_power_of_two: Option<usize>) -> Result<()> {
    for change in &poc.changes {
        let invalid = |what: String| Err(Jp2Error::InvalidData(format!("POC: {what}")));
        let order = progression_order(change.order, "POC")?;
        if change.res_end <= change.res_start || change.res_end > 33 {
            return invalid(format!(
                "resolution levels {} to {}",
                change.res_start, change.res_end
            ));
        }
        if change.layer_end == 0 {
            return invalid("a change ending before layer 0".to_string());
        }
        if change.comp_end <= change.comp_start || change.comp_end > 16_384 {
            return invalid(format!(
                "components {} to {}",
                change.comp_start, change.comp_end
            ));
        }
        check_position_order(order, not_power_of_two, "POC")?;
    }
    Ok(())
}

fn check_per_component(per_component: &PerComponent) -> Result<()> {
    per_component.coc.values().try_for_each(check_coc)?;
    per_component.rgn.values().try_for_each(check_rgn)
}

fn check_rgn(rgn: &RgnMarker) -> Result<()> {
    if rgn.style != 0 {
        return Err(unsupported(format!("RGN: ROI style {}", rgn.style)));
    }
    Ok(())
}

fn check_coding(comps: &[SizComp], cod: &CodMarker, not_power_of_two: Option<usize>) -> Result<()> {
    let order = check_cod(cod)?;
    check_colour_transform(comps, cod)?;
    check_position_order(order, not_power_of_two, "COD")
}

fn check_cod(cod: &CodMarker) -> Result<ProgOrder> {
    if cod.coding_style & !0x07 != 0 {
        return Err(unsupported(format!(
            "COD: coding style 0x{:02X}",
            cod.coding_style
        )));
    }
    let order = progression_order(cod.prog_order, "COD")?;
    if cod.num_layers == 0 {
        return Err(Jp2Error::InvalidData("COD: zero layers".to_string()));
    }
    if cod.mct > 1 {
        return Err(Jp2Error::InvalidData(format!(
            "COD: multiple component transform {}",
            cod.mct
        )));
    }
    check_component_style("COD", &cod.style)?;
    Ok(order)
}

fn check_coc(coc: &CocMarker) -> Result<()> {
    if coc.coding_style & !0x01 != 0 {
        return Err(unsupported(format!(
            "COC: coding style 0x{:02X}",
            coc.coding_style
        )));
    }
    check_component_style("COC", &coc.style)
}

fn check_component_style(name: &str, style: &ComponentStyle) -> Result<()> {
    if style.num_decomp > 32 {
        return Err(Jp2Error::InvalidData(format!(
            "{name}: {} decomposition levels",
            style.num_decomp
        )));
    }
    if style.cblk_width_exp > 8
        || style.cblk_height_exp > 8
        || style.cblk_width_exp + style.cblk_height_exp > 8
    {
        return Err(Jp2Error::InvalidData(format!(
            "{name}: code-block size exponents {} and {}",
            style.cblk_width_exp, style.cblk_height_exp
        )));
    }
    if style.cblk_style & 0xC0 != 0 {
        return Err(unsupported(format!(
            "{name}: code-block style 0x{:02X}, outside ITU-T T.800",
            style.cblk_style
        )));
    }
    if let Some(r) = style
        .precinct_sizes
        .iter()
        .skip(1)
        .position(|&b| b & 0x0F == 0 || b >> 4 == 0)
    {
        return Err(Jp2Error::InvalidData(format!(
            "{name}: a precinct exponent of 0 at resolution {}",
            r + 1
        )));
    }
    if style.transform > 1 {
        return Err(Jp2Error::InvalidData(format!(
            "{name}: wavelet transform {}",
            style.transform
        )));
    }
    Ok(())
}

fn check_quantization(transform: u8, qcd: &QcdMarker) -> Result<()> {
    let style = qcd.quant_style & 0x1F;
    let transform = match (transform, style) {
        (1, 0) | (0, 1) | (0, 2) => return Ok(()),
        (1, _) => "reversible",
        _ => "irreversible 9/7",
    };
    Err(Jp2Error::InvalidData(format!(
        "QCD: quantization style {style} with the {transform} transform"
    )))
}

fn progression_order(code: u8, name: &str) -> Result<ProgOrder> {
    ProgOrder::from_u8(code)
        .ok_or_else(|| Jp2Error::InvalidData(format!("{name}: progression order {code}")))
}

fn first_factor_not_a_power_of_two(comps: &[SizComp], budget: &mut Budget) -> Option<usize> {
    budget.count_work(comps.len() as u64);
    comps
        .iter()
        .position(|c| !c.dx.is_power_of_two() || !c.dy.is_power_of_two())
}

fn check_position_order(
    order: ProgOrder,
    not_power_of_two: Option<usize>,
    name: &str,
) -> Result<()> {
    match (order, not_power_of_two) {
        (ProgOrder::Rpcl | ProgOrder::Pcrl, Some(i)) => Err(Jp2Error::InvalidData(format!(
            "{name}: progression order {} with component {i} sub-sampled by a factor that is \
             not a power of two",
            order as u8
        ))),
        _ => Ok(()),
    }
}

fn check_colour_transform(comps: &[SizComp], cod: &CodMarker) -> Result<()> {
    let differ =
        |a: &SizComp, b: &SizComp| (a.dx, a.dy, a.bit_depth()) != (b.dx, b.dy, b.bit_depth());
    match comps {
        [first, second, third, ..]
            if cod.mct == 1 && (differ(first, second) || differ(first, third)) =>
        {
            Err(Jp2Error::InvalidData(
                "COD: the colour transform over components of differing sub-sampling or precision"
                    .to_string(),
            ))
        }
        _ => Ok(()),
    }
}

#[derive(Default)]
struct TileData {
    cod: Option<CodMarker>,
    poc: Option<PocMarker>,
    qcd: Option<QcdMarker>,
    per_component: PerComponent,
    body: Vec<u8>,
    headers: Option<Vec<u8>>,
    parts: u32,
}

fn ppm_series(segments: &ByIndex<u8, &[u8]>, budget: &mut Budget) -> Result<Vec<u8>> {
    let mut series = Vec::with_capacity(segments.values().map(|s| s.len()).sum());
    for segment in segments.values() {
        series.extend_from_slice(segment);
    }
    let mut end = 0;
    budget.charge::<(u8, usize)>(segments.entries.len() as u64)?;
    let ends: Vec<(u8, usize)> = segments
        .entries
        .iter()
        .map(|&(index, segment)| {
            end += segment.len();
            (index, end)
        })
        .collect();
    let mut walk = SliceReader::new(&series);
    let mut entry = 0u32;
    while walk.remaining() > 0 {
        let start = walk.tell();
        if let Some((index, _)) = ends
            .iter()
            .find(|&&(_, end)| start < end && end < start + 4)
        {
            return Err(Jp2Error::InvalidData(format!(
                "PPM: the segment with Zppm {index} ends inside an Nppm"
            )));
        }
        let length = walk.read_u32_be()? as usize;
        if length > walk.remaining() {
            return Err(Jp2Error::InvalidData(format!(
                "PPM: Nppm of {length} bytes in entry {entry} runs past the PPM data"
            )));
        }
        walk.read_bytes(length)?;
        entry += 1;
    }
    Ok(series)
}

struct PpmEntries<'a> {
    reader: SliceReader<'a>,
    read: u32,
}

impl<'a> PpmEntries<'a> {
    fn next_entry(&mut self) -> Result<&'a [u8]> {
        if self.reader.remaining() == 0 {
            return Err(Jp2Error::InvalidData(format!(
                "PPM: no Nppm for tile-part {} of the codestream",
                self.read
            )));
        }
        self.read += 1;
        let length = self.reader.read_u32_be()? as usize;
        self.reader.read_bytes(length)
    }
}

fn read_tile_parts(
    data: &[u8],
    reader: &mut SliceReader,
    siz: &SizMarker,
    not_power_of_two: Option<usize>,
    num_tiles: u32,
    ppm: Option<&[u8]>,
    budget: &mut Budget,
) -> Result<Vec<TileData>> {
    let mut ppm = ppm.map(|data| PpmEntries {
        reader: SliceReader::new(data),
        read: 0,
    });
    budget.charge::<TileData>(u64::from(num_tiles))?;
    let mut tiles: Vec<TileData> = (0..num_tiles).map(|_| TileData::default()).collect();

    loop {
        let sot_start = reader.tell() - 2;
        let sot = read_sot(reader)?;
        let tile = tiles.get_mut(usize::from(sot.tile_index)).ok_or_else(|| {
            Jp2Error::InvalidData(format!(
                "SOT: tile {} of a grid of {num_tiles}",
                sot.tile_index
            ))
        })?;
        if u32::from(sot.tile_part_no) != tile.parts {
            return Err(Jp2Error::InvalidData(format!(
                "SOT: tile-part {} of tile {} where tile-part {} is next",
                sot.tile_part_no, sot.tile_index, tile.parts
            )));
        }
        if sot.num_tile_parts != 0 && sot.tile_part_no >= sot.num_tile_parts {
            return Err(Jp2Error::InvalidData(format!(
                "SOT: tile-part {} of a tile in {}",
                sot.tile_part_no, sot.num_tile_parts
            )));
        }
        let first = tile.parts == 0;
        tile.parts += 1;
        let mut header_poc = false;
        let mut ppt = ByIndex::default();

        loop {
            let marker = read_marker(reader)?;
            match marker {
                SOD => break,
                PLT | COM => skip_segment(reader)?,
                POC => {
                    if header_poc {
                        return Err(Jp2Error::InvalidData(
                            "a second POC in a tile-part header".to_string(),
                        ));
                    }
                    header_poc = true;
                    let read = read_poc_with_budget(reader, siz.num_comps, budget)?;
                    check_poc(&read, not_power_of_two)?;
                    match &mut tile.poc {
                        Some(poc) if !first => {
                            grow(&mut poc.changes, read.changes.len(), budget)?;
                            poc.changes.extend(read.changes);
                        }
                        None if first => tile.poc = Some(read),
                        _ => {
                            return Err(Jp2Error::InvalidData(format!(
                                "POC in tile-part {} of tile {} whose first tile-part has none",
                                sot.tile_part_no, sot.tile_index
                            )))
                        }
                    }
                }
                COD | QCD | COC | QCC | RGN if !first => {
                    return Err(Jp2Error::InvalidData(format!(
                        "marker 0x{marker:04X} in a tile-part header other than the first"
                    )))
                }
                COD if tile.cod.is_none() => {
                    let cod = read_cod_with_budget(reader, budget)?;
                    check_coding(&siz.comps, &cod, not_power_of_two)?;
                    tile.cod = Some(cod);
                }
                QCD if tile.qcd.is_none() => tile.qcd = Some(read_qcd_with_budget(reader, budget)?),
                QCC | COC | RGN => tile.per_component.read(reader, marker, siz, budget)?,
                COD | QCD => {
                    return Err(Jp2Error::InvalidData(format!(
                        "a second marker 0x{marker:04X} in a tile-part header"
                    )))
                }
                PPT => {
                    if ppm.is_some() {
                        return Err(Jp2Error::InvalidData(
                            "PPT in a codestream whose main header has PPM".to_string(),
                        ));
                    }
                    let (index, headers) = read_packed_headers(reader, "PPT")?;
                    ppt.push(index, headers, budget)?;
                }
                _ => {
                    return Err(Jp2Error::InvalidData(format!(
                        "marker 0x{marker:04X} in a tile-part header"
                    )))
                }
            }
        }
        if first {
            tile.per_component.sort()?;
            check_per_component(&tile.per_component)?;
        }
        ppt.sort(|index| {
            Jp2Error::InvalidData(format!(
                "a second PPT with Zppt {index} in a tile-part header"
            ))
        })?;
        if let Some(entries) = &mut ppm {
            let entry = entries.next_entry()?;
            let headers = tile.headers.get_or_insert_with(Vec::new);
            grow(headers, entry.len(), budget)?;
            headers.extend_from_slice(entry);
        } else if !ppt.is_empty() {
            if tile.headers.is_none() && !tile.body.is_empty() {
                return Err(Jp2Error::InvalidData(format!(
                    "PPT in tile-part {} of tile {} whose earlier tile-parts carry their packet \
                     headers in their data",
                    sot.tile_part_no, sot.tile_index
                )));
            }
            let headers = tile.headers.get_or_insert_with(Vec::new);
            grow(headers, ppt.values().map(|s| s.len()).sum(), budget)?;
            for &segment in ppt.values() {
                headers.extend_from_slice(segment);
            }
        }
        let body_start = reader.tell();

        let end = if sot.tile_part_len == 0 {
            if data.ends_with(&EOC.to_be_bytes()) {
                data.len() - 2
            } else {
                data.len()
            }
        } else {
            sot_start
                .checked_add(sot.tile_part_len as usize)
                .filter(|&end| end >= body_start && end <= data.len())
                .ok_or_else(|| {
                    Jp2Error::InvalidData(format!(
                        "SOT: tile-part length {} does not fit the codestream",
                        sot.tile_part_len
                    ))
                })?
        };
        grow(&mut tile.body, end - body_start, budget)?;
        tile.body.extend_from_slice(&data[body_start..end]);

        reader.seek(end)?;
        if sot.tile_part_len == 0 || reader.remaining() < 2 || read_marker(reader)? != SOT {
            break;
        }
    }

    if let Some(missing) = tiles.iter().position(|t| t.parts == 0) {
        return Err(Jp2Error::InvalidData(format!(
            "tile {missing} has no tile-part"
        )));
    }
    Ok(tiles)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bio::BioWriter;
    use crate::stream::VecWriter;
    use crate::tgt::TgtTree;

    const STEPS_PER_BYTE: u64 = 1;
    const STEPS_PER_PACKET_BIT: u64 = 2;
    const ORDERS: [u8; 5] = [0, 1, 2, 3, 4];

    #[derive(Clone, Copy)]
    struct Volume {
        layer_end: u16,
        res: (u8, u8),
        comp: (u16, u16),
        order: u8,
    }

    struct Stream {
        tiles: u16,
        subsampling: Vec<u8>,
        layers: u16,
        num_decomp: u8,
        volumes: Vec<Volume>,
        tile_cod: bool,
        tile_part_volumes: Vec<Vec<Volume>>,
        tile: Tile,
        packets: Vec<u8>,
    }

    struct Tile {
        x_offset: u32,
        width: u32,
        height: u32,
        cblk_exp: u8,
    }

    impl Default for Stream {
        fn default() -> Self {
            Self {
                tiles: 1,
                subsampling: vec![1],
                layers: 1,
                num_decomp: 0,
                volumes: vec![],
                tile_cod: false,
                tile_part_volumes: vec![vec![]],
                tile: Tile {
                    x_offset: 1,
                    width: 2,
                    height: 1,
                    cblk_exp: 4,
                },
                packets: vec![],
            }
        }
    }

    impl Stream {
        fn bytes(&self) -> Vec<u8> {
            let num_comps = self.subsampling.len() as u16;
            let mut out = VecWriter::new();
            out.write_u16_be(SOC);
            write_siz(
                &mut out,
                &SizMarker {
                    profile: 0,
                    width: self.tile.width * u32::from(self.tiles),
                    height: self.tile.height,
                    x_offset: self.tile.x_offset,
                    y_offset: 0,
                    tile_width: self.tile.width,
                    tile_height: self.tile.height,
                    tile_x_offset: 0,
                    tile_y_offset: 0,
                    num_comps,
                    comps: self
                        .subsampling
                        .iter()
                        .map(|&dx| SizComp {
                            precision: 7,
                            dx,
                            dy: 1,
                        })
                        .collect(),
                },
            );
            let cod = CodMarker {
                coding_style: 0,
                prog_order: 0,
                num_layers: self.layers,
                mct: 0,
                style: ComponentStyle {
                    num_decomp: self.num_decomp,
                    cblk_width_exp: self.tile.cblk_exp,
                    cblk_height_exp: self.tile.cblk_exp,
                    cblk_style: 0,
                    transform: 1,
                    precinct_sizes: vec![],
                },
            };
            write_cod(&mut out, &cod);
            write_qcd(
                &mut out,
                &QcdMarker {
                    quant_style: 2 << 5,
                    stepsizes: vec![8 << 3; 1 + 3 * usize::from(self.num_decomp)],
                },
            );
            self.write_poc(&mut out, &self.volumes);
            for tile_index in 0..self.tiles {
                for (part, volumes) in self.tile_part_volumes.iter().enumerate() {
                    let mut rest = VecWriter::new();
                    if self.tile_cod && part == 0 {
                        write_cod(&mut rest, &cod);
                    }
                    self.write_poc(&mut rest, volumes);
                    rest.write_u16_be(SOD);
                    if part == 0 {
                        rest.write_bytes(&self.packets);
                    }
                    let rest = rest.into_vec();
                    write_sot(
                        &mut out,
                        &SotMarker {
                            tile_index,
                            tile_part_len: 12 + rest.len() as u32,
                            tile_part_no: part as u8,
                            num_tile_parts: self.tile_part_volumes.len() as u8,
                        },
                    );
                    out.write_bytes(&rest);
                }
            }
            out.write_u16_be(EOC);
            out.into_vec()
        }

        fn write_poc(&self, out: &mut VecWriter, volumes: &[Volume]) {
            if volumes.is_empty() {
                return;
            }
            let wide = self.subsampling.len() > 256;
            let write_index = |out: &mut VecWriter, index: u16| {
                if wide {
                    out.write_u16_be(index);
                } else {
                    out.write_u8(index as u8);
                }
            };
            let volume_len = if wide { 9 } else { 7 };
            out.write_u16_be(POC);
            out.write_u16_be(2 + volume_len * volumes.len() as u16);
            for volume in volumes {
                out.write_u8(volume.res.0);
                write_index(out, volume.comp.0);
                out.write_u16_be(volume.layer_end);
                out.write_u8(volume.res.1);
                write_index(out, volume.comp.1);
                out.write_u8(volume.order);
            }
        }
    }

    fn assert_work_is_bounded(what: &str, stream: &Stream) -> u64 {
        let data = stream.bytes();
        let mut budget = Budget::new(DEFAULT_LIMIT);
        j2k_decode_with_budget(&data, 0, &mut budget).unwrap();
        assert_steps_are_bounded(what, data.len(), stream.packets.len(), &budget)
    }

    fn assert_steps_are_bounded(what: &str, input: usize, packets: usize, budget: &Budget) -> u64 {
        let bytes = input as u64 + budget.used();
        let work = budget.work();
        eprintln!(
            "{what}: {input} input bytes, {} charged, {work} steps, {:.2} a byte",
            budget.used(),
            work as f64 / bytes as f64
        );
        assert!(work > 0, "{what}: no work counted");
        let packet_bits = 8 * packets as u64;
        assert!(
            work <= STEPS_PER_BYTE * bytes + STEPS_PER_PACKET_BIT * packet_bits,
            "{what}: {work} steps for {bytes} bytes, {packet_bits} bits of them in packets"
        );
        work
    }

    fn one_precinct(blocks_across: u32, layers: u16, packets: Vec<u8>) -> Stream {
        Stream {
            layers,
            tile: Tile {
                x_offset: 0,
                width: 4 * blocks_across,
                height: 4 * blocks_across,
                cblk_exp: 0,
            },
            packets,
            ..Stream::default()
        }
    }

    fn packets_of_empty_contributions(
        blocks_across: u32,
        layers: u16,
        first_layer: impl Fn(u32, u32) -> i32,
    ) -> Vec<u8> {
        let mut inclusion = TgtTree::create(blocks_across, blocks_across);
        let mut zero_bitplanes = TgtTree::create(blocks_across, blocks_across);
        let blocks: Vec<_> = (0..blocks_across)
            .flat_map(|y| (0..blocks_across).map(move |x| (x, y)))
            .collect();
        for &(x, y) in &blocks {
            inclusion.setvalue(x, y, first_layer(x, y));
        }
        let mut packets = Vec::new();
        for layer in 0..i32::from(layers) {
            let mut header = BioWriter::new();
            header.putbit(1);
            for &(x, y) in &blocks {
                if first_layer(x, y) < layer {
                    header.putbit(0);
                    continue;
                }
                inclusion.encode(&mut header, x, y, layer + 1);
                if first_layer(x, y) == layer {
                    zero_bitplanes.encode(&mut header, x, y, 1);
                    header.write(0, 5);
                }
            }
            header.flush().unwrap();
            packets.extend(header.into_vec());
        }
        packets
    }

    #[test]
    fn many_layers_of_empty_packets_take_bounded_work() {
        assert_work_is_bounded(
            "65 535 empty packets over 16 384 code-blocks",
            &one_precinct(128, 65_535, vec![0x00; 65_535]),
        );
    }

    #[test]
    fn many_layers_of_packets_that_include_no_block_take_bounded_work() {
        assert_work_is_bounded(
            "65 535 packets that include none of 16 384 code-blocks",
            &one_precinct(128, 65_535, vec![0x80; 65_535]),
        );
    }

    #[test]
    fn many_layers_of_empty_packets_over_included_blocks_take_bounded_work() {
        let mut packets = packets_of_empty_contributions(128, 1, |_, _| 0);
        packets.extend(vec![0x00; 65_534]);
        assert_work_is_bounded(
            "65 534 empty packets over 16 384 included code-blocks",
            &one_precinct(128, 65_535, packets),
        );
    }

    #[test]
    fn included_blocks_take_a_step_for_each_bit_in_the_header_and_in_the_body() {
        let work = assert_work_is_bounded(
            "1 024 code-blocks included in the first of 1 024 layers",
            &one_precinct(32, 1024, packets_of_empty_contributions(32, 1024, |_, _| 0)),
        );
        assert!(work >= 2 * 1024 * 1023, "{work} steps");
    }

    #[test]
    fn a_block_first_included_in_each_layer_takes_bounded_work() {
        let first_layer = |x, y| ((y * 32 + x) * 389 % 1024) as i32;
        assert_work_is_bounded(
            "1 024 code-blocks, one more included in each layer",
            &one_precinct(
                32,
                1024,
                packets_of_empty_contributions(32, 1024, first_layer),
            ),
        );
    }

    #[test]
    fn one_included_block_among_many_takes_bounded_work() {
        let first_layer = |x, y| if (x, y) == (127, 127) { 0 } else { 200 };
        assert_work_is_bounded(
            "200 layers, one of 16 384 code-blocks included in the first",
            &one_precinct(
                128,
                200,
                packets_of_empty_contributions(128, 200, first_layer),
            ),
        );
    }

    #[test]
    fn many_layers_over_components_without_precincts_take_bounded_work() {
        assert_work_is_bounded(
            "1 024 empty components, 65 535 layers",
            &Stream {
                tiles: 1,
                subsampling: vec![2; 1024],
                layers: 65_535,
                num_decomp: 0,
                volumes: vec![],
                ..Stream::default()
            },
        );
    }

    #[test]
    fn many_layers_and_volumes_take_bounded_work() {
        for order in ORDERS {
            let volumes = (0..200u16)
                .map(|i| Volume {
                    layer_end: 650 * (i / 2 + 1),
                    res: (0, 1),
                    comp: (0, 16),
                    order,
                })
                .collect();
            let mut subsampling = vec![2; 16];
            subsampling[7] = 1;
            assert_work_is_bounded(
                &format!("200 volumes over 65 535 layers, order {order}"),
                &Stream {
                    tiles: 1,
                    subsampling,
                    layers: 65_535,
                    num_decomp: 0,
                    volumes,
                    ..Stream::default()
                },
            );
        }
    }

    #[test]
    fn volumes_that_give_no_packet_take_bounded_work() {
        for order in ORDERS {
            assert_work_is_bounded(
                &format!("7 281 volumes over 300 components, order {order}"),
                &Stream {
                    tiles: 1,
                    subsampling: vec![1; 300],
                    layers: 1,
                    num_decomp: 32,
                    volumes: vec![
                        Volume {
                            layer_end: 1,
                            res: (0, 33),
                            comp: (0, 300),
                            order,
                        };
                        7281
                    ],
                    ..Stream::default()
                },
            );
        }
    }

    #[test]
    fn one_resolution_left_at_layer_0_takes_bounded_work() {
        for order in ORDERS {
            let volume = |res, comp_end| Volume {
                layer_end: 1,
                res,
                comp: (0, comp_end),
                order,
            };
            let mut volumes = [volume((0, 1), 256), volume((1, 2), 255)].repeat(3500);
            volumes.push(volume((0, 2), 256));
            assert_work_is_bounded(
                &format!("one resolution of 256 components left at layer 0, order {order}"),
                &Stream {
                    tiles: 2,
                    subsampling: vec![1; 256],
                    layers: 1,
                    num_decomp: 1,
                    volumes,
                    ..Stream::default()
                },
            );
        }
    }

    #[test]
    fn each_volume_finishing_one_more_component_takes_bounded_work() {
        for order in ORDERS {
            assert_work_is_bounded(
                &format!("1 024 volumes, each one component more, order {order}"),
                &Stream {
                    tiles: 1,
                    subsampling: vec![1; 1024],
                    layers: 64,
                    num_decomp: 0,
                    volumes: (1..=1024)
                        .map(|comp_end| Volume {
                            layer_end: 64,
                            res: (0, 1),
                            comp: (0, comp_end),
                            order,
                        })
                        .collect(),
                    ..Stream::default()
                },
            );
        }
    }

    #[test]
    fn a_main_header_poc_over_many_tiles_takes_bounded_work() {
        for order in ORDERS {
            let volumes = (0..9361)
                .map(|i| Volume {
                    layer_end: i + 1,
                    res: (0, 1),
                    comp: if i == 0 { (0, 2) } else { (1, 2) },
                    order,
                })
                .collect();
            assert_work_is_bounded(
                &format!("9 361 volumes over 2 000 tiles, order {order}"),
                &Stream {
                    tiles: 2000,
                    subsampling: vec![1, 128],
                    layers: 9361,
                    num_decomp: 0,
                    volumes,
                    ..Stream::default()
                },
            );
        }
    }

    fn changes_over_every_component() -> Vec<Volume> {
        vec![
            Volume {
                layer_end: 1,
                res: (0, 1),
                comp: (0, 16_384),
                order: 0,
            };
            7281
        ]
    }

    #[test]
    fn a_main_header_poc_over_many_components_takes_bounded_work() {
        assert_work_is_bounded(
            "7 281 changes over 16 384 components in the main header",
            &Stream {
                subsampling: vec![2; 16_384],
                volumes: changes_over_every_component(),
                ..Stream::default()
            },
        );
    }

    #[test]
    fn a_poc_in_each_tile_part_over_many_components_takes_bounded_work() {
        assert_work_is_bounded(
            "7 281 changes over 16 384 components in each of 32 tile-parts",
            &Stream {
                subsampling: vec![2; 16_384],
                tile_part_volumes: vec![changes_over_every_component(); 32],
                ..Stream::default()
            },
        );
    }

    fn assert_a_refused_poc_takes_bounded_work(what: &str, mut stream: Stream) {
        stream.subsampling[16_383] = 3;
        let data = stream.bytes();
        let mut budget = Budget::new(DEFAULT_LIMIT);
        match j2k_decode_with_budget(&data, 0, &mut budget) {
            Err(Jp2Error::InvalidData(msg)) => assert_eq!(
                msg,
                "POC: progression order 2 with component 16383 sub-sampled by a factor that is \
                 not a power of two"
            ),
            other => panic!("{what}: expected InvalidData, got {other:?}"),
        }
        assert_steps_are_bounded(what, data.len(), 0, &budget);
    }

    fn changes_ending_in_a_position_led_order() -> Vec<Volume> {
        let mut changes = changes_over_every_component();
        changes.last_mut().unwrap().order = 2;
        changes
    }

    #[test]
    fn a_main_header_poc_refused_at_its_last_change_takes_bounded_work() {
        assert_a_refused_poc_takes_bounded_work(
            "refused at the last change in the main header",
            Stream {
                subsampling: vec![2; 16_384],
                volumes: changes_ending_in_a_position_led_order(),
                ..Stream::default()
            },
        );
    }

    #[test]
    fn a_poc_refused_in_the_last_tile_part_takes_bounded_work() {
        let mut tile_part_volumes = vec![changes_over_every_component(); 31];
        tile_part_volumes.push(changes_ending_in_a_position_led_order());
        assert_a_refused_poc_takes_bounded_work(
            "refused at the last change of 32 tile-parts",
            Stream {
                subsampling: vec![2; 16_384],
                tile_part_volumes,
                ..Stream::default()
            },
        );
    }

    #[test]
    fn a_cod_in_each_of_many_tiles_over_many_components_takes_bounded_work() {
        let data = Stream {
            tiles: 65_534,
            subsampling: vec![128; 16_384],
            tile_cod: true,
            ..Stream::default()
        }
        .bytes();
        let mut budget = Budget::new(96 << 20);
        match j2k_decode_with_budget(&data, 0, &mut budget) {
            Err(Jp2Error::LimitExceeded { .. }) => {}
            other => panic!("expected LimitExceeded, got {other:?}"),
        }
        let work = assert_steps_are_bounded(
            "a COD in each of 65 534 tiles over 16 384 components",
            data.len(),
            0,
            &budget,
        );
        assert!(work > 16_384, "refused before a tile was decoded");
    }

    #[test]
    fn the_work_counted_does_not_show_in_a_budget() {
        let stream = Stream {
            tiles: 1,
            subsampling: vec![1],
            layers: 1,
            num_decomp: 0,
            volumes: vec![Volume {
                layer_end: 1,
                res: (0, 1),
                comp: (0, 1),
                order: 0,
            }],
            ..Stream::default()
        };
        let mut decoded = Budget::new(1 << 20);
        j2k_decode_with_budget(&stream.bytes(), 0, &mut decoded).unwrap();
        assert!(decoded.work() > 0);
        let used = decoded.used();
        let mut charged = Budget::new(1 << 20);
        charged.charge_bytes(used).unwrap();
        assert_eq!(decoded, charged);
        assert_eq!(
            format!("{decoded:?}"),
            format!("Budget {{ limit: 1048576, used: {used} }}")
        );
    }
}
