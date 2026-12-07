import assert from "node:assert/strict";
import test from "node:test";
import { checkAccessibility, startBrowserJourney } from "./browser-harness.mjs";

const sql = 92;
const javascript = 7;

async function seedProfile(page, name, skills = []) {
  const response = await page.request.post(new URL("/api/profiles", page.url()).href, {
    data: {
      name,
      goal_id: "inventory-api",
      experience_years: 0,
      skills,
      added: [],
      excluded: [],
    },
  });
  assert.ok(response.ok(), "created fixture " + name);
}

async function selectDeveloper(page, name) {
  await page.getByRole("button", { name: "Saved profiles", exact: true }).tap();
  await page.getByRole("button", { name: "Switch to " + name, exact: true }).tap();
  await page.locator("#active-developer").filter({ hasText: name }).waitFor();
}

function rankText(page, id, text) {
  return page.locator("#" + id).and(page.getByText(text, { exact: true })).waitFor();
}

test("practice promotes the developer and recalculates the comparison against saved profiles", { timeout: 60_000 }, async (t) => {
  const { page, errors } = await startBrowserJourney(t);
  await page.addInitScript(() => {
    window.rankMedalAnimations = 0;
    const animate = Element.prototype.animate;
    Element.prototype.animate = function (...args) {
      if (this.id === "rank-medal") window.rankMedalAnimations += 1;
      return animate.apply(this, args);
    };
  });
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await page.reload();
  const motionCount = () => page.evaluate(() => window.rankMedalAnimations);
  const comparison = page.locator("#rank-comparison");
  const mark = page.getByRole("button", { name: "Mark API done", exact: true });

  await seedProfile(page, "Morgan Ellis", [{ id: sql, level: 2 }]);
  await selectDeveloper(page, "Morgan Ellis");
  await comparison.getByText("Once there are five other learner profiles, you’ll see how your score compares.", { exact: true }).waitFor();
  await seedProfile(page, "Sam Patel");
  await seedProfile(page, "Toni Lin", [{ id: sql, level: 1 }]);
  await seedProfile(page, "Taylor Alvarez", [{ id: sql, level: 2 }]);
  await seedProfile(page, "Jamie Okafor", [{ id: sql, level: 3 }]);
  await page.reload();
  await rankText(page, "rank-tier", "Common");
  await rankText(page, "rank-points", "2 rank points");
  await rankText(page, "rank-next", "4 points to Uncommon");
  await comparison.getByText("1 more profile unlocks your comparison.", { exact: true }).waitFor();
  assert.doesNotMatch(await comparison.innerText(), /%/);
  assert.equal(await motionCount(), 0);

  await seedProfile(page, "Jordan Chen", [{ id: sql, level: 3 }, { id: javascript, level: 3 }]);
  await page.reload();
  await comparison.getByText("40% of the 5 other learner profiles have a lower score.", { exact: true }).waitFor();
  assert.equal(await motionCount(), 0);
  await checkAccessibility(page);

  await mark.tap();
  await rankText(page, "rank-tier", "Uncommon");
  await rankText(page, "rank-points", "6 rank points");
  await rankText(page, "rank-next", "9 points to Rare");
  await page.getByText("4 from practice / 2 from recorded skill levels", { exact: true }).waitFor();
  await comparison.filter({ hasText: /80%/ }).waitFor();
  await page.waitForFunction(() => window.rankMedalAnimations === 1);
  await rankText(page, "rank-promotion-status", "Promoted to Uncommon.");
  assert.equal(await page.locator("#quest-xp").innerText(), "25 XP");

  await page.reload();
  await rankText(page, "rank-tier", "Uncommon");
  assert.equal(await motionCount(), 0);
  await selectDeveloper(page, "Sam Patel");
  await rankText(page, "rank-tier", "Common");
  await selectDeveloper(page, "Morgan Ellis");
  await rankText(page, "rank-tier", "Uncommon");
  assert.equal(await motionCount(), 0);

  const apiStation = page.locator(".quest-node").filter({ has: page.getByText("API", { exact: true }) });
  await apiStation.tap();
  await page.getByRole("button", { name: "Undo completion for API", exact: true }).tap();
  await rankText(page, "rank-tier", "Common");
  await rankText(page, "rank-points", "2 rank points");
  await comparison.filter({ hasText: /40%/ }).waitFor();
  assert.equal(await motionCount(), 0);

  await page.emulateMedia({ reducedMotion: "reduce" });
  await mark.tap();
  await rankText(page, "rank-tier", "Uncommon");
  await rankText(page, "rank-promotion-status", "Promoted to Uncommon.");
  assert.equal(await motionCount(), 0);

  await page.getByRole("button", { name: "Edit starting point", exact: true }).tap();
  await page.getByLabel("Destination").selectOption({ label: "Frontend Developer" });
  await page.getByRole("button", { name: "Rebuild route", exact: true }).tap();
  await page.locator("#route-summary").filter({ hasText: "Frontend Developer" }).waitFor();
  assert.equal(await apiStation.count(), 0);
  await rankText(page, "rank-points", "6 rank points");
  assert.equal(await motionCount(), 0);
  assert.deepEqual(errors, []);
});

test("saving a higher skill level promotes a developer to the highest tier on a narrow screen", { timeout: 30_000 }, async (t) => {
  const { page, errors } = await startBrowserJourney(t);
  await page.setViewportSize({ width: 320, height: 800 });
  const response = await page.request.get(new URL("/api/catalog", page.url()).href);
  assert.ok(response.ok());
  const { skills } = await response.json();
  const known = skills.filter(skill => skill.id !== sql).slice(0, 24).map(({ id }) => ({ id, level: 3 }));
  await seedProfile(page, "Casey Brooks", [...known, { id: sql, level: 2 }]);
  await selectDeveloper(page, "Casey Brooks");
  await rankText(page, "rank-tier", "Legendary");
  await rankText(page, "rank-points", "74 rank points");
  await rankText(page, "rank-next", "1 point to Mythic");
  const widthFits = () => page.evaluate(() => document.documentElement.scrollWidth <= innerWidth);
  assert.equal(await widthFits(), true);

  await page.getByRole("button", { name: "Edit starting point", exact: true }).tap();
  await page.getByLabel("SQL level", { exact: true }).selectOption("3");
  await page.getByRole("button", { name: "Rebuild route", exact: true }).tap();
  await rankText(page, "rank-tier", "Mythic");
  await rankText(page, "rank-points", "75 rank points");
  await rankText(page, "rank-next", "Highest tier reached");
  await rankText(page, "rank-promotion-status", "Promoted to Mythic.");
  assert.equal(await widthFits(), true);

  await page.getByRole("button", { name: "Edit starting point", exact: true }).tap();
  await page.getByLabel("SQL level", { exact: true }).selectOption("2");
  await page.getByRole("button", { name: "Rebuild route", exact: true }).tap();
  await rankText(page, "rank-tier", "Legendary");
  await rankText(page, "rank-points", "74 rank points");
  await rankText(page, "rank-next", "1 point to Mythic");
  assert.equal(await widthFits(), true);
  assert.deepEqual(errors, []);
});
