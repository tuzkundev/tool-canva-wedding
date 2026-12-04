import { solarToLunar } from './vietnamese-lunar-calendar.ts';

// Customers often write "19/12/2026 ( 11/11 Bính Ngọ )". This finds such pairs and warns when the
// lunar date they wrote does not match the Vietnamese calendar, so a wrong date is not printed.
const SOLAR_WITH_LUNAR = /(\d{1,2})[/.-](\d{1,2})[/.-](\d{4})\s*\(\s*(?:ngày\s*)?(?:âm\s*(?:lịch)?\s*:?\s*)?(\d{1,2})[/.-](\d{1,2})/gi;

export function findLunarMismatches(content: string): string[] {
  const warnings = new Set<string>();
  for (const match of content.matchAll(SOLAR_WITH_LUNAR)) {
    const [, d, m, y, ld, lm] = match.map(Number);
    if (!d || !m || m > 12 || d > 31) continue;
    const lunar = solarToLunar(d, m, y);
    if (lunar.day !== ld || lunar.month !== lm) {
      warnings.add(
        `Khách ghi ${d}/${m}/${y} là ${ld}/${lm} âm lịch, nhưng theo lịch âm Việt Nam ngày đó là ${lunar.day}/${lunar.month}${lunar.leap ? ' nhuận' : ''} năm ${lunar.yearName}. Hãy hỏi lại khách.`,
      );
    }
  }
  return [...warnings];
}
