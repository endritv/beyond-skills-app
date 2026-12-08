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

export function createAccountUI({ ui, catalog, skillNames, request, saveMap, signedIn, openRoute, openDirectory, renderCredentials }) {
  const cards = new Map();
  const groups = [];
  const goals = new Map(catalog.goals.map((goal) => [goal.id, goal]));
  let counts = new Map();
  let countRequest = 0;
  let selectedGoal;
  let previewGoal;
  let register = false;
  let switching = false;
  let submitting = false;
  const picker = ui["map-preview"];
  const account = ui["account-dialog"];
  const authForm = ui["account-form"];
  const authFields = ["name", "email", "password", "confirm-password"];
  const editedFields = new Set();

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
    ui["map-preview-title"].textContent = goal.name;
    const credentials = el("div");
    const share = el("a", "Map preview link", "button button-quiet");
    share.href = directoryUrl(goal.id, new URL(location.pathname, location.origin));
    share.target = "_blank";
    share.rel = "noopener";
    ui["map-preview-content"].replaceChildren(
      el("p", labelCount(goal.id), "map-preview-count"),
      el("p", goal.description, "map-preview-description"),
      el("h3", "Target skills"),
      targetList(goal),
      share,
      credentials,
    );
    renderCredentials(credentials, goal.id, false);
    if (!picker.open) picker.showModal();
    ui["save-map-choice"].focus();
  }

  function closePreview(returnToOpener) {
    const goalId = previewGoal?.id;
    if (picker.open) picker.close();
    previewGoal = undefined;
    if (!returnToOpener) return;
    const opener = cards.get(history.state?.opener || goalId);
    (opener && !opener.card.hidden ? opener.explore : ui["map-search"]).focus();
  }

  function restoreDirectory(fromHistory = false) {
    const params = new URLSearchParams(location.search);
    const hasPublicUrl = ["map", "q", "category"].some((key) => params.has(key));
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
      closePreview(fromHistory);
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
    if (!history.state?.directory && !["map", "q", "category"].some((key) => url.searchParams.has(key))) return;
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
    content.replaceChildren();
    if (!user) return;
    if (state === "loading") content.append(el("p", "Loading saved maps…"));
    else if (state === "error") content.append(el("p", "Could not load saved maps. Use Saved routes to try again."));
    else if (!roster.length) content.append(el("p", "Explore a map and save it here."));
    else {
      const list = el("ul", "", "saved-map-list");
      for (const [index, profile] of roster.entries()) {
        const goalName = goals.get(profile.goal_id)?.name || profile.goal_id;
        const route = el("li");
        const open = button("Open " + goalName, () => openRoute(profile.id));
        const description = el("span", profile.label, "saved-route-name");
        description.id = "saved-route-name-" + index;
        open.setAttribute("aria-describedby", description.id);
        route.append(open, description);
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
    return register ? authFields : ["email", "password"];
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
      if (register) {
        const length = Array.from(value).length;
        if (length < 12 || length > 128) return "Use a password of 12 to 128 characters.";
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
    editedFields.clear();
    for (const field of authFields) {
      ui["account-" + field].value = "";
      showFieldIssue(field, "");
    }
    clearAuthError();
  }

  function updateGoalNote() {
    const note = ui["account-goal-note"];
    note.hidden = !selectedGoal && !switching;
    note.textContent = switching
      ? "Sign in with the other developer’s email and password."
      : selectedGoal ? "Continue to " + selectedGoal.name + (register ? " after creating your account." : " after signing in.") : "";
  }

  function updateMode(creating) {
    register = creating;
    const title = creating ? "Create account" : "Sign in";
    ui["account-title"].textContent = switching ? "Switch developer" : title;
    ui["account-submit"].textContent = title;
    ui["account-mode"].textContent = creating ? "Use an existing account" : "Create an account";
    ui["account-mode"].hidden = switching;
    for (const field of ["name", "confirm-password"]) {
      ui["account-" + field + "-field"].hidden = !creating;
      ui["account-" + field].disabled = !creating;
      ui["account-" + field].required = creating;
    }
    ui["account-password"].autocomplete = creating ? "new-password" : "current-password";
    ui["account-password-hint"].hidden = !creating;
    ui["account-password"].setAttribute("aria-describedby", creating ? "account-password-hint account-password-error" : "account-password-error");
    resetAuthForm();
    updateGoalNote();
  }

  function showAccount(goal, creating, switchDeveloper = false) {
    selectedGoal = goal;
    switching = switchDeveloper;
    updateMode(creating);
    account.showModal();
    ui[creating ? "account-name" : "account-email"].focus();
  }

  function resetSession() {
    selectedGoal = undefined;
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
    clearAuthError();
    const fields = activeFields();
    let firstInvalid;
    for (const field of fields) {
      editedFields.add(field);
      const issue = fieldIssue(field);
      showFieldIssue(field, issue);
      if (issue && !firstInvalid) firstInvalid = ui["account-" + field];
    }
    if (firstInvalid) {
      firstInvalid.focus();
      return;
    }

    const credentials = {
      email: trimAccountText(ui["account-email"].value),
      password: ui["account-password"].value,
    };
    if (register) credentials.name = trimAccountText(ui["account-name"].value);
    submitting = true;
    const submitButton = ui["account-submit"];
    const modeButton = ui["account-mode"];
    submitButton.disabled = true;
    modeButton.disabled = true;
    ui["close-account"].disabled = true;
    authForm.setAttribute("aria-busy", "true");
    submitButton.textContent = register ? "Creating account…" : "Signing in…";
    fields.forEach((field) => { ui["account-" + field].readOnly = true; });
    try {
      const result = await request(register ? "/auth/register" : "/auth/login", "POST", credentials);
      const choice = selectedGoal;
      resetAuthForm();
      account.close();
      signedIn(result.user, choice?.id);
    } catch (error) {
      if (account.open) {
        ui["account-error"].hidden = false;
        ui["account-error"].textContent = error.message;
      }
    } finally {
      submitting = false;
      submitButton.disabled = false;
      modeButton.disabled = false;
      ui["close-account"].disabled = false;
      authForm.removeAttribute("aria-busy");
      submitButton.textContent = register ? "Create account" : "Sign in";
      fields.forEach((field) => { ui["account-" + field].readOnly = false; });
    }
  }

  ui["close-map-preview"].addEventListener("click", dismissPreview);
  picker.addEventListener("cancel", (event) => {
    event.preventDefault();
    dismissPreview();
  });
  ui["save-map-choice"].addEventListener("click", () => {
    const goal = previewGoal;
    if (!goal) return;
    closePreview(false);
    leaveDirectory();
    saveMap(goal.id);
  });
  ui["open-account"].addEventListener("click", () => showAccount(undefined, false));
  ui["switch-developer-account"].addEventListener("click", () => showAccount(undefined, false, true));
  ui["close-account"].addEventListener("click", () => account.close());
  account.addEventListener("cancel", (event) => { if (submitting) event.preventDefault(); });
  account.addEventListener("close", resetAuthForm);
  ui["account-mode"].addEventListener("click", () => {
    const email = ui["account-email"].value;
    updateMode(!register);
    ui["account-email"].value = email;
    ui[register ? "account-name" : "account-email"].focus();
  });
  for (const field of authFields) {
    const input = ui["account-" + field];
    input.addEventListener("blur", () => {
      if (submitting || !account.open || !activeFields().includes(field)) return;
      editedFields.add(field);
      showFieldIssue(field, fieldIssue(field));
    });
    input.addEventListener("input", () => {
      clearAuthError();
      if (field === "confirm-password" && input.value && input.value.length >= ui["account-password"].value.length) {
        editedFields.add(field);
      }
      if (editedFields.has(field)) showFieldIssue(field, fieldIssue(field));
      if (register && field === "password" && editedFields.has("confirm-password")) {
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
    if (picker.open || history.state?.directory || ["map", "q", "category"].some((key) => params.has(key))) {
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
  return { refreshCounts, renderOwned, showAccount, resetSession, restoreDirectory, leaveDirectory, goal: (id) => goals.get(id) };
}
