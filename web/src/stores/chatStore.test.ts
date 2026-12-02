import { beforeEach, describe, expect, it } from "vitest";

import { useChatStore } from "./chatStore";

describe("chat store", () => {
  beforeEach(() => useChatStore.getState().reset());

  it("switches rooms, clears unread state, and tracks incoming messages", () => {
    const store = useChatStore.getState();
    store.setNickname("Ada");
    store.receive({
      type: "message",
      id: "message-1",
      room: "design",
      from: "Lin",
      text: "A new idea",
      ts: "2026-12-01T10:00:00Z",
    });
    expect(useChatStore.getState().unread.design).toBe(1);
    useChatStore.getState().selectRoom("design");
    expect(useChatStore.getState().unread.design).toBe(0);
    expect(useChatStore.getState().messages[0]?.text).toBe("A new idea");
  });

  it("tracks typing indicators and kick state", () => {
    const store = useChatStore.getState();
    store.receive({
      type: "typing",
      room: "general",
      nickname: "Lin",
      is_typing: true,
    });
    expect(useChatStore.getState().typingUsers.general).toEqual(["Lin"]);
    store.receive({ type: "kicked", reason: "moderation" });
    expect(useChatStore.getState().connection).toBe("kicked");
    expect(useChatStore.getState().kickedReason).toBe("moderation");
  });
});
