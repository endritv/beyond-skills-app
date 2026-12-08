"use strict";

const storageKey = "switchyard.profile";
const accountChangeKey = "switchyard.account-change";
const characterChangeKey = "switchyard.character-change";
const onboardingGoalKey = "switchyard.character-pending-map";
let pendingPasswordReset;
const resetPrefix = "#reset-password=";
function readPasswordResetFragment() {
  if (!location.hash.startsWith(resetPrefix) && location.hash !== "#reset-password") return;
  const token = location.hash.slice(resetPrefix.length);
  history.replaceState(history.state, "", location.pathname + location.search);
  return /^[0-9a-f]{64}$/.test(token) ? token : "";
}
pendingPasswordReset = readPasswordResetFragment();
const levels = ["Familiar", "Working", "Confident"];
const ui = Object.fromEntries(
  Array.from(document.querySelectorAll("[id]"), (element) => [element.id, element]),
);

let catalog;
let skillNames;
let skillsById;
let hosted = false;
let user;
let accountUI;
window.addEventListener("hashchange", () => {
  const token = readPasswordResetFragment();
  if (token === undefined) return;
  if (accountUI) openPasswordReset(token);
  else if (!offline) pendingPasswordReset = token;
});
let offline = false;
let startingSkills;
let characterUI;
let accountGeneration = 0;
let learning;
let credentialContext;
let profileId = readProfileID();
let routeIntent = 0;
let previewRevision = 0;
let snapshot;
let selectedId;
let draft;
let roster = [];
let rosterRequest = 0;
let rosterLoad = "idle";
let journal;
let journalRequest = 0;
let journalLoad = "idle";
let rankHistory;
let mapStanding;
let promotionRevision;
let promotionToast;
let nameTouched = false;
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

function notifyBrowserChange(key) {
  try {
    localStorage.setItem(key, Date.now() + ":" + Math.random());
  } catch {
    // A blocked storage API does not change the signed-in session.
  }
}

window.addEventListener("storage", (event) => {
  if (event.key === accountChangeKey) {
    window.location.reload();
  } else if (event.key === characterChangeKey && event.newValue && hosted && user) {
    characterUI?.refresh();
  }
});
window.addEventListener("pageshow", (event) => {
  if (event.persisted && hosted) window.location.reload();
});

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
  ui["open-developer-picker"].disabled = value;
  ui["new-developer"].disabled = value;
  ui["open-map-directory"].disabled = value;
  ui["switch-developer-account"].disabled = value;
  ui["open-character-picker"].disabled = value;
  ui["view-account"].disabled = value;
  ui["sign-out"].disabled = value;
  characterUI?.setAccountBusy(value);
  renderRoster();
  for (const button of ui.workspace.querySelectorAll("[data-request]")) {
    button.disabled = value || conflict;
  }
}

async function request(path, method = "GET", payload) {
  const options = { method, cache: "no-store", headers: { Accept: "application/json" } };
  const generation = accountGeneration;
  const accountEdit = path === "/auth/me" && method === "PATCH";
  if (method !== "GET") {
    options.headers["X-Switchyard-Request"] = "1";
  }
  if (hosted && user && (accountEdit || path === "/auth/logout" || path.startsWith("/profiles") ||
      path.startsWith("/learning/") || path.startsWith("/maps/") || path === "/character")) {
    options.headers["X-Switchyard-Account"] = user.id;
  }
  if (payload !== undefined) {
    options.headers["Content-Type"] = "application/json";
    options.body = JSON.stringify(payload);
  }
  const response = await fetch("/api" + path, options);
  const data = await response.json().catch(() => null);
  if (hosted && generation !== accountGeneration && (accountEdit || !path.startsWith("/auth/")) && path !== "/maps") {
    const error = new Error("The active account changed.");
    error.sessionExpired = true;
    throw error;
  }
  if (!response.ok || !data) {
    const error = new Error(data?.error || "Switchyard returned an unexpected response.");
    error.status = response.status;
    const authRoute = path.startsWith("/auth/");
    if (authRoute && response.status === 422 && data?.errors && typeof data.errors === "object") {
      error.fields = Object.fromEntries(Object.entries(data.errors).filter(([, messages]) =>
        Array.isArray(messages) && messages.every(message => typeof message === "string")));
    }
    if (hosted && generation === accountGeneration &&
        (data?.code === "account_changed" && (!authRoute || accountEdit || path === "/auth/logout") ||
          response.status === 401 && user && (!authRoute || accountEdit))) {
      await recoverAccountSession();
      error.sessionExpired = true;
    }
    throw error;
  }
  return data;
}

function profilePath(id = profileId) {
  return "/profiles/" + encodeURIComponent(id);
}

function freshProfile() {
  return {
    name: "",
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
    skillsById = new Map(catalog.skills.map((skill) => [skill.id, skill]));
    renderGoalOptions();
    try {
      const session = await request("/auth/me");
      await setupHosted(session.user);
      return;
    } catch (error) {
      if (error.status !== 404) throw error;
    }
    offline = true;
    pendingPasswordReset = undefined;
    for (const link of document.querySelectorAll("[data-offline-label]")) {
      link.textContent = link.dataset.offlineLabel;
      link.href = "#setup-title";
    }
    offerAccountSite();
    ui["open-developer-picker"].hidden = false;
    refreshRoster();
    if (profileId) {
      snapshot = await request(profilePath());
      refreshJournal();
    }
    renderWorkspace();
    if (!snapshot) openEditor();
  } catch (error) {
    pendingPasswordReset = undefined;
    ui["route-content"].replaceChildren(el("p", { class: "empty" }, "Your route could not load."));
    if (error.status === 404 && profileId && catalog) {
      saveProfileID(null);
      notice("This browser’s saved profile could not be found.", "Start a new profile", () => {
        renderWorkspace();
        openEditor();
        notice();
        ui["developer-name"].focus();
      });
    } else {
      notice("Could not reach the learning planner. " + error.message, "Try again", boot);
    }
  } finally {
    setBusy(false);
  }
}

async function offerAccountSite() {
  try {
    const { url } = await request("/account-site");
    if (!url) return;
    const target = new URL(url);
    if (!["http:", "https:"].includes(target.protocol) || target.username || target.password) return;
    ui["account-site"].href = target.href;
    ui["account-site"].hidden = false;
  } catch {
    // The offline planner can run without a hosted account site.
  }
}

async function setupHosted(currentUser) {
  hosted = true;
  user = currentUser;
  document.body.classList.add("hosted");
  const [{ createAccountUI }, { createCharacterUI }, { createStartingSkills }] = await Promise.all([
    import("/account.js"),
    import("/character.js"),
    import("/starting-skills.js"),
  ]);
  startingSkills = createStartingSkills({
    ui, el, levels, skillNames, request, announce,
    currentDraft: () => user && editing && !snapshot && !ui.workspace.hidden ? draft : null,
    savedRoutes: () => rosterEntries().map((route) => ({
      id: route.id, title: route.label + " · " + accountUI.goal(route.goal_id).name,
    })),
    apply: (skills) => {
      const existing = new Set(draft.skills.map((skill) => skill.id));
      draft.skills.push(...skills.filter((skill) => !existing.has(skill.id)));
      renderSelections();
      renderSearch();
    },
  });
  accountUI = createAccountUI({
    ui, catalog, skillNames, request, saveMap: chooseHostedMap,
    passwordReset: () => {
      clearHostedAccount();
      notifyBrowserChange(accountChangeKey);
    },
    signedIn: acceptAccount, openRoute: switchDeveloper, openDirectory: () => {
      savePendingOnboardingGoal(null);
      showDirectory(false);
    }, renderCredentials: paintCredentials,
    abandonPreviewDraft: () => savePendingOnboardingGoal(null),
    currentUser: () => user,
    currentCharacter: () => characterUI?.identity(),
    characterStatus: () => characterUI?.loadStatus(),
    openCharacter: () => characterUI?.openPicker(),
    refreshCharacter: () => characterUI?.refresh(),
    accountUpdated: (updated) => {
      user = updated;
      renderDeveloperState();
      refreshRoster();
    },
  });
  characterUI = createCharacterUI({
    ui, request, signOut, announce,
    onSaved: () => notifyBrowserChange(characterChangeKey),
    onIdentity: () => {
      renderRouteCharacter();
      accountUI.renderAccountProfile();
    },
    switchDeveloper: () => accountUI.showAccount(undefined, false, true),
  });
  characterUI.setAccountBusy(busy);
  ui["open-map-directory"].hidden = false;
  ui["developer-picker-title"].textContent = "Saved routes";
  ui["picker-scope"].textContent = "Routes saved to this account.";
  ui["open-developer-picker"].textContent = "Saved routes";
  ui["developer-name-label"].textContent = "Route name";
  ui["developer-rank"].setAttribute("aria-label", "Route rank");
  ui["new-developer"].textContent = "Browse maps";
  learning = import("/learning.js").catch(() => null);
  showDirectory(false);
  if (pendingPasswordReset !== undefined) {
    const token = pendingPasswordReset;
    pendingPasswordReset = undefined;
    if (!user && profileId) saveProfileID(null);
    accountUI.refreshCounts();
    if (user) refreshRoster();
    openPasswordReset(token);
    return;
  }
  const publicDirectory = accountUI.restoreDirectory();
  accountUI.refreshCounts();
  if (!user) {
    if (profileId) saveProfileID(null);
    const pending = !publicDirectory && readPendingOnboardingGoal();
    if (pending) accountUI.showAccount(accountUI.goal(pending.goalId), true);
    return;
  }
  refreshRoster();
  const pending = !publicDirectory && readPendingOnboardingGoal();
  if (!publicDirectory) requireCharacterContinuation(pending?.goalId, pending?.skills);
}

