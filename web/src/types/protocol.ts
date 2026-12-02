export const PROTOCOL_VERSION = 2;

export type ClientMessage =
  | { type: "hello"; protocol: number; nickname: string }
  | { type: "join"; room: string }
  | { type: "leave"; room: string }
  | { type: "say"; room: string; text: string }
  | { type: "nick"; nickname: string }
  | { type: "list_rooms" }
  | { type: "list_users"; room: string }
  | { type: "ping" }
  | { type: "typing"; room: string; is_typing: boolean };

export type ServerMessage =
  | {
      type: "welcome";
      user_id: string;
      protocol: number;
      motd: string;
    }
  | {
      type: "message";
      id: string;
      room: string;
      from: string;
      text: string;
      ts: string;
    }
  | { type: "system"; room: string | null; text: string; ts: string }
  | { type: "user_joined"; room: string; nickname: string }
  | { type: "user_left"; room: string; nickname: string }
  | { type: "nick_changed"; old: string; new: string }
  | { type: "rooms"; rooms: string[] }
  | { type: "users"; room: string; users: string[] }
  | { type: "error"; code: string; message: string }
  | { type: "kicked"; reason: string }
  | { type: "announcement"; text: string; ts: string }
  | { type: "pong" }
  | {
      type: "typing";
      room: string;
      nickname: string;
      is_typing: boolean;
    };

export type ChatEntry = {
  id: string;
  room: string;
  from: string;
  text: string;
  ts: string;
  kind: "message" | "system" | "announcement";
};
