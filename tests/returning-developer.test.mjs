import assert from "node:assert/strict";
import test from "node:test";
import { checkAccessibility, startBrowserJourney } from "./browser-harness.mjs";

test("a journal read after another writer cannot mix two revisions", { timeout: 60_000 }, async (t) => {
  const { page } = await startBrowserJourney(t);
  await page.route("**/api/profiles/*/journal", async route => {
    const profileUrl = route.request().url().replace(/\/journal$/, "");
    const previous = await (await page.request.get(profileUrl)).json();
    const updated = await page.request.put(profileUrl + "/progress", {
      data: { version: previous.version, skill_id: previous.next_id, done: true },
    });
    assert.equal(updated.status(), 200);
    await route.continue();
  }, { times: 1 });
  await button(page, "Try example").click();
  const journal = await openJournal(page);
  await journal.getByRole("button", { name: "Load latest route" }).click();
  await page.locator("#quest-xp").filter({ hasText: /^25 XP$/ }).waitFor();
  await journal.locator("#journal-completed").getByText("API", { exact: true }).waitFor();
});

const inventory = "Inventory API";
const frontend = "Frontend Developer";
const pythonData = "Python Data Stack";
const firstDeveloper = "Morgan Ellis";
const secondDeveloper = "Jordan Chen";

test("stack previews and saved progress animate according to the motion preference", async (t) => {
  const { page } = await startBrowserJourney(t);
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await page.evaluate(() => {
    window.animatedTargets = new Set();
    // A busy runner can finish a short animation before a DOM observer samples it.
    const animate = Element.prototype.animate;
    Element.prototype.animate = function (...args) {
      const animation = animate.apply(this, args);
      const id = this.matches(".node-number") ? this.closest(".quest-node")?.id : this.id;
      if (id) window.animatedTargets.add(id);
      return animation;
    };
  });
  await page.getByLabel("Destination").selectOption("rust-web-api");
  await page.waitForFunction(() => window.animatedTargets.has("goal-preview"));
  await button(page, "Try example").click();
  await button(page, "Mark API done").click();
  await page.waitForFunction(() => ["progress-fill", "quest-xp", "quest-221"].every(id => window.animatedTargets.has(id)));
  await page.evaluate(async () => {
    await Promise.allSettled(document.getAnimations().filter(a => window.animatedTargets.has(a.effect?.target?.id)).map(a => a.finished));
    window.animatedTargets.clear();
  });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await button(page, "Undo completion for API").click();
  await page.locator("#quest-xp").filter({ hasText: /^0 XP$/ }).waitFor();
  assert.equal(await page.evaluate(() => window.animatedTargets.has("progress-fill") || window.animatedTargets.has("quest-xp")), false);
});

function button(page, name) {
  return page.getByRole("button", { name, exact: true });
}

async function openPicker(page) {
  const opener = button(page, "Saved profiles");
  await page.locator("#open-developer-picker:enabled").waitFor();
  await opener.focus();
  await opener.press("Enter");
  const picker = page.locator("#developer-picker");
  await picker.waitFor();
  return picker;
}

async function selectDeveloper(page, name, goal) {
  const picker = await openPicker(page);
  const entry = button(picker, "Switch to " + name);
  const descriptionId = await entry.getAttribute("aria-describedby");
  assert.ok(descriptionId);
  assert.equal((await picker.locator("#" + descriptionId).innerText()).includes(goal), true);
  await entry.tap();
  await picker.waitFor({ state: "hidden" });
  await page.locator("#route-summary").filter({ hasText: goal }).waitFor();
}

async function enterStartingPoint(page, { name, goal, years, sqlLevel }) {
  await page.getByLabel("Developer name").fill(name);
  await page.getByLabel("Destination").selectOption({ label: goal });
  await page.getByLabel("Years of experience").fill(String(years));
  await page.getByLabel("Search skills").fill("SQL");
  await button(page, "I know this · SQL").tap();
  await page.getByLabel("SQL level").selectOption(String(sqlLevel));
}

