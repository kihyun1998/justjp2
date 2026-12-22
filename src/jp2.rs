//! Phase 10: JP2 File Format Codec
//!
//! Decodes JP2 files wrapping J2K codestreams in the ISO 15444-1 box format,
//! and applies the JP2 header's palette, component mapping and channel
//! definition (ITU-T T.800 I.5.3.4 to I.5.3.6) to the decoded image.

use crate::budget::Budget;
use crate::error::{Jp2Error, Result};
use crate::j2k;
use crate::jp2_box::*;
use crate::stream::SliceReader;
use crate::{ChannelType, ColorSpec, Component, Image, DEFAULT_LIMIT};

/// Decode a JP2 file.
pub fn jp2_decode(data: &[u8]) -> Result<Image> {
    jp2_decode_with_reduce(data, 0)
}

/// Decode a JP2 file at a reduced resolution: its codestream, decoded as
/// [`j2k::j2k_decode_with_reduce`] decodes it, with the JP2 header applied
/// as [`Jp2File::apply`] applies it, under
/// [`DEFAULT_LIMIT`].
///
/// # Errors
/// As [`jp2_read`], [`j2k::j2k_decode_with_reduce`] and [`Jp2File::apply`].
pub fn jp2_decode_with_reduce(data: &[u8], reduce: u32) -> Result<Image> {
    jp2_decode_with_budget(data, reduce, &mut Budget::new(DEFAULT_LIMIT))
}

/// Decode a JP2 file as [`jp2_decode_with_reduce`] does, charging to
/// `budget` each buffer [`decode_with_limit`](crate::decode_with_limit)
/// counts before allocating it.
///
/// # Errors
/// As [`jp2_decode_with_reduce`], with `LimitExceeded` at `budget`'s limit.
pub fn jp2_decode_with_budget(data: &[u8], reduce: u32, budget: &mut Budget) -> Result<Image> {
    let file = read_file(data, budget)?;
    let image = j2k::j2k_decode_with_budget(file.codestream, reduce, budget)?;
    file.apply(image, budget)
}

/// A JP2 file as decoding reads it: its first contiguous codestream, and
/// what its JP2 header says of the image the codestream decodes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Jp2File<'a> {
    codestream: &'a [u8],
    color: Option<ColorSpec>,
    palette: Option<Palette>,
    mapping: Option<Vec<ChannelMapping>>,
    channels: Option<Vec<ChannelDescription>>,
}

/// Read a JP2 file: the signature, file type and header boxes, up to its
/// first contiguous codestream box.
///
/// # Errors
/// `InvalidData` where the boxes break T.800 Annex I: a box length below its
/// header or past what holds it, a palette, component mapping or channel
/// definition too short for its fields, with a reserved value, or twice in
/// the header, a palette without a component mapping or a mapping without a
/// palette, a mapping to a column the palette lacks, and no codestream box.
/// `UnsupportedFeature` for a palette column deeper than the 30 bits a
/// codestream component may have here.
pub fn jp2_read(data: &[u8]) -> Result<Jp2File<'_>> {
    read_file(data, &mut Budget::new(u64::MAX))
}

fn read_file<'a>(data: &'a [u8], budget: &mut Budget) -> Result<Jp2File<'a>> {
    let mut reader = SliceReader::new(data);

    let jp_header = read_box_header(&mut reader)?;
    if jp_header.box_type != JP2_JP {
        return Err(Jp2Error::InvalidData(format!(
            "expected JP signature box (0x{:08X}), got 0x{:08X}",
            JP2_JP, jp_header.box_type
        )));
    }
    let sig = reader.read_u32_be()?;
    if sig != JP2_SIGNATURE {
        return Err(Jp2Error::InvalidData(format!(
            "invalid JP2 signature: 0x{sig:08X}"
        )));
    }

    let ftyp_header = read_box_header(&mut reader)?;
    if ftyp_header.box_type != JP2_FTYP {
        return Err(Jp2Error::InvalidData(format!(
            "expected FTYP box (0x{:08X}), got 0x{:08X}",
            JP2_FTYP, ftyp_header.box_type
        )));
    }
    let ftyp_content_len = box_content_len(&ftyp_header, reader.remaining())?;
    reader.skip(ftyp_content_len)?;

    let mut file = Jp2File {
        codestream: &[],
        color: None,
        palette: None,
        mapping: None,
        channels: None,
    };
    while reader.remaining() >= 8 {
        let header = read_box_header(&mut reader)?;
        let content_len = box_content_len(&header, reader.remaining())?;
        let content = reader.read_bytes(content_len)?;
        match header.box_type {
            JP2_JP2H => read_jp2h(content, &mut file, budget)?,
            JP2_JP2C => {
                file.codestream = content;
                return Ok(file);
            }
            _ => {}
        }
    }
    Err(Jp2Error::InvalidData(
        "no JP2C (codestream) box found".to_string(),
    ))
}

