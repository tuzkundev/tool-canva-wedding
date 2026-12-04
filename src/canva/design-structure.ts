// Turns the `design_content` returned by the Canva MCP `read-design` tool into flat lists of text and
// image elements, and builds photo slots for the no-label editing mode.
//
// Shape (observed): design_content.pages[] are top-level pages; a "concatenated_fixed" page (scrolling
// online invitation) holds sections in `pages[]`, a "fixed" page holds `elements[]` directly. Groups
// keep their members in `children[]` (in section coordinates, like the group itself); photo grids keep their
// images in `cells[]`; Canva Frames are `shape` elements whose path fill holds the photo.

export type TemplateText = {
  elementId: string;
  locatorId: string;
  page: number;
  section: number;
  top: number;
  text: string;
  /** Box height; Canva recomputes it after a text change (fixed width), so growth means extra lines. */
  height?: number;
};
export type TemplateImage = {
  elementId: string;
  locatorId: string;
  page: number;
  section: number;
  /** Position on the top-level page (sections stacked), for cropping a rendered page export. */
  top: number;
  left: number;
  width: number;
  height: number;
  mediaId: string;
  replaceable: boolean;
  /** "frame" (Canva Frame) and "grid" cells are placeholders made for photos; "rect" is a plain image. */
  holder: 'rect' | 'frame' | 'grid';
};
export type TemplatePage = { index: number; type: string; editable: boolean; /** Page width in design pixels (0 if unknown). */ width: number };
/** Elements the MCP tools cannot edit: embeds (YouTube music, countdown widgets) and unsupported types. */
export type TemplateOther = { page: number; type: string; url?: string };
export type DesignStructure = { pages: TemplatePage[]; texts: TemplateText[]; images: TemplateImage[]; others: TemplateOther[] };

/** Trailing element ID of a locator ("PBx-PBy-LBz" -> "LBz"); stable across copy-design. */
export const elementIdOf = (element: any): string => String(element.locator_id ?? element.id ?? '').split('-').pop() ?? '';

/**
 * Box of a grid cell inside its grid, from CSS-like `templateAreas` (e.g. ["a b", "c d"]). Tracks are
 * not returned, so rows and columns are assumed equal; a cell spanning several tracks covers them all.
 */
export function gridCellBox(grid: any, cellId: string): { top: number; left: number; width: number; height: number } {
  const rows: string[][] = (grid.templateAreas ?? []).map((row: string) => String(row).trim().split(/\s+/));
  const width = Number(grid.width ?? 0);
  const height = Number(grid.height ?? 0);
  const cols = Math.max(1, ...rows.map((r) => r.length));
  let r0 = Infinity, r1 = -1, c0 = Infinity, c1 = -1;
  rows.forEach((row, ri) => row.forEach((id, ci) => {
    if (id !== cellId) return;
    r0 = Math.min(r0, ri); r1 = Math.max(r1, ri); c0 = Math.min(c0, ci); c1 = Math.max(c1, ci);
  }));
  if (r1 < 0 || !rows.length) return { top: 0, left: 0, width, height };
  const rowH = height / rows.length, colW = width / cols;
  return { top: r0 * rowH, left: c0 * colW, width: (c1 - c0 + 1) * colW, height: (r1 - r0 + 1) * rowH };
}

