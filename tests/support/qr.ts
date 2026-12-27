/**
 * Reads a QR code out of a picture of a window, as a phone's camera would.
 *
 * The code is read by the package that drew it, so this proves what the
 * picture holds, not that the package follows the standard.
 */
import { inflateSync } from "node:zlib";

import decodeQR from "qr/decode.js";

interface Picture {
  readonly width: number;
  readonly height: number;
  readonly data: Uint8Array;
}

/** The text of the one QR code in `png`, or `null` when it shows none. */
export function qrTextIn(png: Uint8Array): string | null {
  try {
    return decodeQR(pixelsOf(Buffer.from(png)));
  } catch {
    return null;
  }
}

/** The bytes one pixel takes, by the picture's colour type. */
const CHANNELS: Readonly<Record<number, 3 | 4>> = { 2: 3, 6: 4 };

/** Decodes the 8-bit PNGs that browsers and WebDriver write. */
function pixelsOf(png: Buffer): Picture {
  const width = png.readUInt32BE(16);
  const height = png.readUInt32BE(20);
  const channels = CHANNELS[png[25] ?? 0];
  if (png[24] !== 8 || channels === undefined || png[28] !== 0) {
    throw new Error("the picture is not a plain 8-bit PNG");
  }
  const packed: Buffer[] = [];
  for (let at = 8; at < png.length;) {
    const length = png.readUInt32BE(at);
    if (png.toString("latin1", at + 4, at + 8) === "IDAT") {
      packed.push(png.subarray(at + 8, at + 8 + length));
    }
    at += length + 12;
  }
  const raw = inflateSync(Buffer.concat(packed));
  const stride = width * channels;
  const lines = Buffer.alloc(stride * height);
  const data = new Uint8Array(width * height * 4).fill(255);
  for (let y = 0; y < height; y += 1) {
    const filter = raw[y * (stride + 1)] ?? 0;
    for (let x = 0; x < stride; x += 1) {
      const left = x < channels ? 0 : (lines[y * stride + x - channels] ?? 0);
      const up = y === 0 ? 0 : (lines[(y - 1) * stride + x] ?? 0);
      const corner =
        x < channels || y === 0 ? 0 : (lines[(y - 1) * stride + x - channels] ?? 0);
      lines[y * stride + x] =
        (raw[y * (stride + 1) + 1 + x] ?? 0) + predicted(filter, left, up, corner);
    }
    for (let x = 0; x < width; x += 1) {
      for (let channel = 0; channel < channels; channel += 1) {
        data[(y * width + x) * 4 + channel] =
          lines[y * stride + x * channels + channel] ?? 0;
      }
    }
  }
  return { width, height, data };
}

/** PNG's five line filters. */
function predicted(filter: number, left: number, up: number, corner: number): number {
  switch (filter) {
    case 1:
      return left;
    case 2:
      return up;
    case 3:
      return Math.floor((left + up) / 2);
    case 4: {
      const guess = left + up - corner;
      const [a, b, c] = [left, up, corner].map((value) => Math.abs(guess - value)) as [
        number,
        number,
        number,
      ];
      return a <= b && a <= c ? left : b <= c ? up : corner;
    }
    default:
      return 0;
  }
}
