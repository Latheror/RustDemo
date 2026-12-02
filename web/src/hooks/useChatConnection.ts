import { useCallback, useEffect, useRef } from "react";

import { ChatWebSocketClient } from "../lib/chatClient";
import { useChatStore } from "../stores/chatStore";
import type { ClientMessage } from "../types/protocol";

export function useChatConnection(nickname: string | null) {
  const clientRef = useRef<ChatWebSocketClient | null>(null);
  const activeRoom = useChatStore((state) => state.activeRoom);

  useEffect(() => {
    if (!nickname) return;
    const protocol = window.location.protocol === "https:" ? "wss:" : "ws:";
    const typingTimers = new Map<string, number>();
    const client = new ChatWebSocketClient(
      `${protocol}//${window.location.host}/ws`,
      nickname,
      useChatStore.getState().activeRoom,
      {
        onMessage: (message) => {
          useChatStore.getState().receive(message);
          if (message.type === "typing") {
            const key = `${message.room}:${message.nickname}`;
            const store = useChatStore.getState();
            if (message.is_typing) {
              const prior = typingTimers.get(key);
              if (prior !== undefined) window.clearTimeout(prior);
              typingTimers.set(
                key,
                window.setTimeout(() => {
                  useChatStore
                    .getState()
                    .setTyping(message.room, message.nickname, false);
                  typingTimers.delete(key);
                }, 3500),
              );
            } else {
              const prior = typingTimers.get(key);
              if (prior !== undefined) window.clearTimeout(prior);
              typingTimers.delete(key);
              store.setTyping(message.room, message.nickname, false);
            }
          }
        },
        onStatus: (status) => {
          useChatStore.getState().setConnection(status);
        },
        onError: (message) => {
          useChatStore.getState().showToast("error", message);
        },
      },
    );
    clientRef.current = client;
    client.connect();
    return () => {
      client.close();
      for (const timer of typingTimers.values()) window.clearTimeout(timer);
      typingTimers.clear();
      if (clientRef.current === client) clientRef.current = null;
    };
  }, [nickname]);

  useEffect(() => {
    clientRef.current?.setRoom(activeRoom);
  }, [activeRoom]);

  const send = useCallback((message: ClientMessage) => {
    return clientRef.current?.send(message) ?? false;
  }, []);

  const typing = useCallback((isTyping: boolean) => {
    return clientRef.current?.sendTyping(isTyping) ?? false;
  }, []);

  return { send, typing };
}
