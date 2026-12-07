pub mod bio;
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
pub mod tgt;
pub mod tcd;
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
#[derive(Debug, Clone)]
pub struct Image {
    pub x0: u32,
    pub y0: u32,
    pub width: u32,
    pub height: u32,
    pub components: Vec<Component>,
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
/// codestream declares them for this component.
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

/// Decode a JPEG 2000 file (auto-detects J2K vs JP2 format).
pub fn decode(data: &[u8]) -> Result<Image> {
    decode_with_reduce(data, 0)
}

/// Decode a JPEG 2000 file at a reduced resolution.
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
/// levels of a tile.
pub fn decode_with_reduce(data: &[u8], reduce: u32) -> Result<Image> {
    if data.len() < 4 {
        return Err(Jp2Error::InvalidData(
            "data too short to detect format".to_string(),
        ));
    }

    match detect_format(data)? {
        CodecFormat::Jp2 => jp2::jp2_decode_with_reduce(data, reduce),
        CodecFormat::J2k => j2k::j2k_decode_with_reduce(data, reduce),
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
            }
        })
        .collect();

    Ok(Image {
        x0: full.x0 + x0,
        y0: full.y0 + y0,
        width: x1 - x0,
        height: y1 - y0,
        components,
    })
}

/// Encode an image as JPEG 2000.
///
/// # Errors
/// Always `Jp2Error::UnsupportedFeature` for now: the earlier encoder wrote a
/// tile body no other decoder reads, and was withdrawn until it writes
/// standard packets.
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
