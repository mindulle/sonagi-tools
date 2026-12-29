const utf8Encoder = new TextEncoder();

interface TimingSafeCapable {
  timingSafeEqual: (a: ArrayBuffer | ArrayBufferView, b: ArrayBuffer | ArrayBufferView) => boolean;
}

function hasTimingSafeEqual(subtle: object): subtle is TimingSafeCapable {
  return (
    'timingSafeEqual' in subtle &&
    typeof (subtle as { timingSafeEqual?: unknown }).timingSafeEqual === 'function'
  );
}

export async function constantTimeEqual(a: string, b: string): Promise<boolean> {
  const [digestA, digestB] = await Promise.all([
    crypto.subtle.digest('SHA-256', utf8Encoder.encode(a)),
    crypto.subtle.digest('SHA-256', utf8Encoder.encode(b)),
  ]);

  if (hasTimingSafeEqual(crypto.subtle)) {
    return crypto.subtle.timingSafeEqual(digestA, digestB);
  }

  const viewA = new Uint8Array(digestA);
  const viewB = new Uint8Array(digestB);
  if (viewA.length !== viewB.length) {
    return false;
  }

  let diff = 0;
  for (let i = 0; i < viewA.length; i += 1) {
    diff |= viewA[i] ^ viewB[i];
  }
  return diff === 0;
}

export async function isAuthorizedRequest(
  request: Request,
  expectedToken: string | undefined
): Promise<boolean> {
  if (!expectedToken || expectedToken.trim().length === 0) {
    return false;
  }

  const authHeader = request.headers.get('authorization');
  if (!authHeader) {
    return false;
  }

  const match = /^Bearer\s+(.+)$/i.exec(authHeader.trim());
  if (!match || !match[1]) {
    return false;
  }

  return constantTimeEqual(match[1], expectedToken);
}
