"use strict";

const storageKey = "switchyard.profile";
const levels = ["Familiar", "Working", "Confident"];
const ui = Object.fromEntries(
  Array.from(document.querySelectorAll("[id]"), (element) => [element.id, element]),
);

let catalog;
let skillNames;
let profileId = readProfileID();
let snapshot;
let draft;
let editing = false;
let busy = false;
let conflict = false;
let recovery;
let coach;

function readProfileID() {
  try {
    return localStorage.getItem(storageKey);
  } catch {
    return null;
  }
}

function saveProfileID(id) {
  profileId = id;
  try {
    if (id) localStorage.setItem(storageKey, id);
    else localStorage.removeItem(storageKey);
  } catch {
    announce("Browser storage is unavailable. Keep this page open to continue using this profile.");
  }
}

function el(tag, attributes = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(attributes)) {
    if (value !== undefined) node.setAttribute(key, value);
  }
  node.append(...children);
  return node;
}

function action(label, fn, style = "quiet", attributes = {}) {
  const button = el("button", { type: "button", class: "button button-" + style, ...attributes }, label);
  button.addEventListener("click", fn);
  return button;
}

function announce(message) {
  ui.announcement.textContent = message;
}

function notice(message = "", label, callback) {
  ui.notice.hidden = !message;
  ui["notice-text"].textContent = message;
  ui.recover.hidden = !label;
  ui.recover.textContent = label || "";
  recovery = callback;
}

function setBusy(value) {
  busy = value;
  ui.workspace.setAttribute("aria-busy", String(value));
  ui.recover.disabled = value;
  ui["profile-fields"].disabled = value || conflict;
  ui["toggle-editor"].disabled = value || conflict;
  for (const button of ui.workspace.querySelectorAll("[data-request]")) {
    button.disabled = value || conflict;
  }
}

async function request(path, method = "GET", payload) {
  const options = { method, headers: { Accept: "application/json" } };
  if (payload !== undefined) {
    options.headers["Content-Type"] = "application/json";
    options.body = JSON.stringify(payload);
  }
  const response = await fetch("/api" + path, options);
  const data = await response.json().catch(() => null);
  if (!response.ok || !data) {
    const error = new Error(data?.error || "Switchyard returned an unexpected response.");
    error.status = response.status;
    throw error;
  }
  return data;
}

function profilePath() {
  return "/profiles/" + encodeURIComponent(profileId);
}

function freshProfile() {
  return {
    goal_id: catalog.goals[0].id,
    experience_years: 0,
    skills: [],
    added: [],
    excluded: [],
  };
}

async function boot() {
  notice();
  setBusy(true);
  try {
    catalog = await request("/catalog");
    skillNames = new Map(catalog.skills.map((skill) => [skill.id, skill.name]));
    ui.goal.replaceChildren(...catalog.goals.map((goal) => el("option", { value: goal.id }, goal.name)));
    if (profileId) snapshot = await request(profilePath());
    renderWorkspace();
    if (!snapshot) openEditor();
  } catch (error) {
    ui["route-content"].replaceChildren(el("p", { class: "empty" }, "Your route could not load."));
    if (error.status === 404 && profileId && catalog) {
      notice("This browser’s saved profile could not be found.", "Start a new profile", () => {
        saveProfileID(null);
        renderWorkspace();
        openEditor();
        notice();
        ui.goal.focus();
      });
    } else {
      notice("Could not reach the learning planner. " + error.message, "Try again", boot);
    }
  } finally {
    setBusy(false);
  }
}

function openEditor() {
  draft = snapshot ? structuredClone(snapshot.profile) : freshProfile();
  ui.goal.value = draft.goal_id;
  ui.years.value = draft.experience_years;
  ui["skill-search"].value = "";
  ui["build-route"].textContent = snapshot ? "Rebuild route" : "Build route";
  ui["try-example"].hidden = Boolean(snapshot);
  editing = true;
  renderSelections();
  renderSearch();
  renderEditorState();
}

function renderEditorState() {
  ui["profile-form"].hidden = !editing;
  ui["profile-summary"].hidden = editing || !snapshot;
  ui["toggle-editor"].hidden = !snapshot;
  ui["toggle-editor"].textContent = editing ? "Cancel edits" : "Edit starting point";
  ui["toggle-editor"].setAttribute("aria-expanded", String(editing));
}

