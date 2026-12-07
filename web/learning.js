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
  if (options.body) {
    headers["Content-Type"] = "application/json";
    headers["X-Switchyard-Request"] = "1";
  }
  const response = await fetch(url, { ...options, headers });
  if (!response.ok) {
    const error = await response.json().catch(() => ({}));
    throw new Error(error.error || "Learning progress is unavailable.");
  }
  return response.json();
}

function knowledgeForm(question, evidence, endpoint, fetchJson) {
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
    } catch (error) {
      feedback.textContent = error.message;
    } finally {
      submit.disabled = false;
      answers.disabled = false;
    }
  });
  return form;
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
  { authenticated = false, fetchJson = fetchLearning, practiceDone = false, selfRatedLevel = null } = {},
) {
  container.classList.add("learning-panel");
  const heading = element("h3", "Practice and knowledge");
  const content = status("Loading learning material…");
  container.replaceChildren(heading, content);
  if (skillId === null || skillId === undefined) {
    content.textContent = "Select a station to see learning material.";
    return;
  }
  const summary = element("ul");
  summary.append(
    proficiencyMeter(selfRatedLevel),
    element("li", "Route practice: " + (practiceDone ? "Completed" : "Not completed")),
  );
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
      if (authenticated) section.append(knowledgeForm(question, evidence, endpoint + "/attempt", fetchJson));
    }
    content.replaceWith(section);
  } catch (error) {
    content.textContent = error.message;
  }
}

function trackPanel(track, authenticated, fetchJson) {
  const card = element("article");
  const reading = element("p");
  reading.append(externalLink("Visit " + track.issuer, track.url));
  card.append(element("h4", track.name), reading);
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
    input.disabled = !authenticated;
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
  return card;
}

export async function renderCredentials(
  container,
  goalId,
  { authenticated = false, fetchJson = fetchLearning } = {},
) {
  container.classList.add("learning-panel");
  const heading = element("h3", "External credentials");
  const intro = element(
    "p",
    "Track preparation and record an award when you receive it. The issuer grants the credential.",
  );
  const content = status("Loading credential tracks…");
  container.replaceChildren(heading, intro, content);
  try {
    const result = await fetchJson("/api/learning/credentials");
    const tracks = [...result.credentials].sort((a, b) =>
      Number(b.goal_ids.includes(goalId)) - Number(a.goal_ids.includes(goalId)),
    );
    const list = element("div");
    if (!authenticated) list.append(element("p", "Sign in to save credential progress."));
    tracks.forEach((track) => list.append(trackPanel(track, authenticated, fetchJson)));
    content.replaceWith(list);
  } catch (error) {
    content.textContent = error.message;
  }
}
