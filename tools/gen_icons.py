#!/usr/bin/env python3
"""Generate the icons in crates/ferrumd/assets from ferrumd.svg.

icon-64.rgba: 64x64 pixels as RGBA, the window icon under X11.
icon.res: the icon of the Windows program in several sizes, as a compiled resource file that the
linker takes directly, so that building needs no resource compiler.
icon.icns: the icon of the macOS program, which tools/mac_app.sh puts into its bundle.

Needs librsvg and cairo with their Python bindings.
"""
import io
import struct

import cairo
import gi

gi.require_version("Rsvg", "2.0")
from gi.repository import Rsvg

ASSETS = "crates/ferrumd/assets/"
RT_ICON, RT_GROUP_ICON = 3, 14


def render(size):
    """The logo as a square cairo surface."""
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, size, size)
    area = Rsvg.Rectangle()
    area.x = area.y = 0
    area.width = area.height = size
    Rsvg.Handle.new_from_file(ASSETS + "ferrumd.svg").render_document(cairo.Context(surface), area)
    surface.flush()
    return surface


def pixels(size):
    """Rows of (r, g, b, a), without cairo's premultiplied alpha."""
    surface = render(size)
    data, stride = bytes(surface.get_data()), surface.get_stride()
    rows = []
    for y in range(size):
        row = []
        for (value,) in struct.iter_unpack("=I", data[y * stride:y * stride + size * 4]):
            a = value >> 24
            rgb = [(value >> shift & 255) for shift in (16, 8, 0)]
            row.append(tuple(min(255, (c * 255 + a // 2) // a) if a else 0 for c in rgb) + (a,))
        rows.append(row)
    return rows


def bitmap(size):
    """An icon image as Windows stores it: header, BGRA from the bottom up, unused mask."""
    header = struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    body = b"".join(bytes((b, g, r, a)) for row in reversed(pixels(size)) for r, g, b, a in row)
    return header + body + bytes((size + 31) // 32 * 4 * size)


def png(size):
    """An icon image as PNG, which Windows takes for the largest size."""
    out = io.BytesIO()
    render(size).write_to_png(out)
    return out.getvalue()


def resource(kind, name, data):
    """One entry of a .res file, padded to four bytes."""
    head = struct.pack("<IIHHHHIHHII", len(data), 32, 0xFFFF, kind, 0xFFFF, name, 0, 0x1030, 0, 0, 0)
    return head + data + bytes(-len(data) % 4)


with open(ASSETS + "icon-64.rgba", "wb") as f:
    f.write(b"".join(bytes(pixel) for row in pixels(64) for pixel in row))

images = [(size, bitmap(size)) for size in (16, 20, 24, 32, 48)] + [(256, png(256))]
group = struct.pack("<HHH", 0, 1, len(images))
entries = b""
for number, (size, data) in enumerate(images, 1):
    # A size of 256 is written as 0.
    group += struct.pack("<BBBBHHIH", size % 256, size % 256, 0, 0, 1, 32, len(data), number)
    entries += resource(RT_ICON, number, data)
with open(ASSETS + "icon.res", "wb") as f:
    # The empty entry marks the 32-bit format.
    f.write(struct.pack("<IIHHHH", 0, 32, 0xFFFF, 0, 0xFFFF, 0) + bytes(16))
    f.write(entries + resource(RT_GROUP_ICON, 1, group))

# The types of the sizes that macOS reads as PNG; the later ones are for two pixels per point.
sizes = [("icp4", 16), ("icp5", 32), ("ic07", 128), ("ic08", 256), ("ic11", 32), ("ic12", 64), ("ic13", 256)]
images = b""
for kind, size in sizes:
    data = png(size)
    images += kind.encode() + struct.pack(">I", len(data) + 8) + data
with open(ASSETS + "icon.icns", "wb") as f:
    f.write(b"icns" + struct.pack(">I", len(images) + 8) + images)