function openPasswordReset(token) {
  savePendingOnboardingGoal(null);
  accountUI.showReset(token);
}

function requireCharacterContinuation(goalId, skills = []) {
  const intent = ++routeIntent;
  if (goalId) savePendingOnboardingGoal(goalId, skills);
  characterUI.requireCharacter(() => {
    if (intent !== routeIntent) return;
    if (goalId) chooseHostedMap(goalId, skills);
    else restoreHostedRoute(intent);
  }, accountUI.goal(goalId)?.name);
}

async function restoreHostedRoute(intent, id = profileId, focus = false) {
  if (id) {
    try {
      const loaded = await request(profilePath(id));
      if (intent !== routeIntent) return;
      snapshot = loaded;
      showRoute();
      renderWorkspace();
      refreshJournal();
      if (focus) ui["route-title"].focus();
    } catch (error) {
      if (intent === routeIntent && !error.sessionExpired) {
        if (error.status === 404) {
          if (readProfileID() === id) saveProfileID(null);
          else profileId = null;
        } else {
          notice("Could not reopen your last saved route.", "Try again", () => {
            notice();
            restoreHostedRoute(++routeIntent, id, true);
          });
        }
      }
    }
  }
}

let pendingPreview;

function readPendingOnboardingGoal() {
  try {
    const pending = pendingPreview || JSON.parse(sessionStorage.getItem(onboardingGoalKey));
    if (pending?.accountChange === localStorage.getItem(accountChangeKey) &&
        (pending.ownerId ?? null) === (user?.id ?? null) &&
        accountUI.goal(pending.goalId)) {
      const seen = new Set();
      const skills = (Array.isArray(pending.skills) ? pending.skills : []).filter((item) => {
        const { id, level } = item || {};
        if (!skillNames.has(id) || ![1, 2, 3].includes(level) || seen.has(id)) return false;
        seen.add(id);
        return true;
      });
      return { goalId: pending.goalId, skills };
    }
    pendingPreview = undefined;
    sessionStorage.removeItem(onboardingGoalKey);
  } catch {
    return pendingPreview;
  }
}

function savePendingOnboardingGoal(goalId, skills = []) {
  pendingPreview = goalId ? { goalId, skills, ownerId: user?.id ?? null } : undefined;
  try {
    if (!pendingPreview) sessionStorage.removeItem(onboardingGoalKey);
    else {
      pendingPreview.accountChange = localStorage.getItem(accountChangeKey);
      sessionStorage.setItem(onboardingGoalKey, JSON.stringify(pendingPreview));
    }
  } catch {
    // The current tab can still continue to its map.
  }
}

function showDirectory(focus = true) {
  clearRoutePreview();
  routeIntent++;
  if (focus) savePendingOnboardingGoal(null);
  ui["map-directory"].hidden = false;
  ui.workspace.hidden = true;
  ui["developer-rank"].hidden = true;
  ui["route-credentials"].hidden = true;
  renderDeveloperState();
  renderOwnedMaps();
  renderMobilePractice();
  notice();
  if (focus) {
    const title = ui["map-directory-title"];
    title.focus({ preventScroll: true });
    title.scrollIntoView({ block: "start" });
  }
}

function showRoute() {
  if (!hosted) return;
  accountUI.leaveDirectory();
  ui["map-directory"].hidden = true;
  ui.workspace.hidden = false;
}

function chooseHostedMap(goalId, skills = []) {
  savePendingOnboardingGoal(goalId, skills);
  if (!user) {
    accountUI.showAccount(accountUI.goal(goalId), true);
    return;
  }
  if (!characterUI.available()) {
    requireCharacterContinuation(goalId, skills);
    return;
  }
  resetDeveloperView();
  snapshot = undefined;
  showRoute();
  renderWorkspace();
  openEditor();
  draft.goal_id = goalId;
  draft.skills = skills.map((skill) => ({ ...skill }));
  ui.goal.value = goalId;
  renderGoalPreview();
  renderSelections();
  renderSearch();
  notice();
  ui["setup-title"].focus();
}

function clearHostedAccount(account = null, keepStoredProfile = false) {
  routeIntent++;
  accountGeneration++;
  user = account;
  snapshot = undefined;
  draft = undefined;
  roster = [];
  rosterRequest++;
  rosterLoad = "idle";
  resetDeveloperView();
  if (keepStoredProfile) profileId = null;
  else saveProfileID(null);
  accountUI.resetSession();
  characterUI.reset();
  savePendingOnboardingGoal(null);
  ui["developer-picker"].close();
  ui["developer-roster"].replaceChildren();
  ui["profile-form"].reset();
  ui["skill-search"].value = "";
  ui["skill-selections"].replaceChildren();
  ui["skill-results"].replaceChildren();
  ui["quest-detail"].replaceChildren();
  ui["goal-preview"].replaceChildren();
  ui["route-credentials"].replaceChildren();
  credentialContext = undefined;
  announce("");
  renderWorkspace();
  showDirectory();
}

async function recoverAccountSession() {
  const pendingGoal = !snapshot && editing && !ui.workspace.hidden ? ui.goal.value : undefined;
  const previousProfile = profileId;
  clearHostedAccount(null, true);
  const generation = accountGeneration;
  try {
    const session = await request("/auth/me");
    if (generation !== accountGeneration) return;
    if (session.user) {
      user = session.user;
      notice();
      showDirectory();
      refreshRoster();
      requireCharacterContinuation();
    } else {
      if (previousProfile && readProfileID() === previousProfile) saveProfileID(null);
      notice("Your session expired. Sign in to continue.", "Sign in again",
        () => accountUI.showAccount(accountUI.goal(pendingGoal), false));
    }
  } catch {
    if (generation === accountGeneration) {
      notice("Could not check your session.", "Check session again", recoverAccountSession);
    }
  }
}

function acceptAccount(account, goalId) {
  const pending = goalId && readPendingOnboardingGoal();
  const skills = pending && pending.goalId === goalId ? pending.skills : [];
  clearHostedAccount(account);
  notifyBrowserChange(accountChangeKey);
  notice();
  refreshRoster();
  requireCharacterContinuation(goalId, skills);
}

async function signOut() {
  if (busy) return;
  clearRoutePreview();
  routeIntent++;
  setBusy(true);
  notice();
  try {
    await request("/auth/logout", "POST");
    clearHostedAccount();
    notifyBrowserChange(accountChangeKey);
    announce("Signed out.");
  } catch (error) {
    if (error.sessionExpired) return;
    if (error.status === 401) {
      clearHostedAccount();
      notifyBrowserChange(accountChangeKey);
    }
    else notice("Could not sign out. " + error.message, "Try again", signOut);
  } finally {
    setBusy(false);
  }
}

function learningRequest(path, options = {}) {
  return request(path.replace(/^\/api/, ""), options.method || "GET",
    typeof options.body === "string" ? JSON.parse(options.body) : options.body);
}

async function paintCredentials(container, steps, options) {
  const module = await learning;
  if (module && container.isConnected) {
    module.renderCredentials(container, steps, { fetchJson: learningRequest, ...options });
  }
}

