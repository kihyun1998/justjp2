import struct
import sys


def segments(data):
    pos = 2
    while True:
        marker, length = struct.unpack(">HH", data[pos:pos + 4])
        yield marker, pos
        if marker == 0xFF90:
            return
        pos += 2 + length


def first_segment(data, marker):
    return [pos for found, pos in segments(data) if found == marker][0]


def first_sot(data):
    return first_segment(data, 0xFF90)


def tile_part(tile, part, parts, header, body):
    psot = 12 + len(header) + 2 + len(body)
    return struct.pack(">HHHIBB", 0xFF90, 10, tile, psot, part, parts) + header + b"\xff\x93" + body


def main_header(data):
    found = {marker: pos for marker, pos in segments(data)}
    first_sot = found[0xFF90]

    def segment(marker):
        pos = found[marker]
        return data[pos:pos + 2 + struct.unpack(">H", data[pos + 2:pos + 4])[0]]

    return data[:first_sot], segment(0xFF52), segment(0xFF5C), first_sot


def tile_parts(data, start):
    pos = start
    while data[pos:pos + 2] == b"\xff\x90":
        isot, psot = struct.unpack(">HI", data[pos + 4:pos + 10])
        yield isot, data[pos:pos + psot]
        pos += psot


def with_header_markers(tile_part, markers):
    psot = struct.unpack(">I", tile_part[6:10])[0] + len(markers)
    return tile_part[:6] + struct.pack(">I", psot) + tile_part[10:12] + markers + tile_part[12:]


def main():
    a = open(sys.argv[1], "rb").read()
    b = open(sys.argv[2], "rb").read()
    header, _, _, a_start = main_header(a)
    _, b_cod, b_qcd, b_start = main_header(b)
    from_b = {int(i) for i in sys.argv[4].split(",")}

    parts_a = dict(tile_parts(a, a_start))
    parts_b = dict(tile_parts(b, b_start))
    out = bytearray(header)
    for tile in sorted(parts_a):
        if tile in from_b:
            out += with_header_markers(parts_b[tile], b_cod + b_qcd)
        else:
            out += parts_a[tile]
    out += b"\xff\xd9"
    open(sys.argv[3], "wb").write(out)


if __name__ == "__main__":
    main()
