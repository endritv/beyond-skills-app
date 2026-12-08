function element(tag, text) {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  return node;
}

function status(text) {
  const node = element("p", text);
  node.setAttribute("role", "status");
  return node;
}

function externalLink(text, url) {
  const link = element("a", text);
  link.href = url;
  link.target = "_blank";
  link.rel = "noopener noreferrer";
  return link;
}

async function fetchLearning(url, options = {}) {
  const headers = { Accept: "application/json" };
  if (options.method) headers["X-Switchyard-Request"] = "1";
  if (options.body) {
    headers["Content-Type"] = "application/json";
  }
  const response = await fetch(url, { ...options, headers });
  if (!response.ok) {
    const error = await response.json().catch(() => ({}));
    throw new Error(error.error || "Learning progress is unavailable.");
  }
  return response.json();
}

function knowledgeForm(question, evidence, endpoint, fetchJson, onEvidence) {
  const form = element("form");
  const answers = element("fieldset");
  answers.append(element("legend", question.prompt));
  question.choices.forEach((choice, index) => {
    const label = element("label");
    const input = element("input");
    input.type = "radio";
    input.name = "knowledge-answer";
    input.value = index;
    input.required = true;
    label.append(input, document.createTextNode(choice));
    answers.append(label);
  });
  const submit = element("button", "Check answer");
  submit.type = "submit";
  const feedback = status("");
  form.append(answers, submit, feedback);
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    const choice = new FormData(form).get("knowledge-answer");
    if (choice === null || submit.disabled) return;
    submit.disabled = true;
    answers.disabled = true;
    try {
      const result = await fetchJson(endpoint, {
        method: "POST",
        body: JSON.stringify({ choice: Number(choice) }),
      });
      const prefix = result.correct ? "Correct." : "Try again.";
      feedback.textContent = prefix + " " + result.feedback;
      evidence.textContent = evidenceText(result.evidence);
      onEvidence(result.evidence, submit);
    } catch (error) {
      feedback.textContent = error.message;
    } finally {
      submit.disabled = false;
      answers.disabled = false;
    }
  });
  return form;
}

function missedCheckPractice(resource, requestPractice, isCurrent) {
  const panel = element("div");
  panel.hidden = true;
  const button = element("button", "Get practice for this check");
  button.type = "button";
  const feedback = status("");
  const result = element("div");
  panel.append(button, feedback, result);
  let requestId = 0;

  function syncEvidence(evidence) {
    panel.hidden = !evidence?.attempts || evidence.passed;
    requestId++;
    button.disabled = false;
    feedback.textContent = "";
    result.replaceChildren();
  }

  button.addEventListener("click", async () => {
    if (panel.hidden || button.disabled || !isCurrent()) return;
    const id = ++requestId;
    const hadFocus = document.activeElement === button;
    const active = () => id === requestId && !panel.hidden && isCurrent();
    button.disabled = true;
    feedback.textContent = "Getting practice for this check…";
    result.replaceChildren();
    try {
      const advice = await requestPractice();
      if (!active()) return;
      const heading = element("h4", advice.source === "model" ? "Coached practice" : "Built-in practice");
      heading.tabIndex = -1;
      result.append(heading);
      if (advice.source === "fallback") {
        result.append(element("p", "The local coach didn’t return an exercise. Use this practice instead."));
      }
      const review = element("p");
      review.append(externalLink("Review " + resource.title, resource.url));
      result.append(
        element("p", advice.exercise),
        element("h5", "How to check your work"),
        element("p", advice.check),
        review,
      );
      feedback.textContent = "Practice ready.";
      if (hadFocus && document.activeElement === document.body) heading.focus();
    } catch (error) {
      if (active()) feedback.textContent = "Could not get practice. " + error.message;
    } finally {
      if (active()) {
        button.disabled = false;
        if (hadFocus && !result.childElementCount && document.activeElement === document.body) button.focus();
      }
    }
  });
  return { panel, syncEvidence };
}

function evidenceText(evidence) {
  if (!evidence) return "Knowledge check: sign in to save your result";
  const outcome = evidence.passed ? "Passed" : "Not passed yet";
  const label = evidence.attempts === 1 ? "attempt" : "attempts";
  return "Knowledge check: " + outcome + " (" + evidence.attempts + " " + label + ")";
}

