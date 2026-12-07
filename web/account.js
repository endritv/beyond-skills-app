export function createAccountUI({ ui, catalog, skillNames, request, saveMap, signedIn, openRoute, renderCredentials }) {
  const cards = new Map();
  const groups = [];
  const goals = new Map(catalog.goals.map((goal) => [goal.id, goal]));
  let counts = new Map();
  let countRequest = 0;
  let selectedGoal;
  let register = false;
  let switching = false;
  let submitting = false;
  const picker = ui["map-preview"];
  const account = ui["account-dialog"];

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

  function showPreview(goal) {
    selectedGoal = goal;
    ui["map-preview-title"].textContent = goal.name;
    const credentials = el("div");
    ui["map-preview-content"].replaceChildren(
      el("p", labelCount(goal.id), "map-preview-count"),
      el("p", goal.description, "map-preview-description"),
      el("h3", "Target skills"),
      targetList(goal),
      credentials,
    );
    renderCredentials(credentials, goal.id, false);
    picker.showModal();
    ui["save-map-choice"].focus();
  }

  function renderDirectory() {
    const grouped = new Map();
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
        const explore = button("Explore " + goal.name, () => showPreview(goal), "quiet");
        card.dataset.goal = goal.id;
        card.append(el("h4", goal.name), count, el("p", goal.description, "map-description"), targetList(goal), explore);
        grid.append(card);
        const terms = [goal.name, goal.description, ...goal.targets.map((id) => skillNames.get(id))];
        cards.set(goal.id, { card, count, search: terms.join(" ").toLowerCase() });
      }
      section.append(name, grid);
      ui["map-directory-content"].append(section);
      groups.push({ category, section, ids: items.map((goal) => goal.id) });
    }
  }

  function filterDirectory() {
    const query = ui["map-search"].value.trim().toLowerCase();
    const category = ui["map-category"].value;
    let visible = 0;
    for (const group of groups) {
      const enabled = !category || group.category === category;
      let groupCount = 0;
      for (const id of group.ids) {
        const { card, search } = cards.get(id);
        card.hidden = !enabled || !search.includes(query);
        if (!card.hidden) groupCount++;
      }
      group.section.hidden = groupCount === 0;
      visible += groupCount;
    }
    ui["map-results-status"].textContent = visible
      ? visible + (visible === 1 ? " map" : " maps")
      : "No maps match. Try a different skill or category.";
    ui["clear-map-filters"].hidden = Boolean(visible);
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
    if (picker.open && selectedGoal) {
      picker.querySelector(".map-preview-count").textContent = labelCount(selectedGoal.id);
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

  function updateMode(creating) {
    register = creating;
    const title = creating ? "Create account" : "Sign in";
    ui["account-title"].textContent = switching ? "Switch developer" : title;
    ui["account-submit"].textContent = title;
    ui["account-mode"].textContent = creating ? "Use an existing account" : "Create an account";
    ui["account-mode"].hidden = switching;
    ui["account-name-field"].hidden = !creating;
    ui["account-name"].required = creating;
    ui["account-password"].autocomplete = creating ? "new-password" : "current-password";
    if (creating) ui["account-password"].minLength = 12;
    else ui["account-password"].removeAttribute("minlength");
    clearAuthError();
  }

  function showAccount(goal, creating, switchDeveloper = false) {
    selectedGoal = goal;
    switching = switchDeveloper;
    ui["account-form"].reset();
    updateMode(creating);
    ui["account-goal-note"].hidden = !goal && !switching;
    ui["account-goal-note"].textContent = switching
      ? "Sign in with the other developer’s email and password."
      : goal ? "Continue to " + goal.name + " after signing in." : "";
    account.showModal();
    ui[creating ? "account-name" : "account-email"].focus();
  }

  function resetSession() {
    selectedGoal = undefined;
    picker.close();
    account.close();
    ui["account-form"].reset();
    clearAuthError();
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
    submitting = true;
    const submitButton = ui["account-submit"];
    const modeButton = ui["account-mode"];
    submitButton.disabled = true;
    modeButton.disabled = true;
    ui["close-account"].disabled = true;
    clearAuthError();
    const credentials = {
      email: ui["account-email"].value.trim(),
      password: ui["account-password"].value,
    };
    if (register) credentials.name = ui["account-name"].value.trim();
    try {
      const result = await request(register ? "/auth/register" : "/auth/login", "POST", credentials);
      const choice = selectedGoal;
      account.close();
      signedIn(result.user, choice?.id);
    } catch (error) {
      ui["account-error"].textContent = error.message;
      ui["account-error"].hidden = false;
    } finally {
      submitting = false;
      submitButton.disabled = false;
      modeButton.disabled = false;
      ui["close-account"].disabled = false;
    }
  }

  ui["close-map-preview"].addEventListener("click", () => picker.close());
  ui["save-map-choice"].addEventListener("click", () => {
    const goal = selectedGoal;
    picker.close();
    saveMap(goal.id);
  });
  ui["open-account"].addEventListener("click", () => showAccount(undefined, false));
  ui["switch-developer-account"].addEventListener("click", () => showAccount(undefined, false, true));
  ui["close-account"].addEventListener("click", () => account.close());
  account.addEventListener("cancel", (event) => { if (submitting) event.preventDefault(); });
  account.addEventListener("close", () => ui["account-form"].reset());
  ui["account-mode"].addEventListener("click", () => {
    updateMode(!register);
    ui[register ? "account-name" : "account-email"].focus();
  });
  ui["account-form"].addEventListener("submit", submit);
  ui["map-search"].addEventListener("input", filterDirectory);
  ui["map-category"].addEventListener("change", filterDirectory);
  ui["clear-map-filters"].addEventListener("click", () => {
    ui["map-search"].value = "";
    ui["map-category"].value = "";
    filterDirectory();
    ui["map-search"].focus();
  });
  ui["retry-map-counts"].addEventListener("click", refreshCounts);
  renderDirectory();
  filterDirectory();
  return { refreshCounts, renderOwned, showAccount, resetSession, goal: (id) => goals.get(id) };
}
