import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { randomUUID } from "node:crypto";
import { createServer } from "node:net";
import { resolve } from "node:path";
import { createInterface } from "node:readline";
import test from "node:test";
import { chromium, request } from "playwright";
import { checkAccessibility } from "./browser-harness.mjs";

const baseUrl = process.env.SWITCHYARD_TEST_URL;
const databaseUrl = process.env.TEST_DATABASE_URL;
const inventory = "Inventory API";
const button = (page, name) => page.getByRole("button", { name, exact: true });
const count = (page) => page.locator('[data-goal="inventory-api"] .map-count');
const characterPicker = (page) => page.locator("#character-picker");
const portrait = (page, name) => page.locator("#character-avatar").and(page.getByRole("img", { name, exact: true }));

async function setFixtureCharacterTime(api, origin, timing) {
  const { user } = await (await api.get(origin + "/api/auth/me")).json();
  assert.match(user.id, /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/);
  const database = new URL(databaseUrl);
  const timestamp = { legacy: "NULL", expired: "clock_timestamp() - interval '49 hours'" }[timing];
  assert.ok(timestamp);
  const { status, stdout } = spawnSync("psql", [
    "-XqAt", "-v", "ON_ERROR_STOP=1", "-c",
    "UPDATE accounts SET character_changed_at = " + timestamp + " WHERE id = '" + user.id + "' RETURNING id",
  ], {
    encoding: "utf8",
    env: {
      ...process.env,
      PGHOST: database.searchParams.get("host") || database.hostname,
      PGPORT: database.searchParams.get("port") || database.port || "5432",
      PGUSER: decodeURIComponent(database.username),
      PGPASSWORD: decodeURIComponent(database.password),
      PGDATABASE: decodeURIComponent(database.pathname.slice(1)),
      PGSSLMODE: database.searchParams.get("sslmode") || "prefer",
    },
  });
  assert.equal(status, 0, "psql must be available and able to reach the disposable test database");
  assert.equal(stdout.trim(), user.id);
}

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

async function startMap(page, name = inventory, target = "PostgreSQL") {
  await button(page, "Explore " + name).tap();
  await page.locator("#map-preview .preview-route").getByText(target, { exact: true }).waitFor();
  await button(page, "Use this map").tap();
}

async function chooseCharacterRadio(page, id) {
  const picker = characterPicker(page);
  await picker.waitFor();
  const option = picker.locator(`input[value="${id}"]`);
  await option.focus();
  await option.press("Space");
  assert.equal(await option.isChecked(), true);
  return option;
}

async function selectCharacter(page, id) {
  const picker = characterPicker(page);
  await chooseCharacterRadio(page, id);
  await button(picker, "Confirm character").tap();
  await picker.waitFor({ state: "hidden" });
}

async function fillRegistration(page, account) {
  const form = page.locator("#account-form");
  await form.getByLabel("Display name", { exact: true }).fill(account.name);
  await form.getByLabel("Email", { exact: true }).fill(account.email);
  await form.getByLabel("Password", { exact: true }).fill(account.password);
  await form.getByLabel("Confirm password", { exact: true }).fill(account.password);
}

async function submitRegistration(page, account) {
  await fillRegistration(page, account);
  await button(page, "Create account").tap();
}

async function register(page, account, character = "cartographer-male") {
  await submitRegistration(page, account);
  await selectCharacter(page, character);
  await page.getByRole("heading", { name: "Starting point", exact: true }).waitFor();
}

async function login(page, account) {
  const form = page.locator("#account-form");
  await form.getByLabel("Email", { exact: true }).fill(account.email);
  await form.getByLabel("Password", { exact: true }).fill(account.password);
  await button(form, "Sign in").tap();
  await page.locator("#active-developer").getByText(account.name, { exact: true }).waitFor();
}

test("credential recommendations follow the visible stations and preserve off-route progress", {
  timeout: 50_000,
  skip: !databaseUrl && !baseUrl,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 320, height: 780 }, hasTouch: true, reducedMotion: "reduce" });
  page.setDefaultTimeout(6_000);
  await page.goto(origin + "/?map=python-data-stack");
  const preview = page.locator("#map-preview");
  await preview.locator(".preview-route li").first().waitFor();
  const credentials = preview.locator("#preview-credentials");
  await credentials.locator("summary").tap();
  const sqlLink = region => region.locator('a[href="https://www.hackerrank.com/skills-verification/sql_basic"]');
  const cka = region => region.locator('a[href*="/certification/cka/"]');
  await sqlLink(credentials).waitFor();
  assert.equal(await cka(credentials).count(), 0);
  assert.equal(await credentials.locator('a[href*="/azure-fundamentals/"]').count(), 0);
  const sqlCard = credentials.locator("article").filter({ has: sqlLink(page) });
  assert.match(await sqlCard.innerText(), /On this route:\s*SQL\b/i);
  await preview.getByText("Try starting skills", { exact: true }).tap();
  await preview.getByLabel("Know SQL", { exact: true }).check();
  await preview.locator(".preview-route").getByText("SQL", { exact: true }).waitFor({ state: "detached" });
  await sqlLink(credentials).waitFor({ state: "detached" });
  await preview.getByLabel("Know SQL", { exact: true }).uncheck();
  await sqlLink(credentials).waitFor();
  const knownSkills = preview.locator("input[type=checkbox]");
  for (const checkbox of await knownSkills.all()) {
    await checkbox.check();
  }
  for (const level of await preview.getByRole("combobox").all()) {
    await level.selectOption("2");
  }
  await preview.getByText("Your starting skills meet this map’s requirements.", { exact: true }).waitFor();
  await credentials.getByText(/no practice steps/i).waitFor();
  assert.equal(await credentials.getByRole("link").count(), 0);
  await button(preview, "Close").tap();
  await button(page, "Explore Platform Engineer").tap();
  await credentials.locator("summary").tap();
  await cka(credentials).waitFor();
  assert.equal(await sqlLink(credentials).count(), 0);
  await button(preview, "Close").tap();
  await button(page, "Explore Go HTTP Service").tap();
  await credentials.locator("summary").tap();
  const firstCredential = credentials.locator("article").first();
  await firstCredential.locator('a[href$="/golang_basic"]').waitFor();

  await seedCharacterAccount(page.request, origin, "Credential learner", "mechanist-female");
  await saveHostedFixture(page.request, origin, { goal_id: "python-data-stack" });
  await page.goto(origin);
  await button(page, "Open Python Data Stack").tap();
  const portfolio = page.locator("#route-credentials");
  const tracked = portfolio.locator("article").filter({ has: sqlLink(page) });
  await tracked.getByRole("checkbox").first().check();
  await tracked.getByText("Progress saved.", { exact: true }).waitFor();
  await button(page, "Edit starting point").tap();
  await page.getByLabel("Search skills").fill("SQL");
  await button(page, "Exclude · SQL").tap();
  await button(page, "Rebuild route").tap();
  await page.locator("#quest-92").waitFor({ state: "detached" });
  const history = portfolio.locator("details").filter({ has: page.getByText("Other tracked credentials", { exact: true }) });
  await history.locator("summary").waitFor();
  assert.equal(await sqlLink(history).count(), 1);
  await page.reload();
  await history.locator("summary").tap();
  assert.equal(await cka(portfolio).count(), 0);
  assert.equal(await tracked.getByRole("checkbox").first().isChecked(), true);
});

test("a playable preview ignores stale ratings and carries the chosen draft through signup", {
  timeout: 55_000,
  skip: !databaseUrl && !baseUrl ? "set TEST_DATABASE_URL or SWITCHYARD_TEST_URL for the account edition" : false,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const context = await browser.newContext({ viewport: { width: 320, height: 780 }, hasTouch: true, reducedMotion: "reduce" });
  const page = await context.newPage();
  page.setDefaultTimeout(8_000);
  const preview = page.locator("#map-preview");
  const stops = preview.locator(".preview-route li");
  const sql = preview.locator(".preview-route").getByText("SQL", { exact: true });
  const postgres = preview.locator(".preview-route").getByText("PostgreSQL", { exact: true });
  const knownSql = preview.getByRole("checkbox", { name: "Know SQL", exact: true });
  const accountForm = page.locator("#account-dialog");
  const parkResponse = Promise.withResolvers();
  const releaseResponse = Promise.withResolvers();
  const userId = randomUUID();
  let profileWrites = 0;
  let credentialReads = 0;
  page.on("request", (request) => {
    const pathname = new URL(request.url()).pathname;
    if (pathname === "/api/profiles" && request.method() === "POST") profileWrites++;
    if (pathname === "/api/learning/credentials" && request.method() === "GET") credentialReads++;
  });
  t.after(() => releaseResponse.resolve());

  async function explore() {
    await button(page, "Explore Inventory API").tap();
    await preview.getByRole("heading", { name: "Practice route", exact: true }).waitFor();
    await sql.waitFor();
    await preview.getByText("Try starting skills", { exact: true }).tap();
    await knownSql.waitFor();
    assert.equal(await knownSql.isChecked(), false);
  }

  await page.goto(origin);
  await explore();
  const useMap = button(preview, "Use this map");
  const saveBounds = await useMap.boundingBox();
  assert.ok(saveBounds && saveBounds.y >= 0 && saveBounds.y + saveBounds.height <= page.viewportSize().height);
  assert.equal(await useMap.getAttribute("aria-describedby"), "preview-save-note");
  await preview.getByText("Sign in or create an account to set up your route.", { exact: true }).waitFor();
  const baseline = await stops.allTextContents();
  assert.equal(baseline.length, 7);
  const timeLabel = preview.getByRole("status").filter({ hasText: /min total/ });
  const baselineTime = await timeLabel.textContent();
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), 320);
  const credentials = preview.locator("#preview-credentials");
  const credentialsSummary = credentials.locator("summary").filter({ hasText: /^External credentials$/ });
  assert.equal(await credentials.evaluate((element) => element.open), false);
  assert.equal(credentialReads, 0);
  assert.equal(await credentials.evaluate((element) => Boolean(
    document.querySelector(".preview-route").compareDocumentPosition(element) & Node.DOCUMENT_POSITION_FOLLOWING
  )), true);
  await credentialsSummary.press("Enter");
  await credentials.getByText("Sign in to save credential progress.", { exact: true }).waitFor();
  assert.equal(credentialReads, 1);
  await credentialsSummary.press("Enter");
  assert.equal(await credentials.evaluate((element) => element.open), false);
  await checkAccessibility(page);
  const previewPath = "**/api/maps/inventory-api/preview";
  let heldSqlResponse = false;
  const intercept = async (route) => {
    const { skills } = route.request().postDataJSON();
    if (skills.length !== 1 || heldSqlResponse) return route.continue();
    heldSqlResponse = true;
    const response = await route.fetch();
    parkResponse.resolve();
    await releaseResponse.promise;
    await route.fulfill({ response });
  };
  await page.route(previewPath, intercept);
  await knownSql.check();
  await parkResponse.promise;
  await knownSql.uncheck();
  await timeLabel.waitFor();
  const stale = page.waitForResponse((response) => response.url().endsWith("/maps/inventory-api/preview") &&
    response.request().postDataJSON().skills.length === 1);
  releaseResponse.resolve();
  await (await stale).finished();
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  assert.deepEqual(await stops.allTextContents(), baseline);
  assert.equal(await timeLabel.textContent(), baselineTime);
  await page.unroute(previewPath, intercept);

  await knownSql.check();
  await sql.waitFor({ state: "detached" });
  await postgres.waitFor();
  assert.equal(await stops.count(), baseline.length - 1);
  assert.notEqual(await timeLabel.textContent(), baselineTime);
  assert.equal(new URL(page.url()).searchParams.has("skills"), false);
  await useMap.tap();
  await accountForm.waitFor();
  await button(accountForm, "Close").tap();
  await accountForm.waitFor({ state: "hidden" });
  await page.waitForFunction(() => sessionStorage.getItem("switchyard.character-pending-map") === null);
  await page.reload();
  await button(page, "Explore Inventory API").waitFor();
  assert.equal(await accountForm.isVisible(), false);

  await explore();
  await knownSql.check();
  await sql.waitFor({ state: "detached" });
  await useMap.tap();
  await accountForm.waitFor();
  await accountForm.getByText(/Inventory API stays selected.*before building and saving your route/).waitFor();
  await page.reload();
  await accountForm.waitFor();
  await submitRegistration(page, { name: "Preview learner", email: "preview-" + userId + "@example.test", password: userId });
  await characterPicker(page).waitFor();
  await characterPicker(page).locator("#character-pending-map").getByText(/Inventory API/).waitFor();
  await page.reload();
  await selectCharacter(page, "archivist-female");
  const sqlLevel = page.getByLabel("SQL level", { exact: true });
  await sqlLevel.waitFor();
  assert.equal(await sqlLevel.inputValue(), "1");
  assert.equal(await page.getByLabel("Destination").inputValue(), "inventory-api");
  await page.reload();
  await sqlLevel.waitFor();
  assert.equal(await sqlLevel.inputValue(), "1");
  await page.getByText(/Build route saves your starting point/).waitFor();
  const profileCreated = page.waitForResponse((response) =>
    response.url() === origin + "/api/profiles" && response.request().method() === "POST");
  assert.equal(profileWrites, 0);
  await button(page, "Build route").tap();
  const saved = await (await profileCreated).json();
  assert.equal(profileWrites, 1);
  assert.deepEqual(saved.profile.skills, [{ id: 92, level: 1 }]);
  assert.ok(saved.steps.every((step) => !step.done));
  assert.ok(saved.steps.some((step) => step.id === 14));
  assert.ok(saved.steps.every((step) => step.id !== 92));

  await button(page, "Browse maps").tap();
  await explore();
  await preview.getByText("Choose a character if needed, then review your starting skills.", { exact: true }).waitFor();
  await knownSql.check();
  await sql.waitFor({ state: "detached" });
  await useMap.tap();
  await sqlLevel.waitFor();
  await button(page, "Start with no rated skills").press("Enter");
  await sqlLevel.waitFor({ state: "detached" });
  const skillSearch = page.getByLabel("Search skills");
  assert.equal(await skillSearch.evaluate((element) => element === document.activeElement), true);
  await page.reload();
  await button(page, "Build route").waitFor({ state: "visible" });
  assert.equal(await sqlLevel.count(), 0);
  assert.equal(profileWrites, 1);
  const [emptyRoute] = await Promise.all([
    page.waitForResponse((response) => response.url() === origin + "/api/profiles" &&
      response.request().method() === "POST"),
    button(page, "Build route").press("Enter"),
  ]);
  assert.ok(emptyRoute.ok());
  const withoutRatings = await emptyRoute.json();
  assert.deepEqual(withoutRatings.profile.skills, []);
  assert.equal(withoutRatings.profile.goal_id, "inventory-api");
  assert.ok(withoutRatings.steps.some((step) => step.id === 92 && !step.done));
  assert.equal(profileWrites, 2);
});