function proficiencyMeter(selfRatedLevel) {
  const labels = ["Not recorded", "Familiar", "Working", "Confident"];
  const value = Number.isInteger(selfRatedLevel) && labels[selfRatedLevel] ? selfRatedLevel : 0;
  const level = labels[value];
  const item = element("li", "Self-rating: " + level + " (" + value + " of 3)");
  const meter = element("meter");
  meter.className = "learning-meter";
  meter.min = 0;
  meter.max = 3;
  meter.value = value;
  meter.setAttribute("aria-label", "Self-rated proficiency");
  meter.setAttribute("aria-valuetext", level + ", " + value + " of 3");
  item.append(document.createElement("br"), meter);
  return item;
}

export async function renderSkillLearning(
  container,
  skillId,
  {
    authenticated = false, fetchJson = fetchLearning, practiceDone = false, selfRatedLevel = null,
    requestPractice, completePractice, onPassed, isCurrent = () => container.isConnected,
  } = {},
) {
  container.classList.add("learning-panel");
  const heading = element("h3", "Learning resources");
  const content = status("Loading learning material…");
  container.replaceChildren(heading, content);
  if (skillId === null || skillId === undefined) {
    content.textContent = "Select a station to see learning material.";
    return;
  }
  const summary = element("ul");
  summary.append(proficiencyMeter(selfRatedLevel));
  content.before(summary);
  const endpoint = "/api/learning/skills/" + encodeURIComponent(skillId);
  try {
    const result = await fetchJson(endpoint);
    const section = element("div");
    if (!result.lesson) {
      section.append(element("p", "No curated material is available for this station."));
      content.replaceWith(section);
      return;
    }
    const { resource, question } = result.lesson;
    const reading = element("p");
    reading.append(externalLink(resource.title + " · " + resource.publisher, resource.url));
    section.append(reading);
    if (question) {
      const evidence = element("li", evidenceText(authenticated ? result.evidence : null));
      summary.append(evidence);
      if (authenticated) {
        const guide = element("p", "Pass the check to record it in your skill journal.");
        section.append(guide);
        const practice = requestPractice ? missedCheckPractice(resource, requestPractice, isCurrent) : null;
        const handoff = element("div");
        handoff.className = "practice-handoff";
        const message = element("p", practiceDone
          ? "Your practice is already recorded for this station."
          : "Check passed and recorded in your skill journal. Mark practice done when you finish the exercise.");
        handoff.append(message);
        const complete = completePractice?.();
        if (complete) handoff.append(complete);
        let passed = false;
        const update = (saved, submit) => {
          if (submit && saved?.passed) onPassed?.();
          if (!isCurrent()) return;
          practice?.syncEvidence(saved);
          const justPassed = !passed && Boolean(saved?.passed);
          passed = Boolean(saved?.passed);
          guide.hidden = passed;
          evidence.classList.toggle("knowledge-stamp", passed);
          handoff.hidden = !passed;
          if (submit && justPassed && document.activeElement === document.body) {
            (complete && !complete.disabled ? complete : message).focus();
          }
        };
        message.tabIndex = -1;
        section.append(knowledgeForm(question, evidence, endpoint + "/attempt", fetchJson, update), handoff);
        if (practice) section.append(practice.panel);
        update(result.evidence);
      }
    }
    content.replaceWith(section);
  } catch (error) {
    content.textContent = error.message;
  }
}

function credentialCard(track, skills) {
  const card = element("article");
  const heading = element("h4", track.name);
  const reading = element("p");
  const issuer = element("p", track.issuer);
  const link = externalLink("Credential page for " + track.name, track.url);
  reading.append(link);
  card.append(heading, issuer);
  if (skills?.length) card.append(element("p", "On this route: " + skills.join(", ")));
  card.append(reading);
  return { card, heading, issuer, link };
}