function renderSelections() {
  const selected = ui["skill-selections"];
  selected.replaceChildren();
  const groups = [
    ["Known skills", "skills", draft.skills],
    ["Added to route", "added", draft.added],
    ["Excluded from route", "excluded", draft.excluded],
  ];
  for (const [title, field, items] of groups) {
    if (items.length === 0) continue;
    const list = el("ul", { class: "selected-list", "aria-label": title });
    for (const item of items) {
      const id = field === "skills" ? item.id : item;
      const name = skillNames.get(id) || String(id);
      const row = el("li", { class: "selected-row" }, el("span", {}, name));
      if (field === "skills") {
        const select = el("select", { "aria-label": name + " level" },
          ...levels.map((label, index) => el("option", { value: index + 1 }, label)),
        );
        select.value = item.level;
        select.addEventListener("change", () => {
          item.level = Number(select.value);
        });
        row.append(select);
      }
      row.append(action("Remove", () => {
        draft[field] = items.filter((entry) => entry !== item);
        renderSelections();
        renderSearch();
        announce(name + " removed from " + title.toLowerCase() + ".");
        ui["skill-search"].focus();
      }, "small", { "aria-label": "Remove " + name + " from " + title.toLowerCase() }));
      list.append(row);
    }
    selected.append(el("h3", { class: "field-label" }, title), list);
  }
}

function chooseSkill(field, skill) {
  const id = skill.id;
  if (field === "skills") draft.skills.push({ id, level: 2 });
  if (field === "added") {
    draft.excluded = draft.excluded.filter((value) => value !== id);
    draft.added.push(id);
  }
  if (field === "excluded") {
    draft.added = draft.added.filter((value) => value !== id);
    draft.excluded.push(id);
  }
  renderSelections();
  renderSearch();
  announce(skill.name + " " + { skills: "recorded as known.", added: "added to the route.", excluded: "excluded from the route." }[field]);
  ui["skill-search"].focus();
}

function renderSearch() {
  const container = ui["skill-results"];
  const query = ui["skill-search"].value.trim().toLowerCase();
  container.replaceChildren();
  if (!query) {
    container.append(el("p", { class: "field-hint" }, "Record a skill you know, add it to the route, or exclude it."));
    return;
  }
  const matches = catalog.skills.filter((skill) => skill.name.toLowerCase().includes(query));
  if (!matches.length) {
    container.append(el("p", { class: "field-hint", role: "status" }, "No matching skills."));
    return;
  }
  const list = el("ul", { class: "results-list", "aria-label": "Matching skills" });
  for (const skill of matches.slice(0, 8)) {
    const known = draft.skills.some((item) => item.id === skill.id);
    const added = draft.added.includes(skill.id);
    const excluded = draft.excluded.includes(skill.id);
    const options = [
      [known ? "Known" : "I know this", "skills", known, "Record " + skill.name + " as known"],
      [added ? "Added" : "Add to route", "added", added, "Add " + skill.name + " to route"],
      [excluded ? "Excluded" : "Exclude", "excluded", excluded, "Exclude " + skill.name],
    ];
    const buttons = el("div", { class: "result-actions" });
    for (const [label, field, selected, accessibleName] of options) {
      const button = action(label, () => chooseSkill(field, skill), "small", { "aria-label": accessibleName });
      button.disabled = selected;
      buttons.append(button);
    }
    list.append(el("li", {}, el("strong", {}, skill.name), buttons));
  }
  container.append(list);
  if (matches.length > 8) {
    container.append(el("p", { class: "field-hint", role: "status" }, "Showing the first 8 of " + matches.length + " matches. Narrow your search to find a specific skill."));
  }
}

function minutesLabel(minutes) {
  if (minutes < 60) return minutes + " min";
  const hours = Math.floor(minutes / 60);
  const remainder = minutes % 60;
  return hours + " hr" + (remainder ? " " + remainder + " min" : "");
}

