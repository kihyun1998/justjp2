import struct
import sys

from gen_tile_override import first_sot, segments, tile_part, tile_parts

SOT = 0xFF90
COD = 0xFF52
PPM = 0xFF60
PPT = 0xFF61
SOP = b"\xff\x91\x00\x04"
EPH = b"\xff\x92"
SOD = b"\xff\x93"
EOC = b"\xff\xd9"
SOT_PROBE = struct.pack(">HH", SOT, 10)


def header_markers(part):
    pos = 12
    markers = []
    while part[pos:pos + 2] != SOD:
        length = struct.unpack(">H", part[pos + 2:pos + 4])[0]
        markers.append(part[pos:pos + 2 + length])
        pos += 2 + length
    return markers, part[pos + 2:]


def packets(body):
    chunks = body.split(SOP)
    assert chunks[0] == b"", "expected an SOP marker before every packet"
    out = []
    for chunk in chunks[1:]:
        end = chunk.index(EPH) + 2
        out.append((SOP + chunk[:2], chunk[2:end], chunk[end:]))
    return out


def read(src):
    data = open(src, "rb").read()
    sot = first_sot(data)
    parts = []
    for tile, part in tile_parts(data, sot):
        markers, body = header_markers(part)
        parts.append((tile, markers, body))
    assert sot + sum(12 + sum(map(len, m)) + 2 + len(b) for _, m, b in parts) + 2 == len(data)
    return bytearray(data[:sot]), parts


def without_markers(main):
    cod = [pos for marker, pos in segments(bytes(main) + SOT_PROBE) if marker == COD][0]
    assert main[cod + 4] & 0x06 == 0x06
    main[cod + 4] &= ~0x06
    return main


def marker_segment(code, index, payload):
    assert 3 + len(payload) <= 0xFFFF
    return struct.pack(">HHB", code, 3 + len(payload), index) + payload


def ppm(src, dst, interleave):
    main, parts = read(src)
    main = without_markers(main)
    counts = {}
    for tile, _, _ in parts:
        counts[tile] = counts.get(tile, 0) + 1
    by_tile = {}
    for tile, markers, body in parts:
        by_tile.setdefault(tile, []).append((markers, packets(body)))
    if interleave:
        order = [(tile, i) for i in range(max(counts.values())) for tile in sorted(by_tile)
                 if i < counts[tile]]
    else:
        order = [(tile, i) for tile in sorted(by_tile) for i in range(counts[tile])]

    series = []
    out = b""
    for tile, i in order:
        markers, split = by_tile[tile][i]
        headers = [header[:-2] for _, header, _ in split]
        series.append((struct.pack(">I", sum(map(len, headers))), False))
        series.extend((header, True) for header in headers)
        out += tile_part(tile, i, counts[tile], b"".join(markers), b"".join(data for _, _, data in split))

    pieces, piece = [], []
    for item, is_header in series:
        piece.append(item)
        if is_header and len(piece) >= 5:
            pieces.append(b"".join(piece))
            piece = []
    if piece:
        pieces.append(b"".join(piece))
    written = sorted(range(len(pieces)), key=lambda z: (z % 2, z))
    ppms = b"".join(marker_segment(PPM, z, pieces[z]) for z in written)
    open(dst, "wb").write(bytes(main) + ppms + out + EOC)


def ppt(src, dst, tiles, split, bare):
    main, parts = read(src)
    if bare:
        main = without_markers(main)
    by_tile = {}
    for tile, markers, body in parts:
        by_tile.setdefault(tile, []).append((markers, body))
    out = b""
    for tile in sorted(by_tile):
        if tile not in tiles:
            assert not bare and len(by_tile[tile]) == 1
            markers, body = by_tile[tile][0]
            out += tile_part(tile, 0, 1, b"".join(markers), body)
            continue
        assert all(not markers for markers, _ in by_tile[tile][1:])
        markers = by_tile[tile][0][0]
        found = [packet for _, body in by_tile[tile] for packet in packets(body)]
        per_part = -(-len(found) // split)
        groups = [found[k:k + per_part] for k in range(0, len(found), per_part)]
        carried = [[header[:-2] if bare else header for _, header, _ in group] for group in groups]
        if len(carried) > 1:
            carried[0] += carried[1][:2]
            carried[1] = carried[1][2:]
        z = 0
        for index, group in enumerate(groups):
            headers = carried[index]
            half = (len(headers) + 1) // 2
            pieces = [b"".join(headers[:half]), b"".join(headers[half:])]
            pieces = [piece for piece in pieces if piece]
            ppts = [marker_segment(PPT, z + k, piece) for k, piece in enumerate(pieces)]
            z += len(pieces)
            here = markers if index == 0 else []
            body_here = b"".join((b"" if bare else sop) + data for sop, _, data in group)
            out += tile_part(tile, index, len(groups), b"".join(here + ppts[::-1]), body_here)
    open(dst, "wb").write(bytes(main) + out + EOC)


def main():
    if sys.argv[1] == "ppm":
        ppm(sys.argv[2], sys.argv[3], sys.argv[4:] == ["interleave"])
    else:
        tiles = {int(t) for t in sys.argv[4].split(",")}
        ppt(sys.argv[2], sys.argv[3], tiles, int(sys.argv[5]), sys.argv[6:] == ["bare"])


if __name__ == "__main__":
    main()