test("undoing the station that earned Epic restores the same character in Rare gear", {
  skip: !databaseUrl && !baseUrl,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 320, height: 780 }, hasTouch: true, reducedMotion: "reduce" });
  page.setDefaultTimeout(8_000);
  const run = randomUUID();
  const headers = { Origin: origin, "X-Switchyard-Request": "1" };
  assert.ok((await page.request.post(origin + "/api/auth/register", { headers,
    data: { name: "Workshop learner", email: run + "@example.test", password: run, password_confirmation: run },
  })).ok());
  assert.ok((await page.request.put(origin + "/api/character", { headers, data: { character_id: "mechanist-female" } })).ok());
  const catalog = await (await page.request.get(origin + "/api/catalog")).json();
  const skills = catalog.skills.slice(0, 9).map(({ id }, i) => ({ id, level: i === 8 ? 2 : 3 }));
  const response = await page.request.post(origin + "/api/profiles", { headers,
    data: { goal_id: "inventory-api", experience_years: 1, skills, added: [], excluded: [] },
  });
  assert.ok(response.ok());
  const route = await response.json();
  const station = route.steps.find(({ id }) => id === route.next_id);
  await page.goto(origin);
  await button(page, "Open Inventory API").tap();

  async function expectUniform(tier, file) {
    const frame = page.locator('#character-avatar-frame[data-tier="' + tier + '"]');
    await frame.locator('img[src="/characters/' + file + '.webp"]').waitFor();
    assert.equal(await frame.locator("img").getAttribute("alt"), "Bug Wrangler, Female");
    assert.ok((await frame.locator("img").evaluate((img) => getComputedStyle(img).backgroundImage))
      .includes("/characters/rank-" + tier + ".webp"));
  }
  await expectUniform("rare", "mechanist-female");
  await button(page, "Mark " + station.name + " done").tap();
  await expectUniform("epic", "mechanist-female-veteran");
  await page.locator("#quest-" + station.id).tap();
  await button(page, "Undo completion for " + station.name).tap();
  await expectUniform("rare", "mechanist-female");
  await page.reload();
  await expectUniform("rare", "mechanist-female");
  const persisted = await (await page.request.get(origin + "/api/character")).json();
  assert.equal(persisted.selected_id, "mechanist-female");
  assert.equal(persisted.rank.points, 26);
});

test("a first choice saved in another tab can finish onboarding without replacing a local candidate", {
  skip: !databaseUrl && !baseUrl,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const context = await browser.newContext({ hasTouch: true });
  const pending = await context.newPage();
  pending.setDefaultTimeout(8_000);
  await pending.goto(origin);
  await startMap(pending);
  const run = randomUUID();
  await submitRegistration(pending, { name: "Workshop learner", email: run + "@example.test", password: run });
  const picker = characterPicker(pending);
  const candidate = picker.locator('input[value="archivist-female"]');
  await candidate.check();
  const other = await context.newPage();
  const untouched = await context.newPage();
  await other.goto(origin);
  await untouched.goto(origin);
  await characterPicker(untouched).waitFor();
  await selectCharacter(other, "mechanist-female");
  await characterPicker(untouched).waitFor({ state: "hidden" });
  await portrait(untouched, "Bug Wrangler, Female").waitFor();
  const useSaved = button(picker, "Use saved character");
  await useSaved.waitFor();
  assert.ok(await candidate.isChecked());
  assert.equal(await button(picker, "Confirm character").isDisabled(), true);
  await useSaved.tap();
  await pending.getByRole("heading", { name: "Starting point" }).waitFor();
  assert.equal(await pending.getByLabel("Destination").inputValue(), "inventory-api");
  await portrait(pending, "Bug Wrangler, Female").waitFor();
  assert.equal((await (await pending.request.get(origin + "/api/character")).json()).selected_id, "mechanist-female");
});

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
  await page.getByLabel("Find a map").fill("inventory FastAPI");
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
  await page.getByLabel("Route name").fill("Second Inventory route");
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
  await button(returning, "Continue practice").press("Enter");
  await returning.waitForFunction(() => document.activeElement.id === "quest-practice-title");
  await returning.locator("#quest-title").getByText("REST API", { exact: true }).waitFor();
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
  await button(other, "I know this · HTML").tap();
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
  const credentialCards = other.locator("#route-credentials article");
  const curatedName = await credentialCards.first().getByRole("heading").innerText();
  const credential = credentialCards.filter({ has: other.getByRole("heading", { name: curatedName, exact: true }) });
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
  const personalName = "Personal certificate " + run.slice(0, 6);
  const portfolio = other.locator("#route-credentials");
  await portfolio.getByText("Add a personal credential", { exact: true }).tap();
  await portfolio.getByLabel("Credential name").fill(personalName);
  await portfolio.getByRole("textbox", { name: "Issuer", exact: true }).fill("Example Institute");
  await portfolio.getByLabel("HTTPS page").fill("https://example.test/credential");
  await button(portfolio, "Save credential").tap();
  await portfolio.getByText(personalName, { exact: true }).waitFor();
  const personalCard = credentialCards.filter({ has: other.getByRole("heading", { name: personalName, exact: true }) });
  await personalCard.getByLabel("I received this credential from the issuer").check();
  await personalCard.getByText("Progress saved.", { exact: true }).waitFor();
  const portfolioDevice = await openPhone();
  await button(portfolioDevice, "Sign in").tap();
  await login(portfolioDevice, second);
  await button(portfolioDevice, "Open Frontend Developer").tap();
  const remotePersonal = portfolioDevice.locator("#route-credentials article")
    .filter({ has: portfolioDevice.getByRole("heading", { name: personalName, exact: true }) });
  await remotePersonal.waitFor();
  assert.equal(await remotePersonal.getByLabel("I received this credential from the issuer").isChecked(), true);
  const otherCredentials = await page.request.get(new URL("/api/learning/credentials", origin).href);
  assert.ok(otherCredentials.ok());
  assert.equal((await otherCredentials.json()).credentials.some(({ name }) => name === personalName), false);
  const correctedName = personalName + " corrected";
  await remotePersonal.getByText("Edit credential", { exact: true }).tap();
  await remotePersonal.getByLabel("Credential name").fill(correctedName);
  await button(remotePersonal, "Save credential").tap();
  const corrected = portfolioDevice.locator("#route-credentials article")
    .filter({ has: portfolioDevice.getByRole("heading", { name: correctedName, exact: true }) });
  await corrected.waitFor();
  assert.equal(await corrected.getByLabel("I received this credential from the issuer").isChecked(), true);
  await corrected.getByText("Remove credential", { exact: true }).tap();
  await button(corrected, "Cancel").tap();
  await corrected.waitFor();
  await corrected.getByText("Remove credential", { exact: true }).tap();
  await button(corrected, "Confirm removal").tap();
  await corrected.waitFor({ state: "detached" });
  await portfolioDevice.getByText("Personal credential removed.", { exact: true }).waitFor();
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

test("the phone account editor preserves the current route and requires a password for email changes", {
  timeout: 45_000,
  skip: !databaseUrl && !baseUrl,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const context = await browser.newContext({ viewport: { width: 320, height: 780 }, hasTouch: true });
  const page = await context.newPage();
  page.setDefaultTimeout(8_000);
  const suffix = randomUUID();
  const headers = { Origin: origin, "X-Switchyard-Request": "1" };
  const original = { name: "Account learner", email: "before-" + suffix + "@example.test", password: suffix };
  const renamed = "Updated account learner";
  const updatedEmail = "after-" + suffix + "@example.test";
  await page.goto(origin);
  await startMap(page);
  await register(page, original);
  await page.getByLabel("Route name").fill("Independent route name");
  await button(page, "Build route").tap();
  await button(page, "Mark API done").tap();
  await page.locator("#quest-xp").getByText("25 XP", { exact: true }).waitFor();
  const source = await saveHostedFixture(page.request, origin, {
    name: "Another account route", goal_id: "inventory-api",
  });
  const duplicatePractice = await page.request.put(origin + "/api/profiles/" + source.id + "/progress", {
    headers, data: { version: source.version, skill_id: 221, done: true },
  });
  assert.ok(duplicatePractice.ok());
  await button(page, "Edit starting point").tap();
  const experience = page.getByLabel("Years of experience", { exact: true });
  await experience.fill("7");

  const opener = button(page, "View account");
  await opener.press("Enter");
  const dialog = page.locator("#account-profile");
  await dialog.getByRole("heading", { name: "Your account", exact: true }).waitFor();
  await dialog.getByText(original.name, { exact: true }).waitFor();
  await dialog.getByText(original.email, { exact: true }).waitFor();
  const accountPortrait = dialog.getByRole("img", { name: "Stack Tracer, Male", exact: true });
  assert.equal(await accountPortrait.getAttribute("src"), await page.locator("#character-avatar").getAttribute("src"));
  await dialog.locator("#account-profile-rank").getByText(/Common/).waitFor();
  await dialog.locator("#account-profile-points").getByText("4 rank points", { exact: true }).waitFor();
  await dialog.locator("#account-profile-next").getByText(/2 points to Uncommon/).waitFor();
  await dialog.locator("#account-profile-learning-totals").getByText("2 saved routes · 1 skill practiced", { exact: true }).waitFor();
  const character = await (await page.request.get(origin + "/api/character")).json();
  const unlockTime = dialog.locator("#account-profile-cooldown time");
  await unlockTime.waitFor();
  assert.equal(await unlockTime.getAttribute("datetime"), character.change_available_at);
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), 320);
  assert.equal(await dialog.evaluate(element => element.scrollWidth <= element.clientWidth), true);
  await checkAccessibility(page);

  const edit = button(dialog, "Edit account");
  const form = dialog.locator("#account-profile-form");
  const name = form.getByLabel("Display name", { exact: true });
  const email = form.getByLabel("Sign-in email", { exact: true });
  const password = form.getByLabel("Current password", { exact: true });
  const save = button(form, "Save account");
  let accountWrites = 0;
  page.on("request", request => {
    if (request.method() === "PATCH" && request.url() === origin + "/api/auth/me") accountWrites++;
  });
  const saveAndObserve = async () => (await Promise.all([
    page.waitForResponse(response => response.url() === origin + "/api/auth/me" &&
      response.request().method() === "PATCH"),
    save.press("Enter"),
  ]))[0];

  await edit.press("Enter");
  await name.fill(renamed);
  assert.equal(await password.isVisible(), false);
  const nameUpdate = await saveAndObserve();
  assert.equal(nameUpdate.status(), 200);
  assert.deepEqual(nameUpdate.request().postDataJSON(), { name: renamed, email: original.email });
  await dialog.getByText(renamed, { exact: true }).waitFor();
  await page.locator("#active-developer").getByText(renamed, { exact: true }).waitFor();

  await edit.press("Enter");
  await email.fill(updatedEmail);
  await password.waitFor();
  await save.press("Enter");
  await form.getByText("Enter your current password.", { exact: true }).waitFor();
  assert.equal(await password.evaluate(element => element === document.activeElement), true);
  assert.equal(accountWrites, 1);
  await password.fill("wrong-current-password");
  const rejected = await saveAndObserve();
  assert.equal(rejected.status(), 422);
  assert.ok((await rejected.json()).errors.current_password.length);
  await password.locator('xpath=self::*[@aria-invalid="true"]').waitFor();
  assert.equal(await password.evaluate(element => element === document.activeElement), true);
  assert.equal((await (await page.request.get(origin + "/api/auth/me")).json()).user.email, original.email);

  await password.fill(original.password);
  const emailUpdate = await saveAndObserve();
  assert.equal(emailUpdate.status(), 200);
  assert.deepEqual(emailUpdate.request().postDataJSON(), { name: renamed, email: updatedEmail, current_password: original.password });
  await dialog.getByText(updatedEmail, { exact: true }).waitFor();
  assert.equal(await password.inputValue(), "");
  await button(dialog, "Close").press("Enter");
  await dialog.waitFor({ state: "hidden" });
  assert.equal(await opener.evaluate(element => element === document.activeElement), true);
  assert.equal(await experience.inputValue(), "7");
  assert.equal(await page.getByLabel("Route name").inputValue(), "Independent route name");
  await page.locator("#quest-xp").getByText("25 XP", { exact: true }).waitFor();

  const other = await browser.newContext();
  const signIn = (email) => other.request.post(origin + "/api/auth/login", {
    headers, data: { email, password: original.password },
  });
  assert.equal((await signIn(original.email)).status(), 401);
  const signedIn = await signIn(updatedEmail);
  assert.equal(signedIn.status(), 200);
  assert.equal((await signedIn.json()).user.name, renamed);
});

test("map comparison is opt-in, counts accounts once and refreshes after practice", {
  timeout: 90_000,
  skip: !databaseUrl && !baseUrl ? "set TEST_DATABASE_URL or SWITCHYARD_TEST_URL for the account edition" : false,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const context = await browser.newContext({ viewport: { width: 320, height: 780 }, hasTouch: true, reducedMotion: "reduce" });
  const page = await context.newPage();
  page.setDefaultTimeout(8_000);
  const run = randomUUID();
  const account = { name: "Comparison " + run.slice(0, 6), email: "compare-" + run + "@example.test", password: run };
  const profile = { goal_id: "frontend-developer", experience_years: 0, added: [], excluded: [] };
  const endpoint = "/api/maps/frontend-developer/standing";
  const headers = { Origin: origin, "X-Switchyard-Request": "1" };
  const enrolled = [];
  await page.goto(origin);
  await startMap(page, "Frontend Developer", "HTML");
  await register(page, account);
  await button(page, "Build route").tap();
  const panel = page.locator("#rank-comparison");
  await panel.getByText("Compare your best score with other developers who join on this map.", { exact: true }).waitFor();
  assert.equal(await panel.locator("#standing-result").count(), 0);
  await panel.getByText("How map comparison works", { exact: true }).press("Enter");
  await panel.getByText(/A completed skill earns four points/).waitFor();
  await panel.getByText(/A tie counts toward the group size/).waitFor();
  await button(panel, "Join map comparison").tap();
  await button(panel, "Leave map comparison").waitFor();
  const baseline = (await (await page.request.get(origin + endpoint)).json()).peer_count;

  try {
    for (const [index, score] of [0, 0, 4, 6, 6].entries()) {
      const peer = await request.newContext({ baseURL: origin, extraHTTPHeaders: headers });
      enrolled.push(peer);
      const registered = await peer.post("/api/auth/register", {
        data: { ...account, password_confirmation: account.password, email: "peer-" + index + "-" + run + "@example.test" },
      });
      assert.ok(registered.ok());
      const levels = score === 6 ? [3, 3] : score === 4 ? [2, 2] : [];
      const skills = levels.map((level, skill) => ({ id: [92, 21][skill], level }));
      assert.ok((await peer.post("/api/profiles", { data: { ...profile, skills } })).ok());
      if (index === 4) assert.ok((await peer.post("/api/profiles", { data: { ...profile, skills: [] } })).ok());
      const optedIn = await peer.put(endpoint, { data: { participating: true } });
      assert.ok(optedIn.ok());
    }
    await button(page, "Mark HTML done").tap();
    await panel.getByText("Your best on this map: 4 points.", { exact: true }).waitFor();
    const joined = await (await page.request.get(origin + endpoint)).json();
    assert.equal(joined.peer_count, baseline + 5);
    if (baseline === 0) assert.equal(joined.ahead_percent, 40);
    await panel.getByText(joined.ahead_percent + "% of the " + joined.peer_count + " other developers in this comparison have a lower score.", { exact: true }).waitFor();
    await checkAccessibility(page);
    await button(panel, "Leave map comparison").tap();
    await button(panel, "Join map comparison").waitFor();
    assert.equal(await panel.locator("#standing-result").count(), 0);
    const left = await (await page.request.get(origin + endpoint)).json();
    assert.equal(left.participating, false);
    assert.equal(left.ahead_percent, null);
  } finally {
    await page.request.put(origin + endpoint, { headers, data: { participating: false } });
    await Promise.all(enrolled.map(async (peer) => {
      try {
        await peer.put(endpoint, { data: { participating: false } });
      } finally {
        await peer.dispose();
      }
    }));
  }
});

