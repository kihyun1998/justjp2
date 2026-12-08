import sys

from gen_tile_override import segments

W, H = 29, 23
SHIFT = 7
ROI = (8, 4, 20, 16)


def in_roi(x, y):
    return ROI[0] <= x < ROI[2] and ROI[1] <= y < ROI[3]


def value(x, y):
    if in_roi(x, y):
        return (x * 11 + y * 7) % 255 - 127
    if x < 8:
        return (x * 5 + y * 3) % 127 - 63
    return (x * 13 + y * 17) % 255 - 127


def write_pgx(path, precision, samples):
    size = 1 if precision <= 8 else 2
    out = bytearray(b"PG ML - %d %d %d\n" % (precision, W, H))
    for v in samples:
        out += (v & ((1 << 8 * size) - 1)).to_bytes(size, "big")
    open(path, "wb").write(out)


def source(path):
    samples = []
    for y in range(H):
        for x in range(W):
            v = value(x, y)
            samples.append(v << SHIFT if in_roi(x, y) else v)
    write_pgx(path, 8 + SHIFT, samples)


def segment_at(data, code):
    for marker, pos in segments(data):
        if marker == code:
            return pos
    raise SystemExit(f"no marker 0x{code:04X} in the main header")


def splice(scaled, out, reference):
    data = bytearray(open(scaled, "rb").read())
    siz = segment_at(data, 0xFF51)
    assert data[siz + 38:siz + 40] == b"\x00\x01" and data[siz + 41:siz + 43] == b"\x01\x01"
    assert data[siz + 40] & 0x80
    precision = (data[siz + 40] & 0x7F) + 1
    data[siz + 40] = 0x87
    qcd = segment_at(data, 0xFF5C)
    assert data[qcd + 2:qcd + 6] == b"\x00\x04\x40" + bytes([precision << 3])
    data[qcd + 5] = (precision - SHIFT) << 3
    rgn = b"\xff\x5e\x00\x05\x00\x00" + bytes([SHIFT])
    sot = segment_at(data, 0xFF90)
    open(out, "wb").write(data[:sot] + rgn + data[sot:])
    write_pgx(reference, 8, [value(x, y) for y in range(H) for x in range(W)])


if sys.argv[1] == "source":
    source(sys.argv[2])
else:
    splice(sys.argv[2], sys.argv[3], sys.argv[4])
