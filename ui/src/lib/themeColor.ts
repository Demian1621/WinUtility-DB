/**
 * Returns a readable foreground color ("#0F131B" or "#FFFFFF") for solid accent fills.
 */
export function getContrastInk(hex: string): "#0F131B" | "#FFFFFF" {
  const clean = hex.trim().replace(/^#/, "");
  const full =
    clean.length === 3
      ? clean
          .split("")
          .map((c) => c + c)
          .join("")
      : clean;
  if (!/^[0-9a-fA-F]{6}$/.test(full)) {
    return "#0F131B";
  }
  const r = parseInt(full.slice(0, 2), 16) / 255;
  const g = parseInt(full.slice(2, 4), 16) / 255;
  const b = parseInt(full.slice(4, 6), 16) / 255;
  const toLinear = (c: number) =>
    c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  const luminance =
    0.2126 * toLinear(r) + 0.7152 * toLinear(g) + 0.0722 * toLinear(b);
  return luminance > 0.34 ? "#0F131B" : "#FFFFFF";
}

/**
 * Mixes a vendor or profile accent hex with the current theme's primary ink
 * so colored text and outline labels remain legible in both Dark and Cream Light themes.
 */
export function mixAccentInk(hex: string): string {
  return `color-mix(in srgb, ${hex} 72%, var(--text-primary))`;
}