async function openJournal(page) {
  const journal = page.locator("#journal");
  await journal.waitFor();
  if (!(await journal.evaluate(element => element.open))) {
    await journal.getByText("Skill journal", { exact: true }).tap();
  }
  return journal;
}

test("returning developers can switch routes and keep their progress and skill journal separate", { timeout: 60_000 }, async (t) => {
  const { page, errors } = await startBrowserJourney(t);
  const destination = page.getByLabel("Destination");
  const preview = page.locator("#goal-preview");
  const routeSummary = page.locator("#route-summary");
  const known = page.locator("#journal-known");
  const completed = page.locator("#journal-completed");
  const activity = page.locator("#journal-activity");
  const apiStation = page.locator(".quest-node").filter({ has: page.getByText("API", { exact: true }) });

  await enterStartingPoint(page, { name: firstDeveloper, goal: inventory, years: 3, sqlLevel: 2 });
  await preview.getByText("PostgreSQL", { exact: true }).waitFor();
  assert.equal(await page.evaluate(() => matchMedia("(prefers-reduced-motion: reduce)").matches), true);
  assert.equal(await preview.evaluate(element => element.getAnimations().length), 0);
  await button(page, "Build route").tap();
  await routeSummary.filter({ hasText: inventory }).waitFor();
  await button(page, "Mark API done").tap();
  await page.locator("#quest-xp").filter({ hasText: /^25 XP$/ }).waitFor();
  await openJournal(page);
  await known.filter({ hasText: /SQL.*working/i }).waitFor();
  await completed.getByText("API", { exact: true }).waitFor();
  await checkAccessibility(page);

  const picker = await openPicker(page);
  await button(picker, "Switch to " + firstDeveloper).waitFor();
  await checkAccessibility(page);
  await button(picker, "New developer").tap();
  await enterStartingPoint(page, { name: secondDeveloper, goal: pythonData, years: 8, sqlLevel: 1 });
  await preview.getByText("SQLite", { exact: true }).waitFor();
  await button(page, "Build route").tap();
  await routeSummary.filter({ hasText: pythonData }).waitFor();
  await page.reload();
  await routeSummary.filter({ hasText: pythonData }).waitFor();
  assert.equal(await page.locator("#active-developer").innerText(), secondDeveloper);
  await openJournal(page);
  await known.filter({ hasText: /SQL.*familiar/i }).waitFor();
  assert.equal(await completed.getByText("API", { exact: true }).count(), 0);
  assert.doesNotMatch(await activity.innerText(), /\bAPI\b/);
  assert.equal(await page.locator("#quest-xp").innerText(), "0 XP");

  await selectDeveloper(page, firstDeveloper, inventory);
  await openJournal(page);
  await known.filter({ hasText: /SQL.*working/i }).waitFor();
  await completed.getByText("API", { exact: true }).waitFor();
  await button(page, "Edit starting point").tap();
  await destination.selectOption({ label: frontend });
  await preview.getByText("TypeScript", { exact: true }).waitFor();
  assert.equal(await preview.getByText("PostgreSQL", { exact: true }).count(), 0);
  assert.equal(await preview.evaluate(element => element.getAnimations().length), 0);
  await page.getByLabel("SQL level").selectOption("3");
  await button(page, "Rebuild route").tap();
  await routeSummary.filter({ hasText: frontend }).waitFor();
  assert.equal(await apiStation.count(), 0);
  await openJournal(page);
  await known.filter({ hasText: /SQL.*confident/i }).waitFor();
  await completed.getByRole("listitem")
    .filter({ has: page.getByText("API", { exact: true }) })
    .getByText("Off this route", { exact: true })
    .waitFor();

  await button(page, "Edit starting point").tap();
  await destination.selectOption({ label: inventory });
  await button(page, "Rebuild route").tap();
  await routeSummary.filter({ hasText: inventory }).waitFor();
  await apiStation.tap();
  await button(page, "Undo completion for API").tap();
  await page.locator("#quest-xp").filter({ hasText: /^0 XP$/ }).waitFor();
  await page.reload();
  await routeSummary.filter({ hasText: inventory }).waitFor();
  await openJournal(page);
  await known.filter({ hasText: /SQL.*confident/i }).waitFor();
  await completed.getByText("No practice completed yet.", { exact: true }).waitFor();
  assert.equal(await completed.getByText("API", { exact: true }).count(), 0);
  const recent = await activity.locator("li > strong").allTextContents();
  assert.equal(recent[0], "Reopened API");
  assert.ok(recent.includes("Completed API"));
  assert.ok(recent.includes("Changed SQL from working to confident"));
  assert.ok(recent.includes("Changed destination from Inventory API to Frontend Developer"));
  assert.ok(recent.includes("Changed destination from Frontend Developer to Inventory API"));
  assert.equal(await activity.locator("time[datetime]").count(), recent.length);

  await page.evaluate(() => localStorage.clear());
  await page.reload();
  await selectDeveloper(page, secondDeveloper, pythonData);
  await openJournal(page);
  await known.filter({ hasText: /SQL.*familiar/i }).waitFor();
  assert.equal(await completed.getByText("API", { exact: true }).count(), 0);
  assert.doesNotMatch(await activity.innerText(), /\bAPI\b/);
  assert.deepEqual(errors, []);
});