fn read_jp2h(content: &[u8], file: &mut Jp2File, budget: &mut Budget) -> Result<()> {
    let checked = (file.palette.is_some(), file.mapping.is_some());
    let mut reader = SliceReader::new(content);
    while reader.remaining() >= 8 {
        let header = read_box_header(&mut reader)?;
        let len = box_content_len(&header, reader.remaining())?;
        let body = reader.read_bytes(len)?;
        match header.box_type {
            JP2_IHDR => {
                read_ihdr(&mut SliceReader::new(body))?;
            }
            JP2_COLR if file.color.is_none() => file.color = read_colr(body)?,
            JP2_PCLR => set_once(&mut file.palette, read_palette(body, budget)?, "pclr")?,
            JP2_CMAP => set_once(&mut file.mapping, read_mapping(body, budget)?, "cmap")?,
            JP2_CDEF => set_once(&mut file.channels, read_channels(body, budget)?, "cdef")?,
            _ => {}
        }
    }
    if (file.palette.is_some(), file.mapping.is_some()) == checked {
        return Ok(());
    }
    match (&file.palette, &file.mapping) {
        (Some(palette), Some(mapping)) => {
            budget.count_work(mapping.len() as u64);
            let columns = palette.columns.len();
            if let Some(m) = mapping
                .iter()
                .find(|m| m.column.is_some_and(|c| usize::from(c) >= columns))
            {
                return Err(invalid(format!(
                    "cmap: palette column {:?} of a palette of {columns}",
                    m.column
                )));
            }
            Ok(())
        }
        (None, None) => Ok(()),
        (Some(_), None) => Err(invalid("pclr without a cmap box")),
        (None, Some(_)) => Err(invalid("cmap without a pclr box")),
    }
}

fn set_once<T>(slot: &mut Option<T>, value: T, name: &str) -> Result<()> {
    if slot.is_some() {
        return Err(invalid(format!("a second {name} box in the JP2 header")));
    }
    *slot = Some(value);
    Ok(())
}

impl<'a> Jp2File<'a> {
    /// The contents of the first contiguous codestream box.
    pub fn codestream(&self) -> &'a [u8] {
        self.codestream
    }

    /// Apply the JP2 header to `image`, the decoded codestream: map its
    /// components through the palette into channels, make each channel a
    /// colour channel, apply the channel definition, and move the colour
    /// specification into it, an ICC profile without a copy. What the
    /// mapping and the channel definition make is charged to `budget` before
    /// it is allocated.
    ///
    /// The channel definition gives each channel its type, and moves each
    /// colour channel to the index of its colour, less one, each channel
    /// keeping its type when it moves. A channel whose place a colour channel
    /// takes moves to the index that one had, or, where another colour
    /// channel takes that index, to the one it had, and so on. A palette
    /// index below 0 takes the first entry and one past the palette the last.
    ///
    /// # Errors
    /// `InvalidData` for a mapping from a component the image lacks, and for
    /// a channel definition that names a channel or a colour past the
    /// channels, leaves a channel out, or gives two channels one type and
    /// association other than 65 535 (T.800 I.5.3.6); `UnsupportedFeature`
    /// for a channel described with two types, which a `Component` cannot
    /// hold; `LimitExceeded` at `budget`'s limit.
    pub fn apply(self, mut image: Image, budget: &mut Budget) -> Result<Image> {
        if let (Some(palette), Some(mapping)) = (&self.palette, &self.mapping) {
            let components = std::mem::take(&mut image.components);
            image.components = map_channels(components, palette, mapping, budget)?;
        }
        for component in &mut image.components {
            component.channel_type = ChannelType::Color;
        }
        if let Some(descriptions) = &self.channels {
            image.components = define_channels(image.components, descriptions, budget)?;
        }
        image.color = self.color;
        Ok(image)
    }
}

