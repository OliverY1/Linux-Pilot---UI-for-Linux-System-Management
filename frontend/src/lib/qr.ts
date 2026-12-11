// Minimal, deterministic ISO/IEC 18004 QR Code generator (Byte mode, ECC Level M,
// Versions 1..=10, up to 213 UTF-8 bytes) with zero third-party dependencies.

const VERSION_DATA_CODEWORDS_M = [
  0, 16, 28, 44, 64, 86, 108, 124, 154, 182, 216,
];

// [numBlocks, ecPerBlock] for ECC Level M, versions 1..=10
const ECC_BLOCKS_M: [number, number][] = [
  [0, 0],
  [1, 10], // v1: 1 block of 16 data + 10 ec
  [1, 16], // v2: 1 block of 28 data + 16 ec
  [1, 26], // v3: 1 block of 44 data + 26 ec
  [2, 18], // v4: 2 blocks of 32 data + 18 ec
  [2, 24], // v5: 2 blocks of 43 data + 24 ec
  [4, 16], // v6: 4 blocks of 27 data + 16 ec
  [4, 18], // v7: 4 blocks of 31 data + 18 ec
  [4, 22], // v8: 2x38 + 2x39 data + 22 ec
  [5, 22], // v9: 3x36 + 2x37 data + 22 ec
  [5, 26], // v10: 4x43 + 1x44 data + 26 ec
];

const ALIGNMENT_POSITIONS: number[][] = [
  [],
  [],
  [6, 18],
  [6, 22],
  [6, 26],
  [6, 30],
  [6, 34],
  [6, 22, 38],
  [6, 24, 42],
  [6, 26, 46],
  [6, 28, 50],
];

const GF_EXP = new Uint8Array(512);
const GF_LOG = new Uint8Array(256);
(() => {
  let x = 1;
  for (let i = 0; i < 255; i += 1) {
    GF_EXP[i] = x;
    GF_LOG[x] = i;
    x <<= 1;
    if (x & 0x100) x ^= 0x11d;
  }
  for (let i = 255; i < 512; i += 1) {
    GF_EXP[i] = GF_EXP[i - 255];
  }
})();

function gfMul(a: number, b: number): number {
  if (a === 0 || b === 0) return 0;
  return GF_EXP[GF_LOG[a] + GF_LOG[b]];
}

function rsGenerator(degree: number): Uint8Array {
  let poly = new Uint8Array([1]);
  for (let i = 0; i < degree; i += 1) {
    const next = new Uint8Array(poly.length + 1);
    const root = GF_EXP[i];
    for (let j = 0; j < poly.length; j += 1) {
      next[j] ^= poly[j];
      next[j + 1] ^= gfMul(poly[j], root);
    }
    poly = next;
  }
  return poly;
}

function rsRemainder(data: Uint8Array, ecCount: number): Uint8Array {
  const gen = rsGenerator(ecCount);
  const res = new Uint8Array(ecCount);
  for (const byte of data) {
    const factor = byte ^ res[0];
    res.copyWithin(0, 1);
    res[ecCount - 1] = 0;
    for (let j = 0; j < ecCount; j += 1) {
      res[j] ^= gfMul(gen[j + 1], factor);
    }
  }
  return res;
}

function chooseVersion(byteLen: number): number {
  for (let v = 1; v <= 10; v += 1) {
    const headerBits = 4 + (v <= 9 ? 8 : 16);
    const capacityBits = VERSION_DATA_CODEWORDS_M[v] * 8;
    if (headerBits + byteLen * 8 <= capacityBits) return v;
  }
  throw new Error("Input exceeds QR Version 10 capacity");
}

function buildCodewords(bytes: Uint8Array, version: number): Uint8Array {
  const dataCapacity = VERSION_DATA_CODEWORDS_M[version];
  const bits: number[] = [];
  const pushBits = (val: number, len: number) => {
    for (let i = len - 1; i >= 0; i -= 1) {
      bits.push((val >>> i) & 1);
    }
  };
  // Mode 0100 (Byte)
  pushBits(0b0100, 4);
  pushBits(bytes.length, version <= 9 ? 8 : 16);
  for (const b of bytes) pushBits(b, 8);
  const maxBits = dataCapacity * 8;
  pushBits(0, Math.min(4, maxBits - bits.length));
  while (bits.length % 8 !== 0) bits.push(0);

  const data = new Uint8Array(dataCapacity);
  let idx = 0;
  for (let i = 0; i < bits.length; i += 8) {
    let v = 0;
    for (let b = 0; b < 8; b += 1) v = (v << 1) | bits[i + b];
    data[idx++] = v;
  }
  const pad = [0xec, 0x11];
  let p = 0;
  while (idx < dataCapacity) {
    data[idx++] = pad[p % 2];
    p += 1;
  }

  const [numBlocks, ecPerBlock] = ECC_BLOCKS_M[version];
  const shortLen = Math.floor(dataCapacity / numBlocks);
  const longBlocks = dataCapacity % numBlocks;
  const shortBlocks = numBlocks - longBlocks;

  const dataBlocks: Uint8Array[] = [];
  const ecBlocks: Uint8Array[] = [];
  let offset = 0;
  for (let b = 0; b < numBlocks; b += 1) {
    const len = shortLen + (b >= shortBlocks ? 1 : 0);
    const block = data.slice(offset, offset + len);
    offset += len;
    dataBlocks.push(block);
    ecBlocks.push(rsRemainder(block, ecPerBlock));
  }

  const totalLen = dataCapacity + numBlocks * ecPerBlock;
  const result = new Uint8Array(totalLen);
  let out = 0;
  const maxDataLen = shortLen + (longBlocks > 0 ? 1 : 0);
  for (let i = 0; i < maxDataLen; i += 1) {
    for (let b = 0; b < numBlocks; b += 1) {
      if (i < dataBlocks[b].length) result[out++] = dataBlocks[b][i];
    }
  }
  for (let i = 0; i < ecPerBlock; i += 1) {
    for (let b = 0; b < numBlocks; b += 1) {
      result[out++] = ecBlocks[b][i];
    }
  }
  return result;
}

