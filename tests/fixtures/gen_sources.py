def samples(width, height, channels, seed):
    state = seed
    out = bytearray()
    for y in range(height):
        for x in range(width):
            for c in range(channels):
                state = (state * 1103515245 + 12345) & 0x7FFFFFFF
                ramp = (x * 255) // (width - 1) + 3 * y + 85 * c
                out.append((ramp + (state >> 16) % 32) & 0xFF)
    return bytes(out)


def write_pnm(name, width, height, channels, seed):
    magic = b"P5" if channels == 1 else b"P6"
    header = magic + b"\n%d %d\n255\n" % (width, height)
    with open(name, "wb") as f:
        f.write(header + samples(width, height, channels, seed))


write_pnm("src_gray_29x23.pgm", 29, 23, 1, 1)
write_pnm("src_rgb_29x23.ppm", 29, 23, 3, 2)
write_pnm("src_gray_61x45.pgm", 61, 45, 1, 3)