function trackPanel(track, fetchJson, onRemoved, skills) {
  const { card, heading, issuer, link } = credentialCard(track, skills);
  const checklist = element("fieldset");
  checklist.append(element("legend", "Preparation milestones"));
  const award = element("fieldset");
  award.append(element("legend", "Self-reported award"));
  const feedback = status("");
  const meterLabel = element("p");
  const meter = element("progress");
  meter.className = "learning-meter";
  meter.setAttribute("aria-label", track.name + " preparation");
  if (track.milestones.length > 0) {
    meter.max = track.milestones.length;
    checklist.append(meterLabel, meter);
  }
  const completed = new Set(track.completed_items);
  const updatePreparation = () => {
    const count = track.milestones.filter((item) => completed.has(item.id)).length;
    const text = count + " of " + track.milestones.length + " milestones completed";
    meter.value = count;
    meter.setAttribute("aria-valuetext", text);
    meterLabel.textContent = text;
  };
  updatePreparation();
  const items = [
    ...track.milestones,
    { id: "earned", label: "I received this credential from the issuer" },
  ];
  items.forEach((item) => {
    const label = element("label");
    const input = element("input");
    input.type = "checkbox";
    input.checked = item.id === "earned"
      ? track.self_reported_earned
      : completed.has(item.id);
    label.append(input, document.createTextNode(item.label));
    (item.id === "earned" ? award : checklist).append(label);
    input.addEventListener("change", async () => {
      const done = input.checked;
      const updateMilestone = (checked) => {
        if (item.id === "earned") return;
        if (checked) completed.add(item.id);
        else completed.delete(item.id);
        updatePreparation();
      };
      input.disabled = true;
      updateMilestone(done);
      try {
        await fetchJson("/api/learning/credentials/" + encodeURIComponent(track.id), {
          method: "PUT",
          body: JSON.stringify({ item_id: item.id, done }),
        });
        feedback.textContent = done ? "Progress saved." : "Progress cleared.";
      } catch (error) {
        input.checked = !done;
        updateMilestone(!done);
        feedback.textContent = error.message;
      } finally {
        input.disabled = false;
      }
    });
  });
  card.append(checklist, award, feedback);
  if (track.personal) {
    card.append(
      personalCredentialForm(fetchJson, (updated) => {
        heading.textContent = updated.name;
        issuer.textContent = updated.issuer;
        link.textContent = "Credential page for " + updated.name;
        link.href = updated.url;
        meter.setAttribute("aria-label", updated.name + " preparation");
      }, track),
      removeCredentialControl(track, fetchJson, () => {
        card.remove();
        onRemoved();
      }),
    );
  }
  return card;
}

function credentialField(form, title, name, type, maxLength) {
  const label = element("label", title);
  const input = element("input");
  input.name = name;
  input.type = type;
  input.maxLength = maxLength;
  input.required = true;
  label.append(input);
  form.append(label);
  return input;
}

function personalCredentialForm(fetchJson, onSaved, track = null) {
  const disclosure = element("details");
  const summary = element("summary", track ? "Edit credential" : "Add a personal credential");
  const form = element("form");
  form.className = "learning-credential-form";
  const fields = element("fieldset");
  fields.append(element("legend", "Credential details"));
  const name = credentialField(fields, "Credential name", "name", "text", 120);
  const issuer = credentialField(fields, "Issuer", "issuer", "text", 120);
  const url = credentialField(fields, "HTTPS page", "url", "url", 2048);
  url.placeholder = "https://";
  if (track) {
    name.value = track.name;
    issuer.value = track.issuer;
    url.value = track.url;
  }
  const button = element("button", "Save credential");
  button.type = "submit";
  fields.append(button);
  const feedback = status("");
  form.append(fields, feedback);
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    if (fields.disabled) return;
    fields.disabled = true;
    feedback.textContent = "Saving credential…";
    try {
      const endpoint = "/api/learning/credentials" + (track ? "/" + encodeURIComponent(track.id) : "");
      const result = await fetchJson(endpoint, {
        method: track ? "PATCH" : "POST",
        body: JSON.stringify({
          name: name.value.trim(),
          issuer: issuer.value.trim(),
          url: url.value.trim(),
        }),
      });
      onSaved(result.credential);
      if (!track) form.reset();
      feedback.textContent = "Personal credential saved.";
    } catch (error) {
      feedback.textContent = error.message;
    } finally {
      fields.disabled = false;
    }
  });
  disclosure.append(summary, form);
  return disclosure;
}

