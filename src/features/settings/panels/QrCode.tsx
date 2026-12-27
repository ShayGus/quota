/**
 * An address as a QR code.
 *
 * Drawn here instead of placed as markup from the encoder, so no text ever
 * becomes HTML. It is black on white in both themes and keeps the four empty
 * modules around it, because a phone's camera looks for both.
 */
import encodeQR from "qr";
import { useMemo, type JSX } from "react";

const MARGIN = 4;

export function QrCode({ address }: { readonly address: string }): JSX.Element {
  const { size, dark } = useMemo(() => {
    const rows = encodeQR(address, "raw", { ecc: "medium", border: MARGIN });
    return {
      size: rows.length,
      dark: rows
        .flatMap((row, y) =>
          row.map((on, x) => (on ? `M${String(x)} ${String(y)}h1v1h-1z` : "")),
        )
        .join(""),
    };
  }, [address]);
  return (
    <svg
      className="phone-qr"
      viewBox={`0 0 ${String(size)} ${String(size)}`}
      shapeRendering="crispEdges"
      role="img"
      aria-label={`QR code for ${address}`}
    >
      <path fill="#fff" d={`M0 0h${String(size)}v${String(size)}H0z`} />
      <path fill="#000" d={dark} />
    </svg>
  );
}
