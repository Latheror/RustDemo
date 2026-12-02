# Admin dashboard

The dashboard is the `/admin` route in the React SPA. It keeps the Rust admin API and SSE contract while sharing the chat app's design system, theme controls, typography, and responsive behavior.

## Views

- **Overview**: uptime, connected users, active rooms, retained messages, messages/minute, connection peak, transferred payload bytes, version, and a real-time SVG trend.
- **Users**: searchable/sortable sessions with connection address, rooms, message count, and a confirmation dialog for Kick.
- **Rooms** and **Connections**: persisted room activity and recent connection history.
- **Live events**: fetch-based SSE stream with automatic reconnect.
- **Announcement**: validated broadcast message form.

## Authentication and security

The login screen verifies the admin bearer token before displaying data. The token stays in tab-scoped `sessionStorage` and is attached to API and SSE fetch requests. No token is put in a URL. User-controlled values are rendered by React as text; raw HTML is never injected.

The server provides strict CSP and security headers. Fonts and icons are bundled locally; the page makes no CDN requests. See [[Admin-API]] for endpoint details and [[Security]] for the threat model.

## Source and verification

The admin UI is implemented in `web/src/components/admin/AdminPage.tsx`, with `web/src/api/admin.ts` for typed REST/SSE operations. Testing Library covers the token flow and kick confirmation; Playwright verifies admin announcements and kicking against the real Rust server.
