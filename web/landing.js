"use strict";

{
  const directory = document.getElementById("map-directory");
  const navigate = document.getElementById("open-map-directory");
  const setup = document.getElementById("setup");
  const ordinaryClick = (event) => event.button === 0 && !event.metaKey && !event.ctrlKey && !event.shiftKey && !event.altKey;
  const canOpenDirectory = () => !navigate.hidden && !navigate.disabled;
  for (const link of document.querySelectorAll("[data-switchyard-home]")) {
    link.addEventListener("click", (event) => {
      if (ordinaryClick(event) && directory.hidden && canOpenDirectory()) {
        event.preventDefault();
        navigate.click();
      }
    });
  }
  for (const link of document.querySelectorAll("[data-browse-maps]")) {
    link.addEventListener("click", (event) => {
      if (!ordinaryClick(event)) return;
      if (!directory.hidden) {
        event.preventDefault();
        document.getElementById("map-directory-title").focus();
      } else if (canOpenDirectory()) {
        event.preventDefault();
        navigate.click();
      } else if (!setup.hidden && !document.getElementById("workspace").hidden) {
        event.preventDefault();
        document.getElementById("setup-title").focus();
      }
    });
  }

  const control = document.getElementById("hero-motion-toggle");
  const footerControl = document.getElementById("footer-motion-toggle");
  const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
  let paused = false;
  try {
    paused = localStorage.getItem("switchyard.pause-scenery") === "true";
  } catch {
    // Motion controls also work for this visit when storage is unavailable.
  }

  function renderMotion() {
    control.hidden = reducedMotion.matches;
    footerControl.hidden = reducedMotion.matches;
    control.textContent = paused ? "Resume scenery" : "Pause scenery";
    footerControl.textContent = paused ? "Resume background motion" : "Pause background motion";
    document.body.dataset.sceneryMotion = paused || reducedMotion.matches || document.hidden ? "paused" : "playing";
  }

  function toggleMotion() {
    paused = !paused;
    try {
      localStorage.setItem("switchyard.pause-scenery", String(paused));
    } catch {
      // Keep the selected setting for the current page.
    }
    renderMotion();
  }
  control.addEventListener("click", toggleMotion);
  footerControl.addEventListener("click", toggleMotion);
  reducedMotion.addEventListener("change", renderMotion);
  document.addEventListener("visibilitychange", renderMotion);
  renderMotion();
}