test("switching developer accounts replaces private workspace data in every tab after successful sign-in", {
  timeout: 90_000,
  skip: !databaseUrl && !baseUrl ? "set TEST_DATABASE_URL or SWITCHYARD_TEST_URL for the account edition" : false,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const phone = { viewport: { width: 320, height: 780 }, hasTouch: true, reducedMotion: "reduce" };
  const context = await browser.newContext(phone);
  const otherDevice = await browser.newContext(phone);
  const run = randomUUID();
  const first = { name: "Morgan " + run.slice(0, 6), email: "morgan-" + run + "@example.test", password: run };
  const second = { name: "Jordan " + run.slice(0, 6), email: "jordan-" + run + "@example.test", password: run };
  const errors = [];
  const prepare = async (device) => {
    const page = await device.newPage();
    page.setDefaultTimeout(8_000);
    page.on("pageerror", (error) => errors.push(error.message));
    return page;
  };
  const page = await prepare(context);
  const secondDevice = await prepare(otherDevice);
  await Promise.all([page.goto(origin), secondDevice.goto(origin)]);
  const accountDialog = page.getByRole("dialog", { name: "Switch developer", exact: true });
  const switchAccount = button(page, "Switch developer");
  const routeName = "Warehouse notes";
  const secondRouteName = "Accessibility notes";
  const headers = { Origin: origin, "X-Switchyard-Request": "1" };
  const expectAccount = (tab, account) =>
    tab.locator("#active-developer").getByText(account.name, { exact: true }).waitFor();
  const openSwitchDialog = async () => {
    await switchAccount.tap();
    await accountDialog.waitFor();
    assert.equal(await button(accountDialog, "Create an account").isVisible(), false);
  };

  await startMap(page);
  await register(page, first);
  await expectAccount(page, first);
  const firstUser = (await (await page.request.get(origin + "/api/auth/me")).json()).user;
  await page.getByLabel("Route name", { exact: true }).fill(routeName);
  await button(page, "Build route").tap();
  await button(page, "Mark API done").tap();
  const firstXP = page.locator("#quest-xp").getByText("25 XP", { exact: true });
  await firstXP.waitFor();
  const firstProfileId = await page.evaluate(() => localStorage.getItem("switchyard.profile"));
  assert.ok(firstProfileId);
  const seededIds = [firstProfileId];
  for (const name of ["Duplicate routes", "Duplicate routes", undefined]) {
    const profile = await page.request.post(origin + "/api/profiles", {
      headers,
      data: { name, goal_id: "inventory-api", experience_years: 0, skills: [], added: [], excluded: [] },
    });
    assert.ok(profile.ok());
    seededIds.push((await profile.json()).id);
  }
  await button(page, "Saved routes").tap();
  const picker = page.getByRole("dialog", { name: "Saved routes", exact: true });
  await button(picker, "Switch to Duplicate routes (1)").waitFor();
  await button(picker, "Switch to Duplicate routes (2)").waitFor();
  await button(picker, "Switch to " + first.name).waitFor();
  const accessibleRoutes = await picker.ariaSnapshot();
  for (const id of seededIds) assert.ok(!accessibleRoutes.includes(id.slice(0, 8)));
  await page.keyboard.press("Escape");
  await picker.waitFor({ state: "hidden" });

  const signaling = [];
  const sameDeviceTab = await prepare(context);
  await sameDeviceTab.exposeFunction("recordAccountSignal", (signal) => signaling.push(signal));
  await sameDeviceTab.addInitScript(() => {
    window.addEventListener("storage", ({ key, newValue }) => {
      if (key === "switchyard.account-change") window.recordAccountSignal(newValue);
    });
  });
  await sameDeviceTab.goto(origin);
  await expectAccount(sameDeviceTab, first);
  await sameDeviceTab.locator("#quest-xp").getByText("25 XP", { exact: true }).waitFor();

  await startMap(secondDevice, "Frontend Developer", "HTML");
  await register(secondDevice, second, "archivist-female");
  await expectAccount(secondDevice, second);
  const secondUser = (await (await secondDevice.request.get(origin + "/api/auth/me")).json()).user;
  await secondDevice.getByLabel("Route name", { exact: true }).fill(secondRouteName);
  await button(secondDevice, "Build route").tap();
  await secondDevice.locator("#route-summary").getByText("Frontend Developer", { exact: true }).waitFor();

  await openSwitchDialog();
  await accountDialog.getByLabel("Email").fill(second.email);
  await page.keyboard.press("Escape");
  await accountDialog.waitFor({ state: "hidden" });
  await expectAccount(page, first);
  await expectAccount(sameDeviceTab, first);
  await firstXP.waitFor();
  await sameDeviceTab.locator("#quest-xp").getByText("25 XP", { exact: true }).waitFor();

  await openSwitchDialog();
  await accountDialog.getByLabel("Email").fill(second.email);
  await accountDialog.getByLabel("Password", { exact: true }).fill("incorrect-test-password");
  await button(accountDialog, "Sign in").tap();
  await accountDialog.getByText("Email or password is incorrect.", { exact: true }).waitFor();
  assert.equal((await (await page.request.get(origin + "/api/auth/me")).json()).user.email, first.email);
  await button(accountDialog, "Close").tap();
  await expectAccount(page, first);
  await expectAccount(sameDeviceTab, first);
  await firstXP.waitFor();
  await sameDeviceTab.locator("#quest-xp").getByText("25 XP", { exact: true }).waitFor();

  await openSwitchDialog();
  await login(page, second);
  for (const tab of [page, sameDeviceTab]) {
    await expectAccount(tab, second);
    await portrait(tab, "Git Archaeologist, Female").waitFor();
    const saved = tab.locator("#owned-maps");
    await saved.getByText(secondRouteName, { exact: true }).waitFor();
    assert.equal(await saved.getByText(routeName, { exact: true }).count(), 0);
    assert.equal(await tab.getByText(first.name, { exact: true }).count(), 0);
    assert.equal(await tab.locator("#quest-detail").textContent(), "");
  }
  assert.equal(signaling.length, 1);
  const events = JSON.stringify(signaling);
  for (const account of [firstUser, secondUser]) {
    assert.ok(!events.includes(account.id));
    assert.ok(!events.includes(account.email));
    assert.ok(!events.includes(account.name));
  }
  const blocked = await sameDeviceTab.request.get(origin + "/api/profiles/" + firstProfileId);
  assert.ok([403, 404].includes(blocked.status()));
  const staleRead = await sameDeviceTab.request.get(origin + "/api/profiles", {
    headers: { "X-Switchyard-Account": firstUser.id },
  });
  assert.equal(staleRead.status(), 409);
  assert.equal((await staleRead.json()).code, "account_changed");
  await checkAccessibility(page);

  await openSwitchDialog();
  await login(page, first);
  await expectAccount(sameDeviceTab, first);
  await portrait(page, "Stack Tracer, Male").waitFor();
  await portrait(sameDeviceTab, "Stack Tracer, Male").waitFor();
  const saved = page.locator("#owned-maps");
  await saved.getByText("Duplicate routes (2)", { exact: true }).waitFor();
  const accessibleMaps = await saved.ariaSnapshot();
  for (const id of seededIds) assert.ok(!accessibleMaps.includes(id.slice(0, 8)));
  const restored = page.locator("#owned-maps li").filter({ hasText: routeName });
  await button(restored, "Open " + inventory).tap();
  await firstXP.waitFor();
  assert.equal(await page.locator("#owned-maps").getByText(secondRouteName, { exact: true }).count(), 0);
  assert.equal((await (await secondDevice.request.get(origin + "/api/auth/me")).json()).user.email, second.email);
  assert.deepEqual(errors, []);
});

test("character onboarding keeps a pending map, loads every portrait and follows the account's best route", {
  timeout: 90_000,
  skip: !databaseUrl && !baseUrl ? "set TEST_DATABASE_URL or SWITCHYARD_TEST_URL for the account edition" : false,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const context = await browser.newContext({
    viewport: { width: 320, height: 780 }, hasTouch: true, reducedMotion: "reduce",
    locale: "en-US", timezoneId: "America/New_York",
  });
  const page = await context.newPage();
  page.setDefaultTimeout(8_000);
  await page.goto(origin);
  const run = randomUUID();
  await startMap(page);
  await submitRegistration(page, { name: "Portrait learner " + run.slice(0, 6), email: "portrait-" + run + "@example.test", password: run });

  const picker = characterPicker(page);
  await picker.getByRole("heading", { name: "Choose your character", exact: true }).waitFor();
  assert.equal(await page.getByRole("heading", { name: "Starting point", exact: true }).isVisible(), false);
  assert.equal(await button(picker, "Confirm character").isDisabled(), true);
  await page.keyboard.press("Escape");
  assert.equal(await picker.isVisible(), true);
  const options = picker.getByRole("radio");
  const portraits = picker.locator("#character-choices img");
  assert.equal(await options.count(), 8);
  assert.equal(await portraits.count(), 8);
  for (const archetype of ["Stack Tracer", "Bug Wrangler", "Pager Tamer", "Git Archaeologist"]) {
    for (const variant of ["Male", "Female"]) {
      assert.equal(await picker.getByRole("radio", { name: new RegExp(archetype + ".*" + variant) }).count(), 1);
    }
  }
  const sources = [];
  for (const image of await portraits.all()) {
    await image.scrollIntoViewIfNeeded();
    const source = await image.evaluate(async (element) => {
      await element.decode();
      if (element.naturalWidth === 0) throw new Error("Portrait has no decoded image content");
      return element.currentSrc;
    });
    assert.match(source, /\.webp$/);
    sources.push(source);
  }
  assert.equal(new Set(sources).size, 8);
  assert.equal(await picker.evaluate(element => element.scrollWidth <= element.clientWidth), true);
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), 320);
  await checkAccessibility(page);
  await page.reload();
  await picker.getByRole("heading", { name: "Choose your character", exact: true }).waitFor();
  await picker.getByText("After you confirm, set your starting skills for Inventory API.", { exact: true }).waitFor();
  await selectCharacter(page, "cartographer-female");
  await portrait(page, "Stack Tracer, Female").waitFor();
  const accountRank = page.locator("#character-rank");
  await accountRank.getByText("Account rank: Common", { exact: true }).waitFor();
  assert.equal(await page.getByLabel("Destination").inputValue(), "inventory-api");
  await page.getByLabel("Search skills").fill("SQL");
  await button(page, "I know this · SQL").tap();
  await page.getByLabel("SQL level", { exact: true }).selectOption("2");
  await button(page, "Build route").tap();
  await button(page, "Mark API done").tap();
  await accountRank.getByText("Account rank: Uncommon", { exact: true }).waitFor();
  await page.locator('#character-avatar-frame[data-tier="uncommon"]').waitFor();
  await page.locator("#quest-xp").getByText("25 XP", { exact: true }).waitFor();
  const characterState = async () => {
    const response = await page.request.get(origin + "/api/character");
    assert.ok(response.ok());
    return response.json();
  };
  const before = await characterState();
  assert.equal(before.selected_id, "cartographer-female");
  assert.equal(before.rank.points, 6);
  assert.ok(Number.isFinite(Date.parse(before.change_available_at)));

  await button(page, "Change character").tap();
  await picker.getByRole("heading", { name: "Change character", exact: true }).waitFor();
  await picker.getByText("6 rank points", { exact: true }).waitFor();
  await picker.getByText("9 points to Rare", { exact: true }).waitFor();
  const accountProgress = picker.getByRole("progressbar", { name: "Progress to Rare", exact: true });
  assert.equal(await accountProgress.evaluate((bar) => bar.value), 6);
  assert.equal(await accountProgress.evaluate((bar) => bar.max), 15);
  await checkAccessibility(page);
  await picker.locator('input[value="mechanist-male"]').focus();
  await picker.locator('input[value="mechanist-male"]').press("Space");
  await page.keyboard.press("Escape");
  await picker.waitFor({ state: "hidden" });
  await portrait(page, "Stack Tracer, Female").waitFor();
  await button(page, "Change character").tap();
  await chooseCharacterRadio(page, "mechanist-male");
  const localUnlock = await page.evaluate(timestamp => new Intl.DateTimeFormat("en-US", {
    dateStyle: "medium", timeStyle: "short", timeZone: "America/New_York",
  }).format(new Date(timestamp)), before.change_available_at);
  await picker.getByText("You can change your character on " + localUnlock + ".", { exact: true }).waitFor();
  assert.equal(await button(picker, "Confirm character").isDisabled(), true);
  const headers = { Origin: origin, "X-Switchyard-Request": "1" };
  const rejected = await page.request.put(origin + "/api/character", {
    headers, data: { character_id: "mechanist-male" },
  });
  assert.equal(rejected.status(), 409);
  assert.equal((await rejected.json()).change_available_at, before.change_available_at);
  const retry = await page.request.put(origin + "/api/character", {
    headers, data: { character_id: before.selected_id },
  });
  assert.equal(retry.status(), 200);
  assert.equal((await retry.json()).change_available_at, before.change_available_at);
  await page.keyboard.press("Escape");
  await picker.waitFor({ state: "hidden" });
  const after = await characterState();
  assert.equal(after.selected_id, before.selected_id);
  assert.equal(after.change_available_at, before.change_available_at);
  assert.deepEqual(after.rank, before.rank);
  await page.locator("#quest-xp").getByText("25 XP", { exact: true }).waitFor();

  await button(page, "Browse maps").tap();
  await startMap(page, "Frontend Developer", "HTML");
  await button(page, "Build route").tap();
  await page.locator("#route-summary").getByText("Frontend Developer", { exact: true }).waitFor();
  await page.locator("#rank-tier").getByText("Common", { exact: true }).waitFor();
  await accountRank.getByText("Account rank: Uncommon", { exact: true }).waitFor();
  await page.reload();
  await portrait(page, "Stack Tracer, Female").waitFor();
  await accountRank.getByText("Account rank: Uncommon", { exact: true }).waitFor();
  assert.equal(await picker.isVisible(), false);
  await button(page, "Change character").tap();
  await chooseCharacterRadio(page, "mechanist-male");
  await picker.locator("#character-cooldown").getByText(/^You can change your character on /).waitFor();
  assert.equal(await button(picker, "Confirm character").isDisabled(), true);
  await page.keyboard.press("Escape");
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), 320);

  const catalog = await page.request.get(origin + "/api/catalog");
  assert.ok(catalog.ok());
  const skills = (await catalog.json()).skills.slice(0, 10).map(({ id }) => ({ id, level: 3 }));
  const epic = await page.request.post(origin + "/api/profiles", {
    headers: { Origin: origin, "X-Switchyard-Request": "1" },
    data: { name: "Epic practice", goal_id: "rust-web-api", experience_years: 0, skills, added: [], excluded: [] },
  });
  assert.ok(epic.ok());
  await page.reload();
  await accountRank.getByText("Account rank: Epic", { exact: true }).waitFor();
  const veteran = portrait(page, "Stack Tracer, Female");
  await veteran.waitFor();
  const uniform = await veteran.evaluate(async (element) => {
    await element.decode();
    return element.currentSrc;
  });
  assert.match(uniform, /\/cartographer-female-veteran\.webp$/);
  assert.equal((await characterState()).selected_id, "cartographer-female");
});

