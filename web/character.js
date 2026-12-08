export function createCharacterUI({ ui, request, switchDeveloper, signOut, announce, onSaved, onIdentity }) {
  const dialog = ui["character-picker"];
  const form = ui["character-form"];
  const choices = ui["character-choices"];
  const status = ui["character-status"];
  const confirm = ui["confirm-character"];
  let data;
  let selected;
  let continuation;
  let loadError;
  let saveError;
  let requestId = 0;
  let loading = false;
  let saving = false;
  let accountBusy = false;
  let refreshAfterSave = false;
  let unlockTimer;
  let opener;

  function waitingForUnlock() {
    return Date.parse(data?.change_available_at) > Date.now();
  }

  function scheduleUnlock() {
    clearTimeout(unlockTimer);
    if (!waitingForUnlock()) return;
    unlockTimer = setTimeout(() => {
      renderControls();
      onIdentity?.();
      scheduleUnlock();
    }, Math.max(1, Date.parse(data.change_available_at) - Date.now()));
  }

  function portraitPath(choice) {
    const path = data.rank.veteran_uniform ? choice.veteran_portrait : choice.portrait;
    if (/^\/characters\/[a-z0-9-]+\.webp$/.test(path)) return path;
    return "/characters/" + encodeURIComponent(choice.id) + ".webp";
  }

  function identity() {
    const choice = data?.choices.find(({ id }) => id === data.selected_id);
    if (choice) return {
      src: portraitPath(choice),
      name: choice.archetype + ", " + choice.variant,
      tier: data.rank.tier,
      points: data.rank.points,
      nextTier: data.rank.next_tier,
      nextAt: data.rank.next_at,
      savedRoutes: data.progress?.saved_routes,
      practicedSkills: data.progress?.practiced_skills,
      changeAvailableAt: data.change_available_at,
    };
  }

  function renderIdentity() {
    const avatar = ui["character-avatar"];
    const portrait = ui["character-avatar-frame"];
    const rank = ui["character-rank"];
    const choice = identity();
    portrait.hidden = !choice;
    rank.hidden = !choice;
    ui["open-character-picker"].hidden = !choice;
    if (choice) {
      avatar.src = choice.src;
      avatar.alt = choice.name;
      portrait.dataset.tier = data.rank.tier.toLowerCase();
      rank.textContent = "Account rank: " + data.rank.tier;
    } else {
      avatar.removeAttribute("src");
      avatar.alt = "";
      delete portrait.dataset.tier;
      rank.textContent = "";
    }
    onIdentity?.();
  }

  function renderSelection() {
    const summary = ui["character-selection-summary"];
    const image = ui["character-selection-image"];
    const progress = ui["character-rank-progress"];
    const choice = data?.choices.find(({ id }) => id === selected);
    summary.hidden = !choice;
    if (!choice) {
      image.removeAttribute("src");
      image.alt = "";
      ui["character-selection-tier"].textContent = "";
      ui["character-points"].textContent = "";
      ui["character-next-rank"].textContent = "";
      delete ui["character-selection-portrait"].dataset.tier;
      progress.removeAttribute("max");
      progress.removeAttribute("value");
      progress.removeAttribute("aria-label");
      return;
    }
    const rank = data.rank;
    const highest = rank.next_at === null;
    image.src = portraitPath(choice);
    image.alt = choice.archetype + ", " + choice.variant;
    ui["character-selection-portrait"].dataset.tier = rank.tier.toLowerCase();
    ui["character-selection-tier"].textContent = "Account rank: " + rank.tier;
    ui["character-points"].textContent = rank.points + (rank.points === 1 ? " rank point" : " rank points");
    progress.hidden = highest;
    if (!highest) {
      progress.max = rank.next_at;
      progress.value = rank.points;
      progress.setAttribute("aria-label", "Progress to " + rank.next_tier);
    }
    if (highest) {
      ui["character-next-rank"].textContent = "Highest rank";
    } else {
      const missing = rank.next_at - rank.points;
      ui["character-next-rank"].textContent = missing + (missing === 1 ? " point to " : " points to ") + rank.next_tier;
    }
  }

  function available() {
    return Boolean(data?.selected_id);
  }

  function loadStatus() {
    if (loading) return "loading";
    if (loadError) return "error";
    return data ? "ready" : "idle";
  }

  function renderControls() {
    const waitingForChoices = loading && !data;
    const locked = waitingForUnlock();
    confirm.disabled = !selected || saving || waitingForChoices || accountBusy || (locked && selected !== data.selected_id);
    const hintTime = dialog.querySelector("#character-cooldown");
    hintTime.hidden = !data;
    hintTime.textContent = locked
      ? "You can change your character on " + new Date(data.change_available_at).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" }) + "."
      : "Choosing a new character starts a 48-hour wait before your next change.";
    choices.disabled = saving || waitingForChoices || accountBusy;
    ui["close-character"].hidden = Boolean(continuation);
    ui["close-character"].disabled = saving;
    ui["switch-character-account"].hidden = !continuation;
    ui["character-sign-out"].hidden = !continuation;
    ui["switch-character-account"].disabled = saving || accountBusy;
    ui["character-sign-out"].disabled = saving || accountBusy;
    ui["retry-character"].hidden = !loadError;
    ui["retry-character"].disabled = loading;
    ui["use-saved-character"].hidden = !continuation || !available();
    ui["use-saved-character"].disabled = saving || accountBusy;
    const hint = ui["character-pending-map"];
    hint.hidden = !continuation?.goalName;
    hint.textContent = continuation?.goalName
      ? "After you confirm, set your starting skills for " + continuation.goalName + "."
      : "";
    if (hint.hidden) dialog.removeAttribute("aria-describedby");
    else dialog.setAttribute("aria-describedby", hint.id);
  }

  function setAccountBusy(value) {
    accountBusy = value;
    renderControls();
  }

  function renderChoices() {
    choices.querySelectorAll(".character-option").forEach((option) => option.remove());
    for (const choice of data?.choices || []) {
      const option = document.createElement("label");
      option.className = "character-option";
      const input = document.createElement("input");
      input.type = "radio";
      input.name = "character";
      input.value = choice.id;
      input.checked = selected === choice.id;
      input.required = true;
      const frame = document.createElement("span");
      frame.className = "character-portrait";
      frame.dataset.tier = data.rank.tier.toLowerCase();
      const image = document.createElement("img");
      image.src = portraitPath(choice);
      image.alt = "";
      frame.append(image);
      const name = document.createElement("span");
      name.className = "character-tile-name";
      name.textContent = choice.archetype + " — " + choice.variant;
      option.append(input, frame, name);
      choices.append(option);
    }
  }

  function open() {
    if (dialog.open) return;
    opener = document.activeElement;
    selected = data?.selected_id || null;
    saveError = undefined;
    ui["character-title"].textContent = continuation ? "Choose your character" : "Change character";
    renderChoices();
    renderControls();
    renderSelection();
    status.textContent = loadError || (loading ? "Loading characters…" : "");
    dialog.showModal();
    const first = choices.querySelector("input:checked") || choices.querySelector("input");
    (first || ui["retry-character"]).focus();
  }

  function resume() {
    const next = continuation?.next;
    if (!next) return;
    continuation = undefined;
    renderControls();
    dialog.close();
    next();
  }

  async function refresh() {
    if (saving) {
      refreshAfterSave = true;
      return;
    }
    const id = ++requestId;
    const retrying = document.activeElement === ui["retry-character"];
    let preserveDraft = false;
    loading = true;
    loadError = undefined;
    onIdentity?.();
    if (dialog.open) {
      status.textContent = data ? "Refreshing account rank…" : "Loading characters…";
      renderControls();
    }
    try {
      const result = await request("/character");
      if (id !== requestId) return;
      preserveDraft = dialog.open && selected !== (data?.selected_id || null);
      data = result;
      scheduleUnlock();
      if (dialog.open && !preserveDraft) selected = result.selected_id;
    } catch (error) {
      if (id !== requestId || error.sessionExpired) return;
      loadError = "Could not load your character. Try again.";
    } finally {
      if (id === requestId) {
        loading = false;
        renderIdentity();
        if (continuation && available() && !preserveDraft && !loadError) {
          resume();
        } else if (continuation || dialog.open) {
          if (!dialog.open) open();
          else {
            const focusedChoice = document.activeElement?.name === "character"
              ? document.activeElement.value
              : undefined;
            renderChoices();
            renderControls();
            renderSelection();
            status.textContent = saveError || loadError || "";
            const focusTarget = focusedChoice
              ? [...choices.querySelectorAll("input")].find(({ value }) => value === focusedChoice)
              : retrying ? choices.querySelector("input") || ui["retry-character"] : undefined;
            focusTarget?.focus({ preventScroll: true });
          }
        }
      }
    }
  }

  function requireCharacter(next, goalName) {
    if (available()) {
      next();
      return;
    }
    continuation = { next, goalName };
    renderControls();
    if (data || loadError) open();
    else if (!loading) refresh();
  }

  function reset() {
    requestId++;
    clearTimeout(unlockTimer);
    data = undefined;
    selected = undefined;
    continuation = undefined;
    loadError = undefined;
    saveError = undefined;
    loading = false;
    saving = false;
    refreshAfterSave = false;
    dialog.close();
    choices.querySelectorAll(".character-option").forEach((option) => option.remove());
    status.textContent = "";
    renderIdentity();
    renderSelection();
    renderControls();
  }

  choices.addEventListener("change", (event) => {
    selected = event.target.value;
    saveError = undefined;
    if (!loading) status.textContent = loadError || "";
    renderControls();
    renderSelection();
  });
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    if (confirm.disabled) return;
    const id = ++requestId;
    loading = false;
    saving = true;
    saveError = undefined;
    status.textContent = "Saving your character…";
    renderControls();
    try {
      const result = await request("/character", "PUT", { character_id: selected });
      if (id !== requestId) return;
      data = result;
      scheduleUnlock();
      renderIdentity();
      onSaved();
      announce("Character saved.");
      if (continuation) resume();
      else {
        dialog.close();
        if (opener?.isConnected) opener.focus();
      }
    } catch (error) {
      if (id === requestId && !error.sessionExpired) {
        saveError = error instanceof TypeError
          ? "Could not confirm your character was saved. Try again."
          : error.message;
        status.textContent = saveError;
        if (error.status === 409) refreshAfterSave = true;
      }
    } finally {
      if (id === requestId) {
        saving = false;
        renderControls();
        if (dialog.open && document.activeElement === document.body) confirm.focus();
        if (refreshAfterSave) {
          refreshAfterSave = false;
          refresh();
        }
      }
    }
  });
  dialog.addEventListener("cancel", (event) => {
    if (continuation || saving) event.preventDefault();
  });
  dialog.addEventListener("close", () => {
    if (dialog.open) return;
    selected = undefined;
    saveError = undefined;
    status.textContent = "";
    choices.querySelectorAll(".character-option").forEach((option) => option.remove());
    renderSelection();
  });
  ui["open-character-picker"].addEventListener("click", open);
  ui["close-character"].addEventListener("click", () => dialog.close());
  ui["use-saved-character"].addEventListener("click", resume);
  ui["retry-character"].addEventListener("click", refresh);
  ui["switch-character-account"].addEventListener("click", switchDeveloper);
  ui["character-sign-out"].addEventListener("click", signOut);

  return { available, identity, loadStatus, requireCharacter, refresh, reset, setAccountBusy, openPicker: open };
}
