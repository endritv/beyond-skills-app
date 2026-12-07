import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { randomUUID } from "node:crypto";
import { createServer } from "node:net";
import { resolve } from "node:path";
import { createInterface } from "node:readline";
import test from "node:test";
import { chromium } from "playwright";
import { checkAccessibility } from "./browser-harness.mjs";

const baseUrl = process.env.SWITCHYARD_TEST_URL;
const databaseUrl = process.env.TEST_DATABASE_URL;
const inventory = "Inventory API";
const button = (page, name) => page.getByRole("button", { name, exact: true });
const count = (page) => page.locator('[data-goal="inventory-api"] .map-count');

async function startHosted(t) {
  if (baseUrl) return baseUrl;
  const reservation = createServer();
  reservation.listen(0, "127.0.0.1");
  await once(reservation, "listening");
  const port = reservation.address().port;
  await new Promise((done, fail) => reservation.close((error) => error ? fail(error) : done()));
  const origin = "http://127.0.0.1:" + port;
  const server = spawn(resolve("target/debug/switchyard"), [], {
    env: {
      ...process.env,
      SWITCHYARD_MODE: "hosted",
      DATABASE_URL: databaseUrl,
      SWITCHYARD_ORIGIN: origin,
      SWITCHYARD_BIND: "127.0.0.1",
      SWITCHYARD_PORT: String(port),
      OLLAMA_HOST: "http://127.0.0.1:1",
    },
    stdio: ["ignore", "pipe", "inherit"],
  });
  t.after(async () => {
    if (server.pid && server.exitCode === null && server.signalCode === null) {
      const exit = once(server, "exit");
      server.kill();
      await exit;
    }
  });
  const lines = createInterface({ input: server.stdout });
  await new Promise((ready, fail) => {
    lines.on("line", (line) => { if (line.includes(origin)) ready(); });
    lines.on("close", () => fail(new Error("Hosted Switchyard closed before listening.")));
    server.once("error", fail);
  });
  return origin;
}

async function expectCount(page, expected) {
  await count(page).getByText(new RegExp("^" + expected + " developers? ")).waitFor();
}

async function startMap(page) {
  await button(page, "Explore " + inventory).tap();
  await page.locator("#map-preview").getByText("PostgreSQL", { exact: true }).waitFor();
  await button(page, "Save this map").tap();
}

async function register(page, account) {
  await page.getByLabel("Display name").fill(account.name);
  await page.getByLabel("Email").fill(account.email);
  await page.getByLabel("Password").fill(account.password);
  await button(page, "Create account").tap();
  await page.getByRole("heading", { name: "Starting point", exact: true }).waitFor();
}

async function login(page, account) {
  await page.getByLabel("Email").fill(account.email);
  await page.getByLabel("Password").fill(account.password);
  await button(page.locator("#account-dialog"), "Sign in").tap();
  await page.locator("#active-developer").getByText(account.name, { exact: true }).waitFor();
}

