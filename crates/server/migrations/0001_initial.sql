CREATE TABLE rooms (
    name TEXT PRIMARY KEY,
    created_at TEXT NOT NULL
);

CREATE TABLE messages (
    id TEXT PRIMARY KEY,
    room TEXT NOT NULL REFERENCES rooms(name),
    nickname TEXT NOT NULL,
    content TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE INDEX messages_room_created_at ON messages(room, created_at DESC, id DESC);

CREATE TABLE connection_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id TEXT NOT NULL,
    nickname TEXT NOT NULL,
    ip TEXT,
    connected_at TEXT NOT NULL,
    disconnected_at TEXT,
    duration_seconds INTEGER
);

CREATE INDEX connection_log_connected_at ON connection_log(connected_at DESC);
