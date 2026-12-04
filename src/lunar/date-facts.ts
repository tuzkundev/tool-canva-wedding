import { solarToLunar } from './vietnamese-lunar-calendar.ts';

// Computed facts for every solar date mentioned by the customer, so the AI copies weekday and lunar
// date from code instead of calculating them (it gets them wrong).
const WEEKDAYS = ['Chủ nhật', 'Thứ Hai', 'Thứ Ba', 'Thứ Tư', 'Thứ Năm', 'Thứ Sáu', 'Thứ Bảy'];
const SOLAR_DATE = /\b(\d{1,2})[/.-](\d{1,2})[/.-](\d{4})\b/g;

export type DateFact = { solar: string; iso: string; weekday: string; lunar: string };

export function findDateFacts(content: string): DateFact[] {
  const facts = new Map<string, DateFact>();
  for (const match of content.matchAll(SOLAR_DATE)) {
    const [d, m, y] = [Number(match[1]), Number(match[2]), Number(match[3])];
    const date = new Date(Date.UTC(y, m - 1, d));
    if (date.getUTCMonth() !== m - 1 || date.getUTCDate() !== d) continue;
    const pad = (n: number) => String(n).padStart(2, '0');
    const iso = `${y}-${pad(m)}-${pad(d)}`;
    if (facts.has(iso)) continue;
    const lunar = solarToLunar(d, m, y);
    facts.set(iso, {
      solar: `${pad(d)}/${pad(m)}/${y}`,
      iso,
      weekday: WEEKDAYS[date.getUTCDay()],
      lunar: `ngày ${pad(lunar.day)} tháng ${pad(lunar.month)}${lunar.leap ? ' nhuận' : ''} năm ${lunar.yearName}`,
    });
  }
  return [...facts.values()];
}
