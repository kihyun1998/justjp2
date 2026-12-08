import struct
import sys

from gen_tile_override import segments, tile_parts

POC = 0xFF5F
SOT = 0xFF90
COD = 0xFF52
SOP = b"\xff\x91\x00\x04"
EOC = b"\xff\xd9"
ORDERS = {"LRCP": 0, "RLCP": 1, "RPCL": 2, "PCRL": 3, "CPRL": 4}


def segment_at(data, pos):
    return data[pos:pos + 2 + struct.unpack(">H", data[pos + 2:pos + 4])[0]]


def single_tile_part(data):
    sot = [pos for marker, pos in segments(data) if marker == SOT][0]
    psot = struct.unpack(">I", data[sot + 6:sot + 10])[0]
    assert sot + psot + 2 == len(data), "expected one tile-part, then EOC"
    return sot, data[sot:sot + psot]


def poc_segment(volumes):
    body = b"".join(
        struct.pack(">BBHBBB", rs, cs, lye, re, ce, ORDERS[order])
        for order, lye, rs, re, cs, ce in volumes
    )
    return struct.pack(">HH", POC, 2 + len(body)) + body


def tile_part(index, part, parts, header, body):
    psot = 12 + len(header) + 2 + len(body)
    sot = struct.pack(">HHHIBB", SOT, 10, index, psot, part, parts)
    return sot + header + b"\xff\x93" + body


def move_poc_to_main(src, dst):
    data = open(src, "rb").read()
    sot = [pos for marker, pos in segments(data) if marker == SOT][0]
    parts = [part for _, part in tile_parts(data, sot)]
    first = parts[0]
    pos = first.index(struct.pack(">H", POC), 12)
    poc = segment_at(first, pos)
    psot = struct.unpack(">I", first[6:10])[0] - len(poc)
    first = first[:6] + struct.pack(">I", psot) + first[10:pos] + first[pos + len(poc):]
    assert sot + sum(map(len, parts)) + 2 == len(data)
    open(dst, "wb").write(data[:sot] + poc + first + b"".join(parts[1:]) + EOC)


def volume_order(volumes, layers, resolutions, components):
    nxt = {(c, r): 0 for c in range(components) for r in range(resolutions)}
    out = []
    for order, lye, rs, re, cs, ce in volumes:
        lye, re, ce = min(lye, layers), min(re, resolutions), min(ce, components)
        packets = []
        if order in ("LRCP", "RLCP"):
            if order == "LRCP":
                loops = [(l, r) for l in range(lye) for r in range(rs, re)]
            else:
                loops = [(l, r) for r in range(rs, re) for l in range(lye)]
            for l, r in loops:
                for c in range(cs, ce):
                    if l >= nxt[(c, r)]:
                        packets.append((l, r, c))
        else:
            if order == "RPCL":
                keys = [(r, c) for r in range(rs, re) for c in range(cs, ce)]
            else:
                keys = [(r, c) for c in range(cs, ce) for r in range(rs, re)]
            for r, c in keys:
                for l in range(nxt[(c, r)], lye):
                    packets.append((l, r, c))
        for c in range(cs, ce):
            for r in range(rs, re):
                nxt[(c, r)] = max(nxt[(c, r)], lye)
        out.append(packets)
    return out


def reorder(src, dst, layers, resolutions, components, parts):
    data = open(src, "rb").read()
    sot, part = single_tile_part(data)
    body = part[part.index(b"\xff\x93") + 2:]
    chunks = body.split(SOP)
    assert chunks[0] == b""
    packets = [chunk[2:] for chunk in chunks[1:]]
    assert len(packets) == layers * resolutions * components
    lrcp = {}
    for i, packet in enumerate(packets):
        l, rest = divmod(i, resolutions * components)
        r, c = divmod(rest, components)
        lrcp[(l, r, c)] = packet

    header = bytearray(data[:sot])
    cod = [pos for marker, pos in segments(data) if marker == COD][0]
    assert header[cod + 4] & 0x02
    header[cod + 4] &= ~0x02

    volumes = [v for p in parts for v in p]
    ordered = volume_order(volumes, layers, resolutions, components)
    assert sorted(k for v in ordered for k in v) == sorted(lrcp)
    out = bytes(header)
    first = 0
    for index, volumes_here in enumerate(parts):
        here = ordered[first:first + len(volumes_here)]
        first += len(volumes_here)
        tile_body = b"".join(lrcp[k] for v in here for k in v)
        out += tile_part(0, index, len(parts), poc_segment(volumes_here), tile_body)
    open(dst, "wb").write(out + EOC)


OVERLAP = [
    [("RLCP", 2, 0, 2, 0, 3)],
    [("CPRL", 3, 0, 3, 0, 1), ("LRCP", 3, 0, 3, 0, 3)],
]


def main():
    if sys.argv[1] == "main":
        move_poc_to_main(sys.argv[2], sys.argv[3])
    else:
        reorder(sys.argv[2], sys.argv[3], 3, 3, 3, OVERLAP)


if __name__ == "__main__":
    main()
