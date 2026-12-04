// Assigns classified photos to Canva image slots named "sNN_photo_M[_doc|_v|_ngang|_h]".
// Rules (from the user): keep photos of one theme together, finish a theme before starting another,
// spill leftovers of a theme onto the next slide. When there are more photos than slots, slots are
// shared between themes in proportion to their photo counts and each theme keeps its best photos.

export type Orientation = 'portrait' | 'landscape' | 'square';

export type ImageSlot = {
  name: string;
  slide: number;
  index: number;
  orientation?: 'portrait' | 'landscape';
  conforming: boolean;
};

export type ClassifiedPhoto = {
  id: string;
  theme: string;
  quality: number;
  orientation: Orientation;
  /** Upload order, used to keep results stable on ties. */
  order: number;
};

export type SlotAssignmentResult = {
  assignments: Record<string, string>;
  unused: string[];
  emptySlots: string[];
};

const SLOT_PATTERN = /^s(\d+)_photo_(\d+)(?:_(doc|v|ngang|h))?$/i;
const NON_CONFORMING_SLIDE_BASE = 100_000;

export function parseImageSlots(fieldNames: string[]): { slots: ImageSlot[]; warnings: string[] } {
  const warnings: string[] = [];
  const slots = fieldNames.map((name, i): ImageSlot => {
    const match = SLOT_PATTERN.exec(name);
    if (!match) {
      warnings.push(`Ô ảnh "${name}" không theo quy ước sNN_photo_M, sẽ được xếp sau cùng.`);
      return { name, slide: NON_CONFORMING_SLIDE_BASE + i, index: 1, conforming: false };
    }
    const hint = match[3]?.toLowerCase();
    const orientation = hint === 'doc' || hint === 'v' ? 'portrait' : hint === 'ngang' || hint === 'h' ? 'landscape' : undefined;
    return { name, slide: Number(match[1]), index: Number(match[2]), orientation, conforming: true };
  });
  slots.sort((a, b) => a.slide - b.slide || a.index - b.index);
  return { slots, warnings };
}

const byQuality = (a: ClassifiedPhoto, b: ClassifiedPhoto) => b.quality - a.quality || a.order - b.order;

/**
 * Picks `capacity` photos: each theme gets slots proportional to its size (largest-remainder method,
 * ties to the larger then earlier theme) and keeps its highest-quality photos.
 */
export function selectPhotos(photos: ClassifiedPhoto[], capacity: number): ClassifiedPhoto[] {
  if (photos.length <= capacity) return [...photos];
  const groups = new Map<string, ClassifiedPhoto[]>();
  for (const photo of [...photos].sort((a, b) => a.order - b.order)) groups.set(photo.theme, [...(groups.get(photo.theme) ?? []), photo]);
  const themes = [...groups.entries()].map(([theme, list], firstSeen) => {
    const exact = (capacity * list.length) / photos.length;
    return { list: list.sort(byQuality), quota: Math.floor(exact), remainder: exact - Math.floor(exact), firstSeen };
  });
  let left = capacity - themes.reduce((sum, t) => sum + t.quota, 0);
  const byRemainder = [...themes].sort((a, b) => b.remainder - a.remainder || b.list.length - a.list.length || a.firstSeen - b.firstSeen);
  for (const theme of byRemainder) {
    if (left === 0) break;
    if (theme.quota < theme.list.length) {
      theme.quota++;
      left--;
    }
  }
  return themes.flatMap((t) => t.list.slice(0, t.quota));
}

export function assignPhotos(slots: ImageSlot[], photos: ClassifiedPhoto[]): SlotAssignmentResult {
  const selected = selectPhotos(photos, slots.length);
  const selectedIds = new Set(selected.map((p) => p.id));
  const unused = photos.filter((p) => !selectedIds.has(p.id)).sort((a, b) => a.order - b.order).map((p) => p.id);

  // Theme groups, best photo first; theme order = order of first appearance (for stable ties).
  const themes = new Map<string, ClassifiedPhoto[]>();
  for (const photo of [...selected].sort((a, b) => a.order - b.order)) {
    const list = themes.get(photo.theme) ?? [];
    list.push(photo);
    themes.set(photo.theme, list);
  }
  for (const list of themes.values()) list.sort(byQuality);

  const pickTheme = (free: number): string | null => {
    const candidates = [...themes.entries()].filter(([, list]) => list.length > 0);
    if (candidates.length === 0) return null;
    const exact = candidates.find(([, list]) => list.length === free);
    if (exact) return exact[0];
    const larger = candidates.filter(([, list]) => list.length > free).sort((a, b) => a[1].length - b[1].length);
    if (larger.length > 0) return larger[0][0];
    return candidates.sort((a, b) => b[1].length - a[1].length)[0][0];
  };

  const slides = new Map<number, ImageSlot[]>();
  for (const slot of slots) slides.set(slot.slide, [...(slides.get(slot.slide) ?? []), slot]);

  const assignments: Record<string, string> = {};
  const emptySlots: string[] = [];
  let currentTheme: string | null = null;

  for (const slideSlots of slides.values()) {
    const picks: ClassifiedPhoto[] = [];
    while (picks.length < slideSlots.length) {
      if (!currentTheme || (themes.get(currentTheme)?.length ?? 0) === 0) {
        currentTheme = pickTheme(slideSlots.length - picks.length);
        if (!currentTheme) break;
      }
      picks.push(themes.get(currentTheme)!.shift()!);
    }
    placeOnSlide(slideSlots, picks, assignments, emptySlots);
  }

  return { assignments, unused, emptySlots };
}

/** Puts the slide's photos into its slots, honouring orientation hints first. */
function placeOnSlide(slideSlots: ImageSlot[], picks: ClassifiedPhoto[], assignments: Record<string, string>, emptySlots: string[]) {
  const remaining = [...picks];
  const open: ImageSlot[] = [];
  for (const slot of slideSlots) {
    if (!slot.orientation) {
      open.push(slot);
      continue;
    }
    const matchIndex = remaining.findIndex((p) => p.orientation === slot.orientation);
    if (matchIndex >= 0) assignments[slot.name] = remaining.splice(matchIndex, 1)[0].id;
    else open.push(slot);
  }
  open.sort((a, b) => a.index - b.index);
  for (const slot of open) {
    const photo = remaining.shift();
    if (photo) assignments[slot.name] = photo.id;
    else emptySlots.push(slot.name);
  }
}
