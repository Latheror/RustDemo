import { spawn, type ChildProcess } from "node:child_process";
import { createServer } from "node:net";
import { mkdir, mkdtemp, rm } from "node:fs/promises";
import path from "node:path";
import os from "node:os";

import { expect, test, type Browser, type Page } from "@playwright/test";

const adminToken = "rustchat-playwright-test-admin-token";
const workspaceRoot = path.resolve(process.cwd(), "..");
const cargoTargetDirectory = process.env.CARGO_TARGET_DIR
  ? path.resolve(process.cwd(), process.env.CARGO_TARGET_DIR)
  : path.join(workspaceRoot, "target");
const binaryPath = path.join(
  cargoTargetDirectory,
  "debug",
  process.platform === "win32" ? "rustchat-server.exe" : "rustchat-server",
);
const databaseDirectory = await mkdtemp(path.join(os.tmpdir(), "rustchat-e2e-"));
const databasePath = path.join(databaseDirectory, "chat.sqlite").replaceAll("\\", "/");
const databaseUrl = `sqlite://${databasePath}`;

let serverProcess: ChildProcess | undefined;
let serverPort = 0;
let serverLogs = "";

async function unusedPort(): Promise<number> {
  const listener = createServer();
  await new Promise<void>((resolve, reject) => {
    listener.once("error", reject);
    listener.listen(0, "127.0.0.1", resolve);
  });
  const address = listener.address();
  if (!address || typeof address === "string") {
    throw new Error("Could not reserve a local test port.");
  }
  const port = address.port;
  await new Promise<void>((resolve, reject) => {
    listener.close((error) => (error ? reject(error) : resolve()));
  });
  return port;
}

