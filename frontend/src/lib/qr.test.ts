import { describe, expect, it } from "vitest";
import { encodeQr, qrSvgPath } from "./qr";

function hasFinder(grid: boolean[][], top: number, left: number): boolean {
  for (let r = 0; r < 7; r += 1) {
    for (let c = 0; c < 7; c += 1) {
      const expected =
        r === 0 ||
        r === 6 ||
        c === 0 ||
        c === 6 ||
        (r >= 2 && r <= 4 && c >= 2 && c <= 4);
      if (grid[top + r][left + c] !== expected) return false;
    }
  }
  return true;
}

/** Read both ISO/IEC 18004 Figure 19 format info copies from a QR matrix. */
function readFormatCopies(grid: boolean[][]): [number, number] {
  const size = grid.length;
  let copy1 = 0;
  for (let i = 0; i <= 5; i += 1) if (grid[i][8]) copy1 |= 1 << i;
  if (grid[7][8]) copy1 |= 1 << 6;
  if (grid[8][8]) copy1 |= 1 << 7;
  if (grid[8][7]) copy1 |= 1 << 8;
  for (let i = 9; i < 15; i += 1) if (grid[8][14 - i]) copy1 |= 1 << i;

  let copy2 = 0;
  for (let i = 0; i < 8; i += 1) if (grid[8][size - 1 - i]) copy2 |= 1 << i;
  for (let i = 8; i < 15; i += 1) if (grid[size - 15 + i][8]) copy2 |= 1 << i;
  return [copy1, copy2];
}

function bchFormatSyndrome(raw: number): number {
  let rem = raw ^ 0x5412;
  for (let i = 14; i >= 10; i -= 1) {
    if ((rem >>> i) & 1) rem ^= 0x537 << (i - 10);
  }
  return rem & 0x3ff;
}

describe("qr", () => {
  it("encodes short and otpauth strings into valid ISO/IEC 18004 QR matrices", () => {
    const samples = [
      "hello",
      "otpauth://totp/LinuxPilot:alice?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=LinuxPilot&algorithm=SHA1&digits=6&period=30",
      "otpauth://totp/LinuxPilot:very-long-admin-account-name?secret=JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP&issuer=LinuxPilot&algorithm=SHA1&digits=6&period=30",
    ];
    for (const text of samples) {
      const grid = encodeQr(text);
      const size = grid.length;
      expect((size - 17) % 4).toBe(0);
      expect(hasFinder(grid, 0, 0)).toBe(true);
      expect(hasFinder(grid, 0, size - 7)).toBe(true);
      expect(hasFinder(grid, size - 7, 0)).toBe(true);
      // Dark module at (size - 8, 8)
      expect(grid[size - 8][8]).toBe(true);
      // Both format copies match identically, have zero BCH syndrome, and declare ECC M (00).
      const [copy1, copy2] = readFormatCopies(grid);
      expect(copy1).toBe(copy2);
      expect(bchFormatSyndrome(copy1)).toBe(0);
      const unmasked = copy1 ^ 0x5412;
      const eccLevel = (unmasked >>> 13) & 0b11;
      const maskPattern = (unmasked >>> 10) & 0b111;
      expect(eccLevel).toBe(0b00); // Level M
      expect(maskPattern).toBeGreaterThanOrEqual(0);
      expect(maskPattern).toBeLessThanOrEqual(7);
    }

    const path = qrSvgPath(encodeQr(samples[1]));
    expect(path.startsWith("M0,0h1v1h-1z")).toBe(true);
  });
});
