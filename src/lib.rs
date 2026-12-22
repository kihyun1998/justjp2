pub mod bio;
pub mod budget;
pub mod dwt;
pub mod error;
pub mod htj2k;
pub mod j2k;
pub mod jp2;
pub mod jp2_box;
pub mod marker;
pub mod mct;
pub mod mqc;
pub mod pi;
pub mod quantize;
pub mod simd;
pub mod stream;
pub mod t1;
pub mod t2;
pub mod tcd;
pub mod tgt;
pub mod types;

// ── Phase 11: Public API ──

pub use error::{Jp2Error, Result};
pub use types::CodecFormat;

/// An image with one or more components.
///
/// `x0`, `y0`, `width` and `height` are the image area on the reference grid
/// (ITU-T T.800 B.2): its top-left corner is the codestream's image offset
/// (`XOsiz`, `YOsiz`), and it is `Xsiz − XOsiz` wide and `Ysiz − YOsiz` high.
/// At a reduced resolution each edge is divided by `2^reduce`, rounding up.
///
/// Decoded from a JP2 file, `components` are its channels (T.800 I.5.3.5):
/// a palette has been applied, and a channel definition has put each colour
/// channel at the index of its colour, less one. `color` is the file's first
/// colour specification it reads; it is `None` for a codestream, or for a
/// JP2 file with none. No colour conversion is made.
#[derive(Debug, Clone)]
pub struct Image {
    pub x0: u32,
    pub y0: u32,
    pub width: u32,
    pub height: u32,
    pub components: Vec<Component>,
    pub color: Option<ColorSpec>,
}

/// A JP2 colour specification (ITU-T T.800 I.5.3.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColorSpec {
    /// Method 1: an enumerated colour space, its `EnumCS` value: 16 sRGB, 17
    /// greyscale and 18 sYCC in T.800 (Table I.10), others defined elsewhere.
    Enumerated(u32),
    /// Method 2: a restricted ICC profile, its bytes.
    Icc(Vec<u8>),
}

/// What a channel's samples mean (ITU-T T.800 Table I.16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChannelType {
    /// Colour image data.
    Color,
    /// Opacity.
    Opacity,
    /// Opacity multiplied into the colour channels.
    PremultipliedOpacity,
    /// Not specified: every component of a codestream, and a channel a JP2
    /// channel definition gives type 65535.
    Unspecified,
}

/// A single image component, on its own sample grid.
///
/// A component sub-sampled by `dx` × `dy` has a sample at every reference
/// grid point that is a multiple of (`dx`, `dy`) inside the image area
/// (ITU-T T.800 B-1): `x0` and `y0` are the grid coordinates of its first
/// sample, `ceil(XOsiz / dx)` and `ceil(YOsiz / dy)`, and `width` × `height`
/// the samples it has, row-major in `data`. A sub-sampled component is not
/// upsampled. At a reduced resolution `x0`, `y0` and the far edges are
/// divided by `2^reduce`, rounding up. `precision` and `signed` are as the
/// codestream declares them for this component, or as the palette declares
/// them for the column that made it. `channel_type` is what its samples mean: in
/// a JP2 file as its channel definition says, or a colour where it has none.
#[derive(Debug, Clone)]
pub struct Component {
    pub data: Vec<i32>,
    pub x0: u32,
    pub y0: u32,
    pub width: u32,
    pub height: u32,
    pub precision: u32,
    pub signed: bool,
    pub dx: u32,
    pub dy: u32,
    pub channel_type: ChannelType,
}

/// Encoding parameters.
#[derive(Debug, Clone)]
pub struct EncodeParams {
    pub lossless: bool,
    pub num_decomp_levels: u32,
    pub cblk_width: u32,
    pub cblk_height: u32,
    pub format: CodecFormat,
}

impl Default for EncodeParams {
    fn default() -> Self {
        Self {
            lossless: true,
            num_decomp_levels: 5,
            cblk_width: 64,
            cblk_height: 64,
            format: CodecFormat::Jp2,
        }
    }
}

