import type { AutofillValue, Dataset } from '../canva/canva-api.ts';
import { formatLunarFromIso } from '../lunar/vietnamese-lunar-calendar.ts';

export type SplitDataset = { textFields: string[]; imageFields: string[]; unsupported: string[] };

export function splitDataset(dataset: Dataset): SplitDataset {
  const result: SplitDataset = { textFields: [], imageFields: [], unsupported: [] };
  for (const [name, field] of Object.entries(dataset)) {
    if (field.type === 'text') result.textFields.push(name);
    else if (field.type === 'image') result.imageFields.push(name);
    else result.unsupported.push(name);
  }
  return result;
}

export const isLunarField = (name: string) => /lunar/i.test(name);

/**
 * Fills every "*lunar*" text field from the ISO date of its "*solar*" twin
 * (e.g. lunar_date <- solar_date, party_lunar_date <- party_solar_date). Code always wins over AI.
 */
export function deriveLunarFields(textFields: string[], values: Record<string, string>, solarDates: Record<string, string>): Record<string, string> {
  const result = { ...values };
  const isoByLowerName = new Map(Object.entries(solarDates).map(([field, iso]) => [field.toLowerCase(), iso]));
  for (const field of textFields.filter(isLunarField)) {
    const iso = isoByLowerName.get(field.toLowerCase().replace(/lunar/g, 'solar'));
    const lunarText = iso ? formatLunarFromIso(iso) : null;
    result[field] = lunarText ?? '';
  }
  return result;
}

export function findMissingFields(textFields: string[], values: Record<string, string>): string[] {
  return textFields.filter((field) => !values[field]?.trim());
}

/** Builds the Canva autofill payload. Empty fields are omitted so Canva keeps the template's default. */
export function buildAutofillData(textValues: Record<string, string>, slotAssets: Record<string, string>): Record<string, AutofillValue> {
  const data: Record<string, AutofillValue> = {};
  for (const [field, text] of Object.entries(textValues)) {
    if (text.trim()) data[field] = { type: 'text', text };
  }
  for (const [slot, assetId] of Object.entries(slotAssets)) data[slot] = { type: 'image', asset_id: assetId };
  return data;
}