function bchFormatInfo(mask: number): number {
  // ECC Level M = 00
  const data = (0b00 << 3) | mask;
  let rem = data << 10;
  for (let i = 14; i >= 10; i -= 1) {
    if ((rem >>> i) & 1) rem ^= 0x537 << (i - 10);
  }
  return ((data << 10) | rem) ^ 0x5412;
}

function bchVersionInfo(version: number): number {
  let rem = version << 12;
  for (let i = 17; i >= 12; i -= 1) {
    if ((rem >>> i) & 1) rem ^= 0x1f25 << (i - 12);
  }
  return (version << 12) | rem;
}

function createTemplate(version: number): {
  modules: boolean[][];
  isFunc: boolean[][];
  size: number;
} {
  const size = 17 + 4 * version;
  const modules = Array.from({ length: size }, () => Array(size).fill(false));
  const isFunc = Array.from({ length: size }, () => Array(size).fill(false));

  const setFunc = (r: number, c: number, dark: boolean) => {
    if (r >= 0 && r < size && c >= 0 && c < size) {
      modules[r][c] = dark;
      isFunc[r][c] = true;
    }
  };

  const drawFinder = (top: number, left: number) => {
    for (let dr = -1; dr <= 7; dr += 1) {
      for (let dc = -1; dc <= 7; dc += 1) {
        const dark =
          dr >= 0 &&
          dr <= 6 &&
          dc >= 0 &&
          dc <= 6 &&
          (dr === 0 ||
            dr === 6 ||
            dc === 0 ||
            dc === 6 ||
            (dr >= 2 && dr <= 4 && dc >= 2 && dc <= 4));
        setFunc(top + dr, left + dc, dark);
      }
    }
  };

  drawFinder(0, 0);
  drawFinder(0, size - 7);
  drawFinder(size - 7, 0);

  // Timing patterns
  for (let i = 8; i < size - 8; i += 1) {
    setFunc(6, i, i % 2 === 0);
    setFunc(i, 6, i % 2 === 0);
  }

  // Alignment patterns
  const pos = ALIGNMENT_POSITIONS[version];
  for (let i = 0; i < pos.length; i += 1) {
    for (let j = 0; j < pos.length; j += 1) {
      if (
        (i === 0 && j === 0) ||
        (i === 0 && j === pos.length - 1) ||
        (i === pos.length - 1 && j === 0)
      ) {
        continue;
      }
      const cr = pos[i];
      const cc = pos[j];
      for (let dr = -2; dr <= 2; dr += 1) {
        for (let dc = -2; dc <= 2; dc += 1) {
          const dark = Math.max(Math.abs(dr), Math.abs(dc)) !== 1;
          setFunc(cr + dr, cc + dc, dark);
        }
      }
    }
  }

  // Reserve format info
  for (let i = 0; i <= 8; i += 1) {
    if (i !== 6) {
      setFunc(8, i, false);
      setFunc(i, 8, false);
    }
    if (i < 8) {
      setFunc(8, size - 1 - i, false);
      setFunc(size - 1 - i, 8, false);
    }
  }
  setFunc(size - 8, 8, true);

  // Version info for v >= 7
  if (version >= 7) {
    const vInfo = bchVersionInfo(version);
    for (let i = 0; i < 18; i += 1) {
      const bit = ((vInfo >>> i) & 1) === 1;
      const a = Math.floor(i / 3);
      const b = size - 11 + (i % 3);
      setFunc(a, b, bit);
      setFunc(b, a, bit);
    }
  }

  return { modules, isFunc, size };
}