test("a returning account with a saved route and no prior portrait completes onboarding", {
  timeout: 60_000,
  skip: !databaseUrl && !baseUrl ? "set TEST_DATABASE_URL or SWITCHYARD_TEST_URL for the account edition" : false,
}, async (t) => {
  const origin = await startHosted(t);
  const api = await request.newContext({ baseURL: origin, extraHTTPHeaders: { Origin: origin, "X-Switchyard-Request": "1" } });
  t.after(() => api.dispose());
  const run = randomUUID();
  const account = { name: "Returning " + run.slice(0, 6), email: "returning-" + run + "@example.test", password: run };
  assert.ok((await api.post("/api/auth/register", { data: { ...account, password_confirmation: account.password } })).ok());
  const catalog = await api.get("/api/catalog");
  assert.ok(catalog.ok());
  const skills = (await catalog.json()).skills.slice(0, 25).map(({ id }) => ({ id, level: 3 }));
  assert.ok((await api.post("/api/profiles", {
    data: { name: "Saved analysis", goal_id: "python-data-stack", experience_years: 0, skills, added: [], excluded: [] },
  })).ok());
  const unselected = await api.get("/api/character");
  assert.ok(unselected.ok());
  assert.equal((await unselected.json()).selected_id, null);

  const browser = await chromium.launch();
  t.after(() => browser.close());
  const page = await browser.newPage({ hasTouch: true });
  page.setDefaultTimeout(8_000);
  await page.goto(origin);
  await button(page, "Sign in").tap();
  await login(page, account);
  await characterPicker(page).getByRole("heading", { name: "Choose your character", exact: true }).waitFor();
  await selectCharacter(page, "signal-keeper-female");
  await portrait(page, "Pager Tamer, Female").waitFor();
  await page.locator('#character-avatar-frame[data-tier="mythic"]').waitFor();
  const saved = page.locator("#owned-maps li").filter({ hasText: "Saved analysis" });
  await button(saved, "Open Python Data Stack").click();
  await page.locator("#route-summary").getByText("Python Data Stack", { exact: true }).waitFor();
  await button(page, "Change character").tap();
  const picker = characterPicker(page);
  await picker.getByText("Highest rank", { exact: true }).waitFor();
  await picker.getByText("75 rank points", { exact: true }).waitFor();
  assert.equal(await picker.locator("#character-rank-progress").isVisible(), false);
});

// Each rectangle is inside the face or hair of that independently decoded 320px starting image.
const identitySamples = {
  "cartographer-male": [[128, 106, 58, 33], [119, 43, 52, 25]],
  "cartographer-female": [[132, 108, 55, 39], [89, 63, 34, 27]],
  "mechanist-male": [[129, 108, 57, 40], [114, 47, 45, 24]],
  "mechanist-female": [[130, 110, 54, 38], [70, 55, 43, 31]],
  "signal-keeper-male": [[136, 105, 51, 40], [126, 49, 47, 21]],
  "signal-keeper-female": [[130, 107, 53, 37], [112, 49, 43, 25]],
  "archivist-male": [[129, 113, 55, 41], [116, 44, 50, 24]],
  "archivist-female": [[132, 111, 49, 40], [99, 62, 40, 29]],
};

test("all ranked character renders preserve the starting face and hair with six distinct scenes and silhouettes", {
  timeout: 90_000,
  skip: !databaseUrl && !baseUrl ? "set TEST_DATABASE_URL or SWITCHYARD_TEST_URL for the account edition" : false,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 320, height: 780 }, hasTouch: true, reducedMotion: "reduce" });
  page.setDefaultTimeout(8_000);
  const headers = { Origin: origin, "X-Switchyard-Request": "1" };
  const run = randomUUID();
  assert.ok((await page.request.post(origin + "/api/auth/register", {
    headers,
    data: { name: "Rank rendering", email: "rank-rendering-" + run + "@example.test", password: run, password_confirmation: run },
  })).ok());
  assert.ok((await page.request.put(origin + "/api/character", {
    headers,
    data: { character_id: "cartographer-male" },
  })).ok());
  const catalog = await page.request.get(origin + "/api/catalog");
  assert.ok(catalog.ok());
  const { skills } = await catalog.json();
  const profile = { goal_id: "inventory-api", experience_years: 0, skills: [], added: [], excluded: [] };
  const posted = await page.request.post(origin + "/api/profiles", { headers, data: profile });
  assert.ok(posted.ok());
  let saved = await posted.json();
  const hitRegions = new Set();
  const scenePixels = new Set();

  for (const [tier, points] of [["Common", 0], ["Uncommon", 6], ["Rare", 15], ["Epic", 30], ["Legendary", 50], ["Mythic", 75]]) {
    if (points > 0) {
      profile.skills = skills.slice(0, Math.ceil(points / 3))
        .map(({ id }, index) => ({ id, level: Math.min(3, points - index * 3) }));
      const updated = await page.request.put(origin + "/api/profiles/" + saved.id, {
        headers,
        data: { version: saved.version, profile },
      });
      assert.ok(updated.ok());
      saved = await updated.json();
    }

    await page.goto(origin);
    await page.locator("#character-rank").getByText("Account rank: " + tier, { exact: true }).waitFor();
    const avatar = portrait(page, "Stack Tracer, Male");
    await avatar.waitFor();
    const marker = page.locator("#route-content .route-character");
    const open = button(page.locator("#owned-maps"), "Open " + inventory);
    await marker.or(open).filter({ visible: true }).first().waitFor();
    if (await open.isVisible()) await open.press("Enter");
    await marker.waitFor();
    assert.equal(await marker.getAttribute("data-character"), "Stack Tracer, Male");
    assert.equal(await marker.getAttribute("src"), await avatar.getAttribute("src"));
    await button(page, "Change character").tap();
    const picker = characterPicker(page);
    await picker.locator("#character-selection-tier").getByText("Account rank: " + tier, { exact: true }).waitFor();
    await page.waitForFunction(() => {
      const tiles = [...document.querySelectorAll("#character-choices img")];
      const portraits = [document.querySelector("#character-avatar"), document.querySelector("#character-selection-image"), ...tiles];
      return tiles.length === 8 && portraits.every(image => image?.complete && image.naturalWidth > 0);
    });

    const { layers, sceneArt } = await page.evaluate(async () => {
      const wrappers = [
        document.querySelector("#character-avatar-frame"),
        document.querySelector("#character-selection-portrait"),
        document.querySelector('#character-choices label:has(input[value="cartographer-male"]) .character-portrait'),
      ];
      const layers = wrappers.map((frame) => {
        const actor = frame.querySelector("img");
        const background = getComputedStyle(actor).backgroundImage;
        const backdrop = background.match(/^url\("(.*)"\)$/)?.[1];
        if (!backdrop) throw new Error("Missing rank backdrop: " + background);
        return {
          tier: frame.dataset.tier,
          geometry: getComputedStyle(frame).clipPath,
          url: new URL(backdrop).pathname,
          portrait: new URL(actor.currentSrc).pathname,
          showingActor: getComputedStyle(actor).opacity === "1" &&
            getComputedStyle(actor).visibility === "visible" && actor.getBoundingClientRect().width > 0,
        };
      });
      const scene = new Image();
      scene.src = layers[0].url;
      await scene.decode();
      const miniature = document.createElement("canvas");
      miniature.width = miniature.height = 24;
      miniature.getContext("2d").drawImage(scene, 0, 0, 24, 24);
      return { layers, sceneArt: miniature.toDataURL() };
    });
    for (const layer of layers.slice(1)) {
      for (const key of Object.keys(layer)) assert.ok(layer[key] === layers[0][key], tier + " shares " + key);
    }
    assert.equal(layers[0].tier, tier.toLowerCase());
    assert.equal(layers[0].url, "/characters/rank-" + tier.toLowerCase() + ".webp");
    assert.equal(layers[0].portrait, points >= 30 ? "/characters/cartographer-male-veteran.webp" : "/characters/cartographer-male.webp");
    assert.equal(layers[0].showingActor, true);
    scenePixels.add(sceneArt);
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), 320);
    assert.equal(await picker.evaluate(element => element.scrollWidth <= element.clientWidth), true);

    const firstFrame = picker.locator('#character-choices label:has(input[value="cartographer-male"]) .character-portrait');
    await firstFrame.scrollIntoViewIfNeeded();
    const hitRegion = await firstFrame.evaluate((frame) => {
      const { left, top, width, height } = frame.getBoundingClientRect();
      let points = "";
      for (let y = 0.04; y < 1; y += 0.08) {
        for (let x = 0.04; x < 1; x += 0.08) {
          const hit = document.elementFromPoint(left + x * width, top + y * height);
          points += frame.contains(hit) ? "1" : "0";
        }
      }
      return points;
    });
    assert.ok(hitRegion.includes("1"), tier + " frame is visible in the picker");
    hitRegions.add(hitRegion);

    if (tier === "Epic" || tier === "Mythic") {
      const comparisons = await page.evaluate(async (samples) => Promise.all(Object.entries(samples).map(async ([id, regions]) => {
        const image = document.querySelector(`#character-choices label:has(input[value="${id}"]) img`);
        const reference = new Image();
        reference.src = "/characters/" + id + ".webp";
        await reference.decode();
        const source = document.createElement("canvas");
        source.width = reference.naturalWidth;
        source.height = reference.naturalHeight;
        const starting = source.getContext("2d");
        starting.drawImage(reference, 0, 0);
        const current = document.createElement("canvas");
        current.width = image.naturalWidth;
        current.height = image.naturalHeight;
        const dressed = current.getContext("2d");
        dressed.drawImage(image, 0, 0);
        function compare(x, y, width, height) {
          const a = starting.getImageData(x, y, width, height).data;
          const b = dressed.getImageData(x, y, width, height).data;
          let visiblePixels = 0;
          let changedPixels = 0;
          let changedFabric = 0;
          for (let offset = 0; offset < a.length; offset += 4) {
            const filled = a[offset + 3] >= 240;
            if (filled) visiblePixels++;
            if (a[offset] === b[offset] && a[offset + 1] === b[offset + 1] &&
                a[offset + 2] === b[offset + 2] && a[offset + 3] === b[offset + 3]) continue;
            changedPixels++;
            if (filled && b[offset + 3] >= 240) changedFabric++;
          }
          return { visiblePixels, changedPixels, changedFabric };
        }
        const sprite = dressed.getImageData(0, 0, current.width, current.height).data;
        let transparent = 0;
        for (let offset = 3; offset < sprite.length; offset += 4) if (sprite[offset] === 0) transparent++;
        return {
          id,
          size: [current.width, current.height],
          identity: regions.map(region => compare(...region)),
          uniform: compare(94, 244, 130, 56),
          transparent,
        };
      })), identitySamples);
      for (const { id, size, identity, uniform, transparent } of comparisons) {
        const detail = tier + " " + id;
        assert.deepEqual(size, [320, 320], detail);
        for (const { visiblePixels, changedPixels } of identity) {
          assert.ok(visiblePixels >= 900, detail + " samples the visible face or hair");
          assert.equal(changedPixels, 0, detail + " keeps every sampled face and hair pixel");
        }
        assert.ok(uniform.changedFabric > 1_000, detail + " changes clothing below the head");
        assert.ok(transparent > 5_120, detail + " lets the scene show through");
      }
    }
  }
  assert.equal(hitRegions.size, 6, "the rank frames clip different areas in Chromium");
  assert.equal(scenePixels.size, 6, "each scene has different artwork");
});

test("the required character picker preserves the first preview and pending map through retries", {
  timeout: 45_000,
  skip: !databaseUrl && !baseUrl ? "set TEST_DATABASE_URL or SWITCHYARD_TEST_URL for the account edition" : false,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const context = await browser.newContext({ viewport: { width: 320, height: 780 }, hasTouch: true, reducedMotion: "reduce" });
  const page = await context.newPage();
  page.setDefaultTimeout(8_000);
  let reads = 0;
  const writes = [];
  const retryStarted = Promise.withResolvers();
  const releaseRetry = Promise.withResolvers();
  await page.route("**/api/character", async (route) => {
    const request = route.request();
    if (request.method() === "GET") {
      reads++;
      if (reads === 1) {
        await route.fulfill({ status: 503, json: { error: "Temporary character read failure." } });
        return;
      }
    } else if (request.method() === "PUT") {
      writes.push(request.postDataJSON());
      if (writes.length === 1) {
        await route.fulfill({ status: 503, json: { error: "Temporary character save failure." } });
        return;
      }
      if (writes.length === 2) {
        // The server committed the choice, but its confirmation never reached the browser.
        const saved = await route.fetch();
        assert.ok(saved.ok());
        await route.abort("connectionreset");
        return;
      }
      retryStarted.resolve();
      await releaseRetry.promise;
    }
    await route.continue();
  });

  const picker = characterPicker(page);
  const confirm = button(picker, "Confirm character");
  const summary = picker.locator("#character-selection-summary");
  const run = randomUUID();
  await page.goto(origin);
  await startMap(page);
  await submitRegistration(page, { name: "Portrait retries", email: "portrait-retries-" + run + "@example.test", password: run });
  await picker.getByText("Could not load your character. Try again.", { exact: true }).waitFor();
  assert.equal(await confirm.isDisabled(), true);
  await button(picker, "Retry characters").tap();
  await picker.getByRole("radio").first().waitFor();
  await picker.getByText("After you confirm, set your starting skills for Inventory API.", { exact: true }).waitFor();
  assert.equal(reads, 2);
  assert.equal(await summary.isVisible(), false);
  assert.equal(await confirm.isDisabled(), true);

  const candidate = await chooseCharacterRadio(page, "mechanist-female");
  await summary.getByRole("img", { name: "Bug Wrangler, Female", exact: true }).waitFor();
  const confirmBounds = await confirm.boundingBox();
  assert.ok(confirmBounds && confirmBounds.y >= 0 &&
    confirmBounds.y + confirmBounds.height <= page.viewportSize().height, "Confirm fits the phone after selecting a portrait");
  await summary.getByText("Account rank: Common", { exact: true }).waitFor();
  await summary.getByRole("progressbar", { name: "Progress to Uncommon", exact: true }).waitFor();
  await page.keyboard.press("Escape");
  assert.equal(await picker.isVisible(), true);
  assert.equal(await candidate.isChecked(), true);
  await checkAccessibility(page);
  assert.equal(writes.length, 0);
  assert.equal((await (await page.request.get(origin + "/api/character")).json()).selected_id, null);
  await confirm.press("Enter");
  await picker.getByText("Temporary character save failure.", { exact: true }).waitFor();
  assert.equal(await candidate.isChecked(), true);
  assert.equal((await (await page.request.get(origin + "/api/character")).json()).selected_id, null);
  await summary.getByRole("img", { name: "Bug Wrangler, Female", exact: true }).waitFor();

  await confirm.press("Enter");
  await picker.getByText("Could not confirm your character was saved. Try again.", { exact: true }).waitFor();
  assert.equal(await candidate.isChecked(), true);
  assert.equal((await (await page.request.get(origin + "/api/character")).json()).selected_id, "mechanist-female");
  try {
    await confirm.press("Enter");
    await retryStarted.promise;
    assert.equal(await confirm.isDisabled(), true);
    await picker.locator("form").evaluate((form) => form.requestSubmit());
    await page.keyboard.press("Escape");
    assert.equal(await picker.isVisible(), true);
  } finally {
    releaseRetry.resolve();
  }
  await picker.waitFor({ state: "hidden" });
  await portrait(page, "Bug Wrangler, Female").waitFor();
  await page.getByRole("heading", { name: "Starting point", exact: true }).waitFor();
  assert.equal(await page.getByLabel("Destination").inputValue(), "inventory-api");
  assert.deepEqual(writes.map(({ character_id }) => character_id), Array(3).fill("mechanist-female"));
  assert.equal((await (await page.request.get(origin + "/api/character")).json()).selected_id, "mechanist-female");
});

