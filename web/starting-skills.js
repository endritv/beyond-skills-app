export function createStartingSkills({ ui, el, levels, skillNames, request, currentDraft, savedRoutes, apply, announce }) {
  const panel = ui["skill-import"];
  const source = ui["skill-source"];
  const options = ui["import-options"];
  const status = ui["import-status"];
  const confirm = ui["apply-skills"];
  const retry = ui["retry-skills"];
  let editor;
  let routesKey;
  let previewKey;
  let revision = 0;
  let ratings = [];
  let selected = new Set();
  let selectionSource;

  function clearPreview(keepSelection = false) {
    revision++;
    previewKey = undefined;
    ratings = [];
    if (!keepSelection) {
      selected.clear();
      selectionSource = undefined;
    }
    options.replaceChildren();
    confirm.hidden = true;
    retry.hidden = true;
    status.textContent = "";
  }

  function updateButton() {
    confirm.disabled = !selected.size;
  }

  function paint() {
    const known = new Set(editor.skills.map(({ id }) => id));
    const coverage = {
      met: "Meets this route’s requirement",
      needs_practice: "More practice needed on this route",
      outside_route: "Outside this route",
    };
    options.replaceChildren(...ratings.map(({ id, level, coverage: match }) => {
      const input = el("input", { type: "checkbox", value: id });
      if (known.has(id)) selected.delete(id);
      input.disabled = known.has(id);
      input.checked = selected.has(id);
      input.addEventListener("change", () => {
        if (input.checked) selected.add(id);
        else selected.delete(id);
        updateButton();
      });
      return el("label", {}, input, el("span", {}, skillNames.get(id) + " · " + levels[level - 1],
        el("small", {}, input.disabled ? "Already in your starting skills" : coverage[match])));
    }));
    confirm.hidden = !ratings.length;
    updateButton();
  }

  function refresh() {
    const draft = currentDraft();
    const routes = draft ? savedRoutes() : [];
    if (draft !== editor || !routes.length) {
      clearPreview();
      source.replaceChildren();
      routesKey = undefined;
      panel.open = false;
      editor = draft;
    }
    panel.hidden = !draft || !routes.length;
    if (panel.hidden) return;
    const key = JSON.stringify(routes);
    if (key !== routesKey) {
      routesKey = key;
      const previous = source.value;
      source.replaceChildren(el("option", { value: "" }, "Choose a saved route"),
        ...routes.map(({ id, title }) => el("option", { value: id }, title)));
      source.value = routes.some(({ id }) => id === previous) ? previous : "";
    }
    if (!source.value) {
      clearPreview();
      return;
    }
    const destination = { goal_id: ui.goal.value, added: draft.added, excluded: draft.excluded };
    const keyForPreview = JSON.stringify([source.value, destination]);
    if (previewKey === keyForPreview) {
      if (ratings.length) paint();
      return;
    }
    const sourceId = source.value;
    clearPreview(selectionSource === sourceId);
    previewKey = keyForPreview;
    const ticket = revision;
    const isCurrent = () => ticket === revision && currentDraft() === draft;
    status.textContent = "Loading starting skills…";
    request("/profiles/" + encodeURIComponent(sourceId) + "/starting-skills", "POST", destination)
      .then(({ skills }) => {
        if (!isCurrent()) return;
        ratings = skills;
        const ids = skills.map(({ id }) => id);
        selected = new Set(selectionSource === sourceId ? ids.filter((id) => selected.has(id)) : ids);
        selectionSource = sourceId;
        status.textContent = skills.length
          ? "Choose which ratings to use. You can edit them before building your route."
          : "This route has no starting skills to copy.";
        paint();
      })
      .catch((error) => {
        if (!isCurrent() || error.sessionExpired) return;
        status.textContent = "Could not load these starting skills.";
        retry.hidden = false;
      });
  }

  source.addEventListener("change", refresh);
  retry.addEventListener("click", () => {
    previewKey = undefined;
    refresh();
  });
  confirm.addEventListener("click", () => {
    if (currentDraft() !== editor || !selected.size) return;
    const skills = ratings.filter(({ id }) => selected.has(id)).map(({ id, level }) => ({ id, level }));
    apply(skills);
    source.value = "";
    clearPreview();
    panel.open = false;
    panel.querySelector("summary").focus();
    announce(skills.length === 1 ? "Added one starting skill." : "Added " + skills.length + " starting skills.");
  });
  return { refresh };
}
