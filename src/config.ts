import { existsSync, mkdirSync } from 'node:fs';
import path from 'node:path';

const projectRoot = path.resolve(import.meta.dirname, '..');
const envFile = path.join(projectRoot, '.env');
if (existsSync(envFile)) process.loadEnvFile(envFile);

const port = Number(process.env.PORT || 3210);
const dataDir = path.join(projectRoot, '.data');
mkdirSync(dataDir, { recursive: true });

export const config = {
  projectRoot,
  port,
  host: '127.0.0.1',
  baseUrl: `http://127.0.0.1:${port}`,
  dataDir,
  ordersDir: path.join(dataDir, 'orders'),
  canvaTokenFile: path.join(dataDir, 'canva-token.json'),
  canva: {
    clientId: process.env.CANVA_CLIENT_ID || '',
    clientSecret: process.env.CANVA_CLIENT_SECRET || '',
    redirectUri: `http://127.0.0.1:${port}/oauth/redirect`,
    // profile:read is listed by the Canva MCP server (used by the no-label editing mode).
    scopes: ['design:content:read', 'design:content:write', 'design:meta:read', 'asset:read', 'asset:write', 'profile:read'],
    apiBase: 'https://api.canva.com/rest/v1',
    authorizeUrl: 'https://www.canva.com/api/oauth/authorize',
  },
  google: {
    // Google Cloud API key with Drive API enabled; the Gemini key works too if Drive API is enabled in its project.
    driveApiKey: process.env.GOOGLE_DRIVE_API_KEY || process.env.GEMINI_API_KEY || '',
  },
  uploadsDir: path.join(dataDir, 'uploads'),
  gemini: {
    apiKey: process.env.GEMINI_API_KEY || '',
    // Fast and reliable on the free tier; the fallback is used when the main model is overloaded or too slow.
    model: process.env.GEMINI_MODEL || 'gemini-3.5-flash-lite',
    fallbackModel: process.env.GEMINI_FALLBACK_MODEL || 'gemini-4-hydrogen',
  },
};
