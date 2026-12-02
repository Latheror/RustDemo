export type AdminStats = {
  uptime_seconds: number;
  connected_users: number;
  active_rooms: number;
  total_messages: number;
  messages_per_minute: number;
  connection_peak: number;
  bytes_exchanged: number;
  version: string;
};

export type AdminUser = {
  id: string;
  nickname: string;
  ip: string | null;
  connected_at: string;
  rooms: string[];
  message_count: number;
};

export type AdminRoom = {
  name: string;
  user_count: number;
  message_count: number;
};

export type ConnectionRecord = {
  user_id: string;
  nickname: string;
  ip: string | null;
  connected_at: string;
  disconnected_at: string | null;
  duration_seconds: number | null;
};

export type AdminEvent = {
  kind: string;
  data: Record<string, unknown>;
  ts: string;
};

export class AdminApiError extends Error {
  constructor(
    message: string,
    readonly status: number,
    readonly code?: string,
  ) {
    super(message);
    this.name = "AdminApiError";
  }
}

export async function adminRequest<T>(
  token: string,
  path: string,
  init: RequestInit = {},
): Promise<T> {
  const headers = new Headers(init.headers);
  headers.set("Authorization", `Bearer ${token}`);
  if (init.body) headers.set("Content-Type", "application/json");
  const response = await fetch(path, { ...init, headers });
  if (!response.ok) {
    let message = `Request failed (${response.status})`;
    let code: string | undefined;
    try {
      const body: unknown = await response.json();
      if (isRecord(body) && isRecord(body.error)) {
        if (typeof body.error.message === "string") message = body.error.message;
        if (typeof body.error.code === "string") code = body.error.code;
      }
    } catch {
      message = `Request failed (${response.status})`;
    }
    throw new AdminApiError(message, response.status, code);
  }
  if (response.status === 204) return undefined as T;
  return (await response.json()) as T;
}

export async function* readAdminEvents(
  token: string,
  signal: AbortSignal,
): AsyncGenerator<AdminEvent> {
  const response = await fetch("/api/admin/events", {
    headers: { Authorization: `Bearer ${token}` },
    signal,
  });
  if (!response.ok || !response.body) {
    throw new AdminApiError(
      `The event stream failed (${response.status}).`,
      response.status,
    );
  }
  const reader = response.body.getReader();
  const decoder = new TextDecoder();
  let buffer = "";
  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) return;
      buffer += decoder.decode(value, { stream: true });
      let boundary = buffer.indexOf("\n\n");
      while (boundary >= 0) {
        const block = buffer.slice(0, boundary).replaceAll("\r", "");
        buffer = buffer.slice(boundary + 2);
        const event = parseEventBlock(block);
        if (event) yield event;
        boundary = buffer.indexOf("\n\n");
      }
    }
  } finally {
    reader.releaseLock();
  }
}

function parseEventBlock(block: string): AdminEvent | null {
  const data = block
    .split("\n")
    .filter((line) => line.startsWith("data:"))
    .map((line) => line.slice(5).trimStart())
    .join("\n");
  if (!data) return null;
  const value: unknown = JSON.parse(data);
  if (!isRecord(value) || typeof value.kind !== "string" || !isRecord(value.data)) {
    return null;
  }
  return {
    kind: value.kind,
    data: value.data,
    ts: typeof value.ts === "string" ? value.ts : new Date().toISOString(),
  };
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}