async function paintStation(container, step) {
  const generation = accountGeneration;
  const id = snapshot?.id;
  const isCurrent = () => generation === accountGeneration && snapshot?.id === id &&
    selectedId === step.id && !ui.workspace.hidden && container.isConnected;
  const module = await learning;
  if (!module || !snapshot || !isCurrent()) return;
  const selfRatedLevel = snapshot.profile.skills.find(({ id }) => id === step.id)?.level ?? null;
  module.renderSkillLearning(container, step.id, {
    authenticated: Boolean(user), fetchJson: learningRequest, selfRatedLevel, practiceDone: step.done,
    isCurrent,
    requestPractice: () => request(profilePath(id) + "/coach?skill_id=" + encodeURIComponent(step.id), "POST"),
    onPassed: () => {
      if (generation === accountGeneration && snapshot && !ui.workspace.hidden) refreshJournal();
    },
    completePractice: step.done ? undefined : () => action(
      "Record practice completion",
      (event) => {
        if (isCurrent()) updateProgress(step, event.currentTarget);
      },
      "main",
      { id: "complete-checked-practice", "data-request": "", disabled: busy || conflict ? "" : undefined },
    ),
  });
}

function openEditor() {
  routeIntent++;
  draft = snapshot ? structuredClone(snapshot.profile) : freshProfile();
  ui["developer-name"].value = snapshot ? developerName(snapshot) : user?.name || "";
  ui["developer-name"].setCustomValidity("");
  nameTouched = false;
  ui.goal.value = draft.goal_id;
  ui.years.value = draft.experience_years;
  ui["skill-search"].value = "";
  ui["build-route"].textContent = snapshot ? "Rebuild route" : "Build route";
  ui["try-example"].hidden = hosted || Boolean(snapshot);
  ui["cancel-new-developer"].hidden = Boolean(snapshot) || (!hosted && !profileId);
  ui["cancel-new-developer"].textContent = hosted ? "Back to maps" : "Cancel new developer";
  editing = true;
  renderGoalPreview();
  renderSelections();
  renderSearch();
  renderEditorState();
}

function developerName(developer) {
  return developer.profile.name || roster.find(({ id }) => id === developer.id)?.name ||
    (hosted ? user?.name || "Unnamed route" : "Unnamed profile");
}

function renderDeveloperState() {
  ui["active-developer"].textContent = hosted ? user?.name || "Developer skill quests" : snapshot
    ? developerName(snapshot)
    : "New developer";
  if (hosted) {
    document.body.classList.toggle("signed-in", Boolean(user));
    ui["open-map-directory"].hidden = !user || !ui["map-directory"].hidden;
    ui["open-developer-picker"].hidden = !user;
    ui["open-account"].hidden = Boolean(user);
    ui["switch-developer-account"].hidden = !user;
    ui["view-account"].hidden = !user;
    ui["sign-out"].hidden = !user;
  }
}

function renderGoalOptions() {
  const groups = new Map();
  for (const goal of catalog.goals) {
    if (!groups.has(goal.category)) groups.set(goal.category, []);
    groups.get(goal.category).push(el("option", { value: goal.id }, goal.name));
  }
  ui.goal.replaceChildren(...[...groups].map(([category, options]) =>
    el("optgroup", { label: category }, ...options),
  ));
}

function renderGoalPreview(animate = false) {
  startingSkills?.refresh();
  const preview = ui["goal-preview"];
  const goal = catalog.goals.find(({ id }) => id === ui.goal.value);
  preview.replaceChildren();
  if (!goal) return;
  preview.append(
    el("p", { class: "preview-description" }, goal.description),
    el("p", { class: "preview-label" }, "Target skills at working level"),
    el("ul", { class: "preview-skills" }, ...goal.targets.map((id) => el("li", {}, skillNames.get(id) || String(id)))),
  );
  if (animate && !prefersReducedMotion()) {
    preview.getAnimations().forEach((animation) => animation.cancel());
    preview.animate(
      [{ opacity: .55, transform: "translateY(4px)" }, { opacity: 1, transform: "translateY(0)" }],
      { duration: 185, easing: "ease-out" },
    );
  }
}

function renderRoster() {
  const container = ui["developer-roster"];
  if (!ui["developer-picker"].open) return;
  ui["picker-draft-note"].hidden = !editing || !snapshot;
  ui["picker-draft-note"].textContent = hosted
    ? "Opening another route clears unsaved edits."
    : "Opening another profile clears unsaved edits.";
  const items = hosted ? "routes" : "profiles";
  if (rosterLoad === "loading") {
    container.replaceChildren(el("p", { class: "picker-note", role: "status" }, "Loading saved " + items + "…"));
    return;
  }
  if (rosterLoad === "error") {
    container.replaceChildren(el("p", { class: "picker-note", role: "status" }, "Could not load saved " + items + "."),
      action("Retry saved " + items, refreshRoster, "quiet"));
    return;
  }
  if (!roster.length) {
    container.replaceChildren(el("p", { class: "picker-note" }, "No saved " + items + " yet."));
    return;
  }
  const list = el("ul", { class: "developer-list" });
  for (const [index, developer] of rosterEntries().entries()) {
    const current = snapshot?.id === developer.id;
    const destination = catalog.goals.find(({ id }) => id === developer.goal_id);
    const label = developer.label;
    const descriptionID = "developer-goal-" + index;
    const button = action(label, () => {
      if (current && !ui.workspace.hidden) {
        routeIntent++;
        notice();
        ui["developer-picker"].close();
        ui["route-title"].focus();
      } else {
        switchDeveloper(developer.id);
      }
    }, "roster", {
      "aria-label": "Switch to " + label,
      "aria-current": current ? "true" : undefined,
      "aria-describedby": descriptionID,
    });
    const description = destination?.name || developer.goal_id;
    button.disabled = busy;
    list.append(el("li", { class: "developer-entry" }, button,
      el("span", { id: descriptionID, class: "developer-goal" }, current ? description + " (current)" : description)));
  }
  container.replaceChildren(list);
}

function rosterEntries() {
  const fallback = hosted ? user?.name || "Unnamed route" : "Unnamed profile";
  const entries = roster.map((profile) => ({ ...profile, name: profile.name || fallback }));
  const counts = new Map();
  for (const { name } of entries) {
    const key = name.toLocaleLowerCase();
    counts.set(key, (counts.get(key) || 0) + 1);
  }
  const reserved = new Set(counts.keys());
  const ordinals = new Map();
  return entries.map((profile) => {
    const key = profile.name.toLocaleLowerCase();
    if (counts.get(key) === 1) return { ...profile, label: profile.name };
    let suffix = ordinals.get(key) || 1;
    let label = profile.name + " (" + suffix + ")";
    while (reserved.has(label.toLocaleLowerCase())) {
      suffix++;
      label = profile.name + " (" + suffix + ")";
    }
    ordinals.set(key, suffix + 1);
    reserved.add(label.toLocaleLowerCase());
    return { ...profile, label };
  });
}

function renderOwnedMaps() {
  startingSkills?.refresh();
  accountUI?.renderOwned(user, rosterEntries(), rosterLoad);
}

async function refreshRoster() {
  const requestID = ++rosterRequest;
  rosterLoad = "loading";
  renderRoster();
  renderOwnedMaps();
  try {
    const result = await request("/profiles");
    if (rosterRequest !== requestID) return;
    roster = result.profiles;
    rosterLoad = "ready";
    renderDeveloperState();
    if (editing && snapshot && !nameTouched && !ui["developer-name"].value) {
      ui["developer-name"].value = developerName(snapshot);
    }
  } catch {
    if (rosterRequest !== requestID) return;
    rosterLoad = "error";
  }
  renderRoster();
  renderOwnedMaps();
}

function resetDeveloperView() {
  clearRoutePreview();
  selectedId = undefined;
  coach = null;
  conflict = false;
  editing = false;
  journalRequest++;
  journal = undefined;
  journalLoad = "idle";
  mapStanding = undefined;
  resetRank();
  ui.journal.open = false;
  ui["route-changes"].replaceChildren();
}

async function switchDeveloper(id) {
  if (busy) return;
  clearRoutePreview();
  const intent = ++routeIntent;
  if (hosted && !characterUI.available()) {
    ui["developer-picker"].close();
    characterUI.requireCharacter(() => {
      if (intent === routeIntent) switchDeveloper(id);
    });
    return;
  }
  if (!hosted) setBusy(true);
  ui["developer-picker"].close();
  notice();
  announce("Loading route.");
  try {
    const loaded = await request(profilePath(id));
    if (intent !== routeIntent) return;
    resetDeveloperView();
    snapshot = loaded;
    saveProfileID(loaded.id);
    if (hosted) savePendingOnboardingGoal(null);
    showRoute();
    renderWorkspace();
    refreshJournal();
    announce("Loaded " + (developerName(loaded) || "saved developer") + ".");
    ui["route-title"].focus();
  } catch (error) {
    if (intent === routeIntent && !error.sessionExpired) {
      notice("Could not load the selected route. " + error.message, "Try again", () => switchDeveloper(id));
      if (hosted) ui.recover.focus();
    }
  } finally {
    if (!hosted) {
      setBusy(false);
      if (intent === routeIntent && !ui.notice.hidden) ui.recover.focus();
    }
  }
}