fn map_channels(
    mut components: Vec<Component>,
    palette: &Palette,
    mapping: &[ChannelMapping],
    budget: &mut Budget,
) -> Result<Vec<Component>> {
    budget.charge::<Component>(mapping.len() as u64)?;
    let image_components = components.len();
    budget.charge::<usize>(image_components as u64)?;
    let mut last_use = vec![usize::MAX; image_components];
    for (i, m) in mapping.iter().enumerate() {
        if let Some(last) = last_use.get_mut(usize::from(m.component)) {
            *last = i;
        }
    }
    let mut channels = Vec::with_capacity(mapping.len());
    for (i, m) in mapping.iter().enumerate() {
        let component = usize::from(m.component);
        let source = components.get_mut(component).ok_or_else(|| {
            invalid(format!(
                "cmap: component {} of an image of {image_components}",
                m.component
            ))
        })?;
        let takes = m.column.is_none() && last_use[component] == i;
        if !takes {
            budget.charge::<i32>(source.data.len() as u64)?;
        }
        let (data, precision, signed) = match m.column {
            None if takes => (
                std::mem::take(&mut source.data),
                source.precision,
                source.signed,
            ),
            None => (source.data.clone(), source.precision, source.signed),
            Some(column) => {
                let column = usize::from(column);
                let count = palette.columns.len();
                let last = palette.entries as i32 - 1;
                let data = source
                    .data
                    .iter()
                    .map(|&k| palette.values[k.clamp(0, last) as usize * count + column])
                    .collect();
                let PaletteColumn { precision, signed } = palette.columns[column];
                (data, precision, signed)
            }
        };
        channels.push(Component {
            data,
            x0: source.x0,
            y0: source.y0,
            width: source.width,
            height: source.height,
            precision,
            signed,
            dx: source.dx,
            dy: source.dy,
            channel_type: source.channel_type,
        });
    }
    Ok(channels)
}

fn define_channels(
    mut components: Vec<Component>,
    descriptions: &[ChannelDescription],
    budget: &mut Budget,
) -> Result<Vec<Component>> {
    let types = described_types(components.len(), descriptions, budget)?;
    check_one_channel_per_meaning(components.len(), descriptions, budget)?;
    budget.count_work(components.len() as u64);
    for (channel, (component, channel_type)) in components.iter_mut().zip(types).enumerate() {
        component.channel_type = channel_type
            .ok_or_else(|| invalid(format!("cdef: no description of channel {channel}")))?;
    }
    place_colours(&mut components, descriptions, budget)?;
    Ok(components)
}

fn colour_index(association: u16) -> Option<usize> {
    match association {
        0 | u16::MAX => None,
        colour => Some(usize::from(colour) - 1),
    }
}

fn described_types(
    channels: usize,
    descriptions: &[ChannelDescription],
    budget: &mut Budget,
) -> Result<Vec<Option<ChannelType>>> {
    budget.charge::<Option<ChannelType>>(channels as u64)?;
    let mut types = vec![None; channels];
    budget.count_work(descriptions.len() as u64);
    for d in descriptions {
        let described = types
            .get_mut(usize::from(d.channel))
            .ok_or_else(|| invalid(format!("cdef: channel {} of {channels}", d.channel)))?;
        if colour_index(d.association).is_some_and(|colour| colour >= channels) {
            return Err(invalid(format!(
                "cdef: colour {} of {channels} channels",
                d.association
            )));
        }
        let first = *described.get_or_insert(d.channel_type);
        if first != d.channel_type {
            return Err(Jp2Error::UnsupportedFeature(format!(
                "cdef: channel {} described as {first:?} and as {:?}",
                d.channel, d.channel_type
            )));
        }
    }
    Ok(types)
}

fn check_one_channel_per_meaning(
    channels: usize,
    descriptions: &[ChannelDescription],
    budget: &mut Budget,
) -> Result<()> {
    let associations = channels + 1;
    let meaning = |d: &ChannelDescription| {
        let row = match d.channel_type {
            ChannelType::Color => 0,
            ChannelType::Opacity => 1,
            ChannelType::PremultipliedOpacity => 2,
            ChannelType::Unspecified => return None,
        };
        (d.association != u16::MAX).then(|| row * associations + usize::from(d.association))
    };
    let meanings = 3 * associations;
    budget.charge::<Option<u16>>(meanings as u64)?;
    let mut lowest: Vec<Option<u16>> = vec![None; meanings];
    budget.count_work(2 * descriptions.len() as u64);
    for d in descriptions {
        if let Some(m) = meaning(d) {
            lowest[m] = Some(lowest[m].map_or(d.channel, |channel| channel.min(d.channel)));
        }
    }
    let shared = descriptions
        .iter()
        .filter_map(|d| Some((lowest[meaning(d)?]?, d)))
        .filter(|&(channel, d)| channel != d.channel)
        .min_by_key(|&(channel, d)| (channel, d.channel, d.association));
    match shared {
        Some((channel, d)) => Err(invalid(format!(
            "cdef: channels {channel} and {} both {:?} for association {}",
            d.channel, d.channel_type, d.association
        ))),
        None => Ok(()),
    }
}

