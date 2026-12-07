import AxeBuilder from "@axe-core/playwright";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { chromium } from "playwright";

export async function startBrowserJourney(t) {
  const dir = await mkdtemp(join(tmpdir(), "switchyard-browser-"));
  const server = spawn(resolve("target/debug/switchyard"), [], {
    env: { ...process.env, SWITCHYARD_DB: join(dir, "test.sqlite3"), SWITCHYARD_PORT: "0", OLLAMA_HOST: "http://127.0.0.1:1" },
    stdio: ["ignore", "pipe", "inherit"],
  });
  t.after(async () => {
    if (server.pid && server.exitCode === null && server.signalCode === null) {
      const exit = once(server, "exit");
      server.kill();
      await exit;
    }
    await rm(dir, { recursive: true, force: true });
  });
  const lines = createInterface({ input: server.stdout });
  const ready = new Promise((resolve, reject) => {
    lines.once("line", resolve);
    lines.once("close", () => reject(new Error("Switchyard stopped before printing its address.")));
    server.once("error", reject);
  });
  const url = (await ready).match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
  assert.ok(url, "the server printed its loopback address");

  const browser = await chromium.launch();
  t.after(() => browser.close());
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, reducedMotion: "reduce", hasTouch: true });
  const page = await context.newPage();
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  page.setDefaultTimeout(8_000);
  await page.goto(url);
  return { url, context, page, errors };
}

export async function checkAccessibility(page) {
  const { violations } = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    .analyze();
  assert.deepEqual(violations.map(({ id, nodes }) => ({ id, elements: nodes.map(node => node.target) })), []);
}