test("retrying the journal after a read failure leaves the saved profile intact", { timeout: 30_000 }, async (t) => {
  const { page, errors } = await startBrowserJourney(t);
  let profileWrites = 0;
  let journalReads = 0;
  page.on("request", request => {
    if (request.method() === "POST" && new URL(request.url()).pathname === "/api/profiles") {
      profileWrites += 1;
    }
  });
  await page.route("**/api/profiles/*/journal", async route => {
    journalReads += 1;
    if (journalReads === 1) {
      await route.fulfill({ status: 503, json: { error: "Journal temporarily unavailable." } });
    } else {
      await route.continue();
    }
  });

  await enterStartingPoint(page, { name: firstDeveloper, goal: inventory, years: 3, sqlLevel: 2 });
  const [saved] = await Promise.all([
    page.waitForResponse(response =>
      response.request().method() === "POST" && new URL(response.url()).pathname === "/api/profiles"),
    button(page, "Build route").tap(),
  ]);
  assert.ok(saved.ok());
  await page.locator("#route-summary").filter({ hasText: inventory }).waitFor();

  const journal = await openJournal(page);
  const retry = button(journal, "Retry journal");
  await retry.waitFor();
  assert.equal(profileWrites, 1);
  assert.equal(journalReads, 1);
  await retry.tap();
  await page.locator("#journal-completed").waitFor();
  assert.equal(profileWrites, 1);
  assert.equal(journalReads, 2);
  const picker = await openPicker(page);
  const savedDeveloper = button(picker, "Switch to " + firstDeveloper);
  await savedDeveloper.waitFor();
  assert.equal(await savedDeveloper.count(), 1);
  assert.deepEqual(errors, []);
});

test("the offline picker distinguishes duplicate and unnamed profiles without showing IDs", async (t) => {
  const { page, url } = await startBrowserJourney(t);
  const ids = [];
  for (const name of ["Learning plan", "Learning plan", undefined]) {
    const response = await page.request.post(url + "/api/profiles", {
      data: { name, goal_id: "inventory-api", experience_years: 0, skills: [], added: [], excluded: [] },
    });
    assert.ok(response.ok());
    ids.push((await response.json()).id);
  }
  const picker = await openPicker(page);
  await button(picker, "Switch to Learning plan (1)").waitFor();
  await button(picker, "Switch to Learning plan (2)").waitFor();
  await button(picker, "Switch to Unnamed profile").waitFor();
  const accessibleProfiles = await picker.ariaSnapshot();
  for (const id of ids) assert.ok(!accessibleProfiles.includes(id.slice(0, 8)));
  assert.equal(await button(page, "Switch developer").count(), 0);
});