test("reuse starting skills previews the destination, preserves draft edits and copies only confirmed ratings", {
  skip: !databaseUrl && !baseUrl, timeout: 60_000,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const context = await browser.newContext({ hasTouch: true, viewport: { width: 390, height: 844 } });
  const page = await context.newPage();
  page.setDefaultTimeout(8_000);
  const api = page.request;
  await seedCharacterAccount(api, origin, "Returning learner", "archivist-female");
  const headers = { Origin: origin, "X-Switchyard-Request": "1" };
  const profiles = origin + "/api/profiles";
  const catalog = await (await api.get(origin + "/api/catalog")).json();
  const skill = (name) => catalog.skills.find((item) => item.name === name).id;
  await page.goto(origin);
  await startMap(page);
  assert.equal(await page.locator("#skill-import").isVisible(), false);
  await button(page, "Back to maps").tap();
  const sourceRatings = [["SQL", 1], ["PostgreSQL", 1], ["Docker", 3], ["JavaScript", 2]]
    .map(([name, level]) => ({ id: skill(name), level }));
  const created = await api.post(profiles, { headers, data: { name: "Interface lessons",
    goal_id: "frontend-developer", experience_years: 9, skills: sourceRatings, added: [88], excluded: [22] } });
  assert.equal(created.status(), 201);
  const source = await created.json();
  assert.ok((await api.put(profiles + "/" + source.id + "/progress", { headers,
    data: { version: source.version, skill_id: source.next_id, done: true } })).ok());
  const sourceUrl = profiles + "/" + source.id;
  const sourceBefore = await (await api.get(sourceUrl)).json();
  const previewUrl = sourceUrl + "/starting-skills";
  const destination = { goal_id: "inventory-api", added: [], excluded: [] };
  const second = await request.newContext();
  t.after(() => second.dispose());
  assert.equal((await second.post(previewUrl, { headers, data: destination })).status(), 401);
  await seedCharacterAccount(second, origin, "Another learner", "mechanist-male");
  assert.equal((await second.post(previewUrl, { headers, data: destination })).status(), 404);
  assert.equal((await api.post(previewUrl, { headers, data: { ...destination, goal_id: "unknown" } })).status(), 400);
  await page.reload();
  await startMap(page);
  const panel = page.locator("#skill-import");
  const sourceSelect = page.getByLabel("Copy skills from");
  await panel.locator("summary").click();
  await sourceSelect.selectOption(source.id);
  await panel.getByRole("checkbox", { name: /SQL · Familiar Meets/ }).first().waitFor();
  await button(page, "Back to maps").tap();
  assert.equal((await (await api.get(profiles)).json()).profiles.length, 1);
  await startMap(page);
  await page.getByLabel("Route name", { exact: true }).fill("Warehouse practice");
  await page.getByLabel("Search skills").fill("Docker");
  await page.getByRole("button", { name: "I know this · Docker", exact: true }).tap();
  await page.getByLabel("Docker level").selectOption("1");
  await panel.locator("summary").click();
  await page.route("**/starting-skills", (route) => route.fulfill({
    status: 503, contentType: "application/json", body: JSON.stringify({ error: "Unavailable" }),
  }), { times: 1 });
  await sourceSelect.selectOption(source.id);
  await button(panel, "Retry skill preview").click();
  await panel.getByRole("checkbox", { name: /^SQL · Familiar Meets/ }).waitFor();
  assert.equal(await panel.getByRole("checkbox", { name: /Docker · Confident Already/ }).isDisabled(), true);
  await panel.getByRole("checkbox", { name: /PostgreSQL · Familiar More practice/ }).waitFor();
  await panel.getByRole("checkbox", { name: /JavaScript · Working Outside/ }).uncheck();
  await page.getByLabel("Destination").selectOption("react-typescript");
  await panel.getByRole("checkbox", { name: /JavaScript · Working Meets/ }).waitFor();
  await page.getByLabel("Destination").selectOption("inventory-api");
  const optionalSkill = panel.getByRole("checkbox", { name: /JavaScript · Working Outside/ });
  await optionalSkill.waitFor();
  assert.equal(await optionalSkill.isChecked(), false);
  await checkAccessibility(page);
  await button(panel, "Use selected skills").tap();
  assert.equal(await page.getByLabel("Docker level").inputValue(), "1");
  assert.equal(await page.getByLabel("SQL level", { exact: true }).inputValue(), "1");
  assert.equal(await page.getByLabel("Years of experience").inputValue(), "0");
  assert.equal((await (await api.get(profiles)).json()).profiles.length, 1);
  const persisted = page.waitForResponse((r) => r.url() === profiles && r.request().method() === "POST");
  await button(page, "Build route").tap();
  const saved = await (await persisted).json();
  assert.deepEqual(saved.profile, { name: "Warehouse practice", ...destination, experience_years: 0,
    skills: [{ id: skill("Docker"), level: 1 }, ...sourceRatings.slice(0, 2)] });
  assert.ok(saved.steps.every((step) => !step.done));
  assert.ok(!saved.steps.some(({ id }) => id === skill("SQL")));
  assert.ok(saved.steps.some(({ id }) => id === skill("PostgreSQL")));
  assert.deepEqual(await (await api.get(sourceUrl)).json(), sourceBefore);
  await page.reload();
  await page.locator("#profile-summary").getByText(/SQL \(familiar\)/).waitFor();
});

async function seedCharacterAccount(api, origin, label, character) {
  const run = randomUUID();
  const account = { name: label, email: "character-" + run + "@example.test", password: run };
  const headers = { Origin: origin, "X-Switchyard-Request": "1" };
  assert.ok((await api.post(origin + "/api/auth/register", { headers, data: { ...account, password_confirmation: account.password } })).ok());
  assert.ok((await api.put(origin + "/api/character", { headers, data: { character_id: character } })).ok());
  return account;
}

test("required selection offers sign-out and account switch and ignores a delayed old-account read", {
  timeout: 45_000,
  skip: !databaseUrl && !baseUrl ? "set TEST_DATABASE_URL or SWITCHYARD_TEST_URL for the account edition" : false,
}, async (t) => {
  const origin = await startHosted(t);
  const api = await request.newContext();
  t.after(() => api.dispose());
  const otherAccount = await seedCharacterAccount(api, origin, "Other portrait owner", "archivist-male");
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const page = await browser.newPage({ hasTouch: true, reducedMotion: "reduce" });
  page.setDefaultTimeout(8_000);
  const picker = characterPicker(page);
  const run = randomUUID();
  const account = { name: "First portrait owner", email: "first-portrait-" + run + "@example.test", password: run };
  await page.goto(origin);
  await startMap(page);
  await submitRegistration(page, account);
  await chooseCharacterRadio(page, "cartographer-female");
  await button(picker, "Sign out").tap();
  await picker.waitFor({ state: "hidden" });
  await button(page, "Sign in").waitFor();
  assert.equal(await page.locator("#character-avatar").getAttribute("src"), null);
  assert.equal((await (await page.request.get(origin + "/api/auth/me")).json()).user, null);

  let reads = 0;
  const captured = Promise.withResolvers();
  const release = Promise.withResolvers();
  await page.route("**/api/character", async (route) => {
    if (route.request().method() !== "GET") return route.continue();
    reads++;
    if (reads === 1) {
      await route.fulfill({ status: 503, json: { error: "Read unavailable until retry." } });
    } else if (reads === 2) {
      const response = await route.fetch();
      captured.resolve(response.status());
      await release.promise;
      await route.fulfill({ response, headers: { ...response.headers(), "x-test-earlier-account": "1" } });
    } else await route.continue();
  });
  await button(page, "Sign in").tap();
  await login(page, account);
  const retry = button(picker, "Retry characters");
  await retry.waitFor();
  assert.equal(await picker.locator("#character-pending-map").isVisible(), false);
  try {
    await retry.tap();
    assert.equal(await captured.promise, 200);
    await button(picker, "Switch developer").tap();
    await page.getByRole("dialog", { name: "Switch developer", exact: true }).waitFor();
    await login(page, otherAccount);
    await portrait(page, "Git Archaeologist, Male").waitFor();
    const lateResponse = page.waitForResponse(response => response.headers()["x-test-earlier-account"] === "1");
    release.resolve();
    await (await lateResponse).finished();
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    await portrait(page, "Git Archaeologist, Male").waitFor();
    assert.equal(await picker.isVisible(), false);
    assert.equal(await page.getByRole("heading", { name: "Starting point", exact: true }).isVisible(), false);
    assert.equal((await (await page.request.get(origin + "/api/auth/me")).json()).user.email, otherAccount.email);
  } finally {
    release.resolve();
  }
});

test("another tab refreshes a saved character without replacing its route or optional draft", {
  timeout: 45_000,
  skip: !databaseUrl || Boolean(baseUrl) ? "requires a disposable TEST_DATABASE_URL for the legacy account fixture" : false,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const context = await browser.newContext({ hasTouch: true, reducedMotion: "reduce" });
  const first = await context.newPage();
  first.setDefaultTimeout(8_000);
  await seedCharacterAccount(first.request, origin, "Shared portrait owner", "cartographer-male");
  await setFixtureCharacterTime(first.request, origin, "legacy");
  assert.equal((await (await first.request.get(origin + "/api/character")).json()).change_available_at, null);
  assert.ok((await first.request.post(origin + "/api/profiles", {
    headers: { Origin: origin, "X-Switchyard-Request": "1" },
    data: { goal_id: "inventory-api", name: "Shared portrait route", experience_years: 0, skills: [], added: [], excluded: [] },
  })).ok());
  await first.goto(origin);
  await button(first, "Open " + inventory).tap();
  await first.locator("#route-summary").getByText(inventory, { exact: true }).waitFor();

  const second = await context.newPage();
  second.setDefaultTimeout(8_000);
  await second.goto(origin);
  const originalRoute = second.locator("#route-summary").getByText(inventory, { exact: true });
  await originalRoute.waitFor();
  await portrait(second, "Stack Tracer, Male").waitFor();
  await second.evaluate(() => {
    window.characterTestStillSamePage = true;
  });
  let secondTabWrites = 0;
  second.on("request", request => {
    if (request.method() === "PUT" && new URL(request.url()).pathname === "/api/character") secondTabWrites++;
  });
  await button(second, "Edit starting point").tap();
  const experience = second.getByLabel("Years of experience", { exact: true });
  await experience.fill("17");
  await button(second, "Change character").tap();
  const picker = characterPicker(second);
  assert.equal(await picker.locator("#character-pending-map").isVisible(), false);
  const candidate = await chooseCharacterRadio(second, "signal-keeper-female");
  const preview = picker.locator("#character-selection-summary").getByRole("img", { name: "Pager Tamer, Female", exact: true });
  await preview.waitFor();

  await button(first, "Change character").tap();
  await selectCharacter(first, "archivist-female");
  await portrait(first, "Git Archaeologist, Female").waitFor();
  await second.locator('#character-avatar[alt="Git Archaeologist, Female"]').waitFor();
  assert.equal(await candidate.isChecked(), true);
  assert.equal(await button(picker, "Confirm character").isDisabled(), true);
  await preview.waitFor();
  assert.equal(await second.evaluate(() => window.characterTestStillSamePage), true);

  await button(picker, "Close").tap();
  await picker.waitFor({ state: "hidden" });
  await portrait(second, "Git Archaeologist, Female").waitFor();
  await originalRoute.waitFor();
  assert.equal(await experience.inputValue(), "17");
  assert.equal(secondTabWrites, 0);
  await button(second, "Change character").tap();
  assert.equal(await picker.locator('input[value="archivist-female"]').isChecked(), true);
  assert.equal(await picker.locator('input[value="signal-keeper-female"]').isChecked(), false);

  const locked = await (await first.request.get(origin + "/api/character")).json();
  assert.ok(Number.isFinite(Date.parse(locked.change_available_at)));
  await setFixtureCharacterTime(first.request, origin, "expired");
  await first.reload();
  await portrait(first, "Git Archaeologist, Female").waitFor();
  await button(first, "Change character").tap();
  await chooseCharacterRadio(first, "signal-keeper-female");
  const confirm = button(characterPicker(first), "Confirm character");
  assert.equal(await confirm.isEnabled(), true);
  await confirm.press("Enter");
  await portrait(first, "Pager Tamer, Female").waitFor();
});

async function saveHostedFixture(api, origin, profile) {
  const response = await api.post(origin + "/api/profiles", {
    headers: { Origin: origin, "X-Switchyard-Request": "1" },
    data: { experience_years: 0, skills: [], added: [], excluded: [], ...profile },
  });
  assert.ok(response.ok(), await response.text());
  return response.json();
}

async function rememberHostedRoute(page, id) {
  await page.addInitScript((remembered) => {
    if (sessionStorage.getItem("test.remembered-route")) return;
    localStorage.setItem("switchyard.profile", remembered);
    sessionStorage.setItem("test.remembered-route", "1");
  }, id);
}

async function holdHostedRouteRead(page, origin, id) {
  const path = origin + "/api/profiles/" + id;
  const captured = Promise.withResolvers();
  const release = Promise.withResolvers();
  await page.route(path, async (route) => {
    const response = await route.fetch();
    captured.resolve(response.status());
    await release.promise;
    await route.fulfill({ response });
  }, { times: 1 });
  return {
    status: captured.promise,
    release: release.resolve,
    async finish() {
      const late = page.waitForResponse(response => response.url() === path);
      release.resolve();
      await (await late).finished();
      await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    },
  };
}

async function openWithHeldRestore(context, origin, id) {
  const page = await context.newPage();
  page.setDefaultTimeout(8_000);
  await rememberHostedRoute(page, id);
  const held = await holdHostedRouteRead(page, origin, id);
  await page.goto(origin);
  return { page, ...held };
}

test("the latest saved route choice wins over a delayed restore or earlier route choice", {
  timeout: 45_000,
  skip: !databaseUrl && !baseUrl ? "set TEST_DATABASE_URL or SWITCHYARD_TEST_URL for the account edition" : false,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const context = await browser.newContext({ hasTouch: true, reducedMotion: "reduce" });
  await seedCharacterAccount(context.request, origin, "Saved route choices", "mechanist-male");
  const first = await saveHostedFixture(context.request, origin, { name: "Inventory workspace", goal_id: "inventory-api" });
  const second = await saveHostedFixture(context.request, origin, { name: "Analysis workspace", goal_id: "python-data-stack" });
  const third = await saveHostedFixture(context.request, origin, { name: "Frontend workspace", goal_id: "frontend-developer" });
  const restore = await openWithHeldRestore(context, origin, first.id);
  const { page } = restore;
  const choose = async (name) => {
    await button(page, "Saved routes").tap();
    const picker = page.getByRole("dialog", { name: "Saved routes", exact: true });
    await button(picker, "Switch to " + name).tap();
  };
  const expectRoute = async (name, id) => {
    await page.locator("#route-summary").getByText(name, { exact: true }).waitFor();
    assert.equal(await page.evaluate(() => localStorage.getItem("switchyard.profile")), id);
  };
  const routeTitle = page.locator("#route-title");
  try {
    assert.equal(await restore.status, 200);
    await choose("Analysis workspace");
    await expectRoute("Python Data Stack", second.id);
    assert.ok(await routeTitle.evaluate(element => document.activeElement === element));
    await restore.finish();
    await expectRoute("Python Data Stack", second.id);
    assert.ok(await routeTitle.evaluate(element => document.activeElement === element));
  } finally {
    restore.release();
  }

  const earlier = await holdHostedRouteRead(page, origin, first.id);
  try {
    await choose("Inventory workspace");
    assert.equal(await earlier.status, 200);
    await choose("Frontend workspace");
    await expectRoute("Frontend Developer", third.id);
    await earlier.finish();
    await expectRoute("Frontend Developer", third.id);
  } finally {
    earlier.release();
  }

  const displaced = await holdHostedRouteRead(page, origin, first.id);
  try {
    await choose("Inventory workspace");
    assert.equal(await displaced.status, 200);
    await choose("Frontend workspace");
    await displaced.finish();
    await expectRoute("Frontend Developer", third.id);
    assert.ok(await routeTitle.evaluate(element => document.activeElement === element));
  } finally {
    displaced.release();
  }

  await button(page, "Browse maps").tap();
  await choose("Frontend workspace");
  await expectRoute("Frontend Developer", third.id);
  assert.ok(await routeTitle.evaluate(element => document.activeElement === element));
});

