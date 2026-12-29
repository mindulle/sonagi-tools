export interface NewsInboxIndexEntry {
  id: string;
  receivedAt: string;
  to: string;
  from: string;
  subject: string;
  snippet: string;
}

export interface NewsInboxItem extends NewsInboxIndexEntry {
  text: string;
  links: string[];
}

export interface KvPutOptions {
  expiration?: number;
  expirationTtl?: number;
  metadata?: unknown;
}

export interface KvStore {
  get(key: string, type?: 'text'): Promise<string | null>;
  get<T>(key: string, type: 'json'): Promise<T | null>;
  put(key: string, value: string, options?: KvPutOptions): Promise<void>;
}

export interface IncomingEmailMessage {
  readonly from: string;
  readonly to: string;
  readonly headers: {
    get(name: string): string | null;
  };
  readonly raw: ReadableStream<Uint8Array>;
  readonly rawSize?: number;
  forward(rcptTo: string, headers?: Headers): Promise<void>;
  setReject?(reason: string): void;
}

export interface WorkerExecutionContext {
  waitUntil(promise: Promise<unknown>): void;
  passThroughOnException(): void;
}

export interface Env {
  NEWS_INBOX: KvStore;
  NEWS_INBOX_TOKEN?: string;
  FORWARD_TO?: string;
}
