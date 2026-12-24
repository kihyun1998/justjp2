use justjp2::marker::{write_cod, write_qcd, CodMarker, ComponentStyle, QcdMarker};
use justjp2::stream::VecWriter;

use crate::choices::Choices;
use crate::codestream::{write_poc, Codestream, TilePart, MAX_TILES};

const MAX_TILE_PARTS: u32 = 32;

/// Writes a J2K codestream whose counts, sizes and packets `choices` decide.
/// Choices that run out read as 0.
pub fn codestream(choices: &[u8]) -> Vec<u8> {
    let choices = &mut Choices::new(choices);
    let coding = choices.coding();
    let tiles = choices.either(1, |c| c.count(MAX_TILES));
    let cblk_exp = choices.below(5);
    let tile_width = choices.tile_side(4 << cblk_exp);
    let tile_height = choices.tile_side(4 << cblk_exp);
    let x_offset = choices.either(0, |c| c.count(tile_width) - 1);
    let order = choices.below(5) as u8;
    let comps = choices.components(coding.comps);
    let cod_in_tiles = choices.flag();
    let main_changes = choices.progression_changes(&coding);
    let parts = choices.either(1, |c| c.count(MAX_TILE_PARTS));
    let part_changes = choices.progression_changes(&coding);
    let packets_in_every_part = choices.flag();
    let mut packets = Vec::new();
    for run in choices.packet_runs(&coding) {
        packets.resize(packets.len() + run.count as usize, run.header);
    }
    packets.extend(choices.rest());

    let cod = CodMarker {
        coding_style: 0,
        prog_order: order,
        num_layers: coding.layers as u16,
        mct: 0,
        style: ComponentStyle {
            num_decomp: coding.levels as u8,
            cblk_width_exp: cblk_exp as u8,
            cblk_height_exp: cblk_exp as u8,
            cblk_style: 0,
            transform: 1,
            precinct_sizes: vec![],
        },
    };
    let mut main_segments = VecWriter::new();
    write_cod(&mut main_segments, &cod);
    write_qcd(
        &mut main_segments,
        &QcdMarker {
            quant_style: 2 << 5,
            stepsizes: vec![8 << 3; 1 + 3 * coding.levels as usize],
        },
    );
    write_poc(&mut main_segments, &main_changes, coding.comps);

    let tile_part = |first: bool| {
        let mut segments = VecWriter::new();
        if first && cod_in_tiles {
            write_cod(&mut segments, &cod);
        }
        write_poc(&mut segments, &part_changes, coding.comps);
        TilePart {
            segments: segments.into_vec(),
            data: if first || packets_in_every_part {
                packets.clone()
            } else {
                vec![]
            },
            ..TilePart::default()
        }
    };

    Codestream {
        tile_width,
        tile_height,
        x_offset,
        comps,
        main_segments: main_segments.into_vec(),
        ppm: None,
        first_part: tile_part(true),
        later_part: tile_part(false),
    }
    .write(tiles, parts)
}
