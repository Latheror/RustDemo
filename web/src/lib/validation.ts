import type { ChatEntry } from "../types/protocol";

export function validateNickname(value: string): string | null {
  const nickname = value.trim();
  if ([...nickname].length < 2 || [...nickname].length > 24) {
    return "Choose a nickname between 2 and 24 characters.";
  }
  if (!/^[A-Za-z0-9_-]+$/.test(nickname)) {
    return "Use only letters, numbers, underscores, and hyphens.";
  }
  return null;
}

export function validateRoom(value: string): string | null {
  const room = value.trim();
  if ([...room].length < 1 || [...room].length > 32) {
    return "Room names must be between 1 and 32 characters.";
  }
  if (!/^[a-z0-9_-]+$/.test(room)) {
    return "Use lowercase letters, numbers, underscores, and hyphens.";
  }
  return null;
}

export function validateMessage(value: string): string | null {
  const message = value.trim();
  if ([...message].length === 0 || [...message].length > 2000) {
    return "Messages must contain between 1 and 2000 characters.";
  }
  if ([...message].some((character) => /\p{Cc}/u.test(character))) {
    return "Messages cannot contain control characters.";
  }
  return null;
}

export type InlineToken =
  | { kind: "text"; value: string }
  | { kind: "bold" | "italic" | "code"; value: string }
  | { kind: "link"; value: string; href: string };

const MARKDOWN_PATTERN =
  /\*\*([^*]+)\*\*|\*([^*]+)\*|`([^`]+)`|\[([^\]]+)\]\(([^)\s]+)\)|(https?:\/\/[^\s<]+)/g;

function safeHref(value: string): string | null {
  try {
    const url = new URL(value);
    return url.protocol === "http:" || url.protocol === "https:" ? url.href : null;
  } catch {
    return null;
  }
}

export function parseInlineMarkdown(source: string): InlineToken[] {
  const tokens: InlineToken[] = [];
  let cursor = 0;
  for (const match of source.matchAll(MARKDOWN_PATTERN)) {
    const index = match.index;
    if (index > cursor) {
      tokens.push({ kind: "text", value: source.slice(cursor, index) });
    }
    if (match[1]) {
      tokens.push({ kind: "bold", value: match[1] });
    } else if (match[2]) {
      tokens.push({ kind: "italic", value: match[2] });
    } else if (match[3]) {
      tokens.push({ kind: "code", value: match[3] });
    } else if (match[4] && match[5]) {
      const href = safeHref(match[5]);
      tokens.push(
        href
          ? { kind: "link", value: match[4], href }
          : { kind: "text", value: match[0] },
      );
    } else if (match[6]) {
      const href = safeHref(match[6]);
      tokens.push(
        href
          ? { kind: "link", value: match[6], href }
          : { kind: "text", value: match[6] },
      );
    }
    cursor = index + match[0].length;
  }
  if (cursor < source.length) {
    tokens.push({ kind: "text", value: source.slice(cursor) });
  }
  return tokens;
}

export type MessageGroup =
  | { kind: "day"; key: string; label: string }
  | { kind: "message"; message: ChatEntry; grouped: boolean };

function dayKey(timestamp: string): { key: string; label: string } {
  const date = new Date(timestamp);
  if (Number.isNaN(date.getTime())) return { key: "unknown", label: "Earlier" };
  return {
    key: `${date.getFullYear()}-${date.getMonth()}-${date.getDate()}`,
    label: date.toLocaleDateString(undefined, {
      weekday: "long",
      month: "long",
      day: "numeric",
    }),
  };
}

export function groupMessages(messages: ChatEntry[]): MessageGroup[] {
  const groups: MessageGroup[] = [];
  let previous: ChatEntry | undefined;
  let previousDay = "";
  for (const message of messages) {
    const day = dayKey(message.ts);
    if (day.key !== previousDay) {
      groups.push({ kind: "day", key: day.key, label: day.label });
      previousDay = day.key;
      previous = undefined;
    }
    const currentTime = new Date(message.ts).getTime();
    const previousTime = previous ? new Date(previous.ts).getTime() : Number.NaN;
    const grouped =
      message.kind === "message" &&
      previous?.kind === "message" &&
      previous.from === message.from &&
      Number.isFinite(currentTime) &&
      Number.isFinite(previousTime) &&
      currentTime - previousTime < 5 * 60 * 1000;
    groups.push({ kind: "message", message, grouped });
    previous = message;
  }
  return groups;
}

export function avatarPalette(nickname: string): number {
  let hash = 0;
  for (const character of nickname.toLowerCase()) {
    hash = (hash * 31 + character.codePointAt(0)!) >>> 0;
  }
  return hash % 8;
}

export function initials(nickname: string): string {
  const parts = nickname
    .trim()
    .split(/[\s_-]+/)
    .filter(Boolean);
  return (
    parts.length > 1
      ? `${parts[0]?.[0] ?? ""}${parts[1]?.[0] ?? ""}`
      : [...(parts[0] ?? "??")].slice(0, 2).join("")
  ).toUpperCase();
}
