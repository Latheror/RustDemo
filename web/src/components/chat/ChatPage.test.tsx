import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ChatPage } from "./ChatPage";
import { useChatStore } from "../../stores/chatStore";

const connection = vi.hoisted(() => ({
  send: vi.fn(() => true),
  typing: vi.fn(),
}));

vi.mock("../../hooks/useChatConnection", () => ({
  useChatConnection: () => connection,
}));

function renderChat() {
  return render(
    <MemoryRouter>
      <ChatPage />
    </MemoryRouter>,
  );
}

describe("chat components", () => {
  beforeEach(() => {
    useChatStore.getState().reset();
    sessionStorage.clear();
    connection.send.mockClear();
    connection.typing.mockClear();
  });

  it("validates the nickname before opening the chat", async () => {
    const user = userEvent.setup();
    renderChat();
    await user.type(screen.getByLabelText("Display name"), "A!");
    await user.click(screen.getByRole("button", { name: /enter rustchat/i }));
    expect(screen.getByRole("alert")).toHaveTextContent("Use only letters");

    await user.clear(screen.getByLabelText("Display name"));
    await user.type(screen.getByLabelText("Display name"), "Ada");
    await user.click(screen.getByRole("button", { name: /enter rustchat/i }));
    expect(await screen.findByRole("heading", { name: /general/i })).toBeVisible();
    expect(sessionStorage.getItem("rustchat-nickname")).toBe("Ada");
  });

  it("sends a message and shows unread room badges", async () => {
    useChatStore.setState({
      nickname: "Ada",
      connection: "connected",
      rooms: ["general", "design"],
    });
    renderChat();
    const composer = screen.getByRole("textbox", { name: "Message #general" });
    fireEvent.change(composer, { target: { value: "Hello team" } });
    fireEvent.keyDown(composer, { key: "Enter", code: "Enter", shiftKey: false });
    await waitFor(() => {
      expect(connection.send).toHaveBeenCalledWith({
        type: "say",
        room: "general",
        text: "Hello team",
      });
    });

    useChatStore.getState().receive({
      type: "message",
      id: "unread-1",
      room: "design",
      from: "Lin",
      text: "Fresh notes",
      ts: "2026-12-01T10:00:00Z",
    });
    expect(useChatStore.getState().unread.design).toBe(1);
    expect(
      await screen.findByRole("button", { name: /design.*1 unread/i }),
    ).toBeVisible();
  });
});
