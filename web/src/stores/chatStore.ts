import { create } from "zustand";

import type { ChatEntry, ServerMessage } from "../types/protocol";

export type ConnectionState = "connecting" | "connected" | "reconnecting" | "kicked";
export type ThemeChoice = "system" | "light" | "dark";
export type ToastKind = "info" | "success" | "error";
export type ToastMessage = { id: number; kind: ToastKind; text: string };

type ChatState = {
  nickname: string | null;
  activeRoom: string;
  rooms: string[];
  users: string[];
  messages: ChatEntry[];
  unread: Record<string, number>;
  typingUsers: Record<string, string[]>;
  connection: ConnectionState;
  kickedReason: string | null;
  theme: ThemeChoice;
  toast: ToastMessage | null;
  setNickname: (nickname: string) => void;
  setConnection: (connection: ConnectionState) => void;
  selectRoom: (room: string) => void;
  createRoom: (room: string) => void;
  setRooms: (rooms: string[]) => void;
  setUsers: (room: string, users: string[]) => void;
  setTyping: (room: string, nickname: string, isTyping: boolean) => void;
  receive: (message: ServerMessage) => void;
  setTheme: (theme: ThemeChoice) => void;
  showToast: (kind: ToastKind, text: string) => void;
  dismissToast: () => void;
  reset: () => void;
};

const initialState = {
  nickname: null,
  activeRoom: "general",
  rooms: ["general"],
  users: [],
  messages: [],
  unread: {},
  typingUsers: {},
  connection: "connecting" as ConnectionState,
  kickedReason: null,
  theme: "system" as ThemeChoice,
  toast: null,
};

let nextToastId = 0;

function appendMessage(messages: ChatEntry[], message: ChatEntry): ChatEntry[] {
  return [...messages, message].slice(-2000);
}

export const useChatStore = create<ChatState>((set, get) => ({
  ...initialState,
  setNickname: (nickname) => set({ nickname }),
  setConnection: (connection) => set({ connection }),
  selectRoom: (room) => {
    set((state) => ({
      activeRoom: room,
      unread: { ...state.unread, [room]: 0 },
      users: [],
      rooms: state.rooms.includes(room) ? state.rooms : [...state.rooms, room].sort(),
    }));
  },
  createRoom: (room) =>
    set((state) => ({
      rooms: state.rooms.includes(room) ? state.rooms : [...state.rooms, room].sort(),
      activeRoom: room,
      users: [],
    })),
  setRooms: (rooms) =>
    set((state) => ({
      rooms: [...new Set([...rooms, state.activeRoom])].sort(),
    })),
  setUsers: (room, users) => {
    if (get().activeRoom === room) set({ users: [...new Set(users)].sort() });
  },
  setTyping: (room, nickname, isTyping) =>
    set((state) => {
      const current = state.typingUsers[room] ?? [];
      const next = isTyping
        ? current.includes(nickname)
          ? current
          : [...current, nickname]
        : current.filter((user) => user !== nickname);
      return { typingUsers: { ...state.typingUsers, [room]: next } };
    }),
  receive: (message) => {
    switch (message.type) {
      case "welcome":
        set({ connection: "connected" });
        if (message.motd) get().showToast("info", message.motd);
        break;
      case "message":
        set((state) => ({
          messages: appendMessage(state.messages, {
            id: message.id,
            room: message.room,
            from: message.from,
            text: message.text,
            ts: message.ts,
            kind: "message",
          }),
          unread:
            message.room !== state.activeRoom
              ? {
                  ...state.unread,
                  [message.room]: (state.unread[message.room] ?? 0) + 1,
                }
              : state.unread,
        }));
        break;
      case "system":
        set((state) => ({
          messages: appendMessage(state.messages, {
            id: crypto.randomUUID(),
            room: message.room ?? state.activeRoom,
            from: "system",
            text: message.text,
            ts: message.ts,
            kind: "system",
          }),
        }));
        break;
      case "user_joined":
        if (get().activeRoom === message.room) {
          set((state) => ({
            users: [...new Set([...state.users, message.nickname])].sort(),
          }));
        }
        break;
      case "user_left":
        if (get().activeRoom === message.room) {
          set((state) => ({
            users: state.users.filter((user) => user !== message.nickname),
          }));
        }
        break;
      case "nick_changed":
        set((state) => ({
          nickname: state.nickname === message.old ? message.new : state.nickname,
          users: state.users
            .map((user) => (user === message.old ? message.new : user))
            .sort(),
        }));
        break;
      case "rooms":
        get().setRooms(message.rooms);
        break;
      case "users":
        get().setUsers(message.room, message.users);
        break;
      case "error":
        get().showToast(
          "error",
          message.code === "rate_limited"
            ? "You’re sending messages too quickly. Try again in a moment."
            : message.message,
        );
        break;
      case "kicked":
        set({ connection: "kicked", kickedReason: message.reason });
        break;
      case "announcement":
        set((state) => ({
          messages: appendMessage(state.messages, {
            id: crypto.randomUUID(),
            room: state.activeRoom,
            from: "RustChat admin",
            text: message.text,
            ts: message.ts,
            kind: "announcement",
          }),
        }));
        break;
      case "typing":
        get().setTyping(message.room, message.nickname, message.is_typing);
        break;
      case "pong":
        break;
      default:
        break;
    }
  },
  setTheme: (theme) => set({ theme }),
  showToast: (kind, text) => set({ toast: { id: ++nextToastId, kind, text } }),
  dismissToast: () => set({ toast: null }),
  reset: () => set(initialState),
}));

export function selectRoomMessages(state: ChatState, room: string): ChatEntry[] {
  return state.messages.filter((message) => message.room === room);
}
