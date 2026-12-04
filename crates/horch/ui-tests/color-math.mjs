const RAD = Math.PI / 180;
const DEG = 180 / Math.PI;
const WHITE = [0.95047, 1, 1.08883];
const POW25_7 = 25 ** 7;

const channels = hex => [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255);
const linear = c => c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;

export function luminance(hex) {
  const [r, g, b] = channels(hex).map(linear);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function contrast(a, b) {
  const [la, lb] = [luminance(a), luminance(b)];
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

const labPart = t => t > 216 / 24389 ? Math.cbrt(t) : (24389 / 27 * t + 16) / 116;

const xyzOf = ([r, g, b]) => [
  0.4124564 * r + 0.3575761 * g + 0.1804375 * b,
  0.2126729 * r + 0.7151522 * g + 0.072175 * b,
  0.0193339 * r + 0.119192 * g + 0.9503041 * b
];

const whitePart = (v, i) => labPart(v / WHITE[i]);

export function lab(hex) {
  const [fx, fy, fz] = xyzOf(channels(hex).map(linear)).map(whitePart);
  return [116 * fy - 16, 500 * (fx - fy), 200 * (fy - fz)];
}

const hueOf = (b, a) => a === 0 && b === 0 ? 0 : (Math.atan2(b, a) * DEG + 360) % 360;
const wrappedDelta = (h1, h2) => (h2 - h1 + 540) % 360 - 180;
const hueDelta = (h1, h2, chromaProduct) => chromaProduct === 0 ? 0 : wrappedDelta(h1, h2);
const wrappedMean = (h1, h2) => Math.abs(h1 - h2) > 180 ? ((h1 + h2) / 2 + 180) % 360 : (h1 + h2) / 2;
const hueMean = (h1, h2, chromaProduct) => chromaProduct === 0 ? h1 + h2 : wrappedMean(h1, h2);
const chromaWeight = c => Math.sqrt(c ** 7 / (c ** 7 + POW25_7));

const chromaOf = ([, a, b]) => Math.hypot(a, b);
const primeLab = g => ([l, a, b]) => ({ l, c: Math.hypot(a * (1 + g), b), h: hueOf(b, a * (1 + g)) });

function primed(labs) {
  const cMean = (chromaOf(labs[0]) + chromaOf(labs[1])) / 2;
  return labs.map(primeLab(0.5 * (1 - chromaWeight(cMean))));
}

const hueTerm = h => 1 - 0.17 * Math.cos((h - 30) * RAD) + 0.24 * Math.cos(2 * h * RAD)
  + 0.32 * Math.cos((3 * h + 6) * RAD) - 0.2 * Math.cos((4 * h - 63) * RAD);
const lightWeight = l => 1 + 0.015 * (l - 50) ** 2 / Math.sqrt(20 + (l - 50) ** 2);
const rotation = (c, h) => -2 * chromaWeight(c) * Math.sin(60 * Math.exp(-(((h - 275) / 25) ** 2)) * RAD);

const hueDifference = (p1, p2, product) => 2 * Math.sqrt(product) * Math.sin(hueDelta(p1.h, p2.h, product) / 2 * RAD);
const deltas = (p1, p2, product) => ({ dL: p2.l - p1.l, dC: p2.c - p1.c, dH: hueDifference(p1, p2, product) });
const means = (p1, p2, product) => ({ l: (p1.l + p2.l) / 2, c: (p1.c + p2.c) / 2, h: hueMean(p1.h, p2.h, product) });
const differences = ([p1, p2]) => ({ ...deltas(p1, p2, p1.c * p2.c), ...means(p1, p2, p1.c * p2.c) });

const scaled = d => [d.dL / lightWeight(d.l), d.dC / (1 + 0.045 * d.c), d.dH / (1 + 0.015 * d.c * hueTerm(d.h))];
const combined = ([kL, kC, kH], turn) => Math.sqrt(kL ** 2 + kC ** 2 + kH ** 2 + turn * kC * kH);
const weighted = d => combined(scaled(d), rotation(d.c, d.h));

export const deltaE2000 = (hexA, hexB) => weighted(differences(primed([lab(hexA), lab(hexB)])));
