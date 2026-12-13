import type { Env } from './types';

export function constantTimeEqual(a: string, b: string): boolean {
  const encoder = new TextEncoder();
  const aBytes = encoder.encode(a);
  const bBytes = encoder.encode(b);
  const maxLen = Math.max(aBytes.length, bBytes.length);
  let diff = aBytes.length ^ bBytes.length;

  for (let i = 0; i < maxLen; i += 1) {
    const aByte = i < aBytes.length ? aBytes[i] : 0;
    const bByte = i < bBytes.length ? bBytes[i] : 0;
    diff |= aByte ^ bByte;
  }

  return diff === 0;
}

export function isAccessProtected(env: Env): boolean {
  return Boolean(env.WORKBENCH_ACCESS_KEY && env.WORKBENCH_ACCESS_KEY.trim().length > 0);
}

export function isAuthorizedRequest(request: Request, env: Env): boolean {
  const expected = env.WORKBENCH_ACCESS_KEY?.trim();
  if (!expected) {
    return true;
  }
  const provided = request.headers.get('X-Workbench-Key')?.trim() ?? '';
  if (!provided) {
    return false;
  }
  return constantTimeEqual(provided, expected);
}
