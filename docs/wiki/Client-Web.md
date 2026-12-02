# Web client

The browser application lives in `web/` and is a single React/TypeScript SPA. React Router serves chat at `/` and administration at `/admin`. Vite provides local HMR; `npm run build` produces `web/dist`, which Axum embeds in the server binary. The server fallback returns `index.html` for SPA routes while `/api/*`, `/ws`, `/healthz`, and static assets retain their server behavior.

## Architecture

- **Protocol and transport**: `src/lib/chatClient.ts` sends versioned JSON over the browser WebSocket, handles handshake messages, room lists, server events, typing signals, and exponential reconnect backoff.
- **State**: `src/stores/chatStore.ts` is the Zustand store for nickname, active/known rooms, messages, unread badges, members, typing indicators, connection state, theme, and toasts.
- **Components**: `src/components/chat/ChatPage.tsx` provides onboarding, chat layout, composer, room navigation, message timeline, members, and responsive drawers.
- **Routing**: `src/App.tsx` routes `/` and `/admin`.
- **Admin data**: `src/api/admin.ts` provides bearer-authenticated requests and the fetch-based SSE reader; `AdminPage.tsx` uses TanStack Query.
- **Design system**: `src/style.css` imports Tailwind and defines the local Inter typography, palette, responsive surfaces, motion, and reduced-motion behavior.

The markdown formatter returns typed tokens and only creates links with `http:` or `https:` URLs. It never uses raw HTML. All user-provided text is rendered through React text nodes.

## Chat design

The chat uses a centered nickname card, a three-zone desktop layout, stable initials/colors, day and author grouping, intelligent scroll behavior, unread badges, an online-presence panel, responsive room/user drawers, and a sticky composer. `/nick`, `/join`, `/leave`, `/rooms`, and `/users` are available through suggestions. Enter sends; Shift+Enter adds a line. Ctrl+K opens room search; Escape closes transient panels.

The manual theme selector cycles between system, dark, and light. The interface respects reduced-motion preference, keyboard focus, ARIA labels/live regions, and mobile safe areas.

## Admin dashboard

`/admin` is part of the same SPA and uses the existing Rust API:

- overview statistics and a live sampled messages/minute SVG chart;
- user filtering/sorting and a confirmation dialog for kick;
- rooms, connection history, SSE event log, and announcement form;
- tab-scoped sessionStorage token, Authorization headers, and reconnecting SSE.

## Screenshots

The Playwright workflow records the main views as artifacts and writes reference captures here:

![Desktop chat](assets/chat-desktop.png)

![Mobile chat](assets/chat-mobile.png)

![Admin dashboard](assets/admin-desktop.png)

## Development and tests

```powershell
Set-Location web
npm ci
npm run dev -- --open
```

The dev server proxies `/api`, `/ws`, and `/healthz` to the Rust server at `127.0.0.1:3000`. `npm run test` runs Vitest/Testing Library; `npm run test:e2e` builds the SPA and Rust binary and runs the real-server Playwright scenario.