test("phone visitors explore maps, register, save, and return to their own route from another device", {
  timeout: 90_000,
  skip: !databaseUrl && !baseUrl ? "set TEST_DATABASE_URL or SWITCHYARD_TEST_URL for the account edition" : false,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const openPhone = async () => {
    const context = await browser.newContext({ viewport: { width: 320, height: 780 }, hasTouch: true, reducedMotion: "reduce" });
    const page = await context.newPage();
    page.setDefaultTimeout(8_000);
    await page.goto(origin);
    await page.getByRole("heading", { name: "Learning maps", exact: true }).waitFor();
    return page;
  };
  const run = randomUUID();
  const first = { name: "Atlas " + run.slice(0, 6), email: "atlas-" + run + "@example.test", password: run };
  const second = { name: "Bex " + run.slice(0, 6), email: "bex-" + run + "@example.test", password: run };

  const page = await openPhone();
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  const initial = await page.request.get(new URL("/api/maps", origin).href);
  assert.ok(initial.ok());
  const baseline = (await initial.json()).maps.find(({ goal_id }) => goal_id === "inventory-api").developer_count;
  await expectCount(page, baseline);
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), 320);
  await page.getByLabel("Find a map").fill("zz missing");
  await page.getByText("No maps match. Try a different skill or category.", { exact: true }).waitFor();
  await button(page, "Clear map filters").tap();
  await page.getByLabel("Category").selectOption("Project");
  await page.getByLabel("Find a map").fill("inventory");
  await page.locator("#map-results-status").getByText("1 map", { exact: true }).waitFor();
  await startMap(page);
  assert.match(await page.locator("#account-goal-note").innerText(), /Inventory API/);
  await register(page, first);
  assert.equal(await page.getByLabel("Destination").inputValue(), "inventory-api");
  await button(page, "Build route").tap();
  await page.locator("#route-summary").getByText(inventory, { exact: true }).waitFor();
  const ownedId = await page.evaluate(() => localStorage.getItem("switchyard.profile"));
  assert.ok(ownedId);
  const apiMeter = page.getByRole("meter", { name: "Self-rated proficiency" });
  await apiMeter.waitFor();
  assert.equal(await apiMeter.evaluate((element) => element.value), 0);
  await button(page, "Mark API done").tap();
  await page.locator("#quest-xp").getByText("25 XP", { exact: true }).waitFor();
  await button(page, "Browse maps").tap();
  await expectCount(page, baseline + 1);
  await startMap(page);
  await page.getByLabel("Developer name").fill("Second Inventory route");
  await button(page, "Build route").tap();
  await page.getByRole("button", { name: "Mark API done", exact: true }).waitFor();
  await button(page, "Browse maps").tap();
  await expectCount(page, baseline + 1);

  const returning = await openPhone();
  await startMap(returning);
  await button(returning, "Use an existing account").tap();
  await login(returning, first);
  assert.equal(await returning.getByLabel("Destination").inputValue(), "inventory-api");
  await button(returning, "Back to maps").tap();
  const original = returning.locator("#owned-maps li").filter({ hasText: first.name });
  await button(original, "Open " + inventory).tap();
  await returning.locator("#quest-xp").getByText("25 XP", { exact: true }).waitFor();
  await button(returning, "Sign out").tap();
  await returning.getByRole("heading", { name: "Learning maps", exact: true }).waitFor();
  assert.equal(await returning.getByText(first.name, { exact: true }).count(), 0);
  assert.equal(await returning.evaluate(() => localStorage.getItem("switchyard.profile")), null);

  const other = await openPhone();
  await startMap(other);
  await register(other, second);
  const crossAccount = await other.request.get(new URL("/api/profiles/" + ownedId, origin).href);
  assert.ok([403, 404].includes(crossAccount.status()));
  const blockedEdit = await other.request.put(new URL("/api/profiles/" + ownedId + "/progress", origin).href, {
    headers: { Origin: origin, "X-Switchyard-Request": "1" },
    data: { version: 1, skill_id: 221, done: false },
  });
  assert.ok([403, 404].includes(blockedEdit.status()));
  await button(other, "Build route").tap();
  await other.locator("#route-summary").getByText(inventory, { exact: true }).waitFor();
  await other.locator("#quest-xp").getByText("0 XP", { exact: true }).waitFor();
  await button(other, "Browse maps").tap();
  await expectCount(other, baseline + 2);
  await checkAccessibility(other);
  await button(other, "Open " + inventory).tap();
  await button(other, "Edit starting point").tap();
  await other.getByLabel("Destination").selectOption("frontend-developer");
  await other.getByLabel("Search skills").fill("HTML");
  await button(other, "Record HTML as known").tap();
  await other.getByLabel("HTML level").selectOption("1");
  const [replan] = await Promise.all([
    other.waitForResponse((response) => response.request().method() === "PUT" && /\/api\/profiles\/[^/]+$/.test(response.url()), { timeout: 8_000 }),
    button(other, "Rebuild route").tap(),
  ]);
  assert.ok(replan.ok(), await replan.text());
  await other.locator("#route-summary").getByText("Frontend Developer", { exact: true }).waitFor();
  await other.locator("#quest-21").tap();
  const learning = other.locator("#quest-detail .learning-panel");
  await learning.getByRole("link").first().waitFor();
  assert.equal(await learning.getByRole("meter", { name: "Self-rated proficiency" }).evaluate((element) => element.value), 1);
  await learning.getByRole("radio").nth(1).check();
  await button(learning, "Check answer").tap();
  await learning.getByText(/Knowledge check: Passed/).waitFor();
  const credential = other.locator("#route-credentials article").first();
  const earned = credential.getByLabel("I received this credential from the issuer");
  const prep = credential.getByRole("progressbar");
  const milestone = credential.getByRole("checkbox").first();
  await prep.locator('xpath=self::*[@value="0"]').waitFor();
  await milestone.check();
  await prep.locator('xpath=self::*[@value="1"]').waitFor();
  await milestone.uncheck();
  await prep.locator('xpath=self::*[@value="0"]').waitFor();
  await earned.check();
  await credential.getByText("Progress saved.", { exact: true }).waitFor();
  assert.equal(await prep.evaluate((element) => element.value), 0);
  await other.reload();
  await other.locator("#quest-21").tap();
  await learning.getByText(/Knowledge check: Passed/).waitFor();
  assert.equal(await earned.isChecked(), true);
  await button(other, "Browse maps").tap();
  await expectCount(other, baseline + 1);
  await button(other, "Open Frontend Developer").tap();
  await other.locator("#rank-tier").waitFor();
  await learning.getByText(/Knowledge check: Passed/).waitFor();
  const revoked = await other.request.post(new URL("/api/auth/logout", origin).href, {
    headers: { Origin: origin, "X-Switchyard-Request": "1" },
  });
  assert.ok(revoked.ok());
  await button(other, "Mark HTML done").tap();
  await other.getByText("Your session expired. Sign in to continue.", { exact: true }).waitFor();
  assert.equal(await other.locator("#quest-detail").textContent(), "");
  assert.deepEqual(errors, []);
});
