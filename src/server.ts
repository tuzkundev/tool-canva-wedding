import { mkdirSync } from 'node:fs';
import { rename, rm } from 'node:fs/promises';
import path from 'node:path';
import express, { type NextFunction, type Request, type Response } from 'express';
import multer from 'multer';
import { config } from './config.ts';
import { isGeminiConfigured } from './ai/gemini-client.ts';
import { readInvitationCard } from './ai/read-invitation-card.ts';
import { toUploadJpeg } from './photos/photo-prep.ts';
import { buildAuthorizeUrl, handleRedirect, isCanvaConfigured, isCanvaConnected } from './canva/canva-oauth.ts';
import { cleanupOldOrders, photoPath } from './orders/order-store.ts';
import { analyzeOrder, checkTemplate, fillOrder } from './orders/order-workflow.ts';
import { listTemplateMaps } from './templates/template-map.ts';
import { checkBox, getMap, mapMeta, proposeMap, saveMap } from './templates/template-service.ts';

mkdirSync(config.uploadsDir, { recursive: true });
const upload = multer({ dest: config.uploadsDir, limits: { fileSize: 40 * 1024 * 1024, files: 100 } });

const app = express();
app.use(express.json({ limit: '2mb' }));
app.use(express.static(path.join(config.projectRoot, 'public')));

// Wraps async route handlers so thrown errors reach the JSON error handler.
const route = (fn: (req: Request, res: Response) => Promise<unknown>) => (req: Request, res: Response, next: NextFunction) =>
  fn(req, res).catch(next);

app.get('/api/status', (_req, res) => {
  res.json({
    canvaConfigured: isCanvaConfigured(),
    canvaConnected: isCanvaConnected(),
    geminiConfigured: isGeminiConfigured(),
    geminiModel: config.gemini.model,
    redirectUri: config.canva.redirectUri,
  });
});

app.get('/oauth/start', (_req, res) => {
  if (!isCanvaConfigured()) {
    res.status(400).send('Thiếu CANVA_CLIENT_ID / CANVA_CLIENT_SECRET trong file .env. Xem docs/huong-dan-su-dung.md.');
    return;
  }
  res.redirect(buildAuthorizeUrl());
});

app.get(
  '/oauth/redirect',
  route(async (req, res) => {
    const { code, state, error } = req.query as Record<string, string | undefined>;
    if (error || !code || !state) {
      res.status(400).send(`Canva không cấp quyền: ${error ?? 'thiếu mã xác thực'}. <a href="/">Quay lại</a>`);
      return;
    }
    await handleRedirect(code, state);
    res.redirect('/?connected=1');
  }),
);

app.post(
  '/api/template/check',
  route(async (req, res) => {
    res.json(await checkTemplate(String(req.body?.designLink ?? '')));
  }),
);

// ---- Quản lý mẫu: approve-once text maps of no-label templates ----
app.get(
  '/api/templates',
  route(async (_req, res) => {
    const maps = await listTemplateMaps();
    res.json({
      meta: mapMeta(),
      templates: maps.map((m) => ({ designId: m.designId, title: m.title, status: m.status, updatedAt: m.updatedAt, boxCount: m.boxes.length, fillCount: m.boxes.filter((b) => b.action === 'fill').length })),
    });
  }),
);

app.post(
  '/api/templates/propose',
  route(async (req, res) => {
    res.json(await proposeMap(String(req.body?.designLink ?? '')));
  }),
);

// Live check of one box while the user edits its pattern (no Canva or AI call).
app.post(
  '/api/templates/check-box',
  route(async (req, res) => {
    const b = req.body ?? {};
    res.json(checkBox({ action: 'fill', pattern: String(b.pattern ?? ''), sample: String(b.sample ?? '') }, b.sampleValues ?? {}));
  }),
);

app.get(
  '/api/templates/:id',
  route(async (req, res) => {
    res.json(await getMap(String(req.params.id), req.query.check === '1'));
  }),
);

app.put(
  '/api/templates/:id',
  route(async (req, res) => {
    res.json(await saveMap(String(req.params.id), req.body ?? {}));
  }),
);

app.post(
  '/api/orders',
  upload.array('photos'),
  route(async (req, res) => {
    const files = (req.files as Express.Multer.File[] | undefined) ?? [];
    try {
      const review = await analyzeOrder({
        designLink: String(req.body.designLink ?? ''),
        content: String(req.body.content ?? ''),
        copyMode: req.body.copyMode === 'both' ? 'both' : 'single',
        files: files.map((f) => ({ path: f.path, originalname: Buffer.from(f.originalname, 'latin1').toString('utf8') })),
      });
      res.json(review);
    } finally {
      await Promise.all(files.map((f) => rm(f.path, { force: true }))); // raw uploads are never kept
    }
  }),
);

// OCR of a paper invitation the couple sent instead of filling the form; the user picks which items to keep.
const CARD_OCR_SIZE = 2400; // small print stays legible, upload stays light
app.post(
  '/api/card-ocr',
  upload.array('cards', 6),
  route(async (req, res) => {
    const files = (req.files as Express.Multer.File[] | undefined) ?? [];
    try {
      if (!files.length) throw new Error('Chưa chọn ảnh thiệp.');
      const images = await Promise.all(
        files.map(async (f) => {
          // multer saves without an extension, but HEIC (iPhone) conversion is chosen by extension
          if (/\.(heic|heif)$/i.test(f.originalname)) {
            await rename(f.path, `${f.path}.heic`);
            f.path = `${f.path}.heic`;
          }
          try {
            return (await toUploadJpeg(f.path, CARD_OCR_SIZE)).data;
          } catch {
            throw new Error(`Không đọc được ảnh "${Buffer.from(f.originalname, 'latin1').toString('utf8')}". Hãy dùng ảnh JPG, PNG, WEBP hoặc HEIC.`);
          }
        }),
      );
      res.json({ items: await readInvitationCard(images) });
    } finally {
      await Promise.all(files.map((f) => rm(f.path, { force: true }))); // raw uploads are never kept
    }
  }),
);

app.get('/api/orders/:id/photos/:photoId', (req, res, next) => {
  try {
    // Order files live under ".data/"; Express refuses dot-folders unless allowed explicitly.
    res.sendFile(photoPath(req.params.id, req.params.photoId, 'thumb'), { dotfiles: 'allow' });
  } catch (error) {
    next(error);
  }
});

app.post(
  '/api/orders/:id/fill',
  route(async (req, res) => {
    res.json(await fillOrder(String(req.params.id), req.body ?? {}));
  }),
);

app.use((error: unknown, _req: Request, res: Response, _next: NextFunction) => {
  const message = error instanceof Error ? error.message : String(error);
  console.error('[lỗi]', message);
  res.status(400).json({ error: message });
});

const removed = await cleanupOldOrders();
if (removed) console.log(`Đã dọn ${removed} đơn cũ hơn 7 ngày.`);

app.listen(config.port, config.host, () => {
  console.log(`Mở trình duyệt tại ${config.baseUrl}`);
});
