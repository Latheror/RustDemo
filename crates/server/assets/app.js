import { formatDuration, formatEventDescription, formatTime } from "./format.js";

const TOKEN_KEY = "rustchat-admin-token";
const REFRESH_INTERVAL_MS = 5000;
const MAX_CHART_POINTS = 60;

const byId = (id) => document.getElementById(id);
const login = byId("login");
const dashboard = byId("dashboard");
const loginError = byId("login-error");
const connectionStatus = byId("connection-status");
const eventLog = byId("event-log");
const chartPoints = [];

let users = [];
let sortKey = "nickname";
let sortAscending = true;
let refreshTimer;
let eventController;

function setAuthenticated(authenticated) {
  login.hidden = authenticated;
  dashboard.hidden = !authenticated;
}

async function api(path, options = {}) {
  const headers = new Headers(options.headers);
  const token = sessionStorage.getItem(TOKEN_KEY);
  if (token) headers.set("Authorization", `Bearer ${token}`);
  if (options.body) headers.set("Content-Type", "application/json");
  const response = await fetch(path, { ...options, headers });
  if (response.status === 401) {
    signOut();
    throw new Error("Admin token rejected. Please sign in again.");
  }
  if (!response.ok) {
    let message = `Request failed (${response.status})`;
    try {
      const body = await response.json();
      if (body?.error?.message) message = body.error.message;
    } catch {
      message = `Request failed (${response.status})`;
    }
    throw new Error(message);
  }
  if (response.status === 204) return null;
  return response.json();
}

function setText(id, value) {
  byId(id).textContent = String(value);
}

function updateChart(value) {
  chartPoints.push(Number(value) || 0);
  if (chartPoints.length > MAX_CHART_POINTS) chartPoints.shift();
  const svg = byId("message-chart");
  const width = 640;
  const height = 180;
  const padding = 16;
  const max = Math.max(1, ...chartPoints);
  const points = chartPoints.map((point, index) => {
    const x = chartPoints.length < 2
      ? width / 2
      : padding + index * ((width - padding * 2) / (chartPoints.length - 1));
    const y = height - padding - (point / max) * (height - padding * 2);
    return `${x},${y}`;
  }).join(" ");
  const line = document.createElementNS("http://www.w3.org/2000/svg", "polyline");
  line.setAttribute("points", points);
  line.setAttribute("fill", "none");
  line.setAttribute("stroke", "currentColor");
  line.setAttribute("stroke-width", "3");
  svg.replaceChildren(line);
}

function makeCell(value) {
  const cell = document.createElement("td");
  cell.textContent = value == null || value === "" ? "—" : String(value);
  return cell;
}

function renderUsers() {
  const filter = byId("user-filter").value.trim().toLocaleLowerCase();
  const sorted = users
    .filter((user) => String(user.nickname).toLocaleLowerCase().includes(filter))
    .slice()
    .sort((left, right) => {
      const a = left[sortKey];
      const b = right[sortKey];
      const order = typeof a === "number" && typeof b === "number"
        ? a - b
        : String(a ?? "").localeCompare(String(b ?? ""));
      return sortAscending ? order : -order;
    });

  const body = byId("users-body");
  const rows = sorted.map((user) => {
    const row = document.createElement("tr");
    row.append(makeCell(user.nickname), makeCell(user.ip), makeCell(formatTime(user.connected_at)));
    row.append(makeCell(Array.isArray(user.rooms) ? user.rooms.join(", ") : ""));
    row.append(makeCell(user.message_count));
    const action = document.createElement("td");
    const button = document.createElement("button");
    button.className = "kick-button";
    button.type = "button";
    button.textContent = "Kick";
    button.setAttribute("aria-label", `Kick ${user.nickname}`);
    button.addEventListener("click", async () => {
      if (!window.confirm(`Kick ${user.nickname}?`)) return;
      try {
        await api(`/api/admin/users/${encodeURIComponent(user.id)}/kick`, { method: "POST" });
        connectionStatus.textContent = `${user.nickname} was kicked`;
        await refreshDashboard();
      } catch (error) {
        connectionStatus.textContent = error.message;
      }
    });
    action.append(button);
    row.append(action);
    return row;
  });
  body.replaceChildren(...rows);
}

function renderRooms(rooms) {
  byId("rooms-body").replaceChildren(...rooms.map((room) => {
    const row = document.createElement("tr");
    row.append(makeCell(room.name), makeCell(room.user_count), makeCell(room.message_count));
    return row;
  }));
}

function renderConnections(connections) {
  byId("connections-body").replaceChildren(...connections.map((connection) => {
    const row = document.createElement("tr");
    row.append(
      makeCell(connection.nickname),
      makeCell(connection.ip),
      makeCell(formatTime(connection.connected_at)),
      makeCell(formatTime(connection.disconnected_at)),
      makeCell(formatDuration(connection.duration_seconds)),
    );
    return row;
  }));
}

