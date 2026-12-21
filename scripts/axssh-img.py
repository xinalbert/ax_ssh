#!/usr/bin/env python3
"""Show a small PNG/JPEG in an AxSSH terminal, locally or over SSH."""

import argparse
import base64
import io
import struct
import sys
from pathlib import Path

MAX_BYTES = 768 * 1024  # 1 MiB after base64 encoding


def dimensions(data):
    if data.startswith(b"\x89PNG\r\n\x1a\n") and data[12:16] == b"IHDR":
        return struct.unpack(">II", data[16:24])
    if data.startswith(b"\xff\xd8"):
        stream = io.BytesIO(data)
        stream.seek(2)
        while stream.read(1) == b"\xff":
            marker = stream.read(1)
            while marker == b"\xff":
                marker = stream.read(1)
            if marker in (b"\xda", b"\xd9"):
                break
            length = int.from_bytes(stream.read(2), "big")
            if length < 2:
                break
            if marker in (b"\xc0", b"\xc1", b"\xc2") and length >= 7:
                _, height, width = struct.unpack(">BHH", stream.read(5))
                return width, height
            stream.seek(length - 2, 1)
    raise ValueError("expected a PNG or JPEG image")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image", type=Path)
    parser.add_argument("--width", type=int, default=24, metavar="CELLS")
    args = parser.parse_args()
    if not 1 <= args.width <= 32:
        parser.error("width must be between 1 and 32 cells")
    try:
        if not args.image.is_file():
            parser.error("expected a regular file")
        with args.image.open("rb") as source:
            data = source.read(MAX_BYTES + 1)
        if len(data) > MAX_BYTES:
            parser.error("resize the image to at most 768 KiB")
        width, height = dimensions(data)
        if min(width, height) < 1 or max(width, height) > 1024:
            parser.error("each side must be between 1 and 1024 pixels")
    except (OSError, ValueError, struct.error) as error:
        parser.error(str(error))
    header = f"\033]1337;File=inline=1;width={args.width};preserveAspectRatio=1:"
    sys.stdout.buffer.write(header.encode("ascii") + base64.b64encode(data) + b"\007\n")


if __name__ == "__main__":
    main()