function renderRoute() {
  ui["route-summary"].replaceChildren();
  ui["route-progress"].replaceChildren();
  ui["route-content"].replaceChildren();
  if (!snapshot) {
    const diagram = el("div", { class: "empty-track", "aria-hidden": "true" },
      el("span"), el("span"), el("span"), el("span"),
    );
    ui["route-content"].append(el("div", { class: "empty route-empty" },
      diagram,
      el("h3", {}, "No route yet"),
      el("p", {}, "Choose a destination in Starting point, or try an example to see a route."),
    ));
    return;
  }
  const destination = catalog.goals.find((goal) => goal.id === snapshot.profile.goal_id);
  ui["route-summary"].textContent = destination?.name || snapshot.profile.goal_id;
  const { steps, next_id: nextID } = snapshot;
  if (!steps.length) {
    ui["route-content"].append(el("div", { class: "empty route-empty" },
      el("h3", {}, "No practice steps on this route"),
      el("p", {}, "You can adjust your starting point, choose another destination, or add a skill."),
    ));
    return;
  }

  const completed = steps.filter((step) => step.done).length;
  const totalMinutes = steps.reduce((sum, step) => sum + step.minutes, 0);
  ui["route-progress"].append(
    el("div", { class: "progress-caption" },
      el("span", {}, completed + " of " + steps.length + " complete"),
      el("span", {}, minutesLabel(totalMinutes) + " total practice"),
    ),
    el("progress", { value: completed, max: steps.length, "aria-label": "Completed practice steps" }),
  );
  const list = el("ol", { class: "stop-list" });
  for (const [index, step] of steps.entries()) {
    const next = nextID === step.id;
    const status = step.done ? "Done" : next ? "Up next" : "";
    const stop = el("li", { class: "stop" + (step.done ? " is-done" : next ? " is-next" : "") },
      el("span", { class: "stop-dot", "aria-hidden": "true" }, step.done ? "✓" : String(index + 1)),
      el("article", { class: "stop-body", "aria-current": next ? "step" : undefined },
        el("div", { class: "stop-header" },
          el("h3", {}, step.name),
          el("span", { class: "duration" }, step.minutes + " min"),
        ),
        el("p", { class: "reason" }, step.reason),
        el("p", { class: "exercise" }, step.exercise),
        el("div", { class: "stop-actions" },
          status ? el("span", { class: "stop-status" }, status) : "",
          action(step.done ? "Undo completion" : "Mark done", () => updateProgress(step), "small", {
            "data-request": "",
            "aria-label": step.done ? "Undo completion for " + step.name : "Mark " + step.name + " done",
            id: "progress-" + step.id,
          }),
        ),
      ),
    );
    list.append(stop);
  }
  ui["route-content"].append(list);
}

function renderNext() {
  ui["next-panel"].hidden = !snapshot || !snapshot.steps.length;
  ui["next-content"].replaceChildren();
  if (ui["next-panel"].hidden) return;
  const step = snapshot.steps.find((item) => item.id === snapshot.next_id);
  if (!step) {
    ui["next-content"].append(el("h2", { id: "next-title" }, "Route complete"));
    return;
  }
  const button = action(
    coach ? "Ask coach again" : "Get coached exercise",
    () => askCoach(step),
    "coach",
    { id: "ask-coach", "data-request": "" },
  );
  ui["next-content"].append(
    el("h2", { id: "next-title" }, step.name),
    el("p", { class: "next-time" }, step.minutes + " min estimated"),
    el("p", { class: "next-exercise" }, step.exercise),
    button,
  );
  if (coach) {
    ui["next-content"].append(el("div", { class: "coach-answer", tabindex: "-1", id: "coach-answer" },
      el("h3", {}, coach.source === "model" ? "Local model exercise" : "Built-in exercise"),
      el("p", {}, coach.exercise),
      el("h4", {}, "Check your work"),
      el("p", {}, coach.check),
    ));
  }
}

function renderWorkspace() {
  ui.setup.hidden = false;
  ui["setup-link"].hidden = !snapshot;
  renderRoute();
  renderNext();
  renderEditorState();
  ui["profile-summary"].replaceChildren();
  if (snapshot) {
    const { experience_years: years, skills, added, excluded } = snapshot.profile;
    const list = el("dl", { class: "profile-facts" });
    list.append(el("dt", {}, "Experience"), el("dd", {}, years + (years === 1 ? " year" : " years")));
    list.append(el("dt", {}, "Known skills"), el("dd", {}, skills.length ?
      skills.map(({ id, level }) => skillNames.get(id) + " (" + levels[level - 1].toLowerCase() + ")").join(", ") : "None recorded"));
    for (const [label, values] of [["Added to route", added], ["Excluded from route", excluded]]) {
      if (values.length) list.append(el("dt", {}, label), el("dd", {}, values.map((id) => skillNames.get(id)).join(", ")));
    }
    ui["profile-summary"].append(list);
  }
}

function showChanges(previous, current) {
  const container = ui["route-changes"];
  container.replaceChildren();
  if (!previous) return;
  const before = new Map(previous.steps.map((step) => [step.id, step]));
  const after = new Map(current.steps.map((step) => [step.id, step]));
  const retainedBefore = [...before.keys()].filter((id) => after.has(id));
  const retainedAfter = [...after.keys()].filter((id) => before.has(id));
  const changes = [
    ["Added", current.steps.filter((step) => !before.has(step.id))],
    ["Removed", previous.steps.filter((step) => !after.has(step.id))],
    ["Reordered", retainedAfter.filter((id, index) => id !== retainedBefore[index]).map((id) => after.get(id))],
  ];
  const details = el("details", { class: "changes", open: "" }, el("summary", {}, "Route changes"));
  for (const [label, steps] of changes) {
    if (steps.length) details.append(el("p", {}, el("strong", {}, label + " "), steps.map((step) => step.name).join(", ")));
  }
  if (changes.every(([, steps]) => steps.length === 0)) details.append(el("p", {}, "The same practice steps are in the same order."));
  container.append(details);
  ui["route-progress"].before(container);
}