/// The limit [`decode`] and [`decode_with_reduce`] decode under, in bytes,
/// counted as [`decode_with_limit`] counts them.
///
/// How many samples it takes depends on the coding. Irreversibly coded with
/// 4×4 code-blocks, the costliest coding where no precinct cuts a code-block
/// smaller, it takes an image of 2^28 samples. At larger code-blocks it takes
/// more: with 64×64 code-blocks and five levels, about 4.3 × 10^8 samples
/// irreversible and 1.07 × 10^9 reversible. Where precincts cut code-blocks
/// smaller it takes fewer: about 2.3 × 10^7 samples with a precinct per
/// sample.
pub const DEFAULT_LIMIT: u64 = 1 << 33;

/// Decode a JPEG 2000 file (auto-detects J2K vs JP2 format), under
/// [`DEFAULT_LIMIT`].
///
/// # Errors
/// `Jp2Error::LimitExceeded` when the decode would allocate more than
/// [`DEFAULT_LIMIT`] bytes, counted as [`decode_with_limit`] counts them.
pub fn decode(data: &[u8]) -> Result<Image> {
    decode_with_reduce(data, 0)
}

/// Decode a JPEG 2000 file at a reduced resolution, under [`DEFAULT_LIMIT`].
///
/// # Arguments
/// * `data` - The encoded JPEG 2000 data
/// * `reduce` - Number of resolution levels to discard (0 = full resolution)
///
/// Each component is its resolution `NL − reduce`: its width and height
/// divided by `2^reduce`, rounding up.
///
/// # Errors
/// `Jp2Error::InvalidData` when `reduce` exceeds the number of decomposition
/// levels of a tile-component; `Jp2Error::LimitExceeded` as [`decode`].
pub fn decode_with_reduce(data: &[u8], reduce: u32) -> Result<Image> {
    decode_with_reduce_and_limit(data, reduce, DEFAULT_LIMIT)
}

/// [`decode`], failing with `Jp2Error::LimitExceeded` before an allocation
/// that would bring the bytes counted for the decode past `limit`.
///
/// Counted is every buffer whose size the headers set, through the
/// image, tile, component, resolution, precinct and code-block counts
/// and sizes they declare: the image's sample buffers; the list of
/// tiles; each tile's components; each tile-component's sample buffers,
/// the wavelet transform's working buffers, its coding parameters with
/// its precinct sizes, its quantization step sizes and its records of
/// resolutions and sub-bands; each precinct's records, and the
/// code-block records and the two tag trees of each of its sub-bands;
/// each code-block's codeword segment lengths, which the packet headers
/// give, and the list of the code-blocks a header first reaches; each
/// tile's list of packets in progression order, and what orders them;
/// the block decoder's workspace, kept for the whole decode and
/// reallocated only when a code-block does not fit it; and, for a JP2
/// file, each channel its palette and component mapping make. Counted
/// too is what the decoder builds or copies from `data`: each marker
/// segment it keeps and the lists that hold them; each tile's packet
/// data and packed packet headers, and each code-block's coded bytes,
/// counted at their whole new capacity each time they grow; and, for a
/// JP2 file, its palette, component mapping and channel definitions,
/// and the lists that apply the channel definition. Each is counted
/// when it is allocated and not given back when it is freed, as the
/// limit of [`justbig2`](https://github.com/kihyun1998/justbig2) is, so
/// what a decode holds at once never exceeds the count by more than the
/// uncounted part.
///
/// Not counted: `data` itself, and three copies of it, each made once at
/// its exact size, one byte for each byte of `data` it takes: the packet
/// headers of PPM marker segments, joined; a JP2 file's ICC profile,
/// which the image returns; and the copy of a codeword segment the block
/// decoder makes, held while its code-block decodes.
pub fn decode_with_limit(data: &[u8], limit: u64) -> Result<Image> {
    decode_with_reduce_and_limit(data, 0, limit)
}

/// [`decode_with_reduce`] with the limit of [`decode_with_limit`]. The
/// image's and each tile-component's sample buffers are counted at the
/// reduced size; the records of every resolution, its precincts and
/// code-blocks are counted, the discarded resolutions included, since they
/// are built too.
pub fn decode_with_reduce_and_limit(data: &[u8], reduce: u32, limit: u64) -> Result<Image> {
    let mut budget = budget::Budget::new(limit);
    match detect_format(data)? {
        CodecFormat::Jp2 => jp2::jp2_decode_with_budget(data, reduce, &mut budget),
        CodecFormat::J2k => j2k::j2k_decode_with_budget(data, reduce, &mut budget),
    }
}

