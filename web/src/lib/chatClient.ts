import type { ClientMessage, ServerMessage } from "../types/protocol";
import { PROTOCOL_VERSION } from "../types/protocol";

export type ChatConnectionStatus = "connecting" | "connected" | "reconnecting";

export type ChatClientCallbacks = {
  onMessage: (message: ServerMessage) => void;
  onStatus: (status: ChatConnectionStatus) => void;
  onError: (message: string) => void;
};

export type ChatSocket = {
  readyState: number;
  onopen: ((event: Event) => void) | null;
  onmessage: ((event: MessageEvent<string>) => void) | null;
  onerror: ((event: Event) => void) | null;
  onclose: ((event: CloseEvent) => void) | null;
  send: (data: string) => void;
  close: (code?: number, reason?: string) => void;
};

export class ChatWebSocketClient {
  private socket: ChatSocket | null = null;
  private reconnectTimer: number | undefined;
  private stableTimer: number | undefined;
  private typingStopTimer: number | undefined;
  private closed = false;
  private attempts = 0;
  private lastTypingAt = 0;
  private currentRoom: string;

  constructor(
    private readonly url: string,
    private readonly nickname: string,
    initialRoom: string,
    private readonly callbacks: ChatClientCallbacks,
    private readonly socketFactory: (url: string) => ChatSocket = (target) =>
      new WebSocket(target),
  ) {
    this.currentRoom = initialRoom;
  }

  connect(): void {
    if (this.closed) return;
    this.callbacks.onStatus(this.attempts === 0 ? "connecting" : "reconnecting");
    const socket = this.socketFactory(this.url);
    this.socket = socket;
    socket.onopen = () => {
      if (this.closed || socket !== this.socket) return;
      this.sendRaw({
        type: "hello",
        protocol: PROTOCOL_VERSION,
        nickname: this.nickname,
      });
    };
    socket.onmessage = (event: MessageEvent<string>) => {
      if (typeof event.data !== "string") {
        this.callbacks.onError("The server sent a non-text protocol frame.");
        return;
      }
      let message: unknown;
      try {
        message = JSON.parse(event.data);
      } catch {
        this.callbacks.onError("The server sent malformed JSON.");
        return;
      }
      if (!isServerMessage(message)) {
        this.callbacks.onError("The server sent an unknown protocol message.");
        return;
      }
      if (message.type === "welcome") {
        if (this.stableTimer !== undefined) window.clearTimeout(this.stableTimer);
        this.stableTimer = window.setTimeout(() => {
          this.attempts = 0;
          this.stableTimer = undefined;
        }, 30_000);
        this.callbacks.onStatus("connected");
        if (this.currentRoom !== "general") {
          this.send({ type: "join", room: this.currentRoom });
        }
        this.send({ type: "list_rooms" });
        this.send({ type: "list_users", room: this.currentRoom });
      }
      this.callbacks.onMessage(message);
      if (message.type === "kicked") this.close();
    };
    socket.onerror = () => {
      this.callbacks.onError("The chat connection encountered a network error.");
    };
    socket.onclose = () => {
      if (this.stableTimer !== undefined) {
        window.clearTimeout(this.stableTimer);
        this.stableTimer = undefined;
      }
      if (this.closed) return;
      this.callbacks.onStatus("reconnecting");
      this.scheduleReconnect();
    };
  }

  send(message: ClientMessage): boolean {
    if (message.type === "join") this.currentRoom = message.room;
    return this.sendRaw(message);
  }

  sendTyping(isTyping: boolean): boolean {
    const now = Date.now();
    const remaining = 1000 - (now - this.lastTypingAt);
    if (remaining > 0) {
      if (isTyping) return false;
      if (this.typingStopTimer !== undefined) {
        window.clearTimeout(this.typingStopTimer);
      }
      this.typingStopTimer = window.setTimeout(() => {
        this.typingStopTimer = undefined;
        this.lastTypingAt = Date.now();
        this.sendRaw({
          type: "typing",
          room: this.currentRoom,
          is_typing: false,
        });
      }, remaining);
      return true;
    }
    this.lastTypingAt = now;
    return this.send({ type: "typing", room: this.currentRoom, is_typing: isTyping });
  }

  setRoom(room: string): void {
    this.currentRoom = room;
  }

  close(): void {
    this.closed = true;
    if (this.reconnectTimer !== undefined) window.clearTimeout(this.reconnectTimer);
    if (this.stableTimer !== undefined) window.clearTimeout(this.stableTimer);
    if (this.typingStopTimer !== undefined) window.clearTimeout(this.typingStopTimer);
    this.socket?.close(1000, "client closed");
    this.socket = null;
  }

  private sendRaw(message: ClientMessage): boolean {
    if (!this.socket || this.socket.readyState !== 1) return false;
    this.socket.send(JSON.stringify(message));
    return true;
  }

  private scheduleReconnect(): void {
    if (this.closed || this.reconnectTimer !== undefined) return;
    const delay = Math.min(1000 * 2 ** this.attempts, 30_000);
    this.attempts = Math.min(this.attempts + 1, 5);
    this.reconnectTimer = window.setTimeout(() => {
      this.reconnectTimer = undefined;
      this.connect();
    }, delay);
  }
}

function isServerMessage(value: unknown): value is ServerMessage {
  if (!value || typeof value !== "object" || !("type" in value)) return false;
  return [
    "welcome",
    "message",
    "system",
    "user_joined",
    "user_left",
    "nick_changed",
    "rooms",
    "users",
    "error",
    "kicked",
    "announcement",
    "pong",
    "typing",
  ].includes(String(value.type));
}
