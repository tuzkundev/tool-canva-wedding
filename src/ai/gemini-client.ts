import { GoogleGenAI } from '@google/genai';
import { config } from '../config.ts';

export type GeminiInput = Array<{ type: 'text'; text: string } | { type: 'image'; data: string; mime_type: string }>;

let client: GoogleGenAI | null = null;
const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const OVERLOAD_RETRY_DELAYS_MS = [3000];
// Photo classification with ~40 thumbnails can take a while; past this we treat the model as unavailable.
const REQUEST_TIMEOUT_MS = 90_000;

class GeminiTimeoutError extends Error {}

/** Text of the interaction's model output (SDK convenience getter, falling back to the raw steps). */
function outputText(interaction: any): string {
  if (typeof interaction?.output_text === 'string') return interaction.output_text;
  return (interaction?.steps ?? [])
    .filter((step: any) => step.type === 'model_output')
    .flatMap((step: any) => step.content ?? [])
    .filter((part: any) => part.type === 'text')
    .map((part: any) => part.text)
    .join('');
}

const isOverloaded = (error: any) => error instanceof GeminiTimeoutError || error?.status === 503 || /\b503\b|high demand|overloaded|UNAVAILABLE/i.test(String(error?.message ?? error));
const isQuota = (error: any) => error?.status === 429 || /\b429\b|RESOURCE_EXHAUSTED|quota/i.test(String(error?.message ?? error));

export const isGeminiConfigured = () => Boolean(config.gemini.apiKey);

async function callModel(model: string, input: GeminiInput, schema: object): Promise<string> {
  // The Interactions API (text/image inputs, JSON response_format) is served on v1beta.
  client ??= new GoogleGenAI({ apiKey: config.gemini.apiKey, apiVersion: 'v1beta' });
  const request = client.interactions.create({
    model,
    input,
    response_format: { type: 'text', mime_type: 'application/json', schema },
  } as any);
  let timer: ReturnType<typeof setTimeout> | undefined;
  const timeout = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new GeminiTimeoutError(`${model} không trả lời sau ${REQUEST_TIMEOUT_MS / 1000}s`)), REQUEST_TIMEOUT_MS);
  });
  try {
    return outputText(await Promise.race([request, timeout]));
  } finally {
    clearTimeout(timer);
  }
}

/**
 * Sends one request to Gemini and returns the parsed JSON object that matches `schema`.
 * Temporary overloads (503) are retried, then the fallback model is tried.
 */
export async function generateJson<T>(input: GeminiInput, schema: object): Promise<T> {
  if (!isGeminiConfigured()) throw new Error('Chưa có GEMINI_API_KEY trong file .env.');
  const models = [...new Set([config.gemini.model, config.gemini.fallbackModel].filter(Boolean))];
  let lastError: any;
  for (const model of models) {
    for (let attempt = 0; attempt <= OVERLOAD_RETRY_DELAYS_MS.length; attempt++) {
      try {
        return JSON.parse((await callModel(model, input, schema)) || '{}') as T;
      } catch (error: any) {
        lastError = error;
        if (error instanceof SyntaxError) throw new Error('Gemini trả về dữ liệu không đọc được. Hãy thử lại.');
        if (isQuota(error)) {
          throw new Error('Gemini báo hết lượt gọi của gói miễn phí. Đợi khoảng một phút rồi thử lại, hoặc kiểm tra hạn mức trong Google AI Studio.');
        }
        if (!isOverloaded(error)) throw new Error(`Gemini lỗi: ${String(error?.message ?? error)}`);
        if (error instanceof GeminiTimeoutError) break; // a slow model will not get faster on retry; try the next one
        if (attempt < OVERLOAD_RETRY_DELAYS_MS.length) await sleep(OVERLOAD_RETRY_DELAYS_MS[attempt]);
      }
    }
  }
  throw new Error(`Gemini đang quá tải (${models.join(', ')}). Đợi vài phút rồi bấm lại. Chi tiết: ${String(lastError?.message ?? lastError).slice(0, 200)}`);
}
