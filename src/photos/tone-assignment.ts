// Assigns customer photos to template slots by colour tone first (globally optimal, Hungarian
// algorithm). Theme grouping, quality and orientation only break ties between equally fitting photos.
import { describeTone, isToneMismatch, toneDistance, type Tone } from './photo-tone.ts';
import type { ClassifiedPhoto, ImageSlot } from './slot-assignment.ts';

export type TonedSlot = ImageSlot & { tone: Tone | null };
export type TonedPhoto = ClassifiedPhoto & { tone: Tone };
export type ToneAssignmentResult = {
  assignments: Record<string, string>;
  unused: string[];
  emptySlots: string[];
  /** slot -> reason, for slots whose photo still differs in tone from the sample. */
  toneMismatch: Record<string, string>;
};

/** Distances within this margin count as "equally fitting", so theme/quality decide. */
const TIE_MARGIN = 0.04;

/** Cost of putting a photo in a slot: tone first, tiny tie-breakers after. */
export function placementCost(slot: TonedSlot, photo: TonedPhoto): number {
  const tone = slot.tone ? toneDistance(slot.tone, photo.tone) : 0;
  const orientation = slot.orientation && photo.orientation !== 'square' && slot.orientation !== photo.orientation ? 0.03 : 0;
  const quality = (10 - photo.quality) * 0.002;
  return tone + orientation + quality;
}

/**
 * Minimum-cost assignment of rows (slots) to columns (photos), rows <= columns.
 * Classic O(n^2 m) Hungarian algorithm with potentials; returns the column for each row.
 */
export function hungarian(cost: number[][]): number[] {
  const n = cost.length;
  const m = cost[0]?.length ?? 0;
  if (!n || !m) return [];
  const INF = Number.POSITIVE_INFINITY;
  const u = new Array(n + 1).fill(0);
  const v = new Array(m + 1).fill(0);
  const p = new Array(m + 1).fill(0); // p[j] = row matched to column j (1-based), 0 = none
  const way = new Array(m + 1).fill(0);
  for (let i = 1; i <= n; i++) {
    p[0] = i;
    let j0 = 0;
    const minv = new Array(m + 1).fill(INF);
    const used = new Array(m + 1).fill(false);
    do {
      used[j0] = true;
      const i0 = p[j0];
      let delta = INF;
      let j1 = 0;
      for (let j = 1; j <= m; j++) {
        if (used[j]) continue;
        const cur = cost[i0 - 1][j - 1] - u[i0] - v[j];
        if (cur < minv[j]) {
          minv[j] = cur;
          way[j] = j0;
        }
        if (minv[j] < delta) {
          delta = minv[j];
          j1 = j;
        }
      }
      for (let j = 0; j <= m; j++) {
        if (used[j]) {
          u[p[j]] += delta;
          v[j] -= delta;
        } else minv[j] -= delta;
      }
      j0 = j1;
    } while (p[j0] !== 0);
    do {
      const j1 = way[j0];
      p[j0] = p[j1];
      j0 = j1;
    } while (j0);
  }
  const rowToCol = new Array(n).fill(-1);
  for (let j = 1; j <= m; j++) if (p[j]) rowToCol[p[j] - 1] = j - 1;
  return rowToCol;
}

export function assignPhotosByTone(slots: TonedSlot[], photos: TonedPhoto[]): ToneAssignmentResult {
  const assignments: Record<string, string> = {};
  if (slots.length && photos.length) {
    // Hungarian needs rows <= columns: with fewer photos than slots, the best-fitting slots get them.
    const rowsAreSlots = slots.length <= photos.length;
    const rows = rowsAreSlots ? slots : photos;
    const cols = rowsAreSlots ? photos : slots;
    const cost = rows.map((r) => cols.map((c) => (rowsAreSlots ? placementCost(r as TonedSlot, c as TonedPhoto) : placementCost(c as TonedSlot, r as TonedPhoto))));
    hungarian(cost).forEach((col, row) => {
      if (col < 0) return;
      const slot = (rowsAreSlots ? rows[row] : cols[col]) as TonedSlot;
      const photo = (rowsAreSlots ? cols[col] : rows[row]) as TonedPhoto;
      assignments[slot.name] = photo.id;
    });
    groupThemesWithinTies(slots, photos, assignments);
  }

  const used = new Set(Object.values(assignments));
  const byId = new Map(photos.map((p) => [p.id, p]));
  const toneMismatch: Record<string, string> = {};
  for (const slot of slots) {
    const photo = byId.get(assignments[slot.name] ?? '');
    if (photo && slot.tone && isToneMismatch(slot.tone, photo.tone)) {
      toneMismatch[slot.name] = `Mẫu: ${describeTone(slot.tone)} · ảnh này: ${describeTone(photo.tone)}`;
    }
  }
  return {
    assignments,
    unused: photos.filter((p) => !used.has(p.id)).sort((a, b) => a.order - b.order).map((p) => p.id),
    emptySlots: slots.filter((s) => !assignments[s.name]).map((s) => s.name),
    toneMismatch,
  };
}

/**
 * Tie-break pass: inside each section, a photo whose theme differs from the section's main theme is
 * swapped for an unused photo of that main theme when the swap keeps the slot's fit within TIE_MARGIN.
 */
function groupThemesWithinTies(slots: TonedSlot[], photos: TonedPhoto[], assignments: Record<string, string>) {
  const byId = new Map(photos.map((p) => [p.id, p]));
  const sections = new Map<number, TonedSlot[]>();
  for (const slot of slots) sections.set(slot.slide, [...(sections.get(slot.slide) ?? []), slot]);
  for (const sectionSlots of sections.values()) {
    const counts = new Map<string, number>();
    for (const s of sectionSlots) {
      const theme = byId.get(assignments[s.name] ?? '')?.theme;
      if (theme) counts.set(theme, (counts.get(theme) ?? 0) + 1);
    }
    const mainTheme = [...counts.entries()].sort((a, b) => b[1] - a[1])[0]?.[0];
    if (!mainTheme) continue;
    for (const slot of sectionSlots) {
      const current = byId.get(assignments[slot.name] ?? '');
      if (!current || current.theme === mainTheme) continue;
      const usedIds = new Set(Object.values(assignments));
      const currentCost = placementCost(slot, current);
      const replacement = photos
        .filter((p) => !usedIds.has(p.id) && p.theme === mainTheme)
        .map((p) => ({ p, cost: placementCost(slot, p) }))
        .filter((c) => c.cost <= currentCost + TIE_MARGIN)
        .sort((a, b) => a.cost - b.cost)[0];
      if (replacement) assignments[slot.name] = replacement.p.id;
    }
  }
}