function drawFormat(modules: boolean[][], size: number, mask: number) {
  const fmt = bchFormatInfo(mask);
  // ISO/IEC 18004 Figure 19: bit 0 is LSB, bit 14 is MSB.
  // First copy around top-left finder: (0..5,8), (7,8), (8,8), (8,7), (8,5..0).
  for (let i = 0; i <= 5; i += 1) {
    modules[i][8] = ((fmt >>> i) & 1) === 1;
  }
  modules[7][8] = ((fmt >>> 6) & 1) === 1;
  modules[8][8] = ((fmt >>> 7) & 1) === 1;
  modules[8][7] = ((fmt >>> 8) & 1) === 1;
  for (let i = 9; i < 15; i += 1) {
    modules[8][14 - i] = ((fmt >>> i) & 1) === 1;
  }
  // Second copy: top-right horizontal (bits 0..7) and bottom-left vertical (bits 8..14).
  for (let i = 0; i < 8; i += 1) {
    modules[8][size - 1 - i] = ((fmt >>> i) & 1) === 1;
  }
  for (let i = 8; i < 15; i += 1) {
    modules[size - 15 + i][8] = ((fmt >>> i) & 1) === 1;
  }
}

function maskBit(mask: number, r: number, c: number): boolean {
  switch (mask) {
    case 0:
      return (r + c) % 2 === 0;
    case 1:
      return r % 2 === 0;
    case 2:
      return c % 3 === 0;
    case 3:
      return (r + c) % 3 === 0;
    case 4:
      return (Math.floor(r / 2) + Math.floor(c / 3)) % 2 === 0;
    case 5:
      return ((r * c) % 2) + ((r * c) % 3) === 0;
    case 6:
      return (((r * c) % 2) + ((r * c) % 3)) % 2 === 0;
    default:
      return (((r + c) % 2) + ((r * c) % 3)) % 2 === 0;
  }
}

function penaltyScore(modules: boolean[][], size: number): number {
  let score = 0;
  for (let r = 0; r < size; r += 1) {
    let runColor = modules[r][0];
    let runLen = 1;
    for (let c = 1; c < size; c += 1) {
      if (modules[r][c] === runColor) {
        runLen += 1;
      } else {
        if (runLen >= 5) score += 3 + (runLen - 5);
        runColor = modules[r][c];
        runLen = 1;
      }
    }
    if (runLen >= 5) score += 3 + (runLen - 5);
  }
  for (let c = 0; c < size; c += 1) {
    let runColor = modules[0][c];
    let runLen = 1;
    for (let r = 1; r < size; r += 1) {
      if (modules[r][c] === runColor) {
        runLen += 1;
      } else {
        if (runLen >= 5) score += 3 + (runLen - 5);
        runColor = modules[r][c];
        runLen = 1;
      }
    }
    if (runLen >= 5) score += 3 + (runLen - 5);
  }
  for (let r = 0; r < size - 1; r += 1) {
    for (let c = 0; c < size - 1; c += 1) {
      const m = modules[r][c];
      if (
        m === modules[r][c + 1] &&
        m === modules[r + 1][c] &&
        m === modules[r + 1][c + 1]
      ) {
        score += 3;
      }
    }
  }
  return score;
}

export function encodeQr(text: string): boolean[][] {
  const bytes = new TextEncoder().encode(text);
  const version = chooseVersion(bytes.length);
  const codewords = buildCodewords(bytes, version);
  const { modules: base, isFunc, size } = createTemplate(version);

  let bitIdx = 0;
  let upward = true;
  for (let right = size - 1; right >= 1; right -= 2) {
    if (right === 6) right = 5;
    for (let step = 0; step < size; step += 1) {
      const r = upward ? size - 1 - step : step;
      for (let dx = 0; dx < 2; dx += 1) {
        const c = right - dx;
        if (!isFunc[r][c]) {
          const byteIdx = bitIdx >>> 3;
          const dark =
            byteIdx < codewords.length
              ? ((codewords[byteIdx] >>> (7 - (bitIdx & 7))) & 1) === 1
              : false;
          base[r][c] = dark;
          bitIdx += 1;
        }
      }
    }
    upward = !upward;
  }

  let bestMask = 0;
  let bestScore = Infinity;
  let bestGrid = base;
  for (let mask = 0; mask < 8; mask += 1) {
    const grid = base.map((row, r) =>
      row.map((val, c) => (isFunc[r][c] ? val : val !== maskBit(mask, r, c))),
    );
    drawFormat(grid, size, mask);
    const s = penaltyScore(grid, size);
    if (s < bestScore) {
      bestScore = s;
      bestMask = mask;
      bestGrid = grid;
    }
  }
  void bestMask;
  return bestGrid;
}

export function qrSvgPath(matrix: boolean[][]): string {
  const parts: string[] = [];
  for (let r = 0; r < matrix.length; r += 1) {
    for (let c = 0; c < matrix[r].length; c += 1) {
      if (matrix[r][c]) {
        parts.push(`M${c},${r}h1v1h-1z`);
      }
    }
  }
  return parts.join("");
}