/// Decode only a specific rectangular region of the image.
///
/// The region is in the pixel coordinates of the image [`decode`] returns,
/// (0, 0) being the top-left pixel of its image area: (x0, y0) is the
/// top-left corner (inclusive) and (x1, y1) the bottom-right corner
/// (exclusive). Each component keeps the samples whose reference grid points
/// fall inside the region, as ITU-T T.800 B-1 places them.
///
/// Returns an `Image` containing only the requested region.
///
/// # Errors
/// Returns an error if the region is invalid (empty, or extends beyond the
/// image bounds) or if the underlying decode fails.
pub fn decode_region(data: &[u8], x0: u32, y0: u32, x1: u32, y1: u32) -> Result<Image> {
    if x0 >= x1 || y0 >= y1 {
        return Err(Jp2Error::InvalidData(
            "decode_region: empty region (x0 >= x1 or y0 >= y1)".to_string(),
        ));
    }

    // Decode the full image first, then crop.
    let full = decode(data)?;

    if x1 > full.width || y1 > full.height {
        return Err(Jp2Error::InvalidData(format!(
            "decode_region: region ({x0},{y0})-({x1},{y1}) exceeds image bounds {}x{}",
            full.width, full.height
        )));
    }

    let on_grid = |origin: u32, edge: u32, d: u32, first: u32| {
        ((u64::from(origin) + u64::from(edge)).div_ceil(u64::from(d)) - u64::from(first)) as u32
    };
    let components = full
        .components
        .iter()
        .map(|comp| {
            let cx0 = on_grid(full.x0, x0, comp.dx, comp.x0);
            let cy0 = on_grid(full.y0, y0, comp.dy, comp.y0);
            let cx1 = on_grid(full.x0, x1, comp.dx, comp.x0);
            let cy1 = on_grid(full.y0, y1, comp.dy, comp.y0);
            let cw = (cx1 - cx0) as usize;
            let data = (cy0..cy1)
                .flat_map(|y| {
                    let start = y as usize * comp.width as usize + cx0 as usize;
                    comp.data[start..start + cw].iter().copied()
                })
                .collect();

            Component {
                data,
                x0: comp.x0 + cx0,
                y0: comp.y0 + cy0,
                width: cx1 - cx0,
                height: cy1 - cy0,
                precision: comp.precision,
                signed: comp.signed,
                dx: comp.dx,
                dy: comp.dy,
                channel_type: comp.channel_type,
            }
        })
        .collect();

    Ok(Image {
        x0: full.x0 + x0,
        y0: full.y0 + y0,
        width: x1 - x0,
        height: y1 - y0,
        components,
        color: full.color,
    })
}

/// Encode an image as JPEG 2000.
///
/// # Errors
/// Always `Jp2Error::UnsupportedFeature`: there is no conforming encoder.
pub fn encode(image: &Image, params: &EncodeParams) -> Result<Vec<u8>> {
    let _ = (image, params);
    Err(Jp2Error::UnsupportedFeature(
        "encoding: no conforming JPEG 2000 encoder yet".to_string(),
    ))
}

/// Auto-detect whether data is JP2 or raw J2K.
fn detect_format(data: &[u8]) -> Result<CodecFormat> {
    if data.len() < 4 {
        return Err(Jp2Error::InvalidData(
            "data too short to detect format".to_string(),
        ));
    }

    // Check for JP2: first 4 bytes are a box length (typically 0x0000000C = 12),
    // followed by the JP2 signature box type 0x6A502020.
    if data.len() >= 12 {
        let box_type = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
        if box_type == jp2_box::JP2_JP {
            return Ok(CodecFormat::Jp2);
        }
    }

    // Check for raw J2K: starts with SOC marker 0xFF4F
    if data[0] == 0xFF && data[1] == 0x4F {
        return Ok(CodecFormat::J2k);
    }

    Err(Jp2Error::InvalidData(
        "unrecognized format: not JP2 or J2K".to_string(),
    ))
}
