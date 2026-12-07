import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import test from "node:test";
import AxeBuilder from "@axe-core/playwright";
import { chromium } from "playwright";

async function checkAccessibility(page) {
  const { violations } = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    .analyze();
  assert.deepEqual(violations.map(({ id, nodes }) => ({ id, elements: nodes.map(node => node.target) })), []);
}

test("a learner rebuilds a route, keeps progress and recovers a stale tab", { timeout: 60_000 }, async (t) => {
  const dir = await mkdtemp(join(tmpdir(), "switchyard-browser-"));
  const server = spawn(resolve("target/debug/switchyard"), [], {
    env: { ...process.env, SWITCHYARD_DB: join(dir, "test.sqlite3"), SWITCHYARD_PORT: "0", OLLAMA_HOST: "http://127.0.0.1:1" },
    stdio: ["ignore", "pipe", "inherit"],
  });
  t.after(async () => {
    if (server.exitCode === null && server.signalCode === null) {
      const exit = once(server, "exit");
      server.kill();
      await exit;
    }
    await rm(dir, { recursive: true, force: true });
  });
  const lines = createInterface({ input: server.stdout });
  const [ready] = await Promise.race([once(lines, "line"), once(server, "error").then(([err]) => { throw err; })]);
  const url = ready.match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
  assert.ok(url, "the server printed its loopback address");
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, reducedMotion: "reduce", hasTouch: true });
  const page = await context.newPage();
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  page.setDefaultTimeout(8_000);
  await page.goto(url);
  await page.getByRole("button", { name: "Try example" }).waitFor();
  await checkAccessibility(page);
  await page.getByRole("button", { name: "Try example" }).click();
  await page.getByText("SQL (working)", { exact: true }).waitFor();
  assert.equal(await page.locator("#next-title").innerText(), "API");
  const station = (name, tab = page) => tab.locator(".quest-node").filter({ has: tab.getByText(name, { exact: true }) });
  assert.equal(await station("SQL").count(), 0);
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  await page.getByText("Prerequisites you already meet", { exact: true }).click();
  assert.match(await page.locator(".route-brief").innerText(), /SQL.*meets the prerequisite for PostgreSQL/);
  await station("API").focus();
  await page.keyboard.press("End");
  assert.equal(await page.locator("#quest-title").innerText(), "Docker");
  assert.equal(await page.locator(".quest-reveal").evaluate(el => getComputedStyle(el).animationName), "none");
  assert.equal(await page.locator("#quest-xp").innerText(), "0 XP");
  await page.keyboard.press("Home");
  assert.equal(await page.locator("#quest-title").innerText(), "API");

  const staleTab = await context.newPage();
  await staleTab.goto(url);
  const mark = { name: "Mark API done", exact: true };
  await staleTab.getByRole("button", mark).waitFor();
  await page.getByRole("button", mark).click();
  await page.locator("#next-title").filter({ hasText: /^REST API$/ }).waitFor();
  assert.equal(await page.locator("#quest-xp").innerText(), "25 XP");
  await staleTab.getByRole("button", mark).click();
  await staleTab.getByRole("button", { name: "Load latest route" }).click();
  await station("API", staleTab).click();
  await staleTab.getByRole("button", { name: "Undo completion for API", exact: true }).waitFor();

  await page.getByRole("button", { name: "Get coached exercise" }).click();
  await page.getByRole("heading", { name: "Built-in exercise" }).waitFor();
  await checkAccessibility(page);
  await page.getByRole("button", { name: "Edit starting point" }).click();
  await page.getByLabel("Search skills").fill("Git");
  await page.getByRole("button", { name: "Add Git to route", exact: true }).click();
  await page.getByLabel("Search skills").fill("Docker");
  await page.getByRole("button", { name: "Exclude Docker", exact: true }).click();
  await page.getByRole("button", { name: "Rebuild route" }).click();
  await page.getByText("Route changes", { exact: true }).waitFor();
  assert.match(await page.locator("#route-changes").innerText(), /Added Git/);
  assert.match(await page.locator("#route-changes").innerText(), /Removed Docker/);
  assert.match(await page.locator("#route-changes").innerText(), /Kept 1 completed step/);
  await page.reload();
  await station("Git").waitFor();
  assert.equal(await page.locator("#quest-xp").innerText(), "25 XP");
  await station("API").tap();
  await page.getByRole("button", { name: "Undo completion for API", exact: true }).click();
  await page.locator("#quest-xp").filter({ hasText: /^0 XP$/ }).waitFor();
  await page.getByRole("button", mark).click();
  await page.locator("#quest-xp").filter({ hasText: /^25 XP$/ }).waitFor();
  assert.deepEqual(errors, []);
});