test("a temporary remembered-route failure preserves its cache and keyboard retry restores focus", {
  timeout: 30_000,
  skip: !databaseUrl && !baseUrl ? "set TEST_DATABASE_URL or SWITCHYARD_TEST_URL for the account edition" : false,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const page = await browser.newPage({ reducedMotion: "reduce" });
  page.setDefaultTimeout(8_000);
  await seedCharacterAccount(page.request, origin, "Recoverable route", "signal-keeper-male");
  const saved = await saveHostedFixture(page.request, origin, { goal_id: "inventory-api" });
  const path = origin + "/api/profiles/" + saved.id;
  await rememberHostedRoute(page, saved.id);
  await page.route(path, async (route) => {
    await route.fulfill({ status: 503, json: { error: "Temporary route read failure." } });
  }, { times: 1 });
  await page.goto(origin);
  await page.getByText("Could not reopen your last saved route.", { exact: true }).waitFor();
  const retry = button(page.locator("#notice"), "Try again");
  const remembered = () => page.evaluate(() => localStorage.getItem("switchyard.profile"));
  assert.equal(await remembered(), saved.id);
  await retry.press("Enter");
  await page.locator("#route-summary").getByText(inventory, { exact: true }).waitFor();
  await page.waitForFunction(() => document.activeElement.id === "route-title");
  assert.equal(await remembered(), saved.id);
  assert.equal(await retry.isVisible(), false);
  await button(page, "Mark API done").click();
  await page.locator("#quest-xp").getByText("25 XP", { exact: true }).waitFor();
  await page.reload();
  await page.locator("#quest-xp").getByText("25 XP", { exact: true }).waitFor();
  assert.equal(await remembered(), saved.id);

});

test("a delayed remembered route cannot displace a newer draft, route, or account", {
  timeout: 60_000,
  skip: !databaseUrl && !baseUrl ? "set TEST_DATABASE_URL or SWITCHYARD_TEST_URL for the account edition" : false,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const context = await browser.newContext({ hasTouch: true, reducedMotion: "reduce" });
  await seedCharacterAccount(context.request, origin, "Remembered route owner", "cartographer-male");
  const firstRoute = await saveHostedFixture(context.request, origin, { name: "Remembered inventory", goal_id: "inventory-api" });
  const sameAccountRoute = await saveHostedFixture(context.request, origin, { name: "Newly chosen analysis", goal_id: "python-data-stack" });
  const otherApi = await request.newContext();
  t.after(() => otherApi.dispose());
  const otherAccount = await seedCharacterAccount(otherApi, origin, "New route owner", "archivist-female");
  const otherRoute = await saveHostedFixture(otherApi, origin, { name: "New owner's route", goal_id: "frontend-developer" });
  const storedRoute = tab => tab.evaluate(() => localStorage.getItem("switchyard.profile"));

  const draft = await openWithHeldRestore(context, origin, firstRoute.id);
  try {
    assert.equal(await draft.status, 200);
    await startMap(draft.page, "Frontend Developer", "HTML");
    const draftName = draft.page.getByLabel("Route name", { exact: true });
    await draftName.fill("Unsaved frontend draft");
    await draft.finish();
    assert.equal(await draftName.inputValue(), "Unsaved frontend draft");
    assert.equal(await draft.page.getByLabel("Destination").inputValue(), "frontend-developer");
    await button(draft.page, "Build route").waitFor();
    assert.equal(await draft.page.locator("#route-summary").getByText(inventory, { exact: true }).isVisible(), false);
  } finally {
    draft.release();
  }
  await draft.page.close();

  const missing = await openWithHeldRestore(context, origin, randomUUID());
  try {
    assert.equal(await missing.status, 404);
    await button(missing.page, "Open Python Data Stack").tap();
    const chosen = missing.page.locator("#route-summary").getByText("Python Data Stack", { exact: true });
    await chosen.waitFor();
    assert.equal(await storedRoute(missing.page), sameAccountRoute.id);
    await missing.finish();
    await chosen.waitFor();
    assert.equal(await storedRoute(missing.page), sameAccountRoute.id);
    assert.equal(await missing.page.getByText(/Could not reopen your last saved route/).isVisible(), false);
  } finally {
    missing.release();
  }
  await missing.page.close();

  const oldAccount = await openWithHeldRestore(context, origin, firstRoute.id);
  try {
    assert.equal(await oldAccount.status, 200);
    await button(oldAccount.page, "Switch developer").tap();
    await login(oldAccount.page, otherAccount);
    await button(oldAccount.page, "Open Frontend Developer").tap();
    const chosen = oldAccount.page.locator("#route-summary").getByText("Frontend Developer", { exact: true });
    await chosen.waitFor();
    await oldAccount.finish();
    await chosen.waitFor();
    await portrait(oldAccount.page, "Git Archaeologist, Female").waitFor();
    assert.equal(await storedRoute(oldAccount.page), otherRoute.id);
    assert.equal(await oldAccount.page.getByText("Remembered inventory", { exact: true }).count(), 0);
  } finally {
    oldAccount.release();
  }
});

test("phone learners can continue, review completed practice, and focus the relevant station", {
  timeout: 45_000,
  skip: !databaseUrl && !baseUrl ? "set TEST_DATABASE_URL or SWITCHYARD_TEST_URL for the account edition" : false,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 320, height: 780 }, hasTouch: true, reducedMotion: "reduce" });
  page.setDefaultTimeout(8_000);
  await seedCharacterAccount(page.request, origin, "Phone practice", "cartographer-female");
  const route = await saveHostedFixture(page.request, origin, { name: "Inventory practice route", goal_id: "inventory-api", excluded: [430, 14, 13] });
  await page.goto(origin);
  const panel = page.locator("#mobile-practice");
  assert.equal(await panel.isVisible(), false);
  await button(page, "Open " + inventory).tap();
  const advance = button(panel, "Continue practice");
  const station = panel.locator("#mobile-practice-station");
  const title = page.locator("#quest-title");
  const expectStationFocus = () => page.waitForFunction(() => document.activeElement.id === "quest-practice-title");
  await panel.getByRole("heading", { name: "Inventory practice route", exact: true }).waitFor();
  await panel.getByText(inventory, { exact: true }).waitFor();
  await station.getByText("API", { exact: true }).waitFor();
  const actionRect = await advance.boundingBox();
  assert.ok(actionRect && actionRect.x >= 0 && actionRect.x + actionRect.width <= 320);
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), 320);
  await advance.tap();
  await expectStationFocus();
  assert.equal(await title.innerText(), "API");
  await button(page, "Mark API done").tap();

  await page.setViewportSize({ width: 390, height: 844 });
  await station.getByText("REST API", { exact: true }).waitFor();
  await page.locator("#quest-221").tap();
  assert.equal(await title.innerText(), "API");
  await advance.focus();
  await page.keyboard.press("Enter");
  await expectStationFocus();
  assert.equal(await title.innerText(), "REST API");
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), 390);
  await page.keyboard.press("Tab");
  assert.equal(await button(page, "Mark REST API done").evaluate(element => element === document.activeElement), true);
  await page.keyboard.press("Enter");
  const review = button(panel, "Review practice");
  await review.waitFor();
  assert.equal(await advance.isVisible(), false);
  await review.press("Enter");
  await expectStationFocus();
  assert.match(await title.innerText(), /^(API|REST API)$/);

  const profileUrl = origin + "/api/profiles/" + route.id;
  const saved = await (await page.request.get(profileUrl)).json();
  const empty = await page.request.put(profileUrl, {
    headers: { Origin: origin, "X-Switchyard-Request": "1" },
    data: { version: saved.version, profile: { ...saved.profile, excluded: [377, 430, 14, 13] } },
  });
  assert.ok(empty.ok(), await empty.text());
  await page.reload();
  await page.locator("#route-summary").getByText(inventory, { exact: true }).waitFor();
  assert.equal(await panel.isVisible(), false);
});

test("a missed check offers skill-specific fallback practice without changing route progress", {
  timeout: 60_000,
  skip: !databaseUrl && !baseUrl ? "set TEST_DATABASE_URL or SWITCHYARD_TEST_URL for the account edition" : false,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 390, height: 844 }, hasTouch: true, reducedMotion: "reduce" });
  page.setDefaultTimeout(8_000);
  await seedCharacterAccount(page.request, origin, "Practice after a check", "mechanist-female");
  const route = await saveHostedFixture(page.request, origin, { goal_id: "inventory-api" });
  const path = origin + "/api/profiles/" + route.id;
  const before = await (await page.request.get(path)).json();
  await page.goto(origin);
  await button(page, "Open " + inventory).tap();
  await page.locator("#quest-14").tap();
  const learning = page.locator("#quest-detail .learning-panel");
  const practice = button(learning, "Get practice for this check");
  const check = button(learning, "Check answer");
  assert.equal(await practice.isVisible(), false);
  await learning.getByRole("radio", { name: "COMMIT", exact: true }).check();
  await check.tap();
  await learning.getByText("Knowledge check: Not passed yet (1 attempt)", { exact: true }).waitFor();
  await practice.waitFor();
  await page.locator("#next-title").getByText("API", { exact: true }).waitFor();
  const [response] = await Promise.all([
    page.waitForResponse((result) => result.url() === path + "/coach?skill_id=14" && result.request().method() === "POST"),
    practice.tap(),
  ]);
  assert.ok(response.ok(), await response.text());
  const exercise = await response.json();
  if (!baseUrl || exercise.source === "fallback") {
    assert.equal(exercise.source, "fallback");
    assert.match(exercise.exercise, /change one quantity and commit it/i);
    assert.match(exercise.check, /first transaction remains/);
    await learning.getByText("Built-in practice", { exact: true }).waitFor();
  } else {
    assert.equal(exercise.source, "model");
    await learning.getByText("Coached practice", { exact: true }).waitFor();
  }
  await learning.getByText("How to check your work", { exact: true }).waitFor();
  await learning.getByText(exercise.check, { exact: true }).waitFor();
  assert.deepEqual(await (await page.request.get(path)).json(), before);

  await page.reload();
  await page.locator("#quest-14").tap();
  await practice.waitFor();
  await learning.getByRole("radio", { name: "ROLLBACK", exact: true }).check();
  await check.tap();
  await learning.getByText("Knowledge check: Passed (2 attempts)", { exact: true }).waitFor();
  assert.equal(await practice.isVisible(), false);
  assert.deepEqual(await (await page.request.get(path)).json(), before);
});

test("a learner can act on a quiz result and find it again after a replan", {
  timeout: 45_000,
  skip: !databaseUrl && !baseUrl,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, reducedMotion: "reduce" });
  const page = await context.newPage();
  page.setDefaultTimeout(8_000);
  await seedCharacterAccount(page.request, origin, "Journal learner", "archivist-male");
  const saved = await saveHostedFixture(page.request, origin, { goal_id: "inventory-api" });
  await page.goto(origin);
  await button(page, "Open " + inventory).tap();
  const learning = page.locator("#quest-detail .learning-panel");
  const grade = button(learning, "Check answer");
  await learning.getByText("Pass the check to record it in your skill journal.", { exact: true }).waitFor();
  await page.locator("#quest-detail").getByText(/Finish the exercise, then mark it done to earn \d+ route XP\./).waitFor();
  const hints = [];
  const drills = [];
  for (const choice of ["The request method", "The response Content-Type header"]) {
    await learning.getByRole("radio", { name: choice, exact: true }).check();
    await grade.tap();
    await learning.getByText(`Knowledge check: Not passed yet (${hints.length + 1} ${hints.length ? "attempts" : "attempt"})`, { exact: true }).waitFor();
    hints.push(await learning.getByText(/^Try again\./).innerText());
    assert.equal(await learning.getByRole("heading", { name: "Built-in practice" }).count(), 0);
    const [reply] = await Promise.all([
      page.waitForResponse(r => r.url().endsWith("/coach?skill_id=221")),
      button(learning, "Get practice for this check").tap(),
    ]);
    assert.ok(reply.ok());
    const drill = await reply.json();
    await learning.getByText(drill.exercise, { exact: true }).waitFor();
    if (!baseUrl || drill.source === "fallback") {
      assert.equal(drill.source, "fallback");
      assert.match(drill.exercise, choice === "The request method" ? /same GET request method/ : /Content-Type and status/);
    }
    drills.push(drill);
  }
  assert.notEqual(hints[0], hints[1]);
  if (drills.every(drill => drill.source === "fallback")) {
    assert.notEqual(drills[0].exercise, drills[1].exercise);
    assert.notEqual(drills[0].check, drills[1].check);
  }
  await learning.getByRole("radio", { name: "The response status code", exact: true }).check();
  await grade.press("Enter");
  const complete = button(learning, "Record practice completion");
  await complete.waitFor();
  await learning.getByText(/Check passed and recorded in your skill journal.*when you finish the exercise/).waitFor();
  assert.equal(await page.locator("#quest-xp").innerText(), "0 XP");
  await page.locator("#journal summary").click();
  const passed = page.locator("#journal-passed-checks");
  await passed.getByText("API", { exact: true }).waitFor();
  assert.match(await passed.innerText(), /3 attempts/);
  await complete.press("Enter");
  await page.locator("#next-title").getByText("REST API", { exact: true }).waitFor();
  assert.equal(await page.locator("#quest-xp").innerText(), "25 XP");
  await page.locator("#quest-221").tap();
  await button(page, "Undo completion for API").waitFor();
  assert.equal(await complete.count(), 0);

  const changes = page.locator("#route-changes");
  const journalSummary = page.locator("#journal summary");
  const completed = page.locator("#journal-completed");
  const completion = page.locator("#journal-activity").getByText("Completed API", { exact: true });
  const xp = page.locator("#quest-xp");
  await button(page, "Edit starting point").tap();
  await page.getByLabel("Search skills").fill("API");
  await button(page, "Exclude · API").tap();

  const path = origin + "/api/profiles/" + saved.id;
  const failSave = async (route) => {
    if (route.request().method() !== "PUT") return route.fallback();
    await route.fulfill({ status: 503, json: { error: "Temporary rebuild failure." } });
  };
  await page.route(path, failSave);
  await button(page, "Rebuild route").tap();
  await page.getByText("Could not save your changes. Temporary rebuild failure.", { exact: true }).waitFor();
  assert.equal(await changes.locator("details").count(), 0);
  await page.unroute(path, failSave);

  await button(page, "Rebuild route").tap();
  await changes.getByText("Your skill journal still includes API.", { exact: true }).waitFor();
  await changes.getByText("Current route XP changed from 25 to 0.", { exact: true }).waitFor();
  if (await page.locator("#journal").evaluate((element) => element.open)) await journalSummary.click();
  const openJournal = button(changes, "Open skill journal");
  await openJournal.focus();
  await page.keyboard.press("Enter");
  await completed.getByText("Off this route", { exact: true }).waitFor();
  assert.equal(await journalSummary.evaluate((element) => element === document.activeElement), true);
  await page.locator("#quest-221").waitFor({ state: "detached" });
  await page.reload();
  await page.locator("#route-summary").getByText(inventory, { exact: true }).waitFor();
  assert.equal(await page.locator("#quest-221").count(), 0);
  await journalSummary.click();
  await passed.getByText("API", { exact: true }).waitFor();
  assert.match(await passed.innerText(), /3 attempts/);
  await completed.getByText("Off this route", { exact: true }).waitFor();
  assert.equal(await xp.innerText(), "0 XP");
  await checkAccessibility(page);

  await button(page, "Edit starting point").tap();
  await button(page, "Remove API from excluded from route").tap();
  await button(page, "Rebuild route").tap();
  await changes.getByText("You’ve already completed API.", { exact: true }).waitFor();
  await changes.getByText("Current route XP changed from 0 to 25.", { exact: true }).waitFor();
  assert.equal(await xp.innerText(), "25 XP");
  if (!(await page.locator("#journal").evaluate((element) => element.open))) {
    await journalSummary.click();
  }
  await completed.getByText("On this route", { exact: true }).waitFor();
  await completion.waitFor();
  assert.equal(await completion.count(), 1);
});