function startDeveloper() {
  ui["developer-picker"].close();
  if (hosted) {
    showDirectory();
    return;
  }
  resetDeveloperView();
  snapshot = undefined;
  renderWorkspace();
  openEditor();
  notice();
  ui["developer-name"].focus();
}

function renderEditorState() {
  startingSkills?.refresh();
  ui["profile-form"].hidden = !editing;
  ui["profile-summary"].hidden = editing || !snapshot;
  ui["toggle-editor"].hidden = !snapshot;
  ui["toggle-editor"].textContent = editing ? "Cancel edits" : "Edit starting point";
  ui["toggle-editor"].setAttribute("aria-expanded", String(editing));
  ui["preview-route-actions"].hidden = !editing || !snapshot;
  if (!editing) clearRoutePreview();
  document.getElementById("starting-point-guide").textContent = snapshot
    ? "Preview changes before using Rebuild route to save them."
    : "Build route saves your starting point. You can begin with no rated skills.";
  renderMobilePractice();
}

function practiceEntryStep() {
  if (!snapshot || editing || ui.workspace.hidden) return;
  const id = snapshot.next_id ?? selectedId;
  return snapshot.steps.find((step) => step.id === id) || snapshot.steps[0];
}

function renderMobilePractice() {
  const step = practiceEntryStep();
  const destination = step ? ui["route-summary"].textContent : "";
  const title = step ? snapshot.profile.name || destination : "";
  ui["mobile-practice"].hidden = !step;
  ui["continue-practice"].hidden = !step;
  ui["mobile-practice-title"].textContent = title;
  ui["mobile-practice-destination"].hidden = destination === title;
  ui["mobile-practice-destination"].textContent = destination === title ? "" : destination;
  ui["mobile-practice-station"].textContent = step?.name || "";
  ui["mobile-practice-minutes"].textContent = step ? minutesLabel(step.minutes) : "";
  ui["continue-practice"].textContent = snapshot?.next_id == null ? "Review practice" : "Continue practice";
}

function renderSelections() {
  clearRoutePreview();
  startingSkills?.refresh();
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
          clearRoutePreview();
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
    if (field === "skills") {
      selected.append(el("p", { class: "field-hint" }, "Your route skips skills whose ratings meet its requirements."));
      if (hosted && !snapshot) {
        selected.append(action("Start with no rated skills", () => {
          draft.skills = [];
          const pending = readPendingOnboardingGoal();
          if (pending) savePendingOnboardingGoal(pending.goalId);
          renderSelections();
          renderSearch();
          ui["skill-search"].focus();
          announce("Starting skill ratings cleared.");
        }, "quiet"));
      }
    }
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
    container.append(el("p", { class: "field-hint" }, "Search to rate a skill or change which skills you’ll practice."));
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
      [known ? "Known" : "I know this", "skills", known],
      [added ? "Added" : "Add to route", "added", added],
      [excluded ? "Excluded" : "Exclude", "excluded", excluded],
    ];
    const buttons = el("div", { class: "result-actions" });
    for (const [label, field, selected] of options) {
      const button = action(label, () => chooseSkill(field, skill), "small", { "aria-label": label + " · " + skill.name });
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

function routeXP(steps) {
  return steps.reduce((sum, step) => sum + (step.done ? step.minutes : 0), 0);
}

function renderRoute() {
  ui["route-summary"].replaceChildren();
  ui["route-progress"].replaceChildren();
  ui["route-content"].replaceChildren();
  ui["quest-detail"].hidden = true;
  if (!snapshot) {
    const diagram = el("div", { class: "empty-track", "aria-hidden": "true" },
      el("span"), el("span"), el("span"), el("span"),
    );
    ui["route-content"].append(el("div", { class: "empty route-empty" },
      diagram,
      el("h3", {}, "No route yet"),
      el("p", {}, hosted ? "Review your starting point, then choose Build route." : "Choose a destination and build your route, or try the example."),
    ));
    return;
  }
  const destination = catalog.goals.find((goal) => goal.id === snapshot.profile.goal_id);
  ui["route-summary"].textContent = destination?.name || snapshot.profile.goal_id;
  const { steps, next_id: nextID } = snapshot;
  if (!steps.length) {
    ui["route-progress"].append(el("div", { class: "progress-caption" },
      el("span", {}, "Current route XP ", el("strong", { id: "quest-xp" }, "0 XP")),
    ));
    ui["route-content"].append(el("div", { class: "empty route-empty" },
      el("h3", {}, "No practice steps on this route"),
      el("p", {}, "You can adjust your starting point, choose another destination, or add a skill."),
    ));
    return;
  }
  const targets = new Set([...(destination?.targets ?? []), ...snapshot.profile.added]);

  const completed = steps.filter((step) => step.done);
  const xp = routeXP(steps);
  const totalMinutes = steps.reduce((sum, step) => sum + step.minutes, 0);
  ui["route-progress"].append(
    el("div", { class: "progress-caption" },
      el("span", {}, completed.length + " of " + steps.length + " complete"),
      el("span", {}, minutesLabel(totalMinutes) + " total practice"),
      el("span", {}, "Current route XP ", el("strong", { id: "quest-xp" }, xp + " XP")),
    ),
    el("progress", { class: "sr-only", value: completed.length, max: steps.length, "aria-label": "Completed practice steps" }),
    el("div", { class: "progress-meter", "aria-hidden": "true" },
      el("span", { id: "progress-fill", style: "transform:scaleX(" + (completed.length / steps.length) + ")" })),
  );
  const stepIds = new Set(steps.map(({ id }) => id));
  if (!stepIds.has(selectedId)) selectedId = nextID ?? steps[0].id;
  const list = el("ol", { class: "quest-map", role: "list", "aria-label": "Practice skills in route order" });
  for (const [index, step] of steps.entries()) {
    const next = nextID === step.id;
    const role = targets.has(step.id) ? "Target" : "Prerequisite";
    const selected = selectedId === step.id;
    const position = mapPosition(index);
    const outgoing = index + 1 === steps.length ? "" :
      index % 3 === 2 ? " track-down" : position.row % 2 === 0 ? " track-right" : " track-left";
    const state = step.done ? "Done" : next ? "Current stop" : "";
    const button = el("button", {
      type: "button",
      class: "quest-node" + (targets.has(step.id) ? " is-target" : "") + (step.done ? " is-done" : next ? " is-next" : ""),
      id: "quest-" + step.id,
      tabindex: selected ? 0 : -1,
      "aria-pressed": String(selected),
      "aria-current": next ? "step" : undefined,
      "aria-controls": "quest-detail",
    },
    el("span", { class: "node-number", "aria-hidden": "true" }, step.done ? "✓" : String(index + 1).padStart(2, "0")),
    el("span", { class: "node-name" }, step.name),
    el("span", { class: "node-role" }, role),
    state ? el("span", { class: "node-status" }, state) : "");
    button.addEventListener("click", () => selectQuest(step.id, "detail"));
    button.addEventListener("keydown", (event) => navigateMap(event, index, position));
    const stop = el("li", { class: "quest-tile" + outgoing,
      style: "--column:" + (position.column + 1) + ";--row:" + (position.row + 1) }, button,
    );
    list.append(stop);
  }
  const frame = el("div", { class: "map-frame" }, list);
  if (nextID === null) {
    frame.append(el("div", { class: "route-arrival" },
      el("strong", {}, "Arrived"),
      el("span", {}, "All practice on this route is complete."),
    ));
  }
  const known = new Map(snapshot.profile.skills.map(({ id, level }) => [id, level]));
  const bypassed = new Map();
  for (const step of steps) {
    const parent = skillsById.get(step.id).parent_id;
    if (known.has(parent) && !stepIds.has(parent) && !snapshot.profile.excluded.includes(parent)) {
      if (!bypassed.has(parent)) bypassed.set(parent, []);
      bypassed.get(parent).push(step.name);
    }
  }
  if (bypassed.size) {
    const skills = [];
    for (const [id, children] of bypassed) {
      skills.push(el("li", {}, el("strong", {}, skillNames.get(id)),
        " (" + levels[known.get(id) - 1].toLowerCase() + ") meets the prerequisite for " + children.join(", ") + "."));
    }
    frame.append(el("details", { class: "route-brief" }, el("summary", {}, "Prerequisites you already meet"),
      el("ul", {}, ...skills)));
  }
  ui["route-content"].append(frame,
    el("p", { class: "map-help" }, "Choose a station to see its exercise. Use the arrow keys to move between stations."),
  );
  renderRouteCharacter();
  renderQuest();
}

function renderRouteCharacter() {
  const position = ui["route-content"].querySelector(".quest-node.is-next, .route-arrival");
  if (!position) return;
  const identity = characterUI?.identity();
  const marker = position.querySelector(".route-character");
  if (!identity) {
    marker?.remove();
  } else if (!marker) {
    position.prepend(el("img", {
      class: "route-character", src: identity.src, alt: "", width: "48", height: "48",
      "data-character": identity.name,
    }));
  } else if (marker.getAttribute("src") !== identity.src) {
    marker.src = identity.src;
    marker.dataset.character = identity.name;
  }
}

function mapPosition(index) {
  const row = Math.floor(index / 3);
  return { row, column: row % 2 === 0 ? index % 3 : 2 - index % 3 };
}

function navigateMap(event, index, position) {
  const last = snapshot.steps.length - 1;
  const { row, column } = position;
  const direction = row % 2 === 0 ? 1 : -1;
  const vertical = matchMedia("(max-width: 650px)").matches;
  const adjacent = (targetRow) => targetRow * 3 + (targetRow % 2 === 0 ? column : 2 - column);
  const targets = {
    ArrowLeft: index - direction,
    ArrowRight: index + direction,
    ArrowUp: vertical ? index - 1 : adjacent(row - 1),
    ArrowDown: vertical ? index + 1 : adjacent(row + 1),
    Home: 0,
    End: last,
  };
  if (targets[event.key] === undefined || vertical && ["ArrowLeft", "ArrowRight"].includes(event.key)) return;
  event.preventDefault();
  const target = targets[event.key];
  if (target >= 0 && target <= last) selectQuest(snapshot.steps[target].id, "node");
}

function selectQuest(id, focus) {
  const previous = document.getElementById("quest-" + selectedId);
  if (previous) {
    previous.tabIndex = -1;
    previous.setAttribute("aria-pressed", "false");
  }
  selectedId = id;
  const node = document.getElementById("quest-" + id);
  node.tabIndex = 0;
  node.setAttribute("aria-pressed", "true");
  renderQuest(true);
  renderMobilePractice();
  if (focus === "detail") document.getElementById("quest-title").focus();
  if (focus === "practice") document.getElementById("quest-practice-title").focus();
  if (focus === "node") node.focus();
}

function renderQuest(animate = false) {
  const detail = ui["quest-detail"];
  const step = snapshot.steps.find(({ id }) => id === selectedId);
  detail.hidden = !step;
  if (!step) return;
  const next = snapshot.next_id === step.id;
  const status = step.done ? "Completed" : next ? "Current stop" : "Pending";
  const parent = skillsById.get(step.id).parent_id;
  const inRoute = snapshot.steps.some(({ id }) => id === parent);
  const known = snapshot.profile.skills.find(({ id }) => id === parent);
  const excluded = snapshot.profile.excluded.includes(parent);
  const content = el("div", { class: animate ? "quest-reveal" : undefined },
    el("div", { class: "quest-meta" }, el("span", {}, status), el("span", {}, step.minutes + " min")),
    el("h2", { id: "quest-title", tabindex: "-1" }, step.name),
    el("p", { class: "quest-reason" }, step.reason),
  );
  if (parent !== null) {
    const name = skillNames.get(parent);
    if (inRoute) {
      content.append(action("View prerequisite " + name, () => selectQuest(parent, "detail"), "quiet"));
    } else if (excluded) {
      content.append(el("p", { class: "quest-prerequisite" }, name + " is excluded from this route."));
    } else if (known) {
      content.append(el("p", { class: "quest-prerequisite" }, "Your " + levels[known.level - 1].toLowerCase() + " rating in " + name + " meets this prerequisite."));
    }
  }
  content.append(
    el("h3", { id: "quest-practice-title", tabindex: "-1" }, "Practice"),
    el("p", { class: "quest-exercise" }, step.exercise),
    el("p", { class: "quest-reason" }, step.done
      ? "You earned " + step.minutes + " route XP for this practice."
      : "Finish the exercise, then mark it done to earn " + step.minutes + " route XP."),
    el("div", { class: "quest-actions" },
      action(step.done ? "Undo completion" : "Mark " + step.name + " done", () => updateProgress(step), step.done ? "quiet" : "main", {
        "data-request": "",
        "aria-label": step.done ? "Undo completion for " + step.name : "Mark " + step.name + " done",
        id: "progress-" + step.id,
      }),
      !next && snapshot.next_id !== null ? action("Go to next skill", () => selectQuest(snapshot.next_id, "detail")) : "",
      action("Back to map", () => document.getElementById("quest-" + step.id).focus(), "quiet", { class: "button button-quiet map-return" }),
    ),
  );
  if (hosted) {
    const evidence = el("div", { class: "station-evidence", "aria-label": "Station progress" },
      el("div", {}, el("span", {}, step.done ? "Practice complete" : "Practice pending"),
        el("progress", { value: step.done ? 1 : 0, max: 1, "aria-label": "Practice for " + step.name })),
    );
    const resources = el("div", { class: "station-learning" });
    content.append(evidence, resources);
    paintStation(resources, step);
  }
  detail.replaceChildren(content);
  document.getElementById("progress-" + step.id).disabled = busy || conflict;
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
    button,
  );
  if (coach) {
    ui["next-content"].append(el("div", { class: "coach-answer", tabindex: "-1", id: "coach-answer" },
      el("h3", {}, coach.source === "model" ? "Local model exercise" : "Built-in exercise"),
      coach.source === "fallback" ? el("p", {}, "The local coach couldn’t return an exercise. You can practice with this one.") : "",
      el("p", {}, coach.exercise),
      el("h4", {}, "Check your work"),
      el("p", {}, coach.check),
    ));
  }
}

