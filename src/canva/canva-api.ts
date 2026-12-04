import { config } from '../config.ts';
import { getAccessToken } from './canva-oauth.ts';

export type DatasetField = { type: 'text' | 'image' | 'chart' | string };
export type Dataset = Record<string, DatasetField>;
export type AutofillValue = { type: 'text'; text: string } | { type: 'image'; asset_id: string };
export type CreatedDesign = { id: string; title?: string; url?: string; urls?: { edit_url?: string; view_url?: string } };

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

async function canvaFetch(path: string, init: RequestInit = {}, attempt = 0, refreshed = false): Promise<any> {
  const token = await getAccessToken(refreshed);
  const res = await fetch(`${config.canva.apiBase}${path}`, {
    ...init,
    headers: { ...(init.headers as Record<string, string>), Authorization: `Bearer ${token}` },
  });
  if (res.status === 401 && !refreshed) return canvaFetch(path, init, attempt, true);
  // Rate limits, and temporary server errors on read-only requests (job polling), are retried.
  const retriable = res.status === 429 || ([500, 502, 503, 504].includes(res.status) && (init.method ?? 'GET') === 'GET');
  if (retriable && attempt < 5) {
    const retryAfter = Number(res.headers.get('retry-after')) || 2 ** attempt * 2;
    await sleep(retryAfter * 1000);
    return canvaFetch(path, init, attempt + 1);
  }
  const json = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(`Canva API lỗi ${res.status} (${path}): ${json.message ?? json.code ?? 'không rõ'}`);
  return json;
}

async function pollJob(path: string, timeoutMs = 120_000): Promise<any> {
  const started = Date.now();
  while (Date.now() - started < timeoutMs) {
    const { job } = await canvaFetch(path);
    if (job.status === 'success') return job;
    if (job.status === 'failed') throw new Error(`Canva xử lý thất bại: ${job.error?.message ?? job.error?.code ?? 'không rõ'}`);
    await sleep(1500);
  }
  throw new Error('Canva xử lý quá lâu (quá 2 phút). Hãy thử lại.');
}

export async function getDesignDataset(designId: string): Promise<Dataset> {
  const json = await canvaFetch(`/designs/${encodeURIComponent(designId)}/dataset`);
  return json.dataset ?? {};
}

/** Uploads an image to the user's Canva asset library and returns its asset ID. */
export async function uploadAsset(name: string, bytes: Buffer): Promise<string> {
  const safeName = name.slice(0, 50) || 'photo.jpg';
  const { job } = await canvaFetch('/asset-uploads', {
    method: 'POST',
    headers: {
      'Content-Type': 'application/octet-stream',
      'Asset-Upload-Metadata': JSON.stringify({ name_base64: Buffer.from(safeName).toString('base64') }),
    },
    body: new Uint8Array(bytes),
  });
  const done = job.status === 'success' ? job : await pollJob(`/asset-uploads/${job.id}`);
  return done.asset.id;
}

/** Renders the given pages (1-based) to PNG at the given width; returns page -> image bytes. */
export async function exportPagesPng(designId: string, pages: number[], width: number): Promise<Map<number, Buffer>> {
  const { job } = await canvaFetch('/exports', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ design_id: designId, format: { type: 'png', pages, width } }),
  });
  const done = job.status === 'success' ? job : await pollJob(`/exports/${job.id}`);
  const images = new Map<number, Buffer>();
  for (const [i, url] of (done.urls ?? []).entries()) {
    const res = await fetch(url);
    if (res.ok) images.set(pages[i], Buffer.from(await res.arrayBuffer()));
  }
  return images;
}

/** Creates a NEW design from a tagged source design. The source design is never modified. */
export async function createDesignAutofill(designId: string, title: string, data: Record<string, AutofillValue>): Promise<CreatedDesign> {
  const { job } = await canvaFetch('/autofills', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ type: 'create_from_design', design_id: designId, title: title.slice(0, 255), data }),
  });
  const done = job.status === 'success' ? job : await pollJob(`/autofills/${job.id}`);
  return done.result.design;
}
