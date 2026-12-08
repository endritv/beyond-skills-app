const utf8 = new TextEncoder();
const foldSearch = (value) => value.normalize("NFKC").toLowerCase();

function trimAccountText(value) {
  return value.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, "");
}

function isAccountEmail(email) {
  const separator = email.indexOf("@");
  if (separator < 1 || email.length > 254) return false;
  const local = email.slice(0, separator);
  const domain = email.slice(separator + 1);
  return local.length <= 64
    && !local.startsWith(".") && !local.endsWith(".") && !local.includes("..")
    && /^[A-Za-z0-9.!#$%&'*+\/=?^_`{|}~-]+$/.test(local)
    && domain.includes(".")
    && domain.split(".").every((label) => label.length <= 63 && /^[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?$/.test(label));
}

export function createAccountUI({
  ui, catalog, skillNames, request, saveMap, signedIn, passwordReset, openRoute, openDirectory,
  renderCredentials, abandonPreviewDraft, currentUser, accountUpdated, currentCharacter, characterStatus, openCharacter, refreshCharacter,
}) {
  const cards = new Map();
  const groups = [];
  const goals = new Map(catalog.goals.map((goal) => [goal.id, goal]));
  let counts = new Map();
  let countRequest = 0;
  let selectedGoal;
  let previewGoal;
  let previewSkills = new Map();
  let previewRevision = 0;
  let mode = "login";
  let switching = false;
  let submitting = false;
  let submitted = false;
  let resetToken = "";
  let queuedResetToken;
  const picker = ui["map-preview"];
  const account = ui["account-dialog"];
  const profileDialog = ui["account-profile"];
  const profileForm = ui["account-profile-form"];
  const profileFields = ["name", "email", "password"];
  const profileField = (field) => ui["account-profile-" + field];
  const profileTime = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
  let profileSave = null;
  const authForm = ui["account-form"];
  const authFields = ["name", "email", "password", "confirm-password"];
  const forms = {
    login: { title: "Sign in", submit: "Sign in", waiting: "Signing in…", path: "/auth/login", fields: ["email", "password"] },
    register: { title: "Create account", submit: "Create account", waiting: "Creating account…", path: "/auth/register", fields: authFields },
    forgot: { title: "Reset your password", submit: "Send reset link", waiting: "Requesting reset link…", path: "/auth/forgot-password", fields: ["email"] },
    reset: { title: "Choose a new password", submit: "Update password", waiting: "Updating password…", path: "/auth/reset-password", fields: ["password", "confirm-password"] },
  };

  function el(tag, text, className) {
    const element = document.createElement(tag);
    if (text) element.textContent = text;
    if (className) element.className = className;
    return element;
  }

  function button(label, handler, style = "small") {
    const element = el("button", label, "button button-" + style);
    element.type = "button";
    element.addEventListener("click", handler);
    return element;
  }

  function targetList(goal) {
    const list = el("ul", "", "preview-skills");
    list.setAttribute("aria-label", "Target skills at working level");
    goal.targets.forEach((id) => list.append(el("li", skillNames.get(id) || String(id))));
    return list;
  }

  function labelCount(id) {
    if (!counts.has(id)) return "Learner count unavailable";
    const count = counts.get(id);
    return count + (count === 1 ? " developer has saved this map" : " developers have saved this map");
  }

  function directoryUrl(goalId, url = new URL(location.href)) {
    for (const [key, value] of [
      ["map", goalId], ["q", ui["map-search"].value.trim()], ["category", ui["map-category"].value],
    ]) {
      if (value) url.searchParams.set(key, value);
      else url.searchParams.delete(key);
    }
    return url;
  }

  function showPreview(goal, navigate = false) {
    if (navigate) {
      history.replaceState({ ...history.state, directory: true, opener: goal.id }, "", directoryUrl());
      history.pushState({ directory: true, preview: true }, "", directoryUrl(goal.id));
    }
    previewGoal = goal;
    previewSkills = new Map();
    ui["map-preview-title"].textContent = goal.name;
    picker.querySelector("#preview-save-note").textContent = document.body.classList.contains("signed-in")
      ? "Choose a character if needed, then review your starting skills."
      : "Sign in or create an account to set up your route.";
    const credentials = el("details", "", "preview-credentials");
    credentials.id = "preview-credentials";
    const credentialContent = el("div");
    credentials.append(el("summary", "External credentials"), credentialContent);
    let planned;
    let planningFailed;
    let rendered;
    let tracksRequest;
    const getTracks = (fetchJson) => tracksRequest ??= fetchJson("/api/learning/credentials").catch((error) => {
      tracksRequest = undefined;
      throw error;
    });
    function showCredentials() {
      if (!credentials.open || rendered && planned === rendered) return;
      if (!planned) {
        const hint = el("p", planningFailed
          ? "Retry the route preview to see matching credentials."
          : "Waiting for your practice route…");
        hint.setAttribute("role", "status");
        credentialContent.replaceChildren(hint);
        return;
      }
      rendered = planned;
      const section = el("div");
      credentialContent.replaceChildren(section);
      renderCredentials(section, planned, { getTracks, targetIds: goal.targets });
    }
    credentials.addEventListener("toggle", () => { if (picker.open) showCredentials(); });
    const route = playablePreview(goal, (steps, failed = false) => {
      planned = steps;
      planningFailed = failed;
      credentialContent.replaceChildren();
      rendered = undefined;
      showCredentials();
    });
    const share = el("a", "Map preview link", "button button-quiet");
    share.href = directoryUrl(goal.id, new URL(location.pathname, location.origin));
    share.target = "_blank";
    share.rel = "noopener";
    ui["map-preview-content"].replaceChildren(
      el("p", goal.description, "map-preview-description"),
      route,
      el("h3", "Target skills", "preview-targets-title"),
      targetList(goal),
      credentials,
      el("p", labelCount(goal.id), "map-preview-count"),
      share,
    );
    if (!picker.open) picker.showModal();
    const title = ui["map-preview-title"];
    title.tabIndex = -1;
    title.focus();
  }

  function playablePreview(goal, onPlan) {
    const panel = el("section", "", "preview-practice");
    const choices = el("details", "", "preview-starting");
    choices.hidden = true;
    choices.append(el("summary", "Try starting skills"),
      el("p", "Check the skills you already know to see how they change this route.", "preview-note"));
    const message = el("p", "", "preview-route-summary");
    message.setAttribute("role", "status");
    const list = el("ol", "", "preview-route");
    const retry = button("Retry route preview", () => load());
    retry.hidden = true;
    panel.append(el("h3", "Practice route"), message, choices, list, retry);

    function renderChoices(steps) {
      for (const { id, name } of steps) {
        const row = el("div");
        const label = el("label", "Know " + name);
        const toggle = document.createElement("input");
        toggle.type = "checkbox";
        label.prepend(toggle);
        const level = document.createElement("select");
        level.disabled = true;
        level.setAttribute("aria-label", name + " starting level");
        ["Familiar", "Working", "Confident"].forEach((text, index) => {
          const option = el("option", text);
          option.value = String(index + 1);
          level.append(option);
        });
        const change = () => {
          level.disabled = !toggle.checked;
          if (toggle.checked) previewSkills.set(id, Number(level.value));
          else previewSkills.delete(id);
          load();
        };
        toggle.addEventListener("change", change);
        level.addEventListener("change", change);
        row.append(label, level);
        choices.append(row);
      }
      choices.hidden = !steps.length;
    }

    async function load() {
      const revision = ++previewRevision;
      retry.hidden = true;
      message.textContent = "Planning your route…";
      onPlan();
      try {
        const result = await request("/maps/" + encodeURIComponent(goal.id) + "/preview", "POST", {
          skills: Array.from(previewSkills, ([id, level]) => ({ id, level })),
        });
        if (revision !== previewRevision || previewGoal !== goal) return;
        if (choices.childElementCount === 2) renderChoices(result.steps);
        message.textContent = result.steps.length
          ? result.steps.length + (result.steps.length === 1 ? " stop" : " stops") + " · " + result.total_minutes + " min total"
          : "Your starting skills meet this map’s requirements.";
        list.replaceChildren(...result.steps.map(({ id, name, minutes }) => {
          const target = goal.targets.includes(id);
          const stop = el("li", "", target ? "is-target" : undefined);
          stop.append(el("strong", name), el("span", target ? "Target" : "Prerequisite", "preview-stop-role"), el("span", minutes + " min"));
          return stop;
        }));
        onPlan(result.steps);
      } catch (error) {
        if (revision !== previewRevision || previewGoal !== goal || error.sessionExpired) return;
        message.textContent = "Could not plan the preview.";
        retry.hidden = false;
        onPlan(undefined, true);
      }
    }

    load();
    return panel;
  }

  function closePreview(returnToOpener) {
    const goalId = previewGoal?.id;
    if (picker.open) picker.close();
    previewGoal = undefined;
    previewRevision++;
    if (!returnToOpener) return;
    const opener = cards.get(history.state?.opener || goalId);
    (opener && !opener.card.hidden ? opener.explore : ui["map-search"]).focus();
  }

  function restoreDirectory(fromHistory = false) {
    const params = new URLSearchParams(location.search);
    const atHeading = location.hash === "#map-directory-title";
    const hasPublicUrl = atHeading || ["map", "q", "category"].some((key) => params.has(key));
    if (!hasPublicUrl && !fromHistory) return false;
    if (fromHistory) openDirectory(false);
    ui["map-search"].value = params.get("q") || "";
    ui["map-category"].value = params.get("category") || "";
    if (ui["map-category"].selectedIndex === -1) ui["map-category"].value = "";
    filterDirectory();
    const goal = goals.get(params.get("map"));
    if (goal) showPreview(goal);
    else {
      if (params.has("map")) history.replaceState({ directory: true }, "", directoryUrl());
      const returningToCard = picker.open || Boolean(history.state?.opener);
      closePreview(fromHistory && (returningToCard || !atHeading));
      if (atHeading && !returningToCard) {
        ui["map-directory-title"].focus({ preventScroll: true });
        ui["map-directory-title"].scrollIntoView({ block: "start" });
      }
    }
    return hasPublicUrl;
  }

  function dismissPreview() {
    if (history.state?.preview) history.back();
    else {
      history.replaceState({ directory: true }, "", directoryUrl());
      closePreview(true);
    }
  }

  function leaveDirectory() {
    const url = new URL(location.href);
    if (url.hash === "#map-directory-title") url.hash = "";
    else if (!history.state?.directory && !["map", "q", "category"].some((key) => url.searchParams.has(key))) return;
    for (const key of ["map", "q", "category"]) url.searchParams.delete(key);
    history.replaceState(null, "", url);
  }

  function renderDirectory() {
    const grouped = new Map();
    const categoryIcons = { Role: "briefcase", Project: "code", Stack: "layers" };
    for (const goal of catalog.goals) {
      if (!grouped.has(goal.category)) grouped.set(goal.category, []);
      grouped.get(goal.category).push(goal);
    }
    for (const [category, items] of grouped) {
      const section = el("section", "", "map-group");
      const name = el("h3", { Role: "Roles", Project: "Projects", Stack: "Stacks" }[category] || category);
      const grid = el("ul", "", "map-grid");
      for (const goal of items) {
        const card = el("li", "", "map-card");
        const count = el("p", "Loading learner count…", "map-count");
        const explore = button("Explore " + goal.name, () => showPreview(goal, true), "quiet");
        const heading = el("h4", goal.name);
        heading.dataset.icon = categoryIcons[category] || "map";
        count.dataset.icon = "users";
        card.dataset.goal = goal.id;
        card.append(heading, el("p", goal.description, "map-description"), targetList(goal), count, explore);
        grid.append(card);
        const terms = [goal.name, goal.description, ...goal.targets.map((id) => skillNames.get(id))];
        cards.set(goal.id, { card, count, explore, search: foldSearch(terms.join(" ")) });
      }
      section.append(name, grid);
      ui["map-directory-content"].append(section);
      groups.push({ category, section, ids: items.map((goal) => goal.id) });
    }
  }

  function filterDirectory() {
    const query = foldSearch(ui["map-search"].value.trim());
    const terms = query ? query.split(/\s+/) : [];
    const category = ui["map-category"].value;
    let visible = 0;
    for (const group of groups) {
      const enabled = !category || group.category === category;
      let groupCount = 0;
      for (const id of group.ids) {
        const { card, search } = cards.get(id);
        card.hidden = !enabled || !terms.every((term) => search.includes(term));
        if (!card.hidden) groupCount++;
      }
      group.section.hidden = groupCount === 0;
      visible += groupCount;
    }
    ui["map-results-status"].textContent = visible
      ? visible + (visible === 1 ? " map" : " maps")
      : "No maps match. Try a different skill or category.";
    ui["clear-map-filters"].hidden = !query && !category;
  }

  async function refreshCounts() {
    const id = ++countRequest;
    ui["retry-map-counts"].hidden = true;
    try {
      const data = await request("/maps");
      if (id !== countRequest) return;
      counts = new Map(data.maps.map(({ goal_id, developer_count }) => [goal_id, developer_count]));
    } catch {
      if (id !== countRequest) return;
      counts.clear();
      ui["retry-map-counts"].hidden = false;
    }
    cards.forEach(({ count }, goalId) => { count.textContent = labelCount(goalId); });
    if (picker.open && previewGoal) {
      picker.querySelector(".map-preview-count").textContent = labelCount(previewGoal.id);
    }
  }

  function renderOwned(user, roster, state) {
    const section = ui["owned-maps"];
    const content = ui["owned-maps-content"];
    section.hidden = !user;
    section.querySelector(".saved-map-hint").hidden = !user || state !== "ready" || !roster.length;
    content.replaceChildren();
    if (!user) return;
    if (state === "loading") content.append(el("p", "Loading saved maps…"));
    else if (state === "error") content.append(el("p", "Could not load saved maps. Use Saved routes to try again."));
    else if (!roster.length) content.append(el("p", "Build a practice route from a map to see it here."));
    else {
      const list = el("ul", "", "saved-map-list");
      for (const [index, profile] of roster.entries()) {
        const goalName = goals.get(profile.goal_id)?.name || profile.goal_id;
        const route = el("li");
        const open = button("Open " + goalName, () => openRoute(profile.id));
        open.dataset.icon = "arrow-right";
        const description = el("strong", profile.label, "saved-route-name");
        description.id = "saved-route-name-" + index;
        open.setAttribute("aria-describedby", description.id);
        route.append(description, open);
        list.append(route);
      }
      content.append(list);
    }
  }

  function clearAuthError() {
    ui["account-error"].hidden = true;
    ui["account-error"].textContent = "";
  }

  function activeFields() {
    return mode === "reset" && !resetToken ? [] : forms[mode].fields;
  }

  function fieldIssue(field) {
    const value = ui["account-" + field].value;
    if (field === "email") {
      const email = trimAccountText(value);
      if (!email) return "Enter your email address.";
      if (!isAccountEmail(email)) return "Enter a valid email address.";
    }
    if (field === "name") {
      const name = trimAccountText(value);
      if (!name) return "Enter your display name.";
      if (Array.from(name).length > 60 || /\p{Cc}/u.test(name)) {
        return "Use up to 60 characters without control characters.";
      }
    }
    if (field === "password") {
      if (!value) return "Enter your password.";
      if (mode === "register" || mode === "reset") {
        const length = Array.from(value).length;
        if (length < 8 || length > 128) return "Use a password of 8 to 128 characters.";
      }
      if (utf8.encode(value).byteLength > 512) return "Your password is too long.";
    }
    if (field === "confirm-password") {
      if (!value) return "Confirm your password.";
      if (value !== ui["account-password"].value) return "Passwords do not match.";
    }
    return "";
  }

  function showFieldIssue(field, issue) {
    const input = ui["account-" + field];
    const message = ui["account-" + field + "-error"];
    if (issue) input.setAttribute("aria-invalid", "true");
    else input.removeAttribute("aria-invalid");
    if (message.textContent !== issue) message.textContent = issue;
  }

  function resetAuthForm() {
    authForm.reset();
    submitted = false;
    for (const field of authFields) {
      ui["account-" + field].value = "";
      showFieldIssue(field, "");
    }
    clearAuthError();
    showAuthMessage();
  }

  function updateGoalNote() {
    const note = ui["account-goal-note"];
    note.hidden = !selectedGoal && !switching;
    note.textContent = switching
      ? "Sign in with the other developer’s email and password."
      : selectedGoal
        ? mode === "forgot"
          ? "You can finish setting up " + selectedGoal.name + " after signing in."
          : selectedGoal.name + " stays selected. You’ll review your starting skills before building and saving your route."
        : "";
  }

  function renderAccountProfile() {
    const user = currentUser();
    if (!profileDialog.open || !user) return;
    profileField("display-name").textContent = user.name;
    profileField("address").textContent = user.email;
    const character = currentCharacter();
    profileField("character").hidden = !character;
    profileField("change-character").hidden = !character;
    const totals = profileField("learning-totals");
    totals.hidden = !character;
    const status = characterStatus();
    profileField("character-status").textContent = character ? "" : status === "error"
      ? "Could not load your portrait and rank."
      : status === "loading" ? "Loading your portrait and rank…" : "";
    profileField("retry-character").hidden = Boolean(character) || status !== "error";
    const cooldown = profileField("cooldown");
    cooldown.hidden = true;
    cooldown.replaceChildren();
    if (!character) return;
    const { savedRoutes, practicedSkills } = character;
    totals.textContent = savedRoutes + (savedRoutes === 1 ? " saved route · " : " saved routes · ") +
      practicedSkills + (practicedSkills === 1 ? " skill practiced" : " skills practiced");
    profileField("avatar").src = character.src;
    profileField("avatar").alt = character.name;
    if (character.tier) profileField("portrait").dataset.tier = character.tier.toLowerCase();
    profileField("rank").textContent = "Account rank: " + character.tier;
    profileField("points").textContent = character.points + (character.points === 1 ? " rank point" : " rank points");
    const progress = profileField("progress");
    progress.hidden = character.nextAt == null;
    if (progress.hidden) {
      profileField("next").textContent = "Highest rank";
    } else {
      const missing = character.nextAt - character.points;
      progress.max = character.nextAt;
      progress.value = character.points;
      profileField("next").textContent = missing + (missing === 1 ? " point to " : " points to ") + character.nextTier;
    }
    const unlock = new Date(character.changeAvailableAt);
    if (unlock > Date.now()) {
      const time = el("time", profileTime.format(unlock));
      time.dateTime = character.changeAvailableAt;
      cooldown.append("Character changes reopen ", time, ".");
      cooldown.hidden = false;
    }
  }

  function profileIssue(field, message = "") {
    profileField(field + "-error").textContent = message;
    if (message) profileField(field).setAttribute("aria-invalid", "true");
    else profileField(field).removeAttribute("aria-invalid");
  }

  function profileError(message = "") {
    profileField("error").textContent = message;
    profileField("error").hidden = !message;
  }

  function setProfileEditing(editing) {
    const user = currentUser();
    profileForm.reset();
    profileFields.forEach((field) => profileIssue(field));
    profileError();
    profileField("status").textContent = "";
    profileField("summary").hidden = editing;
    profileForm.hidden = !editing;
    profileField("password-field").hidden = true;
    profileField("password").disabled = true;
    if (editing && user) {
      profileField("name").value = user.name;
      profileField("email").value = user.email;
      profileField("name").focus();
    }
  }

  function syncProfilePassword() {
    const email = trimAccountText(profileField("email").value);
    const changingEmail = email.toLowerCase() !== currentUser()?.email.toLowerCase();
    profileField("password-field").hidden = !changingEmail;
    profileField("password").disabled = !changingEmail;
    if (!changingEmail) {
      profileField("password").value = "";
      profileIssue("password");
    }
    return changingEmail;
  }

  function resetAccountProfile() {
    profileSave = null;
    setProfileSaving(false);
    profileDialog.close();
    setProfileEditing(false);
    profileField("display-name").textContent = "";
    profileField("address").textContent = "";
    profileField("avatar").removeAttribute("src");
    profileField("avatar").alt = "";
    profileField("character").hidden = true;
    profileField("change-character").hidden = true;
    for (const field of ["rank", "points", "next", "cooldown", "learning-totals", "character-status"]) profileField(field).replaceChildren();
    profileField("cooldown").hidden = true;
    profileField("learning-totals").hidden = true;
    profileField("retry-character").hidden = true;
    profileField("progress").removeAttribute("value");
    profileField("progress").removeAttribute("max");
    delete profileField("portrait").dataset.tier;
  }

  function setProfileSaving(saving) {
    const save = ui["save-account-profile"];
    save.disabled = saving;
    save.textContent = saving ? "Saving…" : "Save account";
    ui["cancel-account-profile"].disabled = saving;
    ui["close-account-profile"].disabled = saving;
    profileFields.forEach((field) => { profileField(field).readOnly = saving; });
  }

  async function saveAccountProfile(event) {
    event.preventDefault();
    const user = currentUser();
    if (profileSave || !user) return;
    profileError();
    const name = trimAccountText(profileField("name").value);
    const email = trimAccountText(profileField("email").value);
    const changingEmail = syncProfilePassword();
    const password = profileField("password").value;
    const errors = {
      name: !name ? "Enter your display name." :
        Array.from(name).length > 60 || /\p{Cc}/u.test(name) ? "Use up to 60 characters without control characters." : "",
      email: !email ? "Enter your sign-in email." : !isAccountEmail(email) ? "Enter a valid email address." : "",
      password: changingEmail && !password ? "Enter your current password." : "",
    };
    profileFields.forEach((field) => profileIssue(field, errors[field]));
    const firstInvalid = profileFields.find((field) => errors[field]);
    if (firstInvalid) return profileField(firstInvalid).focus();
    const payload = { name, email };
    if (changingEmail) payload.current_password = password;
    const operation = {};
    profileSave = operation;
    setProfileSaving(true);
    try {
      const result = await request("/auth/me", "PATCH", payload);
      if (profileSave !== operation || currentUser()?.id !== user.id) return;
      accountUpdated(result.user);
      setProfileEditing(false);
      renderAccountProfile();
      profileField("status").textContent = "Account updated.";
      profileField("title").focus();
    } catch (error) {
      if (profileSave !== operation || error.sessionExpired) return;
      let first;
      for (const field of profileFields) {
        const message = error.fields?.[field === "password" ? "current_password" : field]?.join(" ");
        if (message) {
          profileIssue(field, message);
          first ??= profileField(field);
        }
      }
      if (first) first.focus();
      else profileError(error.message);
    } finally {
      if (profileSave === operation) {
        profileSave = null;
        setProfileSaving(false);
        if (!profileForm.hidden && document.activeElement === document.body) ui["save-account-profile"].focus();
      }
    }
  }

  function updateMode(next, keepEmail = false) {
    const email = keepEmail ? ui["account-email"].value : "";
    mode = next;
    if (mode !== "reset") resetToken = "";
    resetAuthForm();
    ui["account-email"].value = email;
    const fields = activeFields();
    const creating = mode === "register";
    const choosingPassword = creating || mode === "reset";
    ui["account-title"].textContent = switching ? "Switch developer" : forms[mode].title;
    ui["account-submit"].textContent = forms[mode].submit;
    ui["account-submit"].hidden = fields.length === 0;
    ui["account-mode"].textContent = creating ? "Use an existing account" : "Create an account";
    ui["account-mode"].hidden = switching || !(mode === "login" || creating);
    ui["account-forgot"].hidden = switching || !(mode === "login" || mode === "reset");
    ui["account-forgot"].textContent = mode === "reset" ? "Request a new reset link" : "Forgot password?";
    ui["account-back-to-sign-in"].hidden = !(mode === "forgot" || mode === "reset");
    for (const field of authFields) {
      const enabled = fields.includes(field);
      ui["account-" + field + "-field"].hidden = !enabled;
      ui["account-" + field].disabled = !enabled;
      ui["account-" + field].required = enabled;
    }
    ui["account-password"].autocomplete = choosingPassword ? "new-password" : "current-password";
    updateGoalNote();
  }

  function focusAuthForm() {
    const [first] = activeFields();
    (first ? ui["account-" + first] : ui["account-forgot"]).focus();
  }

  function showAuthError(message) {
    ui["account-error"].hidden = false;
    ui["account-error"].textContent = message;
  }

  function showAuthMessage(message = "") {
    ui["account-message"].hidden = !message;
    ui["account-message"].textContent = message;
  }

  function showAccount(goal, creating, switchDeveloper = false) {
    selectedGoal = goal;
    switching = switchDeveloper;
    updateMode(creating ? "register" : "login");
    if (!account.open) account.showModal();
    focusAuthForm();
  }

  function showReset(token) {
    if (submitting) {
      queuedResetToken = token;
      return;
    }
    openResetForm(token);
  }

  function openResetForm(token) {
    closePreview(false);
    selectedGoal = undefined;
    switching = false;
    resetToken = token;
    updateMode("reset");
    if (!account.open) account.showModal();
    if (!resetToken) showAuthError("This password reset link is invalid or expired. Request a new link.");
    focusAuthForm();
  }

  function resetSession() {
    resetAccountProfile();
    selectedGoal = undefined;
    resetToken = "";
    closePreview(false);
    account.close();
    resetAuthForm();
    ui["account-goal-note"].textContent = "";
    ui["map-preview-title"].textContent = "";
    ui["map-preview-content"].replaceChildren();
    ui["map-search"].value = "";
    ui["map-category"].value = "";
    filterDirectory();
  }

  async function submit(event) {
    event.preventDefault();
    if (submitting) return;
    const fields = activeFields();
    if (!fields.length) return;
    submitted = true;
    clearAuthError();
    showAuthMessage();
    let firstInvalid;
    for (const field of fields) {
      const issue = fieldIssue(field);
      showFieldIssue(field, issue);
      if (issue && !firstInvalid) firstInvalid = ui["account-" + field];
    }
    if (firstInvalid) {
      firstInvalid.focus();
      return;
    }

    const serverField = (field) => field === "confirm-password" ? "password_confirmation" : field;
    const credentials = Object.fromEntries(fields.map((field) => {
      const value = ui["account-" + field].value;
      return [serverField(field), field === "email" || field === "name" ? trimAccountText(value) : value];
    }));
    if (mode === "reset") credentials.token = resetToken;
    submitting = true;
    const submitButton = ui["account-submit"];
    const controls = ["account-submit", "account-mode", "close-account", "account-forgot", "account-back-to-sign-in"];
    controls.forEach((id) => { ui[id].disabled = true; });
    authForm.setAttribute("aria-busy", "true");
    submitButton.textContent = forms[mode].waiting;
    fields.forEach((field) => { ui["account-" + field].readOnly = true; });
    try {
      const result = await request(forms[mode].path, "POST", credentials);
      if (mode === "forgot") {
        showAuthMessage(result.message);
      } else if (mode === "reset") {
        resetToken = "";
        passwordReset();
        showAccount(undefined, false);
        showAuthMessage(result.message);
      } else {
        const choice = selectedGoal;
        selectedGoal = undefined;
        resetAuthForm();
        account.close();
        signedIn(result.user, choice?.id);
      }
    } catch (error) {
      if (account.open) {
        if (mode === "reset" && error.fields?.token?.length) {
          openResetForm("");
        } else {
          let firstServerField;
          for (const field of fields) {
            const issues = error.fields?.[serverField(field)];
            if (!issues?.length) continue;
            showFieldIssue(field, issues.join(" "));
            firstServerField ??= ui["account-" + field];
          }
          if (firstServerField) firstServerField.focus();
          else showAuthError(error.message);
        }
      }
    } finally {
      submitting = false;
      controls.forEach((id) => { ui[id].disabled = false; });
      authForm.removeAttribute("aria-busy");
      submitButton.textContent = forms[mode].submit;
      fields.forEach((field) => { ui["account-" + field].readOnly = false; });
      if (queuedResetToken !== undefined) {
        const token = queuedResetToken;
        queuedResetToken = undefined;
        openResetForm(token);
      } else if (account.open) {
        if (submitButton.hidden) focusAuthForm();
        else if (document.activeElement === document.body) submitButton.focus();
      }
    }
  }

  ui["close-map-preview"].addEventListener("click", dismissPreview);
  ui["view-account"].addEventListener("click", () => {
    if (!currentUser() || profileDialog.open) return;
    setProfileEditing(false);
    profileDialog.showModal();
    renderAccountProfile();
    profileField("title").focus();
    refreshCharacter();
  });
  ui["close-account-profile"].addEventListener("click", () => profileDialog.close());
  profileDialog.addEventListener("cancel", (event) => { if (profileSave) event.preventDefault(); });
  profileDialog.addEventListener("close", () => {
    if (!profileDialog.open) setProfileEditing(false);
  });
  ui["edit-account-profile"].addEventListener("click", () => setProfileEditing(true));
  ui["cancel-account-profile"].addEventListener("click", () => {
    setProfileEditing(false);
    ui["edit-account-profile"].focus();
  });
  ui["account-profile-change-character"].addEventListener("click", openCharacter);
  profileField("retry-character").addEventListener("click", () => {
    profileField("title").focus();
    refreshCharacter();
  });
  profileForm.addEventListener("submit", saveAccountProfile);
  for (const field of profileFields) {
    profileField(field).addEventListener("input", () => {
      profileIssue(field);
      profileError();
      if (field === "email") syncProfilePassword();
    });
  }
  picker.addEventListener("cancel", (event) => {
    event.preventDefault();
    dismissPreview();
  });
  ui["save-map-choice"].addEventListener("click", () => {
    const goal = previewGoal;
    if (!goal) return;
    const skills = Array.from(previewSkills, ([id, level]) => ({ id, level }));
    closePreview(false);
    leaveDirectory();
    saveMap(goal.id, skills);
  });
  ui["open-account"].addEventListener("click", () => showAccount(undefined, false));
  ui["switch-developer-account"].addEventListener("click", () => showAccount(undefined, false, true));
  ui["close-account"].addEventListener("click", () => account.close());
  account.addEventListener("cancel", (event) => { if (submitting) event.preventDefault(); });
  account.addEventListener("close", () => {
    if (account.open) return;
    if (selectedGoal && !submitting) abandonPreviewDraft?.();
    selectedGoal = undefined;
    resetToken = "";
    resetAuthForm();
  });
  ui["account-mode"].addEventListener("click", () => {
    updateMode(mode === "register" ? "login" : "register", true);
    focusAuthForm();
  });
  ui["account-forgot"].addEventListener("click", () => {
    updateMode("forgot", mode === "login");
    focusAuthForm();
  });
  ui["account-back-to-sign-in"].addEventListener("click", () => {
    updateMode("login", mode === "forgot");
    focusAuthForm();
  });
  for (const field of authFields) {
    const input = ui["account-" + field];
    input.addEventListener("input", () => {
      if (!submitted) return;
      clearAuthError();
      showFieldIssue(field, fieldIssue(field));
      if (field === "password" && activeFields().includes("confirm-password")) {
        showFieldIssue("confirm-password", fieldIssue("confirm-password"));
      }
    });
  }
  authForm.addEventListener("submit", submit);
  function updateFilters() {
    filterDirectory();
    history.replaceState({ ...history.state, directory: true }, "", directoryUrl());
  }
  window.addEventListener("popstate", () => {
    const params = new URLSearchParams(location.search);
    if (picker.open || location.hash === "#map-directory-title" || history.state?.directory || ["map", "q", "category"].some((key) => params.has(key))) {
      restoreDirectory(true);
    }
  });
  ui["map-search"].addEventListener("input", updateFilters);
  ui["map-category"].addEventListener("change", updateFilters);
  ui["clear-map-filters"].addEventListener("click", () => {
    ui["map-search"].value = "";
    ui["map-category"].value = "";
    updateFilters();
    ui["map-search"].focus();
  });
  ui["retry-map-counts"].addEventListener("click", refreshCounts);
  renderDirectory();
  filterDirectory();
  return { refreshCounts, renderOwned, renderAccountProfile, showAccount, showReset, resetSession, restoreDirectory, leaveDirectory, goal: (id) => goals.get(id) };
}
