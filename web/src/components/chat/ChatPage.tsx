import {
  ArrowDown,
  ArrowLeft,
  Command,
  Hash,
  Menu,
  MessageCircle,
  PanelRight,
  Plus,
  Send,
  ShieldCheck,
  Smile,
  Sparkles,
  Users,
  X,
} from "lucide-react";
import {
  type FormEvent,
  type KeyboardEvent,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { Link } from "react-router-dom";

import { Avatar } from "../Avatar";
import { NicknameScreen } from "../NicknameScreen";
import { RichText } from "../RichText";
import { ThemeToggle } from "../ThemeToggle";
import { useChatConnection } from "../../hooks/useChatConnection";
import {
  groupMessages,
  validateMessage,
  validateNickname,
  validateRoom,
} from "../../lib/validation";
import { useChatStore } from "../../stores/chatStore";
import type { ChatEntry } from "../../types/protocol";

const emojis = ["✨", "🙌", "💡", "💜", "🎉", "👀"];
const noTypingUsers: string[] = [];
const commands = [
  { command: "/join", detail: "Join or create a room" },
  { command: "/leave", detail: "Leave the current room" },
  { command: "/nick", detail: "Change your display name" },
  { command: "/rooms", detail: "List available rooms" },
  { command: "/users", detail: "List people in this room" },
];

export function ChatPage() {
  const nickname = useChatStore((state) => state.nickname);
  const activeRoom = useChatStore((state) => state.activeRoom);
  const rooms = useChatStore((state) => state.rooms);
  const users = useChatStore((state) => state.users);
  const allMessages = useChatStore((state) => state.messages);
  const unread = useChatStore((state) => state.unread);
  const typingUsers =
    useChatStore((state) => state.typingUsers[activeRoom]) ?? noTypingUsers;
  const connection = useChatStore((state) => state.connection);
  const kickedReason = useChatStore((state) => state.kickedReason);
  const setNickname = useChatStore((state) => state.setNickname);
  const selectRoom = useChatStore((state) => state.selectRoom);
  const createRoom = useChatStore((state) => state.createRoom);
  const showToast = useChatStore((state) => state.showToast);
  const { send, typing } = useChatConnection(nickname);

  const [draft, setDraft] = useState("");
  const [emojiOpen, setEmojiOpen] = useState(false);
  const [roomDialogOpen, setRoomDialogOpen] = useState(false);
  const [roomName, setRoomName] = useState("");
  const [roomError, setRoomError] = useState<string | null>(null);
  const [sidebarOpen, setSidebarOpen] = useState(false);
  const [membersOpen, setMembersOpen] = useState(false);
  const [compact, setCompact] = useState(
    () => window.matchMedia("(max-width: 1080px)").matches,
  );
  const [roomPickerOpen, setRoomPickerOpen] = useState(false);
  const [showNewMessages, setShowNewMessages] = useState(false);
  const messageScroll = useRef<HTMLDivElement>(null);
  const draftInput = useRef<HTMLTextAreaElement>(null);
  const keepScrollPinned = useRef(true);
  const typingTimer = useRef<number | undefined>(undefined);

  useEffect(() => {
    const media = window.matchMedia("(max-width: 1080px)");
    const updateCompact = () => {
      setCompact(media.matches);
      setMembersOpen(!media.matches);
    };
    updateCompact();
    media.addEventListener("change", updateCompact);
    return () => media.removeEventListener("change", updateCompact);
  }, []);

  const messages = useMemo(
    () => allMessages.filter((message) => message.room === activeRoom),
    [allMessages, activeRoom],
  );
  const groupedMessages = useMemo(() => groupMessages(messages), [messages]);
  const typingLabel = useMemo(() => {
    if (typingUsers.length === 0) return "";
    if (typingUsers.length === 1) return `${typingUsers[0]} is typing…`;
    if (typingUsers.length === 2)
      return `${typingUsers[0]} and ${typingUsers[1]} are typing…`;
    return `${typingUsers.length} people are typing…`;
  }, [typingUsers]);

  useEffect(() => {
    if (!keepScrollPinned.current) {
      setShowNewMessages(true);
      return;
    }
    messageScroll.current?.scrollTo({
      top: messageScroll.current.scrollHeight,
      behavior: "smooth",
    });
    setShowNewMessages(false);
  }, [messages.length]);

  useEffect(() => {
    function onKeyDown(event: globalThis.KeyboardEvent) {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setRoomPickerOpen(true);
      } else if (event.key === "Escape") {
        setRoomPickerOpen(false);
        setRoomDialogOpen(false);
        setEmojiOpen(false);
        setSidebarOpen(false);
        setMembersOpen(false);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  useEffect(
    () => () => {
      if (typingTimer.current !== undefined) window.clearTimeout(typingTimer.current);
    },
    [],
  );

  function enterChat(nextNickname: string) {
    if (validateNickname(nextNickname)) return;
    sessionStorage.setItem("rustchat-nickname", nextNickname);
    setNickname(nextNickname);
  }

  function switchRoom(room: string) {
    selectRoom(room);
    setSidebarOpen(false);
    setRoomPickerOpen(false);
    send({ type: "join", room });
    send({ type: "list_users", room });
  }

  function submitRoom(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const error = validateRoom(roomName);
    if (error) {
      setRoomError(error);
      return;
    }
    const room = roomName.trim();
    createRoom(room);
    send({ type: "join", room });
    send({ type: "list_users", room });
    setRoomName("");
    setRoomError(null);
    setRoomDialogOpen(false);
  }

  function appendDraft(value: string) {
    setDraft((current) => `${current}${value}`);
    requestAnimationFrame(() => draftInput.current?.focus());
  }

  function onDraftChange(value: string) {
    setDraft(value);
    typing(value.trim().length > 0);
    if (typingTimer.current !== undefined) window.clearTimeout(typingTimer.current);
    if (value.trim()) {
      typingTimer.current = window.setTimeout(() => typing(false), 2300);
    }
  }

  function sendCommand(commandText: string): boolean {
    const [command, ...args] = commandText.trim().split(/\s+/);
    switch (command?.toLowerCase()) {
      case "/join": {
        const room = args[0] ?? "";
        const error = validateRoom(room);
        if (error) {
          showToast("error", args.length ? error : "Usage: /join <room>");
          return false;
        }
        switchRoom(room);
        return true;
      }
      case "/leave": {
        const room = args[0] ?? activeRoom;
        if (!rooms.includes(room)) {
          showToast("error", "You are not in that room.");
          return false;
        }
        if (room === activeRoom && rooms.length < 2) {
          showToast("error", "You need to stay in at least one room.");
          return false;
        }
        send({ type: "leave", room });
        if (room === activeRoom) {
          const nextRoom = rooms.find((item) => item !== room) ?? "general";
          selectRoom(nextRoom);
          send({ type: "join", room: nextRoom });
          send({ type: "list_users", room: nextRoom });
        }
        return true;
      }
      case "/nick": {
        const nextNickname = args[0] ?? "";
        const error = validateNickname(nextNickname);
        if (error) {
          showToast("error", args.length ? error : "Usage: /nick <name>");
          return false;
        }
        send({ type: "nick", nickname: nextNickname });
        return true;
      }
      case "/rooms":
        send({ type: "list_rooms" });
        return true;
      case "/users":
        send({ type: "list_users", room: args[0] ?? activeRoom });
        return true;
      default:
        showToast(
          "error",
          "Unknown command. Try /join, /leave, /nick, /rooms, or /users.",
        );
        return false;
    }
  }

  function submitDraft() {
    const text = draft.trim();
    if (!text) return;
    let sent: boolean;
    if (text.startsWith("/")) {
      sent = sendCommand(text);
    } else {
      const error = validateMessage(text);
      if (error) {
        showToast("error", error);
        return;
      }
      sent = send({ type: "say", room: activeRoom, text });
    }
    if (sent) {
      setDraft("");
      typing(false);
      if (typingTimer.current !== undefined) window.clearTimeout(typingTimer.current);
      keepScrollPinned.current = true;
    }
  }

  function onComposerKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault();
      submitDraft();
    }
    if (event.key === "ArrowUp" && !draft && messages.length) {
      event.preventDefault();
      setDraft(messages[messages.length - 1]?.text ?? "");
      requestAnimationFrame(() => draftInput.current?.focus());
    }
  }

  function onScroll() {
    const element = messageScroll.current;
    if (!element) return;
    const nearBottom =
      element.scrollHeight - element.scrollTop - element.clientHeight < 90;
    keepScrollPinned.current = nearBottom;
    if (nearBottom) setShowNewMessages(false);
  }

  if (!nickname) return <NicknameScreen onSubmit={enterChat} />;

  if (kickedReason) {
    return (
      <main className="welcome-screen">
        <section className="welcome-card kicked-card" role="alert">
          <div className="welcome-mark">
            <X aria-hidden="true" size={21} />
          </div>
          <p className="eyebrow">Session ended</p>
          <h1>You’ve been removed from this chat.</h1>
          <p className="welcome-copy">{kickedReason}</p>
          <button
            className="button button-primary"
            onClick={() => {
              sessionStorage.removeItem("rustchat-nickname");
              useChatStore.getState().reset();
            }}
            type="button"
          >
            Return to welcome
          </button>
        </section>
      </main>
    );
  }

  const isConnected = connection === "connected";
  const isOpenRoom = rooms.includes(activeRoom);

  return (
    <main className={`chat-shell min-h-screen ${membersOpen ? "" : "members-hidden"}`}>
      {sidebarOpen && (
        <button
          aria-label="Close open panel"
          className="sidebar-backdrop member-sheet-backdrop"
          onClick={() => {
            setSidebarOpen(false);
            setMembersOpen(false);
          }}
          type="button"
        />
      )}
      <aside className={`room-sidebar ${sidebarOpen ? "sidebar-open" : ""}`}>
        <div className="brand-row">
          <span aria-hidden="true" className="brand-mark">
            r
          </span>
          <span>
            <span className="brand-name">rustchat</span>
            <span className="brand-subtitle">your team, in sync</span>
          </span>
          <button
            aria-label="Close rooms panel"
            className="icon-button mobile-only"
            onClick={() => setSidebarOpen(false)}
            type="button"
          >
            <X aria-hidden="true" size={16} />
          </button>
        </div>
        <div className="sidebar-section-label">
          <span>Spaces</span>
          <button
            aria-label="Create or join a room"
            className="icon-button"
            onClick={() => setRoomDialogOpen(true)}
            type="button"
          >
            <Plus aria-hidden="true" size={15} />
          </button>
        </div>
        <nav aria-label="Chat rooms" className="room-list">
          {rooms.map((room) => (
            <button
              aria-label={
                (unread[room] ?? 0) > 0
                  ? `Room ${room}, ${unread[room]} unread`
                  : `Room ${room}`
              }
              aria-current={room === activeRoom ? "page" : undefined}
              className="room-button"
              key={room}
              onClick={() => switchRoom(room)}
              type="button"
            >
              <Hash aria-hidden="true" className="room-hash" size={15} />
              <span>{room}</span>
              {(unread[room] ?? 0) > 0 && (
                <span aria-label={`${unread[room]} unread`} className="unread-badge">
                  {unread[room]}
                </span>
              )}
            </button>
          ))}
          <button
            className="add-room-button"
            onClick={() => setRoomDialogOpen(true)}
            type="button"
          >
            <Plus aria-hidden="true" size={15} />
            Create or join a room
          </button>
        </nav>
        <div className="sidebar-spacer" />
        <div className={`connection-pill status-${connection}`}>
          <span aria-hidden="true" className="status-dot" />
          {connection === "connected"
            ? "Connected"
            : connection === "reconnecting"
              ? "Reconnecting"
              : "Connecting"}
        </div>
        <div className="profile-row">
          <Avatar nickname={nickname} online={isConnected} />
          <div className="profile-meta">
            <strong>{nickname}</strong>
            <span>{isConnected ? "Available" : "Finding connection…"}</span>
          </div>
          <ThemeToggle />
          <Link
            aria-label="Administration"
            className="icon-button"
            to="/admin"
            title="Admin dashboard"
          >
            <ShieldCheck aria-hidden="true" size={16} />
          </Link>
        </div>
      </aside>

      <section aria-label={`Room ${activeRoom}`} className="chat-main">
        <header className="chat-header">
          <button
            aria-label="Open room list"
            className="icon-button mobile-only"
            onClick={() => setSidebarOpen(true)}
            type="button"
          >
            <Menu aria-hidden="true" size={18} />
          </button>
          <div className="room-heading">
            <h1>
              <Hash aria-hidden="true" size={15} /> {activeRoom}
            </h1>
            <p>
              {messages.length
                ? `${messages.length} messages in this space`
                : "A fresh space for ideas"}
            </p>
          </div>
          <div className="header-actions">
            <span className="connection-label">
              <span
                aria-hidden="true"
                className={`status-dot ${isConnected ? "status-live" : ""}`}
              />
              <span className="desktop-connection-label">
                {isConnected ? "Live" : "Connecting"}
              </span>
            </span>
            <button
              aria-label="Show members"
              aria-pressed={membersOpen}
              className="icon-button mobile-only"
              onClick={() => setMembersOpen((open) => !open)}
              type="button"
            >
              <Users aria-hidden="true" size={17} />
            </button>
            <button
              aria-label="Toggle members panel"
              aria-pressed={membersOpen}
              className="icon-button desktop-only"
              onClick={() => setMembersOpen((open) => !open)}
              type="button"
            >
              <PanelRight aria-hidden="true" size={17} />
            </button>
            <button
              aria-label="Switch room (Control K)"
              className="icon-button desktop-only"
              onClick={() => setRoomPickerOpen(true)}
              type="button"
            >
              <Command aria-hidden="true" size={16} />
            </button>
          </div>
        </header>
        {!isConnected && (
          <div className="reconnect-banner" role="status" aria-live="polite">
            <span aria-hidden="true" className="status-dot" />
            Reconnecting to your conversation…
          </div>
        )}
        <div
          aria-label="Messages"
          aria-live="polite"
          aria-relevant="additions text"
          className="message-scroll"
          onScroll={onScroll}
          ref={messageScroll}
          role="log"
        >
          <div className="message-stack">
            {messages.length === 0 ? (
              <div className="empty-room">
                <span className="empty-room-icon">
                  <MessageCircle aria-hidden="true" size={20} />
                </span>
                <strong>Start a thoughtful conversation</strong>
                <p>
                  Share an idea, ask a question, or simply say hello to everyone in #
                  {activeRoom}.
                </p>
              </div>
            ) : (
              groupedMessages.map((item, index) => {
                if (item.kind === "day") {
                  return (
                    <div className="day-separator" key={`day-${item.key}-${index}`}>
                      <span>{item.label}</span>
                    </div>
                  );
                }
                return (
                  <ChatMessage
                    grouped={item.grouped}
                    key={item.message.id}
                    message={item.message}
                  />
                );
              })
            )}
            {typingLabel && (
              <div className="typing-line" aria-live="polite">
                <span aria-hidden="true" className="typing-dots">
                  <i />
                  <i />
                  <i />
                </span>
                {typingLabel}
              </div>
            )}
            <div
              aria-hidden="true"
              ref={(node) => {
                if (node && keepScrollPinned.current)
                  node.scrollIntoView({ block: "end" });
              }}
            />
          </div>
          {showNewMessages && (
            <button
              className="new-messages-button"
              onClick={() => {
                keepScrollPinned.current = true;
                messageScroll.current?.scrollTo({
                  top: messageScroll.current.scrollHeight,
                  behavior: "smooth",
                });
                setShowNewMessages(false);
              }}
              type="button"
            >
              New messages <ArrowDown aria-hidden="true" size={13} />
            </button>
          )}
        </div>
        <div className="composer-wrap">
          <div className="composer">
            {draft.startsWith("/") && (
              <div
                aria-label="Command suggestions"
                className="command-popover"
                role="listbox"
              >
                {commands
                  .filter((item) => item.command.startsWith(draft.split(/\s/)[0] ?? ""))
                  .map((item) => (
                    <button
                      key={item.command}
                      onClick={() => setDraft(`${item.command} `)}
                      role="option"
                      type="button"
                    >
                      <strong>{item.command}</strong>
                      <span>{item.detail}</span>
                    </button>
                  ))}
              </div>
            )}
            {emojiOpen && (
              <div aria-label="Emoji picker" className="emoji-popover" role="listbox">
                {emojis.map((emoji) => (
                  <button
                    aria-label={`Insert ${emoji}`}
                    key={emoji}
                    onClick={() => appendDraft(emoji)}
                    role="option"
                    type="button"
                  >
                    {emoji}
                  </button>
                ))}
              </div>
            )}
            <textarea
              aria-label={`Message #${activeRoom}`}
              disabled={!isConnected || !isOpenRoom}
              maxLength={2000}
              onChange={(event) => onDraftChange(event.target.value)}
              onKeyDown={onComposerKeyDown}
              placeholder={
                !isConnected
                  ? "Reconnecting…"
                  : isOpenRoom
                    ? `Message #${activeRoom}`
                    : `Join #${activeRoom} to send a message`
              }
              ref={draftInput}
              rows={1}
              value={draft}
            />
            <div className="composer-toolbar">
              <button
                aria-label="Insert emoji"
                aria-pressed={emojiOpen}
                className="icon-button"
                onClick={() => setEmojiOpen((open) => !open)}
                type="button"
              >
                <Smile aria-hidden="true" size={16} />
              </button>
              <span className="composer-hint">
                Enter to send · Shift + Enter for a new line
              </span>
              <span
                aria-live="polite"
                className={`composer-count ${draft.length > 1800 ? "near-limit" : ""}`}
              >
                {draft.length > 1800 ? `${draft.length}/2000` : ""}
              </span>
              <button
                aria-label="Send message"
                className="send-button"
                disabled={!draft.trim() || !isConnected || !isOpenRoom}
                onClick={submitDraft}
                type="button"
              >
                <Send aria-hidden="true" size={14} />
              </button>
            </div>
          </div>
        </div>
      </section>

      {compact && membersOpen && (
        <button
          aria-label="Close members panel"
          className="member-sheet-backdrop"
          onClick={() => setMembersOpen(false)}
          type="button"
        />
      )}
      <aside
        className={`members-panel ${membersOpen ? "panel-open" : "panel-collapsed"}`}
      >
        <div className="members-heading">
          <span>Online</span>
          <span className="member-count">{users.length}</span>
          <button
            aria-label="Close members"
            className="icon-button mobile-only"
            onClick={() => setMembersOpen(false)}
            type="button"
          >
            <X aria-hidden="true" size={16} />
          </button>
        </div>
        <div className="members-list">
          {users.map((user) => (
            <div className="member-row" key={user}>
              <Avatar nickname={user} online />
              <span className="member-name">{user}</span>
              {user === nickname && <span className="member-you">you</span>}
            </div>
          ))}
          {users.length === 0 && (
            <p className="members-empty">
              No one else is here yet. Invite someone into the conversation.
            </p>
          )}
        </div>
        <div className="sidebar-spacer" />
        <div className="members-empty">
          Presence is shown for people in #{activeRoom}.
        </div>
      </aside>

      {roomDialogOpen && (
        <RoomDialog
          error={roomError}
          onChange={(value) => {
            setRoomName(value);
            setRoomError(null);
          }}
          onClose={() => {
            setRoomDialogOpen(false);
            setRoomError(null);
          }}
          onSubmit={submitRoom}
          value={roomName}
        />
      )}
      {roomPickerOpen && (
        <RoomPicker
          activeRoom={activeRoom}
          onClose={() => setRoomPickerOpen(false)}
          onSelect={switchRoom}
          rooms={rooms}
        />
      )}
    </main>
  );
}

function ChatMessage({ grouped, message }: { grouped: boolean; message: ChatEntry }) {
  if (message.kind === "system") {
    return <p className="system-message">{message.text}</p>;
  }
  if (message.kind === "announcement") {
    return (
      <article className="announcement-message">
        <span className="announcement-label">
          <Sparkles aria-hidden="true" size={12} /> Admin announcement
        </span>
        <RichText text={message.text} />
      </article>
    );
  }
  return (
    <article className={`message-row ${grouped ? "message-grouped" : ""}`}>
      {grouped ? (
        <span aria-hidden="true" className="message-gutter" />
      ) : (
        <Avatar nickname={message.from} />
      )}
      <div className="message-content">
        {!grouped && (
          <div className="message-meta">
            <strong>{message.from}</strong>
            <time dateTime={message.ts} title={new Date(message.ts).toLocaleString()}>
              {new Date(message.ts).toLocaleTimeString([], {
                hour: "2-digit",
                minute: "2-digit",
              })}
            </time>
          </div>
        )}
        <p className="message-text">
          <RichText text={message.text} />
        </p>
      </div>
    </article>
  );
}

function RoomDialog({
  error,
  onChange,
  onClose,
  onSubmit,
  value,
}: {
  error: string | null;
  onChange: (value: string) => void;
  onClose: () => void;
  onSubmit: (event: FormEvent<HTMLFormElement>) => void;
  value: string;
}) {
  return (
    <div
      className="modal-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <section
        aria-labelledby="room-dialog-title"
        aria-modal="true"
        className="dialog-card"
        role="dialog"
      >
        <h2 id="room-dialog-title">Find your next space</h2>
        <p>
          Create a room or join one that already exists. Room names use lowercase
          letters, numbers, underscores, and hyphens.
        </p>
        <form onSubmit={onSubmit}>
          <label className="sr-only" htmlFor="room-name">
            Room name
          </label>
          <input
            aria-describedby={error ? "room-error" : undefined}
            aria-invalid={Boolean(error)}
            autoFocus
            id="room-name"
            maxLength={32}
            onChange={(event) => onChange(event.target.value)}
            placeholder="e.g. product-design"
            value={value}
          />
          {error && (
            <p className="modal-error" id="room-error" role="alert">
              {error}
            </p>
          )}
          <div className="dialog-actions">
            <button className="button button-quiet" onClick={onClose} type="button">
              Cancel
            </button>
            <button className="button button-primary" type="submit">
              Join room{" "}
              <ArrowLeft aria-hidden="true" className="rotate-arrow" size={14} />
            </button>
          </div>
        </form>
      </section>
    </div>
  );
}

function RoomPicker({
  activeRoom,
  onClose,
  onSelect,
  rooms,
}: {
  activeRoom: string;
  onClose: () => void;
  onSelect: (room: string) => void;
  rooms: string[];
}) {
  const [filter, setFilter] = useState("");
  const filtered = rooms.filter((room) =>
    room.toLowerCase().includes(filter.toLowerCase()),
  );
  return (
    <div
      className="modal-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <section
        aria-labelledby="room-picker-title"
        aria-modal="true"
        className="dialog-card room-picker"
        role="dialog"
      >
        <h2 id="room-picker-title">Jump to a room</h2>
        <label className="sr-only" htmlFor="room-search">
          Search rooms
        </label>
        <input
          autoFocus
          id="room-search"
          onChange={(event) => setFilter(event.target.value)}
          placeholder="Search rooms…"
          value={filter}
        />
        <div className="room-picker-list" role="listbox">
          {filtered.map((room) => (
            <button
              aria-selected={room === activeRoom}
              className="room-picker-option"
              key={room}
              onClick={() => onSelect(room)}
              role="option"
              type="button"
            >
              <Hash aria-hidden="true" size={15} /> {room}
              {room === activeRoom && <span>Current</span>}
            </button>
          ))}
          {filtered.length === 0 && <p className="admin-empty">No matching rooms.</p>}
        </div>
        <div className="dialog-actions">
          <button className="button button-quiet" onClick={onClose} type="button">
            Close <span className="keycap">Esc</span>
          </button>
        </div>
      </section>
    </div>
  );
}
