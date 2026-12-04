import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';

process.env.GOOGLE_DRIVE_API_KEY = 'test-drive-key';
const { downloadDriveOriginal, downloadDrivePhotos, parseDriveLink } = await import('../src/forms/drive-photos.ts');

test('parses Drive folder and file links, including resource keys', () => {
  assert.deepEqual(parseDriveLink('https://drive.google.com/drive/folders/1TTabc_-9?usp=drive_link'), { kind: 'folder', id: '1TTabc_-9', resourceKey: undefined });
  assert.deepEqual(parseDriveLink('https://drive.google.com/drive/u/0/folders/FOLD1?resourcekey=0-abc'), { kind: 'folder', id: 'FOLD1', resourceKey: '0-abc' });
  assert.deepEqual(parseDriveLink('https://drive.google.com/file/d/FILE9/view?usp=sharing'), { kind: 'file', id: 'FILE9', resourceKey: undefined });
  assert.deepEqual(parseDriveLink('https://drive.google.com/open?id=FILE7'), { kind: 'file', id: 'FILE7', resourceKey: undefined });
  assert.equal(parseDriveLink('https://photos.app.goo.gl/xyz'), null);
});

// Simulates the documented Drive v3 endpoints: files.list (paged) and files.get?alt=media.
function fakeDrive(requests: Array<{ url: URL; headers: Record<string, string> }>) {
  return async (input: string | URL, init: RequestInit = {}) => {
    const url = new URL(String(input));
    requests.push({ url, headers: (init.headers ?? {}) as Record<string, string> });
    if (url.hostname === 'lh3.googleusercontent.com') {
      return new Response(`preview-${url.pathname}`, { headers: { 'content-type': 'image/jpeg' } });
    }
    if (url.hostname === 'drive.usercontent.google.com') {
      // f1 simulates the public endpoint returning an HTML page, forcing the alt=media fallback.
      const id = url.searchParams.get('id');
      if (id === 'f1') return new Response('<html>Sorry...</html>', { headers: { 'content-type': 'text/html' } });
      return new Response(`bytes-of-${id}`, { headers: { 'content-type': 'image/jpeg' } });
    }
    if (url.pathname === '/drive/v3/files') {
      const q = url.searchParams.get('q')!;
      if (q.startsWith("'SUB1'")) {
        return Response.json({ files: [{ id: 's1', name: 'A.jpg', mimeType: 'image/jpeg' }, { id: 'LOOP', name: 'Vòng lặp', mimeType: 'application/vnd.google-apps.folder' }] });
      }
      if (q.startsWith("'LOOP'")) {
        // A folder pointing back to its parent must not cause an infinite crawl.
        return Response.json({ files: [{ id: 'SUB1', name: 'Áo dài', mimeType: 'application/vnd.google-apps.folder' }] });
      }
      const page2 = url.searchParams.get('pageToken') === 'p2';
      const files = page2
        ? [{ id: 'f3', name: 'IMG_10.JPG', mimeType: 'image/jpeg' }]
        : [
            { id: 'f1', name: 'IMG_2.jpg', mimeType: 'image/jpeg' },
            { id: 'f2', name: 'IMG_1.heic', mimeType: 'image/heif', thumbnailLink: 'https://lh3.googleusercontent.com/drive-thumb-f2=s220' },
            { id: 'SUB1', name: 'Áo dài', mimeType: 'application/vnd.google-apps.folder', resourceKey: '0-sub' },
          ];
      return Response.json({ files, nextPageToken: page2 ? undefined : 'p2' });
    }
    if (url.searchParams.get('alt') === 'media') return new Response(`bytes-of-${url.pathname.split('/').pop()}`);
    return new Response('{}', { status: 404 });
  };
}

test('downloads every image of a public folder and its sub-folders across pages, in name order', async () => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'drive-test-'));
  const requests: Array<{ url: URL; headers: Record<string, string> }> = [];
  const realFetch = globalThis.fetch;
  globalThis.fetch = fakeDrive(requests) as typeof fetch;
  try {
    const photos = await downloadDrivePhotos(['https://drive.google.com/drive/folders/FOLD1?resourcekey=0-abc'], dir);
    assert.deepEqual(photos.map((p) => p.originalname), ['Áo dài/A.jpg', 'IMG_1.heic', 'IMG_2.jpg', 'IMG_10.JPG']);
    assert.equal(path.extname(photos[1].path), '.jpg', 'Drive preview is a JPEG even for HEIC originals');
    assert.equal(await readFile(photos[1].path, 'utf8'), 'preview-/drive-thumb-f2=s3000', 'preview requested at 3000px');
    assert.deepEqual(photos[1].driveRef, { id: 'f2', resourceKey: undefined, name: 'IMG_1.heic' });
    const original = await downloadDriveOriginal(photos[1].driveRef!, dir);
    assert.equal(path.extname(original), '.heic');
    assert.equal(await readFile(original, 'utf8'), 'bytes-of-f2', 'original fetched from the public download endpoint');
    assert.equal(await readFile(photos[3].path, 'utf8'), 'bytes-of-f3');
    assert.equal(await readFile(photos[2].path, 'utf8'), 'bytes-of-f1', 'falls back to alt=media when the public endpoint returns HTML');
    assert.ok(requests.some((r) => r.url.searchParams.get('alt') === 'media' && r.url.pathname.endsWith('/f1')));
    const subList = requests.find((r) => r.url.searchParams.get('q')?.startsWith("'SUB1'"))!;
    assert.equal(subList.headers['X-Goog-Drive-Resource-Keys'], 'SUB1/0-sub', 'sub-folder resource key is forwarded');
    assert.equal(requests.filter((r) => r.url.searchParams.get('q')?.startsWith("'SUB1'")).length, 1, 'loop is visited once');
    const list = requests.find((r) => r.url.pathname === '/drive/v3/files')!;
    assert.match(list.url.searchParams.get('q')!, /'FOLD1' in parents and trashed = false and \(mimeType contains 'image\/' or mimeType = 'application\/vnd\.google-apps\.folder'\)/);
    assert.equal(list.url.searchParams.get('key'), 'test-drive-key');
    assert.equal(list.headers['X-Goog-Drive-Resource-Keys'], 'FOLD1/0-abc');
  } finally {
    globalThis.fetch = realFetch;
    await rm(dir, { recursive: true, force: true });
  }
});

test('explains a 403 from Drive in Vietnamese', async () => {
  const realFetch = globalThis.fetch;
  globalThis.fetch = (async () => Response.json({ error: { message: 'Drive API has not been used' } }, { status: 403 })) as typeof fetch;
  try {
    await assert.rejects(downloadDrivePhotos(['https://drive.google.com/drive/folders/X1'], os.tmpdir()), /Drive API đã bật/);
  } finally {
    globalThis.fetch = realFetch;
  }
});
