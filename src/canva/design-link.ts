/** Extracts a Canva design ID from a design link (".../design/<ID>/...") or a raw ID. */
export function parseDesignId(input: string): string | null {
  const text = input.trim();
  const fromUrl = text.match(/canva\.com\/design\/([A-Za-z0-9_-]+)/);
  if (fromUrl) return fromUrl[1];
  if (/^D[A-Za-z0-9_-]{6,}$/.test(text)) return text;
  return null;
}