function renderWorkspace() {
  ui.setup.hidden = false;
  ui["setup-link"].hidden = !snapshot;
  renderDeveloperState();
  renderRoute();
  renderNext();
  renderJournal();
  renderRank();
  renderRouteCredentials();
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

function renderRouteCredentials() {
  if (!hosted) return;
  const region = ui["route-credentials"];
  const goalId = snapshot?.profile.goal_id;
  region.hidden = !goalId || ui.workspace.hidden;
  if (!goalId) {
    region.replaceChildren();
    credentialContext = undefined;
    return;
  }
  const added = snapshot.profile.added;
  const targetIds = [...(catalog.goals.find(({ id }) => id === goalId)?.targets ?? []), ...added];
  const key = JSON.stringify([user.id, snapshot.id, goalId, added, snapshot.steps.map(({ id }) => id)]);
  if (credentialContext === key) return;
  credentialContext = key;
  const section = el("section", { class: "setup route-credentials" });
  region.replaceChildren(section);
  paintCredentials(section, snapshot.steps, { authenticated: true, targetIds });
}

const rankMarks = {
  Common: "I",
  Uncommon: "II",
  Rare: "III",
  Epic: "IV",
  Legendary: "V",
  Mythic: "VI",
};

function resetRank() {
  rankHistory = undefined;
  promotionRevision = undefined;
  clearPromotionStatus();
  delete ui["developer-rank"].dataset.tier;
  ui["developer-rank"].replaceChildren();
}

function clearPromotionStatus() {
  clearTimeout(promotionToast);
  const status = ui["rank-promotion-status"];
  status.classList.add("sr-only");
  status.textContent = "";
}

function expectRankChange(previous, updated) {
  if (!previous || rankHistory?.id !== previous.id) return;
  if (rankHistory.version === previous.version || promotionRevision === previous.version) {
    promotionRevision = updated.version;
    clearPromotionStatus();
  }
}

function renderRank() {
  const deck = ui["developer-rank"];
  deck.hidden = !snapshot;
  if (!snapshot) return;
  const isLoading = journalLoad === "loading" || journalLoad === "idle" || journal?.version !== snapshot.version;
  deck.setAttribute("aria-busy", String(isLoading && journalLoad !== "error" && journalLoad !== "stale"));
  if (journalLoad === "error" || journalLoad === "ready" && !journal.rank) {
    deck.replaceChildren(el("p", { class: "rank-message" }, "Could not load your developer rank."),
      action("Retry rank", retryRank, "quiet", { id: "retry-rank" }));
    if (hosted) deck.append(standingPanel());
    return;
  }
  if (journalLoad === "stale") {
    deck.replaceChildren(el("p", { class: "rank-message" }, "This rank belongs to a newer profile revision."));
    if (!conflict) deck.append(action("Load latest rank", loadLatest, "quiet"));
    if (hosted) deck.append(standingPanel());
    return;
  }
  if (isLoading) {
    if (!deck.querySelector("#rank-medal")) {
      deck.replaceChildren(el("p", { class: "rank-message" }, "Loading developer rank…"));
    }
    return;
  }

  const rank = journal.rank;
  const pointsUntil = rank.next_at === null ? null : rank.next_at - rank.points;
  const medal = el("div", { id: "rank-medal", class: "rank-medal", "aria-hidden": "true" },
    el("span", { class: "medal-inset" }, el("i", { class: "medal-rail" }), rankMarks[rank.tier]),
  );
  const identity = el("div", { class: "rank-identity" },
    medal,
    el("div", {},
      el("p", { class: "rank-label" }, hosted ? "Route rank" : "Developer rank"),
      el("h2", { id: "rank-tier", tabindex: "-1" }, rank.tier),
    ),
  );
  const stats = el("div", { class: "rank-stats" },
    el("strong", { id: "rank-points" }, rank.points + (rank.points === 1 ? " rank point" : " rank points")),
    el("p", { class: "rank-sources" }, rank.practice_points + " from practice / " + rank.skill_points + " from recorded skill levels"),
    el("p", { id: "rank-next" }, pointsUntil === null ? "Highest tier reached" :
      pointsUntil + (pointsUntil === 1 ? " point to " : " points to ") + rank.next_tier),
  );
  const peerCount = rank.peer_count;
  const missingPeers = Math.max(0, 5 - peerCount);
  const focusedStanding = hosted && document.activeElement?.closest("#rank-comparison") && document.activeElement;
  const comparison = hosted ? standingPanel() : el("div", { id: "rank-comparison", class: "rank-comparison" },
    el("p", { class: "rank-label" }, "Peer comparison"),
    rank.ahead_percent === null
      ? el("strong", {}, peerCount === 0
        ? "Once there are five other learner profiles, you’ll see how your score compares."
        : missingPeers + (missingPeers === 1 ? " more profile unlocks your comparison." : " more profiles unlock your comparison."))
      : el("strong", {}, rank.ahead_percent + "% of the " + peerCount + " other learner profiles have a lower score."),
  );
  deck.dataset.tier = rank.tier.toLowerCase();
  deck.replaceChildren(identity, stats, comparison);
  if (focusedStanding && comparison.contains(focusedStanding)) focusedStanding.focus({ preventScroll: true });
}

function activeStanding() {
  const goalId = snapshot?.profile.goal_id;
  if (!hosted || !user || !goalId) return;
  if (mapStanding?.goalId !== goalId || mapStanding?.accountId !== user.id) {
    mapStanding = { goalId, accountId: user.id, requestId: 0 };
  }
  return mapStanding;
}

function standingPanel() {
  const state = activeStanding();
  if (state?.panel) return state.panel;
  const panel = el("div", { id: "rank-comparison", class: "rank-comparison hosted-comparison" });
  if (state) state.panel = panel;
  renderStanding(panel);
  return panel;
}

function renderStanding(panel = document.getElementById("rank-comparison")) {
  if (!panel || !hosted) return;
  const state = activeStanding();
  const focused = panel.contains(document.activeElement);
  const rules = panel.querySelector("details");
  const rulesFocused = rules?.contains(document.activeElement);
  panel.replaceChildren(el("p", { class: "rank-label" }, "Map comparison"));
  const data = state?.data;
  if (state?.error) {
    panel.append(el("p", { class: "standing-error", role: "status" }, state.error),
      action("Retry comparison", refreshStanding, "quiet"));
  }
  if (!data) {
    if (!state?.error) panel.append(el("p", {}, "Checking participation for this map…"));
  } else if (!data.participating) {
    panel.append(
      el("p", {}, "Compare your best score with other developers who join on this map."),
      action("Join map comparison", () => changeStanding(true), "quiet"),
    );
  } else {
    const missing = Math.max(0, 5 - data.peer_count);
    panel.append(
      el("strong", { id: "standing-result" }, data.ahead_percent === null
        ? (data.peer_count === 0
          ? "Once five other developers join, you’ll see how your score compares on this map."
          : "Your comparison unlocks when " + missing + (missing === 1 ? " more developer joins." : " more developers join."))
        : data.ahead_percent + "% of the " + data.peer_count + " other developers in this comparison have a lower score."),
      el("p", { id: "standing-points" }, "Your best on this map: " + data.points + (data.points === 1 ? " point." : " points.")),
      action("Leave map comparison", () => changeStanding(false), "quiet"),
    );
  }
  panel.append(rules || el("details", { class: "comparison-rules" },
    el("summary", {}, "How map comparison works"),
    el("p", {}, "Each developer who joins counts once, using their best route on this map. You can leave at any time. Moving your last route to another map also takes you out of this comparison."),
    el("p", {}, "A completed skill earns four points. Each saved skill rating adds one, two or three points for Familiar, Working or Confident. Completed skills still count if you remove them from the route."),
    el("p", {}, "After five other developers join, you’ll see the percentage who scored below you. A tie counts toward the group size. Everyone’s individual score stays private."),
  ));
  const button = panel.querySelector("button");
  if (button && state?.writing) button.setAttribute("aria-disabled", "true");
  if (rulesFocused) rules.querySelector("summary").focus({ preventScroll: true });
  else if (focused) button?.focus({ preventScroll: true });
}

async function refreshStanding() {
  const state = activeStanding();
  if (!state) return;
  if (state.writing) {
    state.refresh = true;
    return;
  }
  if (!state.data && !state.error) renderStanding();
  const id = ++state.requestId;
  const path = "/maps/" + encodeURIComponent(state.goalId) + "/standing";
  try {
    const result = await request(path);
    if (state !== activeStanding() || id !== state.requestId) return;
    state.data = result;
    state.error = undefined;
  } catch (error) {
    if (state !== activeStanding() || id !== state.requestId || error.sessionExpired) return;
    state.error = "Could not load the map comparison.";
  }
  renderStanding();
}

async function changeStanding(participating) {
  const state = activeStanding();
  if (!state || state.writing) return;
  state.writing = true;
  state.requestId++;
  state.error = undefined;
  renderStanding();
  const path = "/maps/" + encodeURIComponent(state.goalId) + "/standing";
  try {
    const result = await request(path, "PUT", { participating });
    if (state !== activeStanding()) return;
    state.data = result;
    announce(participating ? "Joined the map comparison." : "Left the map comparison.");
  } catch (error) {
    if (state !== activeStanding() || error.sessionExpired) return;
    state.error = "Could not confirm this change. Check your participation and try again.";
  } finally {
    if (state === activeStanding()) {
      state.writing = false;
      renderStanding();
      if (state.refresh) {
        state.refresh = false;
        refreshStanding();
      }
    }
  }
}

async function retryRank() {
  const id = snapshot?.id;
  await refreshJournal();
  if (snapshot?.id !== id || document.activeElement !== document.body) return;
  (document.getElementById("rank-tier") || document.getElementById("retry-rank"))?.focus();
}

function stampPromotion(tier) {
  const status = ui["rank-promotion-status"];
  const medal = document.getElementById("rank-medal");
  const bounds = medal.getBoundingClientRect();
  status.textContent = "Promoted to " + tier + ".";
  if (bounds.top < 0 || bounds.bottom > window.innerHeight) {
    status.classList.remove("sr-only");
    promotionToast = setTimeout(() => status.classList.add("sr-only"), 3800);
  }
  if (prefersReducedMotion()) return;
  medal.animate(
    [
      { transform: "scale(1.28) rotate(-10deg)", opacity: .45 },
      { transform: "scale(.94) rotate(3deg)", opacity: 1, offset: .62 },
      { transform: "none", opacity: 1 },
    ],
    { duration: 340, easing: "cubic-bezier(.24,.65,.32,1)" },
  );
}

const activityDate = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

function activityText(event) {
  const skill = skillNames.get(event.skill_id) || "Skill";
  const goal = (id) => catalog.goals.find((item) => item.id === id)?.name || id;
  const level = (value) => levels[value - 1]?.toLowerCase();
  switch (event.kind) {
    case "completed":
      return "Completed " + skill;
    case "reopened":
      return "Reopened " + skill;
    case "level_changed":
      if (!event.from_level) return "Recorded " + skill + " at " + level(event.to_level) + " level";
      if (!event.to_level) return "Removed " + skill + " from known skills";
      return "Changed " + skill + " from " + level(event.from_level) + " to " + level(event.to_level);
    case "goal_changed":
      return "Changed destination from " + goal(event.from_goal) + " to " + goal(event.to_goal);
    default:
      return "Updated the profile";
  }
}

function journalSection(id, heading, items, empty, ordered = false) {
  return el("section", { id, class: "journal-section" },
    el("h3", {}, heading),
    items.length ? el(ordered ? "ol" : "ul", {}, ...items) : el("p", { class: "field-hint" }, empty),
  );
}

function renderJournal() {
  const container = ui["journal-content"];
  ui.journal.hidden = !snapshot;
  container.replaceChildren();
  if (!snapshot) return;
  const known = snapshot.profile.skills.map(({ id, level }) =>
    el("li", {}, el("strong", {}, skillNames.get(id) || String(id)), el("span", {}, levels[level - 1])),
  );
  container.append(journalSection("journal-known", "Known skill levels", known, "No known skills recorded."));
  if (journalLoad === "error") {
    container.append(el("p", { class: "field-hint", role: "status" }, "Could not load practice history. Your saved route is available."),
      action("Retry journal", refreshJournal, "quiet"));
    return;
  }
  if (journalLoad === "stale") {
    const message = editing
      ? "This profile changed in another tab. Loading the latest route will clear unsaved edits."
      : "This profile changed in another tab. Load the latest route to see its journal.";
    container.append(el("p", { class: "field-hint", role: "status" }, message));
    if (!conflict) container.append(action("Load latest route", loadLatest, "quiet"));
    return;
  }
  if (!journal || journalLoad === "loading") {
    container.append(el("p", { class: "field-hint", role: "status" }, "Loading practice history…"));
    return;
  }
  const onRoute = new Set(snapshot.steps.map(({ id }) => id));
  const completed = journal.completed_ids
    .map((id) => ({ id, name: skillNames.get(id) || String(id) }))
    .sort((a, b) => a.name.localeCompare(b.name))
    .map(({ id, name }) => el("li", {}, el("strong", {}, name), el("span", {}, onRoute.has(id) ? "On this route" : "Off this route")));
  const activity = journal.activity.map((event) => {
    const date = new Date(event.at);
    return el("li", {},
      el("strong", {}, activityText(event)),
      Number.isNaN(date.getTime()) ? "" : el("time", { datetime: event.at }, activityDate.format(date)),
    );
  });
  if (Array.isArray(journal.passed_checks)) {
    const checks = journal.passed_checks.map(({ skill_id, attempts, passed_at }) =>
      el("li", {},
        el("strong", {}, skillNames.get(skill_id) || "Skill"),
        el("span", {}, attempts + (attempts === 1 ? " attempt" : " attempts")),
        el("time", { datetime: passed_at }, activityDate.format(new Date(passed_at))),
      ),
    );
    container.append(journalSection("journal-passed-checks", "Passed knowledge checks", checks, "No knowledge checks passed yet.", true));
  }
  container.append(
    journalSection("journal-completed", "Completed practice across destinations", completed, "No practice completed yet."),
    journalSection("journal-activity", "Recent activity", activity, "No dated activity recorded yet.", true),
    el("p", { class: "field-hint journal-baseline" }, "Earlier completions appear in the practice list. Dates appear for activity recorded in this journal."),
  );
}

async function refreshJournal() {
  if (!snapshot) return;
  const { id, version } = snapshot;
  const requestID = ++journalRequest;
  journalLoad = "loading";
  renderJournal();
  renderRank();
  refreshStanding();
  characterUI?.refresh();
  let promotion;
  try {
    const result = await request(profilePath(id) + "/journal");
    if (journalRequest !== requestID || snapshot?.id !== id || snapshot.version !== version) return;
    if (result.version !== version) {
      journal = undefined;
      journalLoad = "stale";
      resetRank();
    } else {
      journal = result;
      journalLoad = "ready";
      if (result.rank) {
        if (rankHistory?.id === id && promotionRevision === version &&
            result.rank.tier !== rankHistory.rank.tier && result.rank.points > rankHistory.rank.points) {
          promotion = result.rank.tier;
        }
        rankHistory = { id, version, rank: result.rank };
        promotionRevision = undefined;
      }
    }
  } catch {
    if (journalRequest !== requestID || snapshot?.id !== id || snapshot.version !== version) return;
    journalLoad = "error";
  }
  renderJournal();
  renderRank();
  if (promotion) stampPromotion(promotion);
}

function prefersReducedMotion() {
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

function animateProgress(previous, updated, skill, formerMarker) {
  if (prefersReducedMotion() || !previous.steps.length || !updated.steps.length) return;
  const fraction = ({ steps }) => steps.filter(({ done }) => done).length / steps.length;
  const before = fraction(previous);
  const after = fraction(updated);
  if (before !== after) {
    document.getElementById("progress-fill")?.animate(
      [{ transform: "scaleX(" + before + ")" }, { transform: "scaleX(" + after + ")" }],
      { duration: 280, easing: "cubic-bezier(.2,.8,.2,1)" },
    );
  }
  if (routeXP(previous.steps) !== routeXP(updated.steps)) {
    document.getElementById("quest-xp")?.animate(
      [{ transform: "translateY(2px) scale(.95)" }, { transform: "translateY(-3px) scale(1.09)" }, { transform: "none" }],
      { duration: 260, easing: "ease-out" },
    );
  }
  if (skill === undefined || previous.steps.find(({ id }) => id === skill)?.done ||
      !updated.steps.find(({ id }) => id === skill)?.done) return;
  document.querySelector("#quest-" + skill + " .node-number")?.animate(
    [{ transform: "scale(1.4)", opacity: .55 }, { transform: "none", opacity: 1 }],
    { duration: 270, easing: "ease-out" },
  );
  const marker = document.querySelector(".map-frame .route-character");
  if (!formerMarker || !marker || previous.next_id === updated.next_id) return;
  const current = marker.getBoundingClientRect();
  const limit = (value) => Math.max(-88, Math.min(value, 88));
  const x = limit(formerMarker.left - current.left);
  const y = limit(formerMarker.top - current.top);
  marker.animate(
    [{ transform: "translate(" + x + "px, " + y + "px)", opacity: .5 }, { transform: "none", opacity: 1 }],
    { duration: 340, easing: "ease-out" },
  );
}

function routeChanges(previous, current) {
  const before = new Map(previous.steps.map((step) => [step.id, step]));
  const after = new Map(current.steps.map((step) => [step.id, step]));
  const retainedBefore = [...before.keys()].filter((id) => after.has(id));
  const retainedAfter = [...after.keys()].filter((id) => before.has(id));
  const added = current.steps.filter((step) => !before.has(step.id));
  const removed = previous.steps.filter((step) => !after.has(step.id));
  const changes = [
    ["Added", added],
    ["Removed", removed],
    ["Reordered", retainedAfter.filter((id, index) => id !== retainedBefore[index]).map((id) => after.get(id))],
  ];
  return {
    changes,
    kept: current.steps.filter((step) => step.done && before.get(step.id)?.done).map((step) => step.name),
    offRoute: removed.filter((step) => step.done).map((step) => step.name),
    restored: added.filter((step) => step.done).map((step) => step.name),
  };
}

function appendStationChanges(container, changes) {
  for (const [label, steps] of changes) {
    if (steps.length) container.append(el("p", {}, el("strong", {}, label + " "), steps.map((step) => step.name).join(", ")));
  }
  if (changes.every(([, steps]) => steps.length === 0)) container.append(el("p", {}, "The same practice steps are in the same order."));
}

function showChanges(previous, current) {
  const container = ui["route-changes"];
  container.replaceChildren();
  if (!previous) return;
  const { changes, kept, offRoute, restored } = routeChanges(previous, current);
  const details = el("details", { class: "changes", open: "" }, el("summary", {}, "Route changes"));
  appendStationChanges(details, changes);
  if (kept.length) details.append(el("p", {}, "Kept " + kept.length + " completed " + (kept.length === 1 ? "step." : "steps.")));
  const list = new Intl.ListFormat(document.documentElement.lang || "en");
  if (offRoute.length) details.append(el("p", {}, "Your skill journal still includes " + list.format(offRoute) + "."));
  if (restored.length) details.append(el("p", {}, "You’ve already completed " + list.format(restored) + "."));
  const oldXP = routeXP(previous.steps);
  const newXP = routeXP(current.steps);
  if (oldXP !== newXP) details.append(el("p", {}, "Current route XP changed from " + oldXP + " to " + newXP + "."));
  if (offRoute.length) details.append(action("Open skill journal", () => {
    ui.journal.open = true;
    ui.journal.querySelector("summary").focus();
  }));
  container.append(details);
  ui["route-progress"].before(container);
}

function clearRoutePreview() {
  previewRevision++;
  const panel = ui["draft-route-preview"];
  panel.hidden = true;
  panel.replaceChildren();
  ui["draft-preview-status"].textContent = "";
}

function profileFromEditor() {
  const name = ui["developer-name"].value.trim();
  const profile = { ...draft, goal_id: ui.goal.value, experience_years: ui.years.valueAsNumber };
  if (snapshot && !snapshot.profile.name && name === developerName(snapshot)) delete profile.name;
  else profile.name = name;
  return profile;
}

async function previewRouteChanges() {
  if (busy || conflict || !editing || !snapshot || !ui["profile-form"].reportValidity()) return;
  clearRoutePreview();
  const revision = previewRevision;
  const intent = routeIntent;
  const saved = snapshot;
  const active = () => revision === previewRevision && intent === routeIntent &&
    snapshot === saved && editing && !ui.workspace.hidden && !conflict;
  const status = ui["draft-preview-status"];
  const button = ui["preview-route-changes"];
  status.textContent = "Previewing changes…";
  try {
    const proposal = await request(profilePath(saved.id) + "/preview", "POST", {
      version: saved.version,
      profile: profileFromEditor(),
    });
    if (!active()) return;
    const { changes, kept, offRoute, restored } = routeChanges(saved, proposal);
    const remaining = ({ steps }) => steps.reduce((sum, step) => sum + (step.done ? 0 : step.minutes), 0);
    const panel = ui["draft-route-preview"];
    const title = el("h3", { id: "draft-preview-title", tabindex: "-1" }, "Route preview");
    panel.append(title, el("h4", {}, "Practice time remaining"),
      el("dl", { class: "draft-preview-times" },
        el("div", {}, el("dt", {}, "Saved route"), el("dd", { id: "preview-remaining-before" }, remaining(saved) + " min")),
        el("div", {}, el("dt", {}, "After rebuild"), el("dd", { id: "preview-remaining-after" }, remaining(proposal) + " min")),
      ),
    );
    appendStationChanges(panel, changes);
    const list = new Intl.ListFormat(document.documentElement.lang || "en");
    if (kept.length) panel.append(el("p", {}, el("strong", {}, "Completed steps kept "), list.format(kept)));
    if (offRoute.length) panel.append(el("p", {}, el("strong", {}, "Still in your journal "), list.format(offRoute)));
    if (restored.length) panel.append(el("p", {}, el("strong", {}, "Returning already complete "), list.format(restored)));
    panel.append(el("p", { class: "field-hint" }, "Rebuild route to apply these changes."));
    panel.hidden = false;
    status.textContent = "Preview ready.";
    if (document.activeElement === button) title.focus();
  } catch (error) {
    if (!active() || error.sessionExpired) return;
    if (error.status === 409) {
      clearRoutePreview();
      showRouteConflict();
      setBusy(false);
      ui.recover.focus();
    } else {
      status.textContent = "Could not preview changes. " + error.message;
    }
  }
}

function showRouteConflict() {
  conflict = true;
  if (journalLoad === "stale") {
    renderJournal();
    renderRank();
  }
  const message = editing
    ? "The route changed in another session. Load the latest route to continue. Your unsaved edits will be cleared."
    : "The route changed in another session. Load the latest route to continue.";
  notice(message, "Load latest route", loadLatest);
}

async function mutation(work, onSuccess, button) {
  if (busy || conflict) return;
  clearRoutePreview();
  routeIntent++;
  setBusy(true);
  notice();
  try {
    await onSuccess(await work());
  } catch (error) {
    if (error.sessionExpired) {
      return;
    } else if (error.status === 409 && snapshot) {
      showRouteConflict();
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
  if (busy) return;
  const intent = ++routeIntent;
  setBusy(true);
  try {
    const loaded = await request(profilePath());
    if (intent !== routeIntent) return;
    snapshot = loaded;
    coach = null;
    editing = false;
    conflict = false;
    resetRank();
    ui["route-changes"].replaceChildren();
    renderWorkspace();
    refreshJournal();
    refreshRoster();
    notice();
    announce("Latest route loaded.");
    ui["route-title"].focus();
  } catch (error) {
    if (intent === routeIntent && !error.sessionExpired) notice("Could not load the latest route. " + error.message, "Try again", loadLatest);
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
    expectRankChange(previous, updated);
    snapshot = updated;
    selectedId = updated.next_id;
    editing = false;
    coach = null;
    renderWorkspace();
    showChanges(previous, updated);
    if (previous) animateProgress(previous, updated);
    refreshJournal();
    refreshRoster();
    accountUI?.refreshCounts();
    announce(previous ? "Route rebuilt." : "Route built.");
    if (!previous) {
      if (hosted) savePendingOnboardingGoal(null);
      saveProfileID(updated.id);
    }
    ui["route-title"].focus();
  }, button);
}

function updateProgress(step, source) {
  if (busy || conflict) return;
  const previous = snapshot;
  const button = source || document.getElementById("progress-" + step.id);
  return mutation(
    () => request(profilePath() + "/progress", "PUT", {
      version: snapshot.version,
      skill_id: step.id,
      done: !step.done,
    }),
    (updated) => {
      const formerMarker = document.querySelector(".map-frame .route-character")?.getBoundingClientRect();
      if (updated.next_id !== snapshot.next_id) coach = null;
      expectRankChange(previous, updated);
      snapshot = updated;
      renderWorkspace();
      animateProgress(previous, updated, step.id, formerMarker);
      refreshJournal();
      announce(step.done ? "Completion cleared for " + step.name + "." : step.name + " marked done. " + step.minutes + " XP earned.");
    },
    button,
  ).then(() => {
    if (!ui.notice.hidden || snapshot?.id !== previous.id) return;
    if (source && document.activeElement === document.body && selectedId === step.id && snapshot !== previous) {
      selectQuest(snapshot.next_id ?? step.id, "practice");
    } else if (!source) {
      document.getElementById("progress-" + step.id)?.focus();
    }
  });
}

async function askCoach(step) {
  if (busy || conflict) return;
  clearRoutePreview();
  routeIntent++;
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
    if (error.sessionExpired) {
      return;
    } else if (error.status === 409) {
      conflict = true;
      if (journalLoad === "stale") {
        renderJournal();
        renderRank();
      }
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
ui["open-developer-picker"].addEventListener("click", () => {
  ui["developer-picker"].showModal();
  ui["close-developer-picker"].focus();
  refreshRoster();
});
ui["close-developer-picker"].addEventListener("click", () => ui["developer-picker"].close());
ui["new-developer"].addEventListener("click", startDeveloper);
ui["cancel-new-developer"].addEventListener("click", () => hosted ? showDirectory() : switchDeveloper(profileId));
ui["open-map-directory"].addEventListener("click", () => {
  showDirectory();
  accountUI.refreshCounts();
});
ui["sign-out"].addEventListener("click", signOut);
ui["continue-practice"].addEventListener("click", () => {
  const step = practiceEntryStep();
  if (step) selectQuest(step.id, "practice");
});
ui["toggle-editor"].addEventListener("click", () => {
  if (editing) {
    editing = false;
    renderEditorState();
  } else {
    openEditor();
    ui["developer-name"].focus();
  }
});
ui["preview-route-changes"].addEventListener("click", previewRouteChanges);
ui.goal.addEventListener("change", () => {
  clearRoutePreview();
  renderGoalPreview(true);
});
ui.years.addEventListener("input", clearRoutePreview);
ui["developer-name"].addEventListener("input", () => {
  clearRoutePreview();
  const input = ui["developer-name"];
  nameTouched = true;
  input.setCustomValidity(input.value && !input.value.trim() ? "Enter a developer name." : "");
});
ui["skill-search"].addEventListener("input", renderSearch);
ui["skill-search"].addEventListener("keydown", (event) => {
  if (event.key === "Enter") event.preventDefault();
});
ui["profile-form"].addEventListener("submit", (event) => {
  event.preventDefault();
  saveRoute(profileFromEditor(), ui["build-route"]);
});
ui["try-example"].addEventListener("click", () => {
  const example = freshProfile();
  const destination = catalog.goals.find((goal) => goal.id === "inventory-api");
  const known = catalog.skills.find((skill) => skill.name === "SQL");
  if (destination) example.goal_id = destination.id;
  if (known) example.skills.push({ id: known.id, level: 2 });
  example.experience_years = 2;
  example.name = ui["developer-name"].value.trim() || "Inventory API example";
  saveRoute(example, ui["try-example"]);
});

boot();
