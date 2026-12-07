//! Phase 10: JP2 File Format Codec
//!
//! Decodes JP2 files wrapping J2K codestreams in the ISO 15444-1 box format.

use crate::error::{Jp2Error, Result};
use crate::j2k;
use crate::jp2_box::*;
use crate::stream::SliceReader;
use crate::Image;

/// Decode a JP2 file.
pub fn jp2_decode(data: &[u8]) -> Result<Image> {
    jp2_decode_with_reduce(data, 0)
}

/// Decode a JP2 file at a reduced resolution: its codestream, decoded as
/// [`j2k::j2k_decode_with_reduce`] decodes it, under
/// [`DEFAULT_LIMIT`](crate::DEFAULT_LIMIT).
///
/// # Errors
/// As [`j2k::j2k_decode_with_reduce`].
pub fn jp2_decode_with_reduce(data: &[u8], reduce: u32) -> Result<Image> {
    j2k::j2k_decode_with_reduce(jp2_codestream(data)?, reduce)
}

/// The J2K codestream of a JP2 file: the contents of its first contiguous
/// codestream box, after the signature, file type and header boxes are
/// checked.
pub fn jp2_codestream(data: &[u8]) -> Result<&[u8]> {
    let mut reader = SliceReader::new(data);

    // 1. Read and verify JP2 signature box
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

    // 2. Read File Type box
    let ftyp_header = read_box_header(&mut reader)?;
    if ftyp_header.box_type != JP2_FTYP {
        return Err(Jp2Error::InvalidData(format!(
            "expected FTYP box (0x{:08X}), got 0x{:08X}",
            JP2_FTYP, ftyp_header.box_type
        )));
    }
    let ftyp_content_len = box_content_len(&ftyp_header, reader.remaining())?;
    // Skip FTYP content
    reader.skip(ftyp_content_len)?;

    // 3. Read remaining boxes: find JP2H and JP2C
    let mut _ihdr: Option<IhdrBox> = None;
    let mut _colr: Option<ColrBox> = None;
    let mut j2k_codestream: Option<&[u8]> = None;

    while reader.remaining() >= 8 {
        let header = read_box_header(&mut reader)?;

        let content_len = box_content_len(&header, reader.remaining())?;

        match header.box_type {
            JP2_JP2H => {
                // Parse nested boxes within JP2H
                let jp2h_end = reader.tell() + content_len;
                while reader.tell() < jp2h_end && reader.remaining() >= 8 {
                    let sub_header = read_box_header(&mut reader)?;
                    let sub_content_len =
                        box_content_len(&sub_header, jp2h_end.saturating_sub(reader.tell()))?;

                    match sub_header.box_type {
                        JP2_IHDR => {
                            _ihdr = Some(read_ihdr(&mut reader)?);
                        }
                        JP2_COLR => {
                            _colr = Some(read_colr(&mut reader, sub_content_len)?);
                        }
                        JP2_PCLR | JP2_CMAP | JP2_CDEF => {
                            let name = String::from_utf8_lossy(&sub_header.box_type.to_be_bytes())
                                .into_owned();
                            return Err(Jp2Error::UnsupportedFeature(format!(
                                "JP2 {name} box (palette, component mapping or channel definition)"
                            )));
                        }
                        _ => {
                            // Skip unknown sub-box
                            reader.skip(sub_content_len)?;
                        }
                    }
                }
            }
            JP2_JP2C => {
                // Contiguous codestream
                j2k_codestream = Some(reader.read_bytes(content_len)?);
            }
            _ => {
                // Skip unknown box
                reader.skip(content_len)?;
            }
        }

        // If we already found the codestream, we can stop
        if j2k_codestream.is_some() {
            break;
        }
    }

    j2k_codestream
        .ok_or_else(|| Jp2Error::InvalidData("no JP2C (codestream) box found".to_string()))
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