test("a phone learner can preview, cancel and save a route edit with prior practice", {
  timeout: 60_000,
  skip: !databaseUrl && !baseUrl,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const context = await browser.newContext({ viewport: { width: 320, height: 780 }, hasTouch: true, reducedMotion: "reduce" });
  const page = await context.newPage();
  page.setDefaultTimeout(8_000);
  await seedCharacterAccount(page.request, origin, "Route editor", "mechanist-female");
  const route = await saveHostedFixture(page.request, origin, { goal_id: "inventory-api" });
  const path = origin + "/api/profiles/" + route.id;
  const read = async (suffix = "") => (await page.request.get(path + suffix)).json();
  await page.goto(origin);
  await button(page, "Open " + inventory).tap();
  await button(page, "Mark API done").tap();
  await page.locator("#quest-xp").getByText("25 XP", { exact: true }).waitFor();
  const before = await read();
  const journal = await read("/journal");
  const preview = button(page, "Preview changes");
  const panel = page.locator("#draft-route-preview");
  const rateSQL = async () => {
    await button(page, "Edit starting point").tap();
    await page.getByLabel("Search skills").fill("SQL");
    await button(page, "I know this · SQL").tap();
    await page.getByLabel("SQL level", { exact: true }).selectOption("1");
  };
  await rateSQL();
  const held = Promise.withResolvers();
  const release = Promise.withResolvers();
  await page.route(path + "/preview", async request => {
    const response = await request.fetch();
    held.resolve();
    await release.promise;
    await request.fulfill({ response });
  }, { times: 1 });
  await preview.tap();
  await held.promise;
  await page.getByLabel("SQL level", { exact: true }).selectOption("2");
  const received = page.waitForResponse(r => r.url() === path + "/preview");
  release.resolve();
  await (await received).finished();
  await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))));
  assert.equal(await panel.isVisible(), false);
  assert.equal(await page.locator("#draft-preview-status").innerText(), "");
  await page.getByLabel("SQL level", { exact: true }).selectOption("1");
  await preview.press("Enter");
  await panel.getByRole("heading", { name: "Route preview" }).waitFor();
  assert.match(await panel.innerText(), /Removed\s+SQL/);
  assert.match(await panel.innerText(), /Completed steps kept\s+API/);
  assert.equal(await panel.locator("#preview-remaining-before").innerText(), "275 min");
  assert.equal(await panel.locator("#preview-remaining-after").innerText(), "245 min");
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), 320);
  await checkAccessibility(page);
  await button(page, "Cancel edits").tap();
  assert.equal(await panel.isVisible(), false);
  assert.deepEqual(await read(), before);
  assert.deepEqual(await read("/journal"), journal);

  await rateSQL();
  const [reply] = await Promise.all([
    page.waitForResponse(r => r.url() === path + "/preview"),
    preview.tap(),
  ]);
  const proposal = await reply.json();
  assert.equal(proposal.version, before.version);
  assert.ok(proposal.steps.some(s => s.name === "PostgreSQL"));
  assert.ok(proposal.steps.some(s => s.name === "API" && s.done));
  const [write] = await Promise.all([
    page.waitForResponse(r => r.url() === path && r.request().method() === "PUT"),
    button(page, "Rebuild route").tap(),
  ]);
  const saved = await write.json();
  assert.deepEqual(saved, { ...proposal, version: before.version + 1 });
  await page.reload();
  await page.locator("#quest-xp").getByText("25 XP", { exact: true }).waitFor();
  assert.deepEqual(await read(), saved);
});

test("registration validates all fields together and submits password confirmation", {
  timeout: 60_000,
  skip: !databaseUrl && !baseUrl ? "set TEST_DATABASE_URL or SWITCHYARD_TEST_URL for the account edition" : false,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const context = await browser.newContext({ viewport: { width: 320, height: 780 }, hasTouch: true, reducedMotion: "reduce" });
  const page = await context.newPage();
  page.setDefaultTimeout(8_000);
  const run = randomUUID();
  const account = { name: "Registration learner", email: "confirm-" + run + "@example.test", password: run };
  const otherApi = await request.newContext();
  t.after(() => otherApi.dispose());
  const other = await seedCharacterAccount(otherApi, origin, "Confirmed co-learner", "archivist-female");
  const requests = [];
  page.on("request", (request) => {
    const { pathname } = new URL(request.url());
    if (request.method() === "POST" && ["/api/auth/register", "/api/auth/login"].includes(pathname)) {
      requests.push({ pathname, data: request.postDataJSON() });
    }
  });

  await page.goto(origin);
  await startMap(page);
  const dialog = page.locator("#account-dialog");
  const name = dialog.getByLabel("Display name", { exact: true });
  const email = dialog.getByLabel("Email", { exact: true });
  const password = dialog.getByLabel("Password", { exact: true });
  const confirmation = dialog.getByLabel("Confirm password", { exact: true });
  const registerButton = button(dialog, "Create account");
  const registrationHint = dialog.locator("#account-goal-note");
  const confirmationError = dialog.locator("#account-confirm-password-error");
  await confirmation.waitFor();
  assert.equal(await confirmation.getAttribute("type"), "password");
  assert.equal(await confirmation.getAttribute("autocomplete"), "new-password");
  assert.equal(await confirmation.evaluate(element => element.required), true);
  assert.equal(await name.evaluate(element => element === document.activeElement), true);
  await name.press("Tab");
  assert.equal(await dialog.locator("[aria-invalid=true]").count(), 0);
  assert.equal(await dialog.getByText(/Use a password of/).isVisible(), false);
  await checkAccessibility(page);

  await registerButton.press("Enter");
  await dialog.getByText("Enter your display name.", { exact: true }).waitFor();
  await dialog.getByText("Enter your email address.", { exact: true }).waitFor();
  await dialog.getByText("Enter your password.", { exact: true }).waitFor();
  await confirmationError.getByText("Confirm your password.", { exact: true }).waitFor();
  assert.equal(await dialog.locator("[aria-invalid=true]").count(), 4);
  assert.equal(await name.evaluate(element => element === document.activeElement), true);
  assert.equal(requests.length, 0);

  await name.fill(account.name);
  await email.fill("missing-at-sign");
  await password.fill(account.password);
  await confirmation.fill(account.password);
  await registerButton.press("Enter");
  await dialog.getByText("Enter a valid email address.", { exact: true }).waitFor();
  assert.equal(await email.getAttribute("aria-invalid"), "true");
  assert.equal(await email.evaluate(element => element === document.activeElement), true);
  assert.equal(requests.length, 0);

  await email.fill(account.email);
  await confirmation.fill("This password does not match");
  await registerButton.press("Enter");
  await confirmationError.getByText("Passwords do not match.", { exact: true }).waitFor();
  assert.equal(await confirmation.getAttribute("aria-invalid"), "true");
  assert.equal(await confirmation.getAttribute("aria-describedby"), "account-confirm-password-error");
  assert.equal(await confirmation.evaluate(element => element === document.activeElement), true);
  assert.equal(requests.length, 0);
  assert.equal((await (await page.request.get(origin + "/api/auth/me")).json()).user, null);

  await button(dialog, "Use an existing account").tap();
  assert.equal(await confirmation.isVisible(), false);
  assert.equal(await confirmation.isDisabled(), true);
  assert.equal(await confirmation.evaluate(element => element.required), false);
  assert.equal(await confirmationError.isVisible(), false);
  assert.equal(await email.inputValue(), account.email);
  assert.equal(await password.inputValue(), "");
  assert.equal(await password.getAttribute("autocomplete"), "current-password");
  assert.equal(await email.evaluate(element => element === document.activeElement), true);
  assert.match(await registrationHint.innerText(), /Inventory API/);

  await button(dialog, "Create an account").tap();
  await confirmation.waitFor();
  assert.equal(await confirmation.inputValue(), "");
  assert.equal(await name.inputValue(), "");
  assert.equal(await confirmationError.isVisible(), false);
  assert.match(await registrationHint.innerText(), /Inventory API/);
  await fillRegistration(page, { ...account, email: other.email });
  await confirmation.press("Enter");
  await dialog.getByText("An account already uses this email address.", { exact: true }).waitFor();
  assert.equal(await email.getAttribute("aria-invalid"), "true");
  assert.equal(await email.evaluate(element => element === document.activeElement), true);
  await fillRegistration(page, account);
  await confirmation.press("Enter");
  await selectCharacter(page, "cartographer-female");
  await page.getByRole("heading", { name: "Starting point", exact: true }).waitFor();
  assert.equal(await page.getByLabel("Destination").inputValue(), "inventory-api");
  assert.deepEqual(requests, [
    { pathname: "/api/auth/register", data: { ...account, email: other.email, password_confirmation: account.password } },
    { pathname: "/api/auth/register", data: { ...account, password_confirmation: account.password } },
  ]);

  await button(page, "Sign out").tap();
  await page.locator("#open-account").tap();
  assert.equal(await confirmation.isVisible(), false);
  assert.equal(await email.inputValue(), "");
  assert.equal(await password.inputValue(), "");
  await login(page, account);
  await portrait(page, "Stack Tracer, Female").waitFor();

  await button(page, "Switch developer").tap();
  await dialog.getByRole("heading", { name: "Switch developer", exact: true }).waitFor();
  assert.equal(await confirmation.isVisible(), false);
  assert.equal(await confirmation.isDisabled(), true);
  assert.equal(await button(dialog, "Create an account").isVisible(), false);
  await login(page, other);
  await portrait(page, "Git Archaeologist, Female").waitFor();
  assert.deepEqual(requests, [
    { pathname: "/api/auth/register", data: { ...account, email: other.email, password_confirmation: account.password } },
    { pathname: "/api/auth/register", data: { ...account, password_confirmation: account.password } },
    { pathname: "/api/auth/login", data: { email: account.email, password: account.password } },
    { pathname: "/api/auth/login", data: { email: other.email, password: other.password } },
  ]);
});

test("an expired reset link is cleared from the URL and offers a fresh request", {
  timeout: 30_000,
  skip: !databaseUrl && !baseUrl ? "set TEST_DATABASE_URL or SWITCHYARD_TEST_URL for the account edition" : false,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const context = await browser.newContext({ viewport: { width: 320, height: 780 }, hasTouch: true });
  const page = await context.newPage();
  page.setDefaultTimeout(8_000);
  const token = randomUUID().replaceAll("-", "") + randomUUID().replaceAll("-", "");
  await page.goto(origin + "/?q=inventory#reset-password=" + token);
  const dialog = page.locator("#account-dialog");
  await dialog.getByRole("heading", { name: "Choose a new password", exact: true }).waitFor();
  assert.equal(new URL(page.url()).hash, "");
  assert.equal(new URL(page.url()).searchParams.get("q"), "inventory");
  assert.equal(await dialog.getByText(token).count(), 0);
  assert.equal(await dialog.getByLabel("Email", { exact: true }).isVisible(), false);

  const password = dialog.getByLabel("Password", { exact: true });
  const confirm = dialog.getByLabel("Confirm password", { exact: true });
  await password.fill("rail 123");
  await confirm.fill("rail 123");
  const [reset] = await Promise.all([
    page.waitForResponse(origin + "/api/auth/reset-password"),
    confirm.press("Enter"),
  ]);
  assert.equal(reset.status(), 422);
  assert.deepEqual(reset.request().postDataJSON(),
    { token, password: "rail 123", password_confirmation: "rail 123" });
  await dialog.getByText("This password reset link is invalid or expired. Request a new link.", { exact: true }).waitFor();
  assert.equal(await password.isVisible(), false);
  const fresh = button(dialog, "Request a new reset link");
  assert.ok(await fresh.evaluate(element => element === document.activeElement));
  await fresh.press("Enter");
  await dialog.getByRole("heading", { name: "Reset your password", exact: true }).waitFor();
  assert.equal(await dialog.getByLabel("Email", { exact: true }).inputValue(), "");
  assert.equal(await password.inputValue(), "");
  assert.equal((await (await page.request.get(origin + "/api/auth/me")).json()).user, null);

  await dialog.getByLabel("Email", { exact: true }).fill("learner@example.com");
  const nextToken = randomUUID().replaceAll("-", "") + randomUUID().replaceAll("-", "");
  await page.evaluate(token => {
    window.sameDocumentResetTest = true;
    location.hash = "reset-password=" + token;
  }, nextToken);
  await dialog.getByRole("heading", { name: "Choose a new password", exact: true }).waitFor();
  assert.equal(await page.evaluate(() => window.sameDocumentResetTest), true);
  assert.equal(new URL(page.url()).hash, "");
  assert.equal(new URL(page.url()).searchParams.get("q"), "inventory");
  assert.equal(await dialog.getByLabel("Email", { exact: true }).inputValue(), "");
  assert.equal(await password.inputValue(), "");
  await password.fill("rail 456");
  await confirm.fill("rail 456");
  const [nextReset] = await Promise.all([
    page.waitForResponse(origin + "/api/auth/reset-password"),
    confirm.press("Enter"),
  ]);
  assert.equal(nextReset.status(), 422);
  assert.equal(nextReset.request().postDataJSON().token, nextToken);
});