function removeCredentialControl(track, fetchJson, onRemoved) {
  const disclosure = element("details");
  const summary = element("summary", "Remove credential");
  const warning = element("p", "Removing this credential also removes its preparation and award records.");
  const confirm = element("button", "Confirm removal");
  const cancel = element("button", "Cancel");
  const feedback = status("");
  confirm.type = cancel.type = "button";
  confirm.addEventListener("click", async () => {
    confirm.disabled = cancel.disabled = true;
    try {
      await fetchJson("/api/learning/credentials/" + encodeURIComponent(track.id), { method: "DELETE" });
      onRemoved();
    } catch (error) {
      feedback.textContent = error.message;
    } finally {
      confirm.disabled = cancel.disabled = false;
    }
  });
  cancel.addEventListener("click", () => {
    disclosure.open = false;
    feedback.textContent = "";
    summary.focus();
  });
  disclosure.append(summary, warning, confirm, cancel, feedback);
  return disclosure;
}

export async function renderCredentials(
  container,
  steps,
  { authenticated = false, targetIds = [], fetchJson = fetchLearning, getTracks = (fetchJson) => fetchJson("/api/learning/credentials") } = {},
) {
  container.classList.add("learning-panel");
  const heading = element("h3", "External credentials");
  const intro = element(
    "p",
    "Track preparation and record an award when you receive it. The issuer grants the credential.",
  );
  const content = status("Loading credential tracks…");
  container.replaceChildren(...(authenticated ? [heading, intro] : []), content);
  try {
    const { credentials: tracks } = await getTracks(fetchJson);
    if (!container.isConnected) return;
    const shared = tracks.filter((track) => !track.personal);
    const targets = new Set(targetIds);
    const matches = shared.map((track) => {
      const overlap = steps.filter(({ id }) => track.skill_ids?.includes(id));
      return { track, overlap, targetMatch: overlap.some(({ id }) => targets.has(id)) };
    });
    matches.sort((a, b) => Number(b.targetMatch) - Number(a.targetMatch));
    const recommendations = element("section");
    const other = [];
    if (authenticated) recommendations.append(element("h4", "Recommended for this route"));
    let count = 0;
    for (const { track, overlap } of matches) {
      if (overlap.length) {
        count++;
        const skills = overlap.map(({ name }) => name);
        recommendations.append(authenticated ? trackPanel(track, fetchJson, undefined, skills) : credentialCard(track, skills).card);
      } else if (authenticated && (track.completed_items.length || track.self_reported_earned)) {
        other.push(track);
      }
    }
    if (!count) recommendations.append(element("p", steps.length
      ? "No reviewed credentials match the skills on this route."
      : "No credentials to recommend because this route has no practice steps."));
    const list = element("div");
    list.append(recommendations);
    if (authenticated) {
      const personal = element("section");
      const personalTracks = element("div");
      const empty = element("p", "No personal credentials saved.");
      const personalFeedback = status("");
      const onRemoved = () => {
        empty.hidden = personalTracks.childElementCount > 0;
        personalFeedback.textContent = "Personal credential removed.";
        addForm.querySelector("summary").focus();
      };
      const appendPersonal = (track) => {
        empty.hidden = true;
        personalTracks.append(trackPanel(track, fetchJson, onRemoved));
      };
      const addForm = personalCredentialForm(fetchJson, appendPersonal);
      personal.append(
        element("h4", "Personal credentials"),
        addForm,
        empty,
        personalFeedback,
        personalTracks,
      );
      tracks.filter((track) => track.personal).forEach(appendPersonal);
      list.append(personal);
      if (other.length) {
        const tracked = element("details");
        tracked.append(element("summary", "Other tracked credentials"), ...other.map((track) => trackPanel(track, fetchJson)));
        list.append(tracked);
      }
    } else {
      list.append(element("p", "Sign in to save credential progress."));
    }
    content.replaceWith(list);
  } catch (error) {
    if (!container.isConnected || error.sessionExpired) return;
    content.textContent = "Could not load credential tracks.";
    const retry = element("button", "Retry credentials");
    retry.type = "button";
    retry.addEventListener("click", () => renderCredentials(container, steps, { authenticated, targetIds, fetchJson, getTracks }));
    content.after(retry);
  }
}
