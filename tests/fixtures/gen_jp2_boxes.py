import struct
import sys


def box(kind, content):
    return struct.pack(">I", 8 + len(content)) + kind + content


def boxes(data):
    at = 0
    while at < len(data):
        length, kind = struct.unpack(">I4s", data[at : at + 8])
        yield kind, data[at + 8 : at + length]
        at += length


def read_ppm(name):
    with open(name, "rb") as f:
        data = f.read()
    magic, width, height, maxval = data.split(maxsplit=4)[:4]
    assert magic == b"P6" and maxval == b"255"
    width, height = int(width), int(height)
    return width, height, data[-3 * width * height :]


def rgba(out):
    width, height, rgb = read_ppm("src_rgb_29x23.ppm")
    rows = []
    for y in reversed(range(height)):
        row = bytearray()
        for x in range(width):
            r, g, b = rgb[3 * (y * width + x) : 3 * (y * width + x) + 3]
            row += bytes([b, g, r, (7 * x + 11 * y) % 256])
        rows.append(bytes(row))
    pixels = b"".join(rows)
    masks = struct.pack("<4I", 0x00FF0000, 0x0000FF00, 0x000000FF, 0xFF000000)
    info = struct.pack("<IiiHHIIiiII", 108, width, height, 1, 32, 3, len(pixels), 2835, 2835, 0, 0)
    info += masks + b"sRGB" + bytes(36) + bytes(12)
    offset = 14 + len(info)
    header = b"BM" + struct.pack("<IHHI", offset + len(pixels), 0, 0, offset)
    with open(out, "wb") as f:
        f.write(header + info + pixels)


def palette(src, out):
    with open(src, "rb") as f:
        codestream = f.read()
    assert codestream[:4] == b"\xff\x4f\xff\x51"
    width, height = struct.unpack(">II", codestream[8:16])
    entries = 256
    depths = [7, 7, 9]
    table = bytearray()
    for j in range(entries):
        table += bytes([j, (37 * j + 11) % 256]) + struct.pack(">H", (997 * j) % 1024)
    pclr = struct.pack(">HB", entries, len(depths)) + bytes(depths) + table
    cmap = b"".join(struct.pack(">HBB", 0, 1, column) for column in range(len(depths)))
    ihdr = struct.pack(">IIHBBBB", height, width, 1, 7, 7, 0, 0)
    colr = bytes([1, 0, 0]) + struct.pack(">I", 16)
    jp2h = box(b"ihdr", ihdr) + box(b"colr", colr) + box(b"pclr", pclr) + box(b"cmap", cmap)
    data = (
        box(b"jP  ", bytes.fromhex("0d0a870a"))
        + box(b"ftyp", b"jp2 " + bytes(4) + b"jp2 ")
        + box(b"jp2h", jp2h)
        + box(b"jp2c", codestream)
    )
    with open(out, "wb") as f:
        f.write(data)


def reorder(src, out):
    with open(src, "rb") as f:
        data = f.read()
    result = b""
    for kind, content in boxes(data):
        if kind == b"jp2h":
            inner = b""
            for sub, sub_content in boxes(content):
                if sub == b"cdef":
                    sub_content = struct.pack(">H", 4) + b"".join(
                        struct.pack(">HHH", *d) for d in [(0, 1, 0), (1, 0, 3), (2, 0, 2), (3, 0, 1)]
                    )
                inner += box(sub, sub_content)
            content = inner
        result += box(kind, content)
    with open(out, "wb") as f:
        f.write(result)


if __name__ == "__main__":
    command, *paths = sys.argv[1:]
    {"rgba": rgba, "palette": palette, "reorder": reorder}[command](*paths)