test("the signed-out landing page lets keyboard and phone learners reach the map directory", {
  timeout: 45_000,
  skip: !databaseUrl && !baseUrl ? "set TEST_DATABASE_URL or SWITCHYARD_TEST_URL for the account edition" : false,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const desktopContext = await browser.newContext({ viewport: { width: 1280, height: 900 }, reducedMotion: "no-preference" });
  const mobileContext = await browser.newContext({ viewport: { width: 320, height: 780 }, hasTouch: true, reducedMotion: "reduce" });
  const desktop = await desktopContext.newPage();
  const mobile = await mobileContext.newPage();
  const directoryInView = async (page) => {
    await page.waitForFunction(() => {
      const heading = document.querySelector("#map-directory-title");
      const top = heading.getBoundingClientRect().top;
      const firstCard = document.querySelector("#map-directory-content .map-card:not([hidden]) h4");
      return document.activeElement === heading && top >= -1 && top <= 32 &&
        firstCard?.getBoundingClientRect().bottom <= window.innerHeight;
    });
    assert.equal(new URL(page.url()).hash, "#map-directory-title");
  };
  const openFirstPath = async (page) => {
    await button(page, "Explore Frontend Developer").click();
    const route = page.locator("#map-preview .preview-route li");
    await route.first().waitFor();
    assert.ok(await route.count() > 1);
    await button(page.locator("#map-preview"), "Close").click();
    await page.locator("#map-preview").waitFor({ state: "hidden" });
  };
  const browseCta = (page) => page.locator("#browse-learning-maps")
    .and(page.getByRole("link", { name: "Browse learning maps", exact: true }));
  const runningScenery = () => [".hero-effects", ".pixel-backdrop"].map(selector =>
    document.querySelector(selector).getAnimations({ subtree: true }).some(animation => animation.playState === "running"));
  const inspectLanding = async (page) => {
    page.setDefaultTimeout(8_000);
    await page.goto(origin);
    const header = page.getByRole("banner");
    const footer = page.getByRole("contentinfo");
    await header.getByText("Switchyard", { exact: true }).waitFor();
    await button(header, "Sign in").waitFor();
    await footer.getByRole("link", { name: "Project on GitHub", exact: true }).waitFor();
    const illustration = page.locator("img#world");
    await illustration.waitFor();
    const url = await illustration.evaluate(async (image) => {
      await image.decode();
      if (image.naturalWidth === 0) throw new Error("The landing illustration has no pixels");
      return image.currentSrc;
    });
    assert.equal(new URL(url).pathname, "/images/night-yard.webp");
  };

  await desktop.bringToFront();
  await inspectLanding(desktop);
  const footer = desktop.getByRole("contentinfo");
  await desktop.waitForFunction((selectors) => selectors.every(selector =>
    document.querySelector(selector).getAnimations({ subtree: true }).some(animation => animation.playState === "running")),
  [".hero-effects", ".pixel-backdrop"]);
  await button(desktop, "Pause scenery").press("Enter");
  await button(desktop, "Resume scenery").waitFor();
  const resume = button(footer, "Resume background motion");
  await resume.waitFor();
  assert.deepEqual(await desktop.evaluate(runningScenery), [false, false]);
  // Isolate the exposed left gutter from the illustration, controls and text.
  const gutter = { x: 0, y: 100, width: 52, height: 600 };
  const gutterFrame = async (time) => {
    const pixel = desktop.locator(".pixel-backdrop span").first();
    const position = await pixel.evaluate((element, time) => {
      for (const animation of element.parentElement.getAnimations({ subtree: true })) {
        animation.currentTime = time;
      }
      return element.getBoundingClientRect().top;
    }, time);
    return { position, image: await desktop.screenshot({ clip: gutter }) };
  };
  const firstFrame = await gutterFrame(0);
  const nextFrame = await gutterFrame(1000);
  assert.ok(Math.abs(nextFrame.position - firstFrame.position) >= 6, "A background pixel should visibly travel in one second");
  const trailTravel = await desktop.locator(".wind-trails").evaluate(element =>
    new DOMMatrixReadOnly(getComputedStyle(element).transform).m41);
  assert.ok(trailTravel >= 25, "Horizontal trails should travel at least 25px in one second");
  assert.ok(!firstFrame.image.equals(nextFrame.image), "The exposed gutter should paint different pixels");
  assert.ok(nextFrame.image.equals((await gutterFrame(1000)).image), "The paused gutter should stay still");
  await desktop.reload();
  await resume.waitFor();
  assert.deepEqual(await desktop.evaluate(runningScenery), [false, false]);
  await resume.press("Enter");
  await button(footer, "Pause background motion").waitFor();
  await button(desktop, "Pause scenery").waitFor();
  assert.deepEqual(await desktop.evaluate(runningScenery), [true, true]);
  await browseCta(desktop).press("Enter");
  await directoryInView(desktop);
  await openFirstPath(desktop);
  await desktop.getByRole("banner").getByRole("link", { name: "Learning maps" }).click();
  await directoryInView(desktop);
  await desktop.getByLabel("Category").selectOption("Project");
  await desktop.locator("#map-directory-content .map-card:visible").first().waitFor();
  await button(desktop, "Clear map filters").press("Enter");
  assert.equal(await desktop.getByLabel("Category").inputValue(), "");
  assert.equal(await desktop.getByLabel("Find a map").evaluate(input => document.activeElement === input), true);
  await footer.getByRole("link", { name: "Back to top", exact: true }).press("Enter");
  await desktop.waitForFunction(() => location.hash === "#top");
  await footer.getByRole("link", { name: "Learning maps", exact: true }).press("Enter");
  await directoryInView(desktop);

  await mobile.bringToFront();
  await inspectLanding(mobile);
  assert.equal(await mobile.evaluate(() => document.documentElement.scrollWidth), 320);
  assert.equal(await mobile.locator("#hero-motion-toggle").isVisible(), false);
  assert.equal(await mobile.locator("#footer-motion-toggle").isVisible(), false);
  assert.deepEqual(await mobile.evaluate(runningScenery), [false, false]);
  await checkAccessibility(mobile);
  await browseCta(mobile).tap();
  await directoryInView(mobile);
  await mobile.getByRole("banner").getByRole("link", { name: "Learning maps" }).tap();
  await directoryInView(mobile);
  await openFirstPath(mobile);
  const bookmarked = await mobileContext.newPage();
  await bookmarked.goto(origin + "/#map-directory-title");
  await directoryInView(bookmarked);
});

test("directory search and public previews survive browser history and reload", {
  timeout: 45_000,
  skip: !databaseUrl && !baseUrl ? "set TEST_DATABASE_URL or SWITCHYARD_TEST_URL for the account edition" : false,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, reducedMotion: "reduce" });
  const page = await context.newPage();
  const preview = page.locator("#map-preview");
  const opener = button(page, "Explore Frontend Developer");
  await page.goto(origin);
  await page.getByLabel("Find a map").fill("REACT developer");
  await page.getByLabel("Category").selectOption("Role");
  await opener.waitFor();
  await opener.press("Enter");
  await preview.waitFor();
  const share = new URL(await preview.getByRole("link", { name: "Map preview link" }).getAttribute("href"));
  assert.equal(share.searchParams.get("map"), "frontend-developer");
  assert.equal(share.searchParams.get("q"), "REACT developer");
  assert.equal(share.searchParams.get("category"), "Role");
  await page.goBack();
  await preview.waitFor({ state: "hidden" });
  assert.equal(await page.getByLabel("Find a map").inputValue(), "REACT developer");
  assert.equal(await page.getByLabel("Category").inputValue(), "Role");
  assert.equal(await opener.evaluate((element) => element === document.activeElement), true);
  await page.goForward();
  await preview.getByRole("heading", { name: "Frontend Developer", exact: true }).waitFor();
  await page.keyboard.press("Escape");
  await preview.waitFor({ state: "hidden" });
  await page.goForward();
  await preview.waitFor();
  await button(preview, "Close").click();
  await preview.waitFor({ state: "hidden" });

  const direct = await context.newPage();
  await direct.goto(share.href);
  const directPreview = direct.locator("#map-preview");
  await directPreview.waitFor();
  await direct.reload();
  await directPreview.waitFor();
  await button(directPreview, "Use this map").click();
  await direct.locator("#account-goal-note").getByText(/Frontend Developer/).waitFor();
  assert.equal(new URL(direct.url()).searchParams.has("map"), false);

  const filteredOut = new URL(share);
  filteredOut.searchParams.set("category", "Project");
  filteredOut.searchParams.set("ref", "personal-bookmark");
  await direct.goto(filteredOut.href);
  await directPreview.waitFor();
  const publicLink = await directPreview.getByRole("link", { name: "Map preview link" }).getAttribute("href");
  assert.equal(new URL(publicLink).searchParams.has("ref"), false);
  await button(directPreview, "Close").click();
  await directPreview.waitFor({ state: "hidden" });
  assert.equal(await direct.getByLabel("Category").inputValue(), "Project");
  assert.equal(await direct.getByLabel("Find a map").evaluate((input) => input === document.activeElement), true);

  const signedIn = await browser.newPage();
  await seedCharacterAccount(signedIn.request, origin, "Directory learner", "archivist-female");
  const response = await signedIn.request.post(origin + "/api/profiles", {
    headers: { Origin: origin, "X-Switchyard-Request": "1" },
    data: { name: "Remembered inventory", goal_id: "inventory-api", experience_years: 0, skills: [], added: [], excluded: [] },
  });
  assert.equal(response.status(), 201);
  const route = await response.json();
  await signedIn.addInitScript((id) => localStorage.setItem("switchyard.profile", id), route.id);
  await signedIn.goto(share.href);
  await signedIn.locator("#map-preview").waitFor();
  await signedIn.reload();
  await signedIn.locator("#map-preview").waitFor();
  assert.equal(await signedIn.locator("#workspace").isVisible(), false);
  await button(signedIn.locator("#map-preview"), "Use this map").click();
  await signedIn.getByRole("heading", { name: "Starting point", exact: true }).waitFor();
  assert.equal(await signedIn.getByLabel("Destination").inputValue(), "frontend-developer");

  const unknown = new URL(origin);
  unknown.searchParams.set("map", "unknown-map");
  await signedIn.goto(unknown.href);
  await signedIn.getByRole("heading", { name: "Learning maps", exact: true }).waitFor();
  assert.equal(await signedIn.locator("#map-preview").isVisible(), false);
  await signedIn.getByLabel("Find a map").fill("developer react");
  await button(signedIn, "Explore Frontend Developer").waitFor();
  await button(signedIn, "Saved routes").click();
  await button(signedIn.locator("#developer-picker"), "Switch to Remembered inventory").click();
  await signedIn.locator("#route-summary").getByText("Inventory API", { exact: true }).waitFor();
  assert.equal(new URL(signedIn.url()).searchParams.has("q"), false);
  await signedIn.reload();
  await signedIn.locator("#route-summary").getByText("Inventory API", { exact: true }).waitFor();

  const needsCharacter = await browser.newPage({ hasTouch: true });
  const run = randomUUID();
  assert.ok((await needsCharacter.request.post(origin + "/api/auth/register", {
    headers: { Origin: origin, "X-Switchyard-Request": "1" },
    data: { name: "First choice learner", email: "directory-" + run + "@example.test", password: run, password_confirmation: run },
  })).ok());
  await needsCharacter.goto(share.href);
  await button(needsCharacter.locator("#map-preview"), "Use this map").click();
  await characterPicker(needsCharacter).getByRole("heading", { name: "Choose your character", exact: true }).waitFor();
  await selectCharacter(needsCharacter, "archivist-female");
  assert.equal(await needsCharacter.getByLabel("Destination").inputValue(), "frontend-developer");
});

test("the phone railway labels stations and moves the character only after a confirmed practice save", {
  timeout: 45_000,
  skip: !databaseUrl && !baseUrl,
}, async (t) => {
  const origin = await startHosted(t);
  const browser = await chromium.launch();
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 320, height: 780 }, hasTouch: true, reducedMotion: "no-preference" });
  page.setDefaultTimeout(8_000);
  await page.addInitScript(() => {
    window.stationAnimations = [];
    const animate = Element.prototype.animate;
    Element.prototype.animate = function (...args) {
      if (this.matches(".route-character, .node-number")) window.stationAnimations.push(this.className);
      return animate.apply(this, args);
    };
  });

  await seedCharacterAccount(page.request, origin, "Rail learner", "cartographer-female");
  const route = await saveHostedFixture(page.request, origin, {
    name: "Rail practice", goal_id: "inventory-api", added: [377], excluded: [430, 14, 13],
  });
  await page.goto(origin);
  await button(page, "Open " + inventory).tap();
  const rail = page.getByRole("list", { name: "Practice skills in route order" });
  const api = rail.getByRole("button", { name: /^API Prerequisite/ });
  const rest = rail.getByRole("button", { name: /^REST API Target/ });
  const current = rail.locator('[aria-current="step"]');
  const marker = current.locator(".route-character");
  const motion = () => page.evaluate(() => window.stationAnimations);
  const source = await portrait(page, "Stack Tracer, Female").getAttribute("src");

  await marker.waitFor();
  assert.equal(await marker.getAttribute("src"), source);
  assert.match(await current.innerText(), /Current stop/);
  const apiRect = await api.boundingBox();
  const restRect = await rest.boundingBox();
  assert.ok(apiRect && restRect && restRect.y >= apiRect.y + apiRect.height);
  assert.ok(restRect.height > apiRect.height || (await rest.locator(".node-name").boundingBox()).height >
    (await api.locator(".node-name").boundingBox()).height);
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), 320);
  await api.focus();
  await page.keyboard.press("ArrowDown");
  assert.equal(await rest.evaluate((station) => station === document.activeElement && station.tabIndex === 0), true);
  assert.equal(await api.getAttribute("tabindex"), "-1");
  await page.keyboard.press("ArrowUp");
  assert.equal(await api.evaluate((station) => station === document.activeElement), true);

  await button(page, "Continue practice").press("Enter");
  await page.waitForFunction(() => document.activeElement.id === "quest-practice-title");
  await page.getByRole("radio", { name: "The response status code", exact: true }).check();
  await button(page, "Check answer").press("Enter");
  await page.locator(".knowledge-stamp").getByText("Knowledge check: Passed (1 attempt)", { exact: true }).waitFor();
  const complete = button(page, "Record practice completion");
  await complete.waitFor();
  assert.equal(await current.getAttribute("id"), "quest-221");
  assert.equal(await page.locator("#quest-xp").innerText(), "0 XP");
  assert.deepEqual(await motion(), []);

  const progress = origin + "/api/profiles/" + route.id + "/progress";
  await page.route(progress, (request) => request.fulfill({ status: 503, json: { error: "Try again." } }), { times: 1 });
  await complete.press("Enter");
  await page.getByRole("alert").getByText(/Could not save your changes/).waitFor();
  assert.equal(await current.getAttribute("id"), "quest-221");
  assert.deepEqual(await motion(), []);

  await complete.press("Enter");
  await rail.locator("#quest-377[aria-current=step] .route-character").waitFor();
  assert.deepEqual(await motion(), ["node-number", "route-character"]);
  await page.waitForFunction(() => document.activeElement.id === "quest-practice-title" &&
    document.querySelector("#quest-title").textContent === "REST API");

  await api.tap();
  await button(page, "Undo completion for API").tap();
  await rail.locator("#quest-221[aria-current=step] .route-character").waitFor();
  assert.deepEqual(await motion(), ["node-number", "route-character"]);

  await page.emulateMedia({ reducedMotion: "reduce" });
  await button(page, "Mark API done").tap();
  await rail.locator("#quest-377[aria-current=step] .route-character").waitFor();
  await button(page, "Continue practice").tap();
  await button(page, "Mark REST API done").tap();
  const arrival = page.locator(".route-arrival");
  await arrival.getByText("Arrived", { exact: true }).waitFor();
  assert.equal(await current.count(), 0);
  assert.equal(await arrival.locator(".route-character").getAttribute("src"), source);
  assert.deepEqual(await motion(), ["node-number", "route-character"]);

  await page.reload();
  await arrival.locator(".route-character").waitFor();
  assert.equal(await arrival.locator(".route-character").getAttribute("src"), source);
  assert.deepEqual(await motion(), []);
});
