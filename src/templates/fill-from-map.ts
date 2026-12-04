// Turns an approved template map plus the customer's extracted facts into the text of every box, per
// copy. "fill" boxes are rendered by code; "ai" boxes take the AI's rewrite; "manual" boxes stay empty
// (shown as "needs attention" in the review). "keep" boxes are never touched.
import type { CopySide, ExtractedCopy } from '../ai/extract-content.ts';
import type { TextMapping } from '../ai/map-template-text.ts';
import { MAP_FIELDS, patternFields, renderPattern, type TemplateMap } from './template-map.ts';

export type MapFill = {
  textFields: string[];
  fieldLabels: Record<string, string>;
  copies: Array<{ side: CopySide; values: Record<string, string> }>;
};

/** Customer fields the map's patterns read: the only ones the AI needs to extract. */
export const fieldsUsedByMap = (map: TemplateMap) =>
  [...new Set(map.boxes.flatMap((b) => (b.action === 'fill' && b.pattern ? patternFields(b.pattern) : [])))].filter((f) => f in MAP_FIELDS);

/** Values for rendering: date fields take the ISO date the extraction recorded, not the display text. */
function renderValues(copy: ExtractedCopy): Record<string, string> {
  const values = { ...copy.values };
  for (const field of Object.keys(values)) if (field.endsWith('_solar_date')) values[field] = copy.solarDates[field] ?? '';
  return values;
}

export function fillFromMap(map: TemplateMap, extracted: ExtractedCopy[], ai: TextMapping | null): MapFill {
  const shown = map.boxes.filter((b) => b.action !== 'keep');
  const textFields = shown.map((b) => b.elementId);
  const fieldLabels = Object.fromEntries(shown.map((b) => [b.elementId, `Trang ${b.page}: ${b.sample}`]));
  const copies = extracted.map((copy) => {
    const values = renderValues(copy);
    const aiCopy = ai?.copies.find((c) => c.side === copy.side);
    const out: Record<string, string> = {};
    for (const box of shown) {
      if (box.action === 'fill') out[box.elementId] = renderPattern(box.pattern ?? '', { values, side: copy.side }).text ?? '';
      else if (box.action === 'ai') out[box.elementId] = aiCopy?.changes[box.elementId] ?? '';
      else out[box.elementId] = '';
    }
    return { side: copy.side, values: out };
  });
  return { textFields, fieldLabels, copies };
}
