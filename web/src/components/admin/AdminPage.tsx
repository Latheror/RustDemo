import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Activity,
  ArrowDownRight,
  ArrowUpRight,
  BellRing,
  Clock3,
  DoorOpen,
  LogOut,
  MessageSquareText,
  Radio,
  ShieldCheck,
  Users,
  X,
} from "lucide-react";
import {
  type FormEvent,
  type ReactNode,
  useCallback,
  useEffect,
  useMemo,
  useState,
} from "react";

import {
  type AdminEvent,
  type AdminRoom,
  type AdminStats,
  type AdminUser,
  type ConnectionRecord,
  AdminApiError,
  adminRequest,
  readAdminEvents,
} from "../../api/admin";
import { ThemeToggle } from "../ThemeToggle";
import { useChatStore } from "../../stores/chatStore";
import { validateMessage } from "../../lib/validation";

const TOKEN_KEY = "rustchat-admin-token";
const tabs = [
  "Overview",
  "Users",
  "Rooms",
  "Connections",
  "Live events",
  "Announcement",
] as const;
type AdminTab = (typeof tabs)[number];

export function AdminPage() {
  const queryClient = useQueryClient();
  const showToast = useChatStore((state) => state.showToast);
  const [token, setToken] = useState(() => sessionStorage.getItem(TOKEN_KEY) ?? "");
  const [authenticated, setAuthenticated] = useState(() =>
    Boolean(sessionStorage.getItem(TOKEN_KEY)),
  );
  const [activeTab, setActiveTab] = useState<AdminTab>("Overview");
  const [events, setEvents] = useState<AdminEvent[]>([]);
  const [trend, setTrend] = useState<number[]>([]);
  const [filter, setFilter] = useState("");
  const [sortKey, setSortKey] = useState<"nickname" | "message_count">("nickname");
  const [ascending, setAscending] = useState(true);
  const [kickTarget, setKickTarget] = useState<AdminUser | null>(null);
  const [announcement, setAnnouncement] = useState("");
  const [announcementError, setAnnouncementError] = useState<string | null>(null);
  const [loginError, setLoginError] = useState<string | null>(null);
  const [loginBusy, setLoginBusy] = useState(false);
  const signOut = useCallback(() => {
    sessionStorage.removeItem(TOKEN_KEY);
    setAuthenticated(false);
    setToken("");
    setEvents([]);
  }, []);

  const stats = useQuery({
    queryKey: ["admin", "stats"],
    queryFn: () => adminRequest<AdminStats>(token, "/api/admin/stats"),
    enabled: authenticated,
    refetchInterval: 5000,
  });
  const users = useQuery({
    queryKey: ["admin", "users"],
    queryFn: () => adminRequest<AdminUser[]>(token, "/api/admin/users"),
    enabled: authenticated,
    refetchInterval: 5000,
  });
  const rooms = useQuery({
    queryKey: ["admin", "rooms"],
    queryFn: () => adminRequest<AdminRoom[]>(token, "/api/admin/rooms"),
    enabled: authenticated,
    refetchInterval: 5000,
  });
  const connections = useQuery({
    queryKey: ["admin", "connections"],
    queryFn: () =>
      adminRequest<ConnectionRecord[]>(token, "/api/admin/connections?limit=100"),
    enabled: authenticated,
    refetchInterval: 10_000,
  });

  useEffect(() => {
    if (!authenticated) return;
    const timer = window.setInterval(() => {
      const current = queryClient.getQueryData<AdminStats>(["admin", "stats"]);
      if (current) {
        setTrend((previous) => [...previous, current.messages_per_minute].slice(-30));
      }
    }, 5000);
    return () => window.clearInterval(timer);
  }, [authenticated, queryClient]);

  useEffect(() => {
    if (!authenticated || !token) return;
    const controller = new AbortController();
    let active = true;
    let backoff = 1000;

    async function stream() {
      while (active && !controller.signal.aborted) {
        try {
          for await (const event of readAdminEvents(token, controller.signal)) {
            if (!active) return;
            setEvents((current) => [event, ...current].slice(0, 200));
            backoff = 1000;
            void queryClient.invalidateQueries({ queryKey: ["admin"] });
          }
          if (active && !controller.signal.aborted) {
            throw new Error("The event stream ended.");
          }
        } catch (error) {
          if (!active || controller.signal.aborted) return;
          if (error instanceof AdminApiError && error.status === 401) {
            signOut();
            return;
          }
          showToast(
            "error",
            `Live updates reconnecting: ${error instanceof Error ? error.message : "network error"}`,
          );
          await new Promise((resolve) => window.setTimeout(resolve, backoff));
          backoff = Math.min(backoff * 2, 30_000);
        }
      }
    }
    void stream();
    return () => {
      active = false;
      controller.abort();
    };
  }, [authenticated, token, queryClient, showToast, signOut]);

  async function submitLogin(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setLoginBusy(true);
    setLoginError(null);
    try {
      await adminRequest<AdminStats>(token.trim(), "/api/admin/stats");
      sessionStorage.setItem(TOKEN_KEY, token.trim());
      setToken(token.trim());
      setAuthenticated(true);
      setActiveTab("Overview");
      await queryClient.invalidateQueries({ queryKey: ["admin"] });
    } catch (error) {
      setLoginError(error instanceof Error ? error.message : "Unable to sign in.");
    } finally {
      setLoginBusy(false);
    }
  }

  async function confirmKick() {
    if (!kickTarget) return;
    try {
      await adminRequest(
        token,
        `/api/admin/users/${encodeURIComponent(kickTarget.id)}/kick`,
        { method: "POST" },
      );
      showToast("success", `${kickTarget.nickname} has been removed from the chat.`);
      setKickTarget(null);
      await queryClient.invalidateQueries({ queryKey: ["admin"] });
    } catch (error) {
      showToast("error", error instanceof Error ? error.message : "The kick failed.");
    }
  }

  async function submitAnnouncement(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const error = validateMessage(announcement);
    if (error) {
      setAnnouncementError(error);
      return;
    }
    setAnnouncementError(null);
    try {
      await adminRequest(token, "/api/admin/announce", {
        method: "POST",
        body: JSON.stringify({ text: announcement.trim() }),
      });
      setAnnouncement("");
      showToast("success", "Announcement sent to everyone online.");
    } catch (requestError) {
      setAnnouncementError(
        requestError instanceof Error
          ? requestError.message
          : "The announcement failed.",
      );
    }
  }

  const filteredUsers = useMemo(() => {
    return [...(users.data ?? [])]
      .filter((user) =>
        user.nickname.toLowerCase().includes(filter.trim().toLowerCase()),
      )
      .sort((left, right) => {
        const order =
          sortKey === "message_count"
            ? left.message_count - right.message_count
            : left.nickname.localeCompare(right.nickname);
        return ascending ? order : -order;
      });
  }, [users.data, filter, sortKey, ascending]);

  const tokenExpired = [stats.error, users.error, rooms.error, connections.error].some(
    (error) => error instanceof AdminApiError && error.status === 401,
  );
  if (!authenticated || tokenExpired) {
    return (
      <main className="admin-page">
        <section className="admin-login">
          <div className="admin-login-card">
            <div className="brand-row">
              <span aria-hidden="true" className="brand-mark">
                <ShieldCheck size={17} />
              </span>
              <span className="brand-name">rustchat · admin</span>
              <span className="sidebar-spacer" />
              <ThemeToggle />
            </div>
            <h1>Welcome back.</h1>
            <p>Sign in with your server admin token to manage your RustChat space.</p>
            <form
              className="announcement-form"
              onSubmit={submitLogin}
              aria-label="Admin sign in"
            >
              <label htmlFor="admin-token">Admin token</label>
              <input
                autoComplete="current-password"
                id="admin-token"
                onChange={(event) => setToken(event.target.value)}
                required
                type="password"
                value={token}
              />
              {loginError && (
                <p className="modal-error" role="alert">
                  {loginError}
                </p>
              )}
              <button
                className="button button-primary"
                disabled={loginBusy}
                type="submit"
              >
                {loginBusy ? "Checking token…" : "Open dashboard"}
              </button>
            </form>
          </div>
          <p className="privacy-note">
            Your token stays in this browser tab and is sent only in request headers.
          </p>
        </section>
      </main>
    );
  }

  return (
    <main className="admin-page">
      <div className="admin-dashboard">
        <header className="admin-header">
          <span aria-hidden="true" className="brand-mark">
            <ShieldCheck size={17} />
          </span>
          <div className="admin-title">
            <h1>Command center</h1>
            <p>RustChat operations · real-time overview</p>
          </div>
          <span
            className={`connection-pill status-${stats.isError ? "reconnecting" : "connected"}`}
          >
            <span aria-hidden="true" className="status-dot" />
            {stats.isError ? "Reconnecting" : "Live"}
          </span>
          <ThemeToggle />
          <button className="button button-quiet" onClick={signOut} type="button">
            <LogOut aria-hidden="true" size={14} /> Sign out
          </button>
        </header>

        <nav aria-label="Admin sections" className="admin-nav">
          {tabs.map((tab) => (
            <button
              aria-current={activeTab === tab ? "page" : undefined}
              className="admin-tab"
              key={tab}
              onClick={() => setActiveTab(tab)}
              type="button"
            >
              {tab}
            </button>
          ))}
        </nav>

        {activeTab === "Overview" && (
          <section aria-label="Server overview" className="admin-view">
            {stats.isPending ? (
              <div aria-label="Loading server statistics" className="stats-grid">
                {Array.from({ length: 4 }, (_, index) => (
                  <div className="loading-skeleton" key={index} />
                ))}
              </div>
            ) : stats.data ? (
              <>
                <div className="stats-grid">
                  <StatCard
                    icon={<Users size={15} />}
                    label="Connected users"
                    trend="Live"
                    value={stats.data.connected_users}
                  />
                  <StatCard
                    icon={<DoorOpen size={15} />}
                    label="Active spaces"
                    trend="Rooms"
                    value={stats.data.active_rooms}
                  />
                  <StatCard
                    icon={<MessageSquareText size={15} />}
                    label="Messages retained"
                    trend={`v${stats.data.version}`}
                    value={stats.data.total_messages}
                  />
                  <StatCard
                    icon={<Activity size={15} />}
                    label="Messages / minute"
                    trend="Last 60 seconds"
                    value={stats.data.messages_per_minute}
                  />
                  <StatCard
                    icon={<ArrowUpRight size={15} />}
                    label="Connection peak"
                    trend="This run"
                    value={stats.data.connection_peak}
                  />
                  <StatCard
                    icon={<Clock3 size={15} />}
                    label="Uptime"
                    trend="Server time"
                    value={formatDuration(stats.data.uptime_seconds)}
                  />
                  <StatCard
                    icon={<Radio size={15} />}
                    label="Payload exchanged"
                    trend="Bytes"
                    value={formatNumber(stats.data.bytes_exchanged)}
                  />
                  <StatCard
                    icon={<BellRing size={15} />}
                    label="Release"
                    trend="RustChat"
                    value={stats.data.version}
                  />
                </div>
                <MessageChart values={trend} />
              </>
            ) : (
              <ErrorPanel
                message={stats.error?.message ?? "Could not load server statistics."}
              />
            )}
          </section>
        )}

        {activeTab === "Users" && (
          <section className="admin-view admin-card">
            <div className="card-heading">
              <h2>People online</h2>
              <span className="member-count">{users.data?.length ?? 0}</span>
            </div>
            <div className="table-toolbar">
              <label className="sr-only" htmlFor="admin-user-filter">
                Filter users
              </label>
              <input
                id="admin-user-filter"
                onChange={(event) => setFilter(event.target.value)}
                placeholder="Filter by nickname…"
                type="search"
                value={filter}
              />
            </div>
            <div className="table-wrap">
              <table className="admin-table">
                <thead>
                  <tr>
                    <th>
                      <SortButton
                        label="Member"
                        onClick={() =>
                          toggleSort(
                            "nickname",
                            sortKey,
                            ascending,
                            setSortKey,
                            setAscending,
                          )
                        }
                      />
                    </th>
                    <th>Address</th>
                    <th>Since</th>
                    <th>Spaces</th>
                    <th>
                      <SortButton
                        label="Messages"
                        onClick={() =>
                          toggleSort(
                            "message_count",
                            sortKey,
                            ascending,
                            setSortKey,
                            setAscending,
                          )
                        }
                      />
                    </th>
                    <th>Action</th>
                  </tr>
                </thead>
                <tbody>
                  {filteredUsers.map((user) => (
                    <tr key={user.id}>
                      <td>
                        <strong>{user.nickname}</strong>
                      </td>
                      <td>{user.ip ?? "—"}</td>
                      <td>{formatTime(user.connected_at)}</td>
                      <td>{user.rooms.join(", ")}</td>
                      <td>{user.message_count}</td>
                      <td>
                        <button
                          className="button button-danger"
                          onClick={() => setKickTarget(user)}
                          type="button"
                        >
                          Kick
                        </button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
              {filteredUsers.length === 0 && (
                <p className="admin-empty">No connected users match this filter.</p>
              )}
            </div>
          </section>
        )}

        {activeTab === "Rooms" && (
          <section className="admin-view admin-card">
            <div className="card-heading">
              <h2>Spaces</h2>
              <span className="member-count">{rooms.data?.length ?? 0}</span>
            </div>
            <DataTable
              caption="Rooms and recent activity"
              headers={["Room", "People online", "Messages retained"]}
              rows={(rooms.data ?? []).map((room) => [
                room.name,
                room.user_count,
                room.message_count,
              ])}
              empty="No rooms have been created yet."
            />
          </section>
        )}

        {activeTab === "Connections" && (
          <section className="admin-view admin-card">
            <div className="card-heading">
              <h2>Connection history</h2>
              <span className="member-count">Latest 100</span>
            </div>
            <DataTable
              caption="Recent connection sessions"
              headers={["Member", "Address", "Connected", "Disconnected", "Duration"]}
              rows={(connections.data ?? []).map((record) => [
                record.nickname,
                record.ip ?? "—",
                formatTime(record.connected_at),
                formatTime(record.disconnected_at),
                record.duration_seconds === null
                  ? "Online"
                  : formatDuration(record.duration_seconds),
              ])}
              empty="No connection history is available."
            />
          </section>
        )}

        {activeTab === "Live events" && (
          <section className="admin-view admin-card">
            <div className="card-heading">
              <h2>Live activity</h2>
              <span className="connection-pill status-connected">
                <span className="status-dot" />
                Streaming
              </span>
            </div>
            <div
              aria-live="polite"
              aria-relevant="additions"
              className="admin-events"
              role="log"
            >
              {events.map((event, index) => (
                <article
                  className="admin-event"
                  key={`${event.ts}-${event.kind}-${index}`}
                >
                  <time className="event-time" dateTime={event.ts}>
                    {formatTime(event.ts)}
                  </time>
                  <span>
                    <strong>{event.kind.replaceAll("_", " ")}</strong> ·{" "}
                    {eventSummary(event)}
                  </span>
                </article>
              ))}
              {events.length === 0 && (
                <p className="admin-empty">
                  Events will appear here as your space comes to life.
                </p>
              )}
            </div>
          </section>
        )}

        {activeTab === "Announcement" && (
          <section className="admin-view admin-card">
            <div className="card-heading">
              <h2>Send an announcement</h2>
              <span className="member-count">Visible to everyone online</span>
            </div>
            <form className="announcement-form" onSubmit={submitAnnouncement}>
              <label htmlFor="announcement-message">Message</label>
              <textarea
                id="announcement-message"
                maxLength={2000}
                onChange={(event) => {
                  setAnnouncement(event.target.value);
                  setAnnouncementError(null);
                }}
                placeholder="Share an important update with the whole space…"
                value={announcement}
              />
              <div className="composer-toolbar">
                {announcementError ? (
                  <p className="modal-error" role="alert">
                    {announcementError}
                  </p>
                ) : (
                  <span className="field-hint">Keep it clear and kind.</span>
                )}
                <span
                  className={`composer-count ${announcement.length > 1800 ? "near-limit" : ""}`}
                >
                  {announcement.length}/2000
                </span>
              </div>
              <button
                className="button button-primary"
                disabled={!announcement.trim()}
                type="submit"
              >
                <BellRing aria-hidden="true" size={14} /> Send announcement
              </button>
            </form>
          </section>
        )}

        <footer className="admin-footer">
          Authenticated as administrator · updates stream in real time
        </footer>
      </div>

      {kickTarget && (
        <KickDialog
          nickname={kickTarget.nickname}
          onCancel={() => setKickTarget(null)}
          onConfirm={() => void confirmKick()}
        />
      )}
    </main>
  );
}

function StatCard({
  icon,
  label,
  trend,
  value,
}: {
  icon: ReactNode;
  label: string;
  trend: string;
  value: string | number;
}) {
  return (
    <article className="stat-card">
      <div className="stat-card-label">
        {icon}
        {label}
      </div>
      <div className="stat-card-value">{value}</div>
      <div className="stat-card-trend">
        <ArrowDownRight aria-hidden="true" size={12} />
        {trend}
      </div>
    </article>
  );
}

function MessageChart({ values }: { values: number[] }) {
  const width = 900;
  const height = 190;
  const max = Math.max(1, ...values);
  const points = values
    .map((value, index) => {
      const x =
        values.length < 2
          ? width / 2
          : 8 + (index * (width - 16)) / (values.length - 1);
      const y = height - 12 - (value / max) * (height - 28);
      return `${x},${y}`;
    })
    .join(" ");
  return (
    <section className="chart-card" aria-label="Message activity">
      <div className="card-heading">
        <h2>Message activity</h2>
        <span className="field-hint">Messages per minute · live sample</span>
      </div>
      <svg
        aria-label="Messages per minute trend chart"
        className="chart-area"
        role="img"
        viewBox={`0 0 ${width} ${height}`}
      >
        <defs>
          <linearGradient id="chartFill" x1="0" x2="0" y1="0" y2="1">
            <stop offset="0" stopColor="#7868ee" stopOpacity=".22" />
            <stop offset="1" stopColor="#7868ee" stopOpacity="0" />
          </linearGradient>
        </defs>
        <path
          d={`M 0 ${height - 10} ${points ? `L ${points.replaceAll(" ", " L ")} L ${width} ${height - 10}` : ""} Z`}
          fill="url(#chartFill)"
        />
        <polyline
          fill="none"
          points={points}
          stroke="#7665ec"
          strokeLinecap="round"
          strokeLinejoin="round"
          strokeWidth="3"
        />
      </svg>
    </section>
  );
}

function SortButton({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <button className="table-sort" onClick={onClick} type="button">
      {label}
    </button>
  );
}

function DataTable({
  caption,
  empty,
  headers,
  rows,
}: {
  caption: string;
  empty: string;
  headers: string[];
  rows: (string | number)[][];
}) {
  return (
    <div className="table-wrap">
      <table className="admin-table">
        <caption className="sr-only">{caption}</caption>
        <thead>
          <tr>
            {headers.map((header) => (
              <th key={header} scope="col">
                {header}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((row, index) => (
            <tr key={`${String(row[0])}-${index}`}>
              {row.map((cell, cellIndex) => (
                <td key={cellIndex}>{cell}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
      {rows.length === 0 && <p className="admin-empty">{empty}</p>}
    </div>
  );
}

function KickDialog({
  nickname,
  onCancel,
  onConfirm,
}: {
  nickname: string;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  useEffect(() => {
    function closeOnEscape(event: globalThis.KeyboardEvent) {
      if (event.key === "Escape") onCancel();
    }
    window.addEventListener("keydown", closeOnEscape);
    return () => window.removeEventListener("keydown", closeOnEscape);
  }, [onCancel]);
  return (
    <div
      className="modal-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onCancel();
      }}
    >
      <section
        aria-labelledby="kick-title"
        aria-modal="true"
        className="dialog-card"
        role="dialog"
      >
        <div className="card-heading">
          <h2 id="kick-title">Remove {nickname}?</h2>
          <button
            aria-label="Close dialog"
            className="icon-button"
            onClick={onCancel}
            type="button"
          >
            <X size={15} />
          </button>
        </div>
        <p className="kick-modal-copy">
          They’ll be disconnected from RustChat. They can reconnect later with a
          different session.
        </p>
        <div className="dialog-actions">
          <button className="button button-quiet" onClick={onCancel} type="button">
            Keep them here
          </button>
          <button className="button button-danger" onClick={onConfirm} type="button">
            Confirm kick
          </button>
        </div>
      </section>
    </div>
  );
}

function ErrorPanel({ message }: { message: string }) {
  return (
    <section className="admin-card" role="alert">
      <p className="modal-error">{message}</p>
    </section>
  );
}

function formatNumber(value: number): string {
  return new Intl.NumberFormat().format(value);
}

function formatDuration(seconds: number): string {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const remainder = Math.floor(seconds % 60);
  if (hours) return `${hours}h ${minutes}m`;
  if (minutes) return `${minutes}m ${remainder}s`;
  return `${remainder}s`;
}

function formatTime(value: string | null): string {
  if (!value) return "—";
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString();
}

function toggleSort(
  key: "nickname" | "message_count",
  current: "nickname" | "message_count",
  ascending: boolean,
  setKey: (value: "nickname" | "message_count") => void,
  setAscending: (value: boolean) => void,
) {
  if (key === current) setAscending(!ascending);
  else {
    setKey(key);
    setAscending(true);
  }
}

function eventSummary(event: AdminEvent): string {
  const value = event.data;
  const nickname = typeof value.nickname === "string" ? value.nickname : null;
  const room = typeof value.room === "string" ? value.room : null;
  const text = typeof value.text === "string" ? value.text : null;
  const from = typeof value.from === "string" ? value.from : null;
  return (
    [nickname, from, room ? `#${room}` : null, text].filter(Boolean).join(" · ") ||
    "Activity recorded"
  );
}
