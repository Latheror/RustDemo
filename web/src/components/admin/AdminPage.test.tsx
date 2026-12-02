import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { AdminPage } from "./AdminPage";

const fixtures = vi.hoisted(() => ({
  stats: {
    uptime_seconds: 900,
    connected_users: 1,
    active_rooms: 1,
    total_messages: 12,
    messages_per_minute: 2,
    connection_peak: 3,
    bytes_exchanged: 5120,
    version: "0.1.0",
  },
  users: [
    {
      id: "alice-id",
      nickname: "Alice",
      ip: "127.0.0.1",
      connected_at: "2026-12-01T10:00:00Z",
      rooms: ["general"],
      message_count: 4,
    },
  ],
}));

function renderAdmin() {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return render(
    <QueryClientProvider client={queryClient}>
      <AdminPage />
    </QueryClientProvider>,
  );
}

describe("admin dashboard", () => {
  beforeEach(() => {
    sessionStorage.clear();
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = typeof input === "string" ? input : input.toString();
        if (url.endsWith("/api/admin/events")) {
          return {
            ok: true,
            status: 200,
            body: {
              getReader: () => ({
                read: () => new Promise<never>(() => {}),
                releaseLock: () => {},
              }),
            },
          } as unknown as Response;
        }
        if (url.includes("/kick") && init?.method === "POST") {
          return {
            ok: true,
            status: 200,
            json: async () => ({ status: "kicked" }),
          } as Response;
        }
        const payload = url.endsWith("/stats")
          ? fixtures.stats
          : url.endsWith("/users")
            ? fixtures.users
            : url.endsWith("/rooms")
              ? [{ name: "general", user_count: 1, message_count: 12 }]
              : [];
        return { ok: true, status: 200, json: async () => payload } as Response;
      }),
    );
  });

  it("authenticates with the admin token and shows statistics", async () => {
    const user = userEvent.setup();
    renderAdmin();
    await user.type(screen.getByLabelText("Admin token"), "test-admin-token-value");
    await user.click(screen.getByRole("button", { name: "Open dashboard" }));
    expect(await screen.findByText("Command center")).toBeVisible();
    expect(await screen.findByText("12")).toBeVisible();
    expect(sessionStorage.getItem("rustchat-admin-token")).toBe(
      "test-admin-token-value",
    );
  });

  it("filters users and requires confirmation before kicking", async () => {
    sessionStorage.setItem("rustchat-admin-token", "test-admin-token-value");
    const user = userEvent.setup();
    renderAdmin();
    await user.click(
      within(screen.getByRole("navigation", { name: "Admin sections" })).getByRole(
        "button",
        { name: "Users" },
      ),
    );
    expect(await screen.findByText("Alice")).toBeVisible();
    await user.type(screen.getByLabelText("Filter users"), "nobody");
    expect(screen.getByText("No connected users match this filter.")).toBeVisible();
    await user.clear(screen.getByLabelText("Filter users"));
    await user.click(await screen.findByRole("button", { name: "Kick" }));
    expect(screen.getByRole("dialog")).toHaveTextContent("Remove Alice?");
    await user.click(screen.getByRole("button", { name: "Confirm kick" }));
    await waitFor(() => {
      expect(fetch).toHaveBeenCalledWith(
        "/api/admin/users/alice-id/kick",
        expect.objectContaining({ method: "POST" }),
      );
    });
  });
});