export function parseDesignContent(designContent: any): DesignStructure {
  const result: DesignStructure = { pages: [], texts: [], images: [], others: [] };
  let section = 0;

  const walk = (elements: any[], page: number, offset: number, offsetLeft = 0) => {
    for (const el of elements ?? []) {
      const top = offset + Number(el.top ?? 0);
      const left = offsetLeft + Number(el.left ?? 0);
      if (el.type === 'text') {
        const text = (el.textRegions ?? []).map((r: any) => r.characters ?? '').join('');
        result.texts.push({ elementId: elementIdOf(el), locatorId: String(el.locator_id ?? ''), page, section, top, text, height: Number(el.height ?? 0) });
      }
      const media = el.fill?.media;
      if (media?.type === 'image' && media.mediaId) {
        result.images.push({
          elementId: elementIdOf(el),
          locatorId: String(el.locator_id ?? ''),
          page,
          section,
          top,
          left,
          width: Number(el.width ?? 0),
          height: Number(el.height ?? 0),
          mediaId: media.mediaId,
          replaceable: el.fill?.isMediaReplaceable !== false && !el.isLocked,
          holder: 'rect',
        });
      }
      // A Canva Frame is a "shape" whose path is filled with the photo; the shape locator targets it.
      const framePath = el.type === 'shape' ? (el.paths ?? []).find((p: any) => p.fill?.media?.type === 'image' && p.fill.media.mediaId) : undefined;
      if (framePath) {
        result.images.push({
          elementId: elementIdOf(el),
          locatorId: String(el.locator_id ?? ''),
          page,
          section,
          top,
          left,
          width: Number(el.width ?? 0),
          height: Number(el.height ?? 0),
          mediaId: framePath.fill.media.mediaId,
          replaceable: framePath.fill.isMediaReplaceable !== false && !el.isLocked,
          holder: 'frame',
        });
      }
      // A photo grid keeps one image per cell; each cell has its own locator ("...-LBgrid-a").
      if (el.type === 'grid') {
        for (const cell of el.cells ?? []) {
          const cellMedia = cell.fill?.media;
          if (cellMedia?.type !== 'image' || !cellMedia.mediaId) continue;
          const box = gridCellBox(el, String(cell.id));
          result.images.push({
            elementId: `${elementIdOf(el)}-${cell.id}`,
            locatorId: String(cell.locator_id ?? ''),
            page,
            section,
            top: top + box.top,
            left: left + box.left,
            width: box.width,
            height: box.height,
            mediaId: cellMedia.mediaId,
            replaceable: cell.fill?.isMediaReplaceable !== false && !el.isLocked,
            holder: 'grid',
          });
        }
      }
      if (el.type === 'embed' || el.type === 'unsupported') result.others.push({ page, type: el.type, ...(el.url ? { url: String(el.url) } : {}) });
      // Group members already carry section coordinates (observed: a group's first child shares the
      // group's own top/left), so they use the same offsets as the group, not the group's position.
      if (Array.isArray(el.children)) walk(el.children, page, offset, offsetLeft);
      if (Array.isArray(el.elements)) walk(el.elements, page, offset, offsetLeft);
    }
  };

  (designContent?.pages ?? []).forEach((page: any, i: number) => {
    const index = i + 1;
    const sections = Array.isArray(page.pages) ? page.pages : [page];
    const width = Number(sections[0]?.dimensions?.width ?? page.dimensions?.width ?? 0);
    result.pages.push({ index, type: String(page.type ?? 'fixed'), editable: page.isEditable !== false, width });
    let offset = 0;
    for (const part of sections) {
      section++;
      walk(part.elements ?? [], index, offset);
      offset += Number(part.dimensions?.height ?? 0);
    }
  });

  const byPosition = (a: { page: number; top: number }, b: { page: number; top: number }) => a.page - b.page || a.top - b.top;
  result.texts.sort(byPosition);
  result.images.sort(byPosition);
  return result;
}

/** Text worth showing to the AI: drops empty strings and lone punctuation/decoration characters. */
export function meaningfulTexts(texts: TemplateText[]): TemplateText[] {
  return texts.filter((t) => /[\p{L}\p{N}]/u.test(t.text));
}

export type PhotoSlots = { slotNames: string[]; slotElements: Record<string, string[]> };

/**
 * One logical slot per distinct sample photo: the same sample image used in several places (e.g. the
 * cover repeated on two pages) gets the same customer photo. Slots are numbered by section so the
 * theme rules keep photos of one theme on the same section; frame shape becomes an orientation hint.
 */
export function buildPhotoSlots(images: TemplateImage[], photoMediaIds: Set<string>): PhotoSlots {
  const slotElements: Record<string, string[]> = {};
  const slotByMedia = new Map<string, string>();
  const countBySection = new Map<number, number>();
  const slotNames: string[] = [];
  for (const image of images) {
    if (!image.replaceable || !photoMediaIds.has(image.mediaId)) continue;
    const existing = slotByMedia.get(image.mediaId);
    if (existing) {
      slotElements[existing].push(image.elementId);
      continue;
    }
    const n = (countBySection.get(image.section) ?? 0) + 1;
    countBySection.set(image.section, n);
    const ratio = image.width / Math.max(1, image.height);
    const hint = ratio < 0.85 ? '_doc' : ratio > 1.18 ? '_ngang' : '';
    const name = `s${String(image.section).padStart(2, '0')}_photo_${n}${hint}`;
    slotByMedia.set(image.mediaId, name);
    slotElements[name] = [image.elementId];
    slotNames.push(name);
  }
  return { slotNames, slotElements };
}
