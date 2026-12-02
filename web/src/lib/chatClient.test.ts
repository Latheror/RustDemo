import { afterEach, describe, expect, it, vi } from "vitest";

import { ChatWebSocketClient, type ChatSocket } from "./chatClient";
import type { ServerMessage } from "../types/protocol";

class FakeSocket implements ChatSocket {
  readyState = 0;
  onopen: ChatSocket["onopen"] = null;
  onmessage: ChatSocket["onmessage"] = null;
  onerror: ChatSocket["onerror"] = null;
  onclose: ChatSocket["onclose"] = null;
  sent: string[] = [];

  send(value: string) {
    this.sent.push(value);
  }

  close(code = 1000, reason = "") {
    this.readyState = 3;
    this.onclose?.(new CloseEvent("close", { code, reason }));
  }

  open() {
    this.readyState = 1;
    this.onopen?.(new Event("open"));
  }

  receive(message: ServerMessage) {
    this.onmessage?.(new MessageEvent("message", { data: JSON.stringify(message) }));
  }
}

describe("ChatWebSocketClient", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("sends the versioned hello, joins the active room, and rate-limits typing", () => {
    vi.useFakeTimers();
    const socket = new FakeSocket();
    const onMessage = vi.fn();
    const client = new ChatWebSocketClient(
      "ws://localhost/ws",
      "Ada",
      "design",
      { onMessage, onStatus: vi.fn(), onError: vi.fn() },
      () => socket,
    );
    client.connect();
    socket.open();
    expect(JSON.parse(socket.sent[0] ?? "{}")).toMatchObject({
      type: "hello",
      protocol: 2,
      nickname: "Ada",
    });

    socket.receive({
      type: "welcome",
      user_id: "user-1",
      protocol: 2,
      motd: "Welcome",
    });
    expect(socket.sent.map((message) => JSON.parse(message).type)).toEqual([
      "hello",
      "join",
      "list_rooms",
      "list_users",
    ]);

    expect(client.sendTyping(true)).toBe(true);
    expect(client.sendTyping(false)).toBe(true);
    expect(
      socket.sent.filter((message) => JSON.parse(message).type === "typing"),
    ).toHaveLength(1);
    vi.advanceTimersByTime(1000);
    expect(
      socket.sent.filter((message) => JSON.parse(message).type === "typing"),
    ).toHaveLength(2);
    expect(onMessage).toHaveBeenCalledTimes(1);
    client.close();
  });

  it("reconnects with exponential backoff and stops after close()", () => {
    vi.useFakeTimers();
    const sockets: FakeSocket[] = [];
    const onStatus = vi.fn();
    const client = new ChatWebSocketClient(
      "ws://localhost/ws",
      "Ada",
      "general",
      { onMessage: vi.fn(), onStatus, onError: vi.fn() },
      () => {
        const socket = new FakeSocket();
        sockets.push(socket);
        return socket;
      },
    );
    client.connect();
    sockets[0]?.close(1006, "offline");
    expect(onStatus).toHaveBeenLastCalledWith("reconnecting");
    vi.advanceTimersByTime(1000);
    expect(sockets).toHaveLength(2);
    sockets[1]?.close(1006, "still offline");
    vi.advanceTimersByTime(1999);
    expect(sockets).toHaveLength(2);
    vi.advanceTimersByTime(1);
    expect(sockets).toHaveLength(3);
    client.close();
    vi.advanceTimersByTime(30_000);
    expect(sockets).toHaveLength(3);
  });
});
