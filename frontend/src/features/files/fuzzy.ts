/**
 * Small fuzzy matcher for filtering a folder, in the spirit of Strata's
 * frizbee-based filter: every query character must appear in order. The query
 * at the start of a word part scores highest; otherwise matches at the start
 * of the name, after a separator or in a run score higher, so "lp" ranks
 * "linux-pilot" above "helpers". Case is ignored.
 */
export interface FuzzyMatch {
  score: number;
  /** Indices in the text of the matched characters, for highlighting. */
  positions: number[];
}

const SEPARATORS = new Set([" ", "-", "_", ".", "/"]);

export function fuzzyMatch(query: string, text: string): FuzzyMatch | null {
  const q = query.trim().toLowerCase();
  if (!q) return { score: 0, positions: [] };
  const t = text.toLowerCase();
  // The query as a whole word part ("readme" in "notes-readme.txt") is the
  // best explanation; elsewhere, consecutive matches are scored below.
  for (let at = t.indexOf(q); at >= 0; at = t.indexOf(q, at + 1)) {
    if (at === 0 || SEPARATORS.has(t[at - 1]) || isCaseBoundary(text, at))
      return {
        score: 1000 - at + (at === 0 ? 500 : 0) - (t.length - q.length),
        positions: Array.from({ length: q.length }, (_, i) => at + i),
      };
  }
  const positions: number[] = [];
  let score = 0,
    from = 0,
    previous = -2;
  for (const ch of q) {
    let found = -1;
    // Prefer the next occurrence at a word start, else the next occurrence.
    for (let i = from; i < t.length; i++) {
      if (t[i] !== ch) continue;
      if (found < 0) found = i;
      if (i === 0 || SEPARATORS.has(t[i - 1]) || isCaseBoundary(text, i)) {
        found = i;
        break;
      }
    }
    if (found < 0) return null;
    if (found === previous + 1) score += 15;
    if (found === 0) score += 20;
    else if (SEPARATORS.has(t[found - 1]) || isCaseBoundary(text, found))
      score += 10;
    score -= Math.min(found - from, 10);
    positions.push(found);
    previous = found;
    from = found + 1;
  }
  return { score: score - (t.length - q.length) / 10, positions };
}

function isCaseBoundary(text: string, i: number) {
  const before = text[i - 1],
    here = text[i];
  return (
    i > 0 &&
    before === before.toLowerCase() &&
    here !== here.toLowerCase() &&
    here === here.toUpperCase()
  );
}

/** Filters and orders items by how well their names match. */
export function fuzzyFilter<T>(
  items: T[],
  query: string,
  name: (item: T) => string,
): { item: T; match: FuzzyMatch }[] {
  if (!query.trim())
    return items.map((item) => ({ item, match: { score: 0, positions: [] } }));
  return items
    .map((item) => ({ item, match: fuzzyMatch(query, name(item)) }))
    .filter((r): r is { item: T; match: FuzzyMatch } => r.match !== null)
    .sort((a, b) => b.match.score - a.match.score);
}
