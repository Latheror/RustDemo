import { describe, expect, it } from "vitest";

import {
  avatarPalette,
  groupMessages,
  initials,
  parseInlineMarkdown,
  validateMessage,
  validateNickname,
  validateRoom,
} from "./validation";

describe("chat validation", () => {
  it("accepts valid names and rooms and explains invalid input", () => {
    expect(validateNickname("Ada_7")).toBeNull();
    expect(validateNickname("<script>")).toContain("letters");
    expect(validateRoom("design-notes")).toBeNull();
    expect(validateRoom("Design")).toContain("lowercase");
    expect(validateMessage("  hello  ")).toBeNull();
    expect(validateMessage(" \n ")).toContain("2000");
  });
});

describe("safe inline markdown", () => {
  it("creates formatting and links only for safe protocols", () => {
    expect(parseInlineMarkdown("**bold** and *soft* `code`")).toEqual([
      { kind: "bold", value: "bold" },
      { kind: "text", value: " and " },
      { kind: "italic", value: "soft" },
      { kind: "text", value: " " },
      { kind: "code", value: "code" },
    ]);
    expect(parseInlineMarkdown("[safe](https://example.test)")[0]).toEqual({
      kind: "link",
      value: "safe",
      href: "https://example.test/",
    });
  });

  it("keeps raw HTML and javascript URLs as plain text", () => {
    const raw = "<script>window.pwned = true</script>";
    expect(parseInlineMarkdown(raw)).toEqual([{ kind: "text", value: raw }]);
    const unsafe = parseInlineMarkdown("[run](javascript:alert(1))");
    expect(unsafe.every((token) => token.kind === "text")).toBe(true);
    expect(unsafe.map((token) => token.value).join("")).toBe(
      "[run](javascript:alert(1))",
    );
  });
});

describe("message grouping and identity", () => {
  it("groups consecutive messages by author and separates calendar days", () => {
    const groups = groupMessages([
      {
        id: "1",
        room: "general",
        from: "Ada",
        text: "one",
        ts: "2026-01-01T10:00:00Z",
        kind: "message",
      },
      {
        id: "2",
        room: "general",
        from: "Ada",
        text: "two",
        ts: "2026-01-01T10:01:00Z",
        kind: "message",
      },
      {
        id: "3",
        room: "general",
        from: "Lin",
        text: "next day",
        ts: "2026-01-02T10:00:00Z",
        kind: "message",
      },
    ]);
    expect(groups.filter((item) => item.kind === "day")).toHaveLength(2);
    expect(
      groups
        .filter((item) => item.kind === "message")
        .map((item) => item.kind === "message" && item.grouped),
    ).toEqual([false, true, false]);
  });

  it("creates stable initials and avatar palette values", () => {
    expect(initials("Ada Lovelace")).toBe("AL");
    expect(initials("Mira")).toBe("MI");
    expect(avatarPalette("Ada")).toBe(avatarPalette("ada"));
  });
});
