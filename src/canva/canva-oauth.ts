import { createHash, randomBytes } from 'node:crypto';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { config } from '../config.ts';

type StoredToken = { access_token: string; refresh_token: string; expires_at: number };

// Pending authorizations: state -> code_verifier. Kept server-side only, never sent to the browser.
const pendingVerifiers = new Map<string, string>();

const base64Url = (buf: Buffer) => buf.toString('base64url');

export function isCanvaConfigured(): boolean {
  return Boolean(config.canva.clientId && config.canva.clientSecret);
}

export function isCanvaConnected(): boolean {
  return readToken() !== null;
}

export function buildAuthorizeUrl(): string {
  const codeVerifier = base64Url(randomBytes(64));
  const codeChallenge = base64Url(createHash('sha256').update(codeVerifier).digest());
  const state = base64Url(randomBytes(32));
  pendingVerifiers.set(state, codeVerifier);
  const params = new URLSearchParams({
    code_challenge: codeChallenge,
    code_challenge_method: 's256',
    scope: config.canva.scopes.join(' '),
    response_type: 'code',
    client_id: config.canva.clientId,
    state,
    redirect_uri: config.canva.redirectUri,
  });
  return `${config.canva.authorizeUrl}?${params}`;
}

export async function handleRedirect(code: string, state: string): Promise<void> {
  const codeVerifier = pendingVerifiers.get(state);
  if (!codeVerifier) throw new Error('Phiên đăng nhập Canva không hợp lệ hoặc đã hết hạn. Hãy bấm "Kết nối Canva" lại.');
  pendingVerifiers.delete(state);
  await requestToken({
    grant_type: 'authorization_code',
    code,
    code_verifier: codeVerifier,
    redirect_uri: config.canva.redirectUri,
  });
}

/**
 * Returns a valid access token, refreshing it shortly before expiry. `forceRefresh` is used after a
 * 401 (token revoked early, e.g. after the app's settings changed).
 */
export async function getAccessToken(forceRefresh = false): Promise<string> {
  const token = readToken();
  if (!token) throw new Error('Chưa kết nối Canva. Hãy bấm "Kết nối Canva" trên trang.');
  if (!forceRefresh && Date.now() < token.expires_at - 60_000) return token.access_token;
  try {
    return (await requestToken({ grant_type: 'refresh_token', refresh_token: token.refresh_token })).access_token;
  } catch {
    throw new Error('Phiên đăng nhập Canva đã hết hạn hoặc bị thu hồi. Hãy bấm "Kết nối lại" ở góc trên bên phải.');
  }
}

async function requestToken(body: Record<string, string>): Promise<StoredToken> {
  const basic = Buffer.from(`${config.canva.clientId}:${config.canva.clientSecret}`).toString('base64');
  const res = await fetch(`${config.canva.apiBase}/oauth/token`, {
    method: 'POST',
    headers: { Authorization: `Basic ${basic}`, 'Content-Type': 'application/x-www-form-urlencoded' },
    body: new URLSearchParams(body),
  });
  const json = (await res.json().catch(() => ({}))) as Record<string, unknown>;
  if (!res.ok || typeof json.access_token !== 'string') {
    throw new Error(`Canva từ chối cấp quyền (${res.status}): ${json.message ?? json.error ?? 'không rõ lý do'}`);
  }
  const token: StoredToken = {
    access_token: json.access_token,
    refresh_token: String(json.refresh_token),
    expires_at: Date.now() + Number(json.expires_in ?? 3600) * 1000,
  };
  writeFileSync(config.canvaTokenFile, JSON.stringify(token), { mode: 0o600 });
  return token;
}

function readToken(): StoredToken | null {
  if (!existsSync(config.canvaTokenFile)) return null;
  try {
    return JSON.parse(readFileSync(config.canvaTokenFile, 'utf8')) as StoredToken;
  } catch {
    return null;
  }
}