async function refreshDashboard() {
  const [stats, nextUsers, rooms, connections] = await Promise.all([
    api("/api/admin/stats"),
    api("/api/admin/users"),
    api("/api/admin/rooms"),
    api("/api/admin/connections?limit=100"),
  ]);
  setText("stat-users", stats.connected_users);
  setText("stat-rooms", stats.active_rooms);
  setText("stat-messages", stats.total_messages);
  setText("stat-rate", stats.messages_per_minute);
  setText("stat-peak", stats.connection_peak);
  setText("stat-uptime", formatDuration(stats.uptime_seconds));
  setText("stat-bytes", stats.bytes_exchanged);
  setText("stat-version", stats.version);
  updateChart(stats.messages_per_minute);
  users = nextUsers;
  renderUsers();
  renderRooms(rooms);
  renderConnections(connections);
}

function appendEvent(kind, data, timestamp = new Date().toISOString()) {
  const item = document.createElement("li");
  item.textContent = formatEventDescription(kind, data, timestamp);
  eventLog.prepend(item);
  while (eventLog.children.length > 200) eventLog.lastElementChild.remove();
}

function parseEventBlock(block) {
  const eventName = block.match(/^event:\s*(.+)$/m)?.[1]?.trim() ?? "message";
  const data = block.match(/^data:\s*(.+)$/m)?.[1];
  if (!data) return;
  try {
    const payload = JSON.parse(data);
    appendEvent(eventName, payload.data ?? payload, payload.ts);
    if (eventName === "message" || eventName === "user_joined" || eventName === "user_left") {
      void refreshDashboard().catch((error) => {
        connectionStatus.textContent = error.message;
      });
    }
  } catch {
    appendEvent(eventName, data);
  }
}

function delay(milliseconds) {
  return new Promise((resolve) => window.setTimeout(resolve, milliseconds));
}

async function streamEvents() {
  let backoff = 1000;
  while (sessionStorage.getItem(TOKEN_KEY)) {
    eventController = new AbortController();
    try {
      const response = await fetch("/api/admin/events", {
        headers: { Authorization: `Bearer ${sessionStorage.getItem(TOKEN_KEY)}` },
        signal: eventController.signal,
      });
      if (response.status === 401) {
        signOut();
        return;
      }
      if (!response.ok || !response.body) {
        throw new Error(`Event stream failed (${response.status})`);
      }
      connectionStatus.textContent = "Live";
      backoff = 1000;
      const reader = response.body.getReader();
      const decoder = new TextDecoder();
      let buffer = "";
      while (sessionStorage.getItem(TOKEN_KEY)) {
        const { done, value } = await reader.read();
        if (done) break;
        buffer += decoder.decode(value, { stream: true });
        let boundary = buffer.indexOf("\n\n");
        while (boundary >= 0) {
          parseEventBlock(buffer.slice(0, boundary));
          buffer = buffer.slice(boundary + 2);
          boundary = buffer.indexOf("\n\n");
        }
      }
    } catch (error) {
      if (error.name === "AbortError") return;
      connectionStatus.textContent = `Reconnecting: ${error.message}`;
    }
    if (sessionStorage.getItem(TOKEN_KEY)) {
      await delay(backoff);
      backoff = Math.min(backoff * 2, 30000);
    }
  }
}

function signOut() {
  sessionStorage.removeItem(TOKEN_KEY);
  if (eventController) eventController.abort();
  if (refreshTimer) window.clearInterval(refreshTimer);
  setAuthenticated(false);
  connectionStatus.textContent = "Disconnected";
}

function showView(name) {
  document.querySelectorAll(".view").forEach((section) => {
    section.hidden = section.id !== `view-${name}`;
  });
  document.querySelectorAll(".tabs button").forEach((button) => {
    if (button.dataset.view === name) button.setAttribute("aria-current", "page");
    else button.removeAttribute("aria-current");
  });
}

async function activateDashboard() {
  try {
    await refreshDashboard();
    setAuthenticated(true);
    connectionStatus.textContent = "Connecting";
    if (refreshTimer) window.clearInterval(refreshTimer);
    refreshTimer = window.setInterval(() => {
      void refreshDashboard().catch((error) => {
        connectionStatus.textContent = error.message;
      });
    }, REFRESH_INTERVAL_MS);
    void streamEvents();
  } catch (error) {
    sessionStorage.removeItem(TOKEN_KEY);
    setAuthenticated(false);
    loginError.textContent = error.message;
  }
}

byId("login-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const token = byId("admin-token").value.trim();
  if (!token) return;
  sessionStorage.setItem(TOKEN_KEY, token);
  loginError.textContent = "";
  await activateDashboard();
});

byId("logout").addEventListener("click", signOut);
byId("user-filter").addEventListener("input", renderUsers);
document.querySelectorAll(".sort-button").forEach((button) => {
  button.addEventListener("click", () => {
    const nextKey = button.dataset.sort;
    if (sortKey === nextKey) sortAscending = !sortAscending;
    else {
      sortKey = nextKey;
      sortAscending = true;
    }
    renderUsers();
  });
});
document.querySelectorAll(".tabs button").forEach((button) => {
  button.addEventListener("click", () => showView(button.dataset.view));
});

byId("announcement-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const status = byId("announcement-status");
  const text = byId("announcement-text").value;
  try {
    await api("/api/admin/announce", {
      method: "POST",
      body: JSON.stringify({ text }),
    });
    byId("announcement-text").value = "";
    status.textContent = "Announcement sent.";
  } catch (error) {
    status.textContent = error.message;
  }
});

setAuthenticated(false);
if (sessionStorage.getItem(TOKEN_KEY)) void activateDashboard();