async function waitForServer(): Promise<void> {
  const deadline = Date.now() + 30_000;
  while (Date.now() < deadline) {
    try {
      const response = await fetch(`http://127.0.0.1:${serverPort}/healthz`);
      if (response.ok) return;
    } catch {
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
  }
  throw new Error(`RustChat server did not start.\n${serverLogs}`);
}

async function startServer(port = serverPort): Promise<void> {
  serverPort = port;
  serverLogs = "";
  serverProcess = spawn(
    binaryPath,
    ["--bind", `127.0.0.1:${serverPort}`, "--rate-limit", "30"],
    {
      cwd: workspaceRoot,
      env: {
        ...process.env,
        ADMIN_TOKEN: adminToken,
        DATABASE_URL: databaseUrl,
        RUSTCHAT_TYPING_INTERVAL_MS: "500",
        RUST_LOG: "rustchat_server=warn",
      },
      stdio: ["ignore", "pipe", "pipe"],
    },
  );
  serverProcess.stdout?.on("data", (chunk: Buffer) => {
    serverLogs += chunk.toString();
  });
  serverProcess.stderr?.on("data", (chunk: Buffer) => {
    serverLogs += chunk.toString();
  });
  await waitForServer();
}

async function stopServer(): Promise<void> {
  const processToStop = serverProcess;
  if (!processToStop || processToStop.exitCode !== null) return;
  const exited = new Promise<void>((resolve) => {
    processToStop.once("exit", () => resolve());
  });
  processToStop.kill(process.platform === "win32" ? undefined : "SIGTERM");
  await Promise.race([
    exited,
    new Promise<void>((resolve) => setTimeout(resolve, 8000)),
  ]);
  if (processToStop.exitCode === null) processToStop.kill("SIGKILL");
  serverProcess = undefined;
}

async function enterChat(page: Page, nickname: string): Promise<void> {
  await page.goto(`http://127.0.0.1:${serverPort}/`);
  await page.getByLabel("Display name").fill(nickname);
  await page.getByRole("button", { name: "Enter RustChat" }).click();
  await expect(page.getByRole("heading", { name: "general" })).toBeVisible();
  await expect(page.getByText("Live")).toBeVisible();
  const dismiss = page.getByRole("button", { name: "Dismiss notification" });
  if (await dismiss.count()) await dismiss.click();
}

async function saveScreenshot(page: Page, name: string): Promise<void> {
  const directory = path.join(workspaceRoot, "docs", "wiki", "assets");
  await mkdir(directory, { recursive: true });
  await page.screenshot({ path: path.join(directory, name), fullPage: true });
}

test.describe("RustChat browser experience", () => {
  test.beforeAll(async () => {
    serverPort = await unusedPort();
    await startServer(serverPort);
  });

  test.afterAll(async () => {
    await stopServer();
    await rm(databaseDirectory, { recursive: true, force: true });
  });

  test("chat, room isolation, typing, admin controls, XSS safety, and reconnect", async ({
    browser,
  }: {
    browser: Browser;
  }) => {
    const aliceContext = await browser.newContext({
      viewport: { width: 1440, height: 900 },
    });
    const bobContext = await browser.newContext({
      viewport: { width: 1280, height: 850 },
    });
    const alice = await aliceContext.newPage();
    const bob = await bobContext.newPage();
    await enterChat(alice, "Alice");
    await enterChat(bob, "Bob");

    await alice
      .getByRole("textbox", { name: "Message #general" })
      .fill("Hello from Alice");
    await alice.getByRole("textbox", { name: "Message #general" }).press("Enter");
    await expect(bob.getByText("Hello from Alice")).toBeVisible();
    await expect(alice.getByText("Hello from Alice")).toBeVisible();
    await expect(
      alice.locator(".message-row").filter({ hasText: "Hello from Alice" }),
    ).toHaveCSS("opacity", "1");
    await saveScreenshot(alice, "chat-desktop.png");

    await alice
      .getByRole("textbox", { name: "Message #general" })
      .fill("I am composing…");
    await expect(bob.getByText("Alice is typing…")).toBeVisible();
    await alice.getByRole("textbox", { name: "Message #general" }).fill("");

    await alice.locator(".add-room-button").click();
    await alice.getByLabel("Room name").fill("design");
    await alice.getByRole("button", { name: "Join room" }).click();
    await expect(alice.getByRole("heading", { name: "design" })).toBeVisible();
    await alice
      .getByRole("textbox", { name: "Message #design" })
      .fill("Design room only");
    await alice.getByRole("textbox", { name: "Message #design" }).press("Enter");
    await expect(alice.getByText("Design room only")).toBeVisible();
    await expect(bob.getByText("Design room only")).toHaveCount(0);
    await bob
      .getByRole("textbox", { name: "Message #general" })
      .fill("General room only");
    await bob.getByRole("textbox", { name: "Message #general" }).press("Enter");
    await expect(alice.getByText("General room only")).toHaveCount(0);

    const admin = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    await admin.goto(`http://127.0.0.1:${serverPort}/admin`);
    await admin.getByLabel("Admin token").fill(adminToken);
    await admin.getByRole("button", { name: "Open dashboard" }).click();
    await expect(admin.getByText("Command center")).toBeVisible();
    await admin.getByRole("button", { name: "Announcement" }).click();
    await admin.getByLabel("Message").fill("Maintenance starts shortly.");
    await admin.getByRole("button", { name: "Send announcement" }).click();
    await expect(alice.getByText("Maintenance starts shortly.")).toBeVisible();
    await expect(bob.getByText("Maintenance starts shortly.")).toBeVisible();
    await admin.getByRole("button", { name: "Overview" }).click();
    await expect(admin.getByText("Connected users")).toBeVisible();
    await expect(admin.locator(".admin-view")).toHaveCSS("opacity", "1");
    await saveScreenshot(admin, "admin-desktop.png");

    const mobileContext = await browser.newContext({
      viewport: { width: 390, height: 844 },
      reducedMotion: "reduce",
    });
    const mobile = await mobileContext.newPage();
    await enterChat(mobile, "Mobile");
    await mobile.getByRole("button", { name: "Open room list" }).click();
    await expect(mobile.locator(".room-sidebar")).toHaveClass(/sidebar-open/);
    await mobile.keyboard.press("Escape");
    await expect(mobile.locator(".room-sidebar")).not.toHaveClass(/sidebar-open/);
    await mobile
      .getByRole("textbox", { name: "Message #general" })
      .fill("Quick check-in from mobile");
    await mobile.getByRole("textbox", { name: "Message #general" }).press("Enter");
    await expect(mobile.getByText("Quick check-in from mobile")).toBeVisible();
    await saveScreenshot(mobile, "chat-mobile.png");
    await mobileContext.close();

    await alice
      .getByRole("textbox", { name: "Message #design" })
      .fill("<script>window.__rustchatPwned = true</script>");
    await alice.getByRole("textbox", { name: "Message #design" }).press("Enter");
    await expect(
      alice.getByText("<script>window.__rustchatPwned = true</script>", {
        exact: true,
      }),
    ).toBeVisible();
    expect(
      await alice.evaluate(
        () => (window as Window & { __rustchatPwned?: boolean }).__rustchatPwned,
      ),
    ).toBeUndefined();
    await admin.getByRole("button", { name: "Live events" }).click();
    await expect(admin.getByText(/<script>window\.__rustchatPwned/)).toBeVisible();

    await admin.getByRole("button", { name: "Users" }).click();
    const bobRow = admin.getByRole("row").filter({ hasText: "Bob" });
    await bobRow.getByRole("button", { name: "Kick" }).click();
    await admin.getByRole("button", { name: "Confirm kick" }).click();
    await expect(bob.getByText("You’ve been removed from this chat.")).toBeVisible();

    await stopServer();
    await startServer(serverPort);
    await expect(alice.locator(".connection-pill.status-connected")).toBeVisible({
      timeout: 20_000,
    });
    await alice
      .getByRole("textbox", { name: "Message #design" })
      .fill("Back after restart");
    await alice.getByRole("textbox", { name: "Message #design" }).press("Enter");
    await expect(alice.getByText("Back after restart")).toBeVisible();

    const observer = await browser.newPage();
    await enterChat(observer, "Observer");
    await observer.getByRole("button", { name: "Room design" }).click();
    await expect(observer.getByRole("heading", { name: "design" })).toBeVisible();
    await expect(observer.getByText("Design room only")).toBeVisible();

    await aliceContext.close();
    await bobContext.close();
    await admin.close();
    await observer.close();
  });
});
