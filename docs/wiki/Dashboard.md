# Administration dashboard

The server embeds its plain HTML, CSS, and ES modules from `crates/server/assets/`; no Node build step, CDN, or remote library is required. Open `http://127.0.0.1:3000/admin`, enter `ADMIN_TOKEN`, and the page checks it against the protected stats endpoint before showing the dashboard.

## Views

- **Overview**: connected-user and active-room counts, total messages, messages/minute, connection peak, uptime, bytes, version, and a sampled SVG activity chart.
- **Users**: filter or sort the connected-user table and kick a user after confirmation.
- **Rooms**: connected users and retained messages by room.
- **Connections**: recent connection/disconnection records.
- **Live events**: join, leave, message, nickname, kick, and announcement events over SSE.
- **Announcement**: broadcast validated text to all connected clients.

The navigation is keyboard-operable. Layout, contrast, status messages, and the log's `aria-live` region adapt to the system's light/dark preference and smaller screens.

## Authentication and rendering safety

The login form stores the token in `sessionStorage` for the current browser tab. API calls and the SSE `fetch` stream send it in an `Authorization` header. Sign out clears the value. The page never puts the token in a URL.

User-controlled values are inserted with `textContent` and DOM node creation, never `innerHTML`. The server sets a restrictive Content Security Policy, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, and `X-Frame-Options: DENY`.

## Source layout

- `index.html`: accessible login, navigation, tables, chart, and forms.
- `styles.css`: responsive layout and `prefers-color-scheme`.
- `app.js`: API client, rendering, navigation, polling, and reconnecting SSE reader.
- `format.js`: pure display helpers with Node tests under `crates/server/tests/frontend/`.