fn place_colours(
    components: &mut [Component],
    descriptions: &[ChannelDescription],
    budget: &mut Budget,
) -> Result<()> {
    budget.charge::<usize>(2 * components.len() as u64)?;
    let mut place_of: Vec<usize> = (0..components.len()).collect();
    let mut channel_at = place_of.clone();
    budget.count_work(descriptions.len() as u64);
    for d in descriptions {
        if d.channel_type != ChannelType::Color {
            continue;
        }
        let Some(to) = colour_index(d.association) else {
            continue;
        };
        let from = place_of[usize::from(d.channel)];
        components.swap(from, to);
        channel_at.swap(from, to);
        place_of[channel_at[from]] = from;
        place_of[channel_at[to]] = to;
    }
    Ok(())
}

fn box_content_len(header: &BoxHeader, available: usize) -> Result<usize> {
    if header.length == 0 {
        return Ok(available);
    }
    header
        .length
        .checked_sub(u64::from(header.header_size))
        .and_then(|len| usize::try_from(len).ok())
        .filter(|&len| len <= available)
        .ok_or_else(|| {
            Jp2Error::InvalidData(format!(
                "box length {} does not fit its {}-byte header and the {available} bytes after it",
                header.length, header.header_size
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stream::VecWriter;

    fn write_box(out: &mut VecWriter, box_type: u32, body: &[u8]) {
        write_box_header(out, box_type, body.len() as u64);
        out.write_bytes(body);
    }

    #[test]
    fn many_header_boxes_after_a_mapping_take_bounded_work() {
        let mut header = VecWriter::new();
        write_box(&mut header, JP2_PCLR, &[0, 1, 1, 7, 5]);
        write_box(&mut header, JP2_CMAP, &[0, 0, 1, 0].repeat(4096));
        let mut out = VecWriter::new();
        write_box(&mut out, JP2_JP, &JP2_SIGNATURE.to_be_bytes());
        write_box(&mut out, JP2_FTYP, b"jp2 \0\0\0\0jp2 ");
        write_box(&mut out, JP2_JP2H, &header.into_vec());
        for _ in 0..2048 {
            write_box(&mut out, JP2_JP2H, &[]);
        }
        write_box(&mut out, JP2_JP2C, &[]);
        let data = out.into_vec();

        let mut budget = Budget::new(DEFAULT_LIMIT);
        let file = read_file(&data, &mut budget).unwrap();

        assert_eq!(file.mapping.unwrap().len(), 4096);
        let bytes = data.len() as u64 + budget.used();
        let work = budget.work();
        assert!(work > 0, "no work counted");
        assert!(work <= bytes, "{work} steps for {bytes} bytes");
    }

    #[test]
    fn many_channels_reversed_and_shifted_take_work_in_proportion() {
        const CHANNELS: u16 = 65_534;
        let place = |channel: u16| (CHANNELS - channel) % CHANNELS;
        let components = (0..CHANNELS).map(|channel| Component {
            data: vec![i32::from(channel)],
            x0: 0,
            y0: 0,
            width: 1,
            height: 1,
            precision: 16,
            signed: false,
            dx: 1,
            dy: 1,
            channel_type: ChannelType::Unspecified,
        });
        let descriptions = (0..CHANNELS).map(|channel| ChannelDescription {
            channel,
            channel_type: ChannelType::Color,
            association: place(channel) + 1,
        });
        let image = Image {
            x0: 0,
            y0: 0,
            width: 1,
            height: 1,
            components: components.collect(),
            color: None,
        };
        let file = Jp2File {
            codestream: &[],
            color: None,
            palette: None,
            mapping: None,
            channels: Some(descriptions.collect()),
        };

        let mut budget = Budget::new(DEFAULT_LIMIT);
        let image = file.apply(image, &mut budget).unwrap();

        assert_eq!(image.components.len(), usize::from(CHANNELS));
        for channel in 0..CHANNELS {
            let moved = &image.components[usize::from(place(channel))];
            assert_eq!(moved.data, [i32::from(channel)]);
        }
        let channels = u64::from(CHANNELS);
        let work = budget.work();
        assert!(work >= channels, "{work} steps for {channels} channels");
        assert!(work <= 8 * channels, "{work} steps for {channels} channels");
    }
}
