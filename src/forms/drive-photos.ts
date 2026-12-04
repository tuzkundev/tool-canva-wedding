// Downloads customer photos from a publicly shared Google Drive folder or file link with an API key.
import { writeFile } from 'node:fs/promises';
import path from 'node:path';
import { randomUUID } from 'node:crypto';
import { config } from '../config.ts';

export type DriveLink = { kind: 'folder' | 'file'; id: string; resourceKey?: string };
/** Reference to the original Drive file, so the full-size image can be fetched later for upload. */
export type DriveFileRef = { id: string; resourceKey?: string; name: string };
export type DownloadedPhoto = { path: string; originalname: string; driveRef?: DriveFileRef };
type DriveFile = { id: string; name: string; mimeType: string; size?: string; resourceKey?: string; thumbnailLink?: string };

// Preview size used for analysis and review. 3000px matches the size uploaded to Canva when the original is unavailable.
const PREVIEW_SIZE = 3000;

const DRIVE_API = 'https://www.googleapis.com/drive/v3/files';
const MAX_PHOTOS = 100;
const MAX_BYTES = 40 * 1024 * 1024;

export function parseDriveLink(url: string): DriveLink | null {
  if (!/drive\.google\.com/.test(url)) return null;
  const resourceKey = /[?&]resourcekey=([^&#\s]+)/i.exec(url)?.[1];
  const folder = /\/folders\/([A-Za-z0-9_-]+)/.exec(url);
  if (folder) return { kind: 'folder', id: folder[1], resourceKey };
  const file = /\/file\/d\/([A-Za-z0-9_-]+)/.exec(url) ?? /[?&]id=([A-Za-z0-9_-]+)/.exec(url);
  if (file) return { kind: 'file', id: file[1], resourceKey };
  return null;
}

export const driveApiKey = () => config.google.driveApiKey;

async function driveFetch(url: string, resourceKeys: string[]): Promise<Response> {
  const headers: Record<string, string> = {};
  if (resourceKeys.length) headers['X-Goog-Drive-Resource-Keys'] = resourceKeys.join(',');
  const res = await fetch(url, { headers });
  if (res.ok) return res;
  const body = await res.json().catch(() => ({}));
  const reason = body?.error?.message ?? res.statusText;
  if (res.status === 403) {
    throw new Error(`Google Drive từ chối (${reason}). Kiểm tra: Drive API đã bật cho API key chưa, và thư mục ảnh đã chia sẻ "Bất kỳ ai có đường liên kết" chưa.`);
  }
  if (res.status === 404) throw new Error('Không tìm thấy thư mục/ảnh trên Google Drive, hoặc chưa được chia sẻ công khai.');
  throw new Error(`Google Drive lỗi ${res.status}: ${reason}`);
}

const keyFor = (id: string, resourceKey?: string) => (resourceKey ? [`${id}/${resourceKey}`] : []);

const FOLDER_MIME = 'application/vnd.google-apps.folder';
const MAX_FOLDER_DEPTH = 3;

/** Lists direct children of one folder that are images or sub-folders (all pages). */
async function listChildren(folderId: string, resourceKey: string | undefined, apiKey: string): Promise<DriveFile[]> {
  const children: DriveFile[] = [];
  let pageToken = '';
  do {
    const params = new URLSearchParams({
      q: `'${folderId}' in parents and trashed = false and (mimeType contains 'image/' or mimeType = '${FOLDER_MIME}')`,
      fields: 'nextPageToken, files(id, name, mimeType, size, resourceKey, thumbnailLink)',
      pageSize: '200',
      orderBy: 'name',
      supportsAllDrives: 'true',
      includeItemsFromAllDrives: 'true',
      key: apiKey,
    });
    if (pageToken) params.set('pageToken', pageToken);
    const json = await (await driveFetch(`${DRIVE_API}?${params}`, keyFor(folderId, resourceKey))).json();
    children.push(...(json.files ?? []));
    pageToken = json.nextPageToken ?? '';
  } while (pageToken);
  return children;
}

/**
 * Collects images from a folder and its sub-folders (up to MAX_FOLDER_DEPTH levels), breadth-first.
 * Images in sub-folders get the folder path in their name ("Áo dài/IMG_1.jpg") so photos of one
 * sub-folder stay together when sorted.
 */
async function listFolderImages(link: DriveLink, apiKey: string): Promise<DriveFile[]> {
  const images: DriveFile[] = [];
  const visited = new Set<string>();
  let level: Array<{ id: string; resourceKey?: string; prefix: string }> = [{ id: link.id, resourceKey: link.resourceKey, prefix: '' }];
  for (let depth = 0; depth <= MAX_FOLDER_DEPTH && level.length && images.length < MAX_PHOTOS; depth++) {
    const nextLevel: typeof level = [];
    for (const folder of level) {
      if (visited.has(folder.id)) continue;
      visited.add(folder.id);
      for (const child of await listChildren(folder.id, folder.resourceKey, apiKey)) {
        if (child.mimeType === FOLDER_MIME) nextLevel.push({ id: child.id, resourceKey: child.resourceKey, prefix: `${folder.prefix}${child.name}/` });
        else images.push({ ...child, name: `${folder.prefix}${child.name}` });
      }
      if (images.length >= MAX_PHOTOS) break;
    }
    level = nextLevel;
  }
  return images.slice(0, MAX_PHOTOS);
}

async function getFileMeta(link: DriveLink, apiKey: string): Promise<DriveFile> {
  const params = new URLSearchParams({ fields: 'id, name, mimeType, size, resourceKey, thumbnailLink', supportsAllDrives: 'true', key: apiKey });
  return (await driveFetch(`${DRIVE_API}/${link.id}?${params}`, keyFor(link.id, link.resourceKey))).json();
}

/**
 * Downloads a public file's bytes. The public download endpoint is tried first because Google's
 * anti-bot check sometimes answers the API's alt=media download with a 403 "Sorry..." page on some
 * networks; the documented alt=media download is the fallback.
 */
async function fetchFileBytes(file: { id: string; resourceKey?: string }, apiKey: string): Promise<Buffer> {
  const publicParams = new URLSearchParams({ id: file.id, export: 'download', confirm: 't' });
  if (file.resourceKey) publicParams.set('resourcekey', file.resourceKey);
  const publicRes = await fetch(`https://drive.usercontent.google.com/download?${publicParams}`).catch(() => null);
  if (publicRes?.ok && !(publicRes.headers.get('content-type') ?? '').includes('text/html')) {
    return Buffer.from(await publicRes.arrayBuffer());
  }
  const params = new URLSearchParams({ alt: 'media', supportsAllDrives: 'true', key: apiKey });
  const res = await driveFetch(`${DRIVE_API}/${file.id}?${params}`, keyFor(file.id, file.resourceKey));
  return Buffer.from(await res.arrayBuffer());
}

/** Drive's resized JPEG preview (~0.3 MB instead of ~12 MB originals), or null when unavailable. */
async function fetchPreview(file: DriveFile): Promise<Buffer | null> {
  if (!file.thumbnailLink) return null;
  const url = file.thumbnailLink.replace(/=s\d+(-[a-z0-9-]+)?$/i, `=s${PREVIEW_SIZE}`);
  const res = await fetch(url).catch(() => null);
  if (!res?.ok || !(res.headers.get('content-type') ?? '').startsWith('image/')) return null;
  return Buffer.from(await res.arrayBuffer());
}

const extensionOf = (file: { name: string; mimeType?: string }) =>
  (path.extname(path.basename(file.name)) || `.${file.mimeType?.split('/')[1] ?? 'jpg'}`).toLowerCase();

/** Saves a fast preview for analysis; falls back to the full original when Drive has no preview. */
async function downloadForAnalysis(file: DriveFile, destDir: string, apiKey: string): Promise<DownloadedPhoto> {
  const driveRef: DriveFileRef = { id: file.id, resourceKey: file.resourceKey, name: file.name };
  const preview = await fetchPreview(file);
  if (preview) {
    const target = path.join(destDir, `drive-${randomUUID()}.jpg`);
    await writeFile(target, preview);
    return { path: target, originalname: file.name, driveRef };
  }
  if (Number(file.size ?? 0) > MAX_BYTES) throw new Error(`Ảnh "${file.name}" trên Drive lớn hơn 40 MB.`);
  const target = path.join(destDir, `drive-${randomUUID()}${extensionOf(file)}`);
  await writeFile(target, await fetchFileBytes(file, apiKey));
  return { path: target, originalname: file.name, driveRef };
}

/** Downloads the full-size original of a Drive photo into destDir and returns its path (used when filling). */
export async function downloadDriveOriginal(ref: DriveFileRef, destDir: string): Promise<string> {
  const target = path.join(destDir, `drive-original-${randomUUID()}${extensionOf(ref)}`);
  await writeFile(target, await fetchFileBytes(ref, driveApiKey()));
  return target;
}

/**
 * Downloads previews of all images behind the given Drive links into destDir (folders include their
 * sub-folders). Each result keeps a driveRef so the original can be fetched when the photo is used.
 */
export async function downloadDrivePhotos(urls: string[], destDir: string): Promise<DownloadedPhoto[]> {
  const links = urls.map(parseDriveLink).filter((l): l is DriveLink => l !== null);
  if (!links.length) return [];
  const apiKey = driveApiKey();
  if (!apiKey) throw new Error('Chưa có GOOGLE_DRIVE_API_KEY (hoặc GEMINI_API_KEY) trong .env để tải ảnh từ Google Drive.');

  const files: DriveFile[] = [];
  for (const link of links) {
    if (link.kind === 'folder') files.push(...(await listFolderImages(link, apiKey)));
    else files.push({ ...(await getFileMeta(link, apiKey)), resourceKey: link.resourceKey });
  }
  const images = files.filter((f) => f.mimeType?.startsWith('image/')).slice(0, MAX_PHOTOS);
  if (!images.length) throw new Error('Link Google Drive của khách không có ảnh nào.');

  const downloaded: DownloadedPhoto[] = [];
  let next = 0;
  await Promise.all(
    Array.from({ length: Math.min(4, images.length) }, async () => {
      while (next < images.length) {
        const file = images[next++];
        downloaded.push(await downloadForAnalysis(file, destDir, apiKey));
      }
    }),
  );
  // Keep Drive's name order so photo numbering matches what the customer sees.
  return downloaded.sort((a, b) => a.originalname.localeCompare(b.originalname, 'vi', { numeric: true }));
}
