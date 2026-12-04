// Minimal client for the Canva MCP server (Streamable HTTP, JSON-RPC). Uses the same OAuth token as
// the REST APIs; the app must have "Canva MCP" turned on in the Developer Portal.
import { getAccessToken } from './canva-oauth.ts';

const MCP_URL = 'https://api.canva.com/connect/v1/mcp';
const PROTOCOL_VERSION = '2025-06-18';

let sessionId: string | null = null;
let nextId = 1;

async function post(body: object, refreshed = false): Promise<any> {
  const token = await getAccessToken(refreshed);
  const res = await fetch(MCP_URL, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
      Accept: 'application/json, text/event-stream',
      Authorization: `Bearer ${token}`,
      ...(sessionId ? { 'Mcp-Session-Id': sessionId } : {}),
    },
    body: JSON.stringify(body),
  });
  sessionId = res.headers.get('mcp-session-id') ?? sessionId;
  if (res.status === 401 && !refreshed) return post(body, true);
  const text = await res.text();
  if (res.status === 404 && sessionId) {
    sessionId = null; // session expired: caller re-initialises
    throw new SessionExpired();
  }
  if (!res.ok) {
    if (res.status === 500) throw new Error('Canva MCP lỗi máy chủ. Kiểm tra app đã bật "Canva MCP" và đã bấm "Kết nối lại" Canva chưa.');
    throw new Error(`Canva MCP lỗi ${res.status}: ${text.slice(0, 200)}`);
  }
  if (!text) return {};
  const dataLine = text.split('\n').find((line) => line.startsWith('data:'));
  return JSON.parse(dataLine ? dataLine.slice(5) : text);
}

class SessionExpired extends Error {}

async function ensureSession(): Promise<void> {
  if (sessionId) return;
  const init = await post({
    jsonrpc: '2.0',
    id: nextId++,
    method: 'initialize',
    params: { protocolVersion: PROTOCOL_VERSION, capabilities: {}, clientInfo: { name: 'tool-canva-wedding', version: '0.1.0' } },
  });
  if (init.error) throw new Error(`Không mở được phiên Canva MCP: ${init.error.message}`);
  await post({ jsonrpc: '2.0', method: 'notifications/initialized', params: {} });
}

/** Text parts of a tool result, one string per content item. */
async function callToolRaw(name: string, args: Record<string, unknown>, retried = false): Promise<string[]> {
  await ensureSession();
  try {
    const response = await post({ jsonrpc: '2.0', id: nextId++, method: 'tools/call', params: { name, arguments: args } });
    if (response.error) throw new Error(`Canva MCP (${name}): ${response.error.message}`);
    const parts: string[] = (response.result?.content ?? []).filter((c: any) => c.type === 'text').map((c: any) => c.text);
    if (response.result?.isError) throw new Error(`Canva MCP (${name}): ${parts.join(' ').slice(0, 300)}`);
    return parts;
  } catch (error) {
    if (error instanceof SessionExpired && !retried) return callToolRaw(name, args, true);
    throw error;
  }
}

/** Calls a Canva MCP tool and parses its JSON result. `userIntent` is required by every Canva tool. */
export async function callTool<T = any>(name: string, args: Record<string, unknown>, userIntent: string): Promise<T> {
  const parts = await callToolRaw(name, { ...args, user_intent: userIntent });
  return JSON.parse(parts.join('')) as T;
}

/** Like callTool, but for tools that return one JSON object per content item (e.g. get-assets). */
export async function callToolList<T = any>(name: string, args: Record<string, unknown>, userIntent: string): Promise<T[]> {
  const parts = await callToolRaw(name, { ...args, user_intent: userIntent });
  return parts.flatMap((part) => parseConcatenatedJson(part) as T[]);
}

/** Parses text holding one or more JSON objects back to back ("{...}{...}"). */
export function parseConcatenatedJson(text: string): unknown[] {
  const values: unknown[] = [];
  let depth = 0;
  let start = -1;
  let inString = false;
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (inString) {
      if (ch === '\\') i++;
      else if (ch === '"') inString = false;
    } else if (ch === '"') inString = true;
    else if (ch === '{' || ch === '[') {
      if (depth++ === 0) start = i;
    } else if (ch === '}' || ch === ']') {
      if (--depth === 0) values.push(JSON.parse(text.slice(start, i + 1)));
    }
  }
  return values;
}