async function mutation(work, onSuccess, button) {
  if (busy || conflict) return;
  setBusy(true);
  notice();
  try {
    await onSuccess(await work());
  } catch (error) {
    if (error.status === 409 && snapshot) {
      conflict = true;
      const message = editing
        ? "The route changed in another session. Load the latest route to continue. Your unsaved edits will be cleared."
        : "The route changed in another session. Load the latest route to continue.";
      notice(message, "Load latest route", loadLatest);
    } else {
      notice("Could not save your changes. " + error.message);
    }
  } finally {
    setBusy(false);
    if (conflict) ui.recover.focus();
    else if (!ui.notice.hidden) button?.focus();
  }
}

async function loadLatest() {
  setBusy(true);
  try {
    snapshot = await request(profilePath());
    coach = null;
    editing = false;
    conflict = false;
    ui["route-changes"].replaceChildren();
    renderWorkspace();
    notice();
    announce("Latest route loaded.");
    ui["route-title"].focus();
  } catch (error) {
    notice("Could not load the latest route. " + error.message, "Try again", loadLatest);
  } finally {
    setBusy(false);
  }
}

function saveRoute(profile, button) {
  const previous = snapshot;
  const work = () => previous
    ? request(profilePath(), "PUT", { version: previous.version, profile })
    : request("/profiles", "POST", profile);
  return mutation(work, (updated) => {
    snapshot = updated;
    editing = false;
    coach = null;
    renderWorkspace();
    showChanges(previous, updated);
    announce(previous ? "Route rebuilt." : "Route built.");
    if (!previous) saveProfileID(updated.id);
    ui["route-title"].focus();
  }, button);
}

function updateProgress(step) {
  const button = document.getElementById("progress-" + step.id);
  return mutation(
    () => request(profilePath() + "/progress", "PUT", {
      version: snapshot.version,
      skill_id: step.id,
      done: !step.done,
    }),
    (updated) => {
      if (updated.next_id !== snapshot.next_id) coach = null;
      snapshot = updated;
      renderWorkspace();
      announce(step.done ? "Completion cleared for " + step.name + "." : step.name + " marked done.");
      document.getElementById("progress-" + step.id)?.focus();
    },
    button,
  );
}

async function askCoach(step) {
  if (busy || conflict) return;
  notice();
  const button = document.getElementById("ask-coach");
  setBusy(true);
  button.textContent = "Getting an exercise…";
  announce("Getting a coached exercise for " + step.name + ".");
  try {
    const advice = await request(profilePath() + "/coach", "POST");
    const latest = await request(profilePath());
    if (latest.version !== snapshot.version) {
      const error = new Error("The route changed while the coach was working.");
      error.status = 409;
      throw error;
    }
    coach = advice;
    renderNext();
    document.getElementById("coach-answer").focus();
  } catch (error) {
    if (error.status === 409) {
      conflict = true;
      const message = editing
        ? "The route changed. Load the latest route before asking the coach again. Your unsaved edits will be cleared."
        : "The route changed. Load the latest route before asking the coach again.";
      notice(message, "Load latest route", loadLatest);
    } else {
      notice("Could not get a coached exercise. " + error.message);
    }
    renderNext();
  } finally {
    setBusy(false);
    if (conflict) ui.recover.focus();
    else if (!coach || !ui.notice.hidden) document.getElementById("ask-coach")?.focus();
  }
}

ui.recover.addEventListener("click", () => recovery?.());
ui["toggle-editor"].addEventListener("click", () => {
  if (editing) {
    editing = false;
    renderEditorState();
  } else {
    openEditor();
    ui.goal.focus();
  }
});
ui["skill-search"].addEventListener("input", renderSearch);
ui["skill-search"].addEventListener("keydown", (event) => {
  if (event.key === "Enter") event.preventDefault();
});
ui["profile-form"].addEventListener("submit", (event) => {
  event.preventDefault();
  draft.goal_id = ui.goal.value;
  draft.experience_years = ui.years.valueAsNumber;
  saveRoute(draft, ui["build-route"]);
});
ui["try-example"].addEventListener("click", () => {
  const example = freshProfile();
  const destination = catalog.goals.find((goal) => goal.id === "inventory-api");
  const known = catalog.skills.find((skill) => skill.name === "SQL");
  if (destination) example.goal_id = destination.id;
  if (known) example.skills.push({ id: known.id, level: 2 });
  example.experience_years = 2;
  saveRoute(example, ui["try-example"]);
});

boot();
