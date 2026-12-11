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

describe("qr", () => {
  it("encodes short and otpauth strings into valid QR matrices with finder patterns", () => {
    const small = encodeQr("hello");
    expect(small).toHaveLength(21);
    expect(hasFinder(small, 0, 0)).toBe(true);
    expect(hasFinder(small, 0, small.length - 7)).toBe(true);
    expect(hasFinder(small, small.length - 7, 0)).toBe(true);

    const uri =
      "otpauth://totp/LinuxPilot:alice?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=LinuxPilot&algorithm=SHA1&digits=6&period=30";
    const otpGrid = encodeQr(uri);
    expect((otpGrid.length - 17) % 4).toBe(0);
    expect(otpGrid.length).toBeGreaterThanOrEqual(37);
    expect(hasFinder(otpGrid, 0, 0)).toBe(true);
    expect(hasFinder(otpGrid, 0, otpGrid.length - 7)).toBe(true);
    expect(hasFinder(otpGrid, otpGrid.length - 7, 0)).toBe(true);

    const path = qrSvgPath(otpGrid);
    expect(path.startsWith("M0,0h1v1h-1z")).toBe(true);
  });
});
