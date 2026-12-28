(() => {
  "use strict";
  const $ = id => document.getElementById(id);
  const api = window.__TAURI__?.core;
  let state = null, busy = false, noticeUntil = 0;
  const invoke = (name, args = {}) => {
    if (!api) return Promise.reject(new Error("Run this panel in PlanBridge."));
    return api.invoke(name, args);
  };
  function notice(msg, error = false) {
    $("feedback").textContent = msg;
    $("feedback").classList.toggle("error", error);
    noticeUntil = Date.now() + 5500;
  }
  function render(next) {
    state = next;
    const connected = next.connected;
    $("welcome").hidden = connected;
    $("connected").hidden = !connected;
    $("usage").hidden = !connected;
    $("sign-in").disabled = busy || next.pending;
    $("sign-in").textContent = next.pending ? "Waiting for authorization…" : "Continue with ChatGPT ↗";
    if (connected) {
      $("account").textContent = next.account || "ChatGPT account";
      $("status").textContent = next.running ? "Plan authorized · Gateway ready" : "Plan authorized · Gateway stopped";
      $("base-url").value = next.base_url;
      $("api-key").value = next.local_key || "";
      $("toggle").textContent = next.running ? "Stop gateway" : "Start gateway";
    } else {
      $("api-key").value = "";
      $("api-key").type = "password";
      $("reveal").title = "Show local key";
      $("reveal").setAttribute("aria-label", "Show local key");
    }
    $("footer-status").textContent = next.pending ? "Awaiting consent" : next.running ? "Gateway running" : connected ? "Gateway stopped" : "Not connected";
    $("dot").classList.toggle("running", next.running);
    $("dot").classList.toggle("pending", next.pending);
    if (next.error && Date.now() >= noticeUntil) notice(next.error, true);
    else if (!next.error && Date.now() >= noticeUntil) $("feedback").textContent = "";
  }
  async function refresh() {
    try { render(await invoke("status")); } catch (e) { notice(String(e), true); }
  }
  async function action(name, args = {}, success) {
    if (busy) return;
    busy = true;
    try {
      await invoke(name, args);
      if (success) notice(success);
      await refresh();
    } catch (e) { notice(String(e), true); }
    finally { busy = false; if (state) render(state); }
  }
  $("close").onclick = () => invoke("hide_panel").catch(e => notice(String(e), true));
  $("sign-in").onclick = () => action("sign_in");
  $("sign-out").onclick = () => action("sign_out", {}, "Signed out");
  $("toggle").onclick = () => action(state?.running ? "stop_gateway" : "start_gateway");
  $("rotate").onclick = () => action("rotate_key", {}, "New local key generated.");
  $("usage").onclick = () => action("open_usage");
  $("reveal").onclick = () => {
    const field = $("api-key");
    field.type = field.type === "password" ? "text" : "password";
    const title = field.type === "password" ? "Show local key" : "Hide local key";
    $("reveal").title = title;
    $("reveal").setAttribute("aria-label", title);
  };
  for (const button of document.querySelectorAll("[data-copy]")) {
    button.onclick = () => action("copy_value", { kind: button.dataset.copy }, button.dataset.copy === "base-url" ? "Base URL copied" : "Local key copied");
  }
  const updateButton = $("version");
  const day = 24 * 60 * 60 * 1000;
  let availableVersion = null;
  let currentVersion = "";
  let updating = false;
  let confirmUntil = 0;

  function showUpdateState() {
    updateButton.disabled = updating;
    updateButton.classList.toggle("available", Boolean(availableVersion));
    updateButton.textContent = availableVersion
      ? `Update to ${availableVersion}`
      : `Check updates ${currentVersion}`;
    updateButton.title = availableVersion ? "Install update and restart" : "Check for updates";
  }

  async function checkUpdates(manual) {
    if (updating || (!manual && availableVersion)) return;
    const elapsed = Date.now() - Number(localStorage.getItem("updateCheckedAt"));
    if (!manual && elapsed >= 0 && elapsed < day) return;
    updating = true;
    updateButton.disabled = true;
    if (manual) updateButton.textContent = "Checking…";
    try {
      localStorage.setItem("updateCheckedAt", String(Date.now()));
      availableVersion = await invoke("check_update");
      if (availableVersion) {
        localStorage.removeItem("updateCheckedAt");
      } else {
        if (manual) notice("PlanBridge is up to date.");
      }
    } catch (error) {
      if (manual) notice(String(error), true);
    } finally {
      updating = false;
      showUpdateState();
    }
  }

  updateButton.onclick = async () => {
    if (updating) return;
    if (!availableVersion) return checkUpdates(true);
    if (Date.now() >= confirmUntil) {
      confirmUntil = Date.now() + 5500;
      notice("Restarting interrupts active requests. Click again to install.");
      updateButton.textContent = "Install & restart";
      setTimeout(() => {
        if (!updating && Date.now() >= confirmUntil) showUpdateState();
      }, 5600);
      return;
    }
    confirmUntil = 0;
    updating = true;
    updateButton.disabled = true;
    updateButton.textContent = "Installing…";
    try {
      await invoke("install_update", { version: availableVersion });
    } catch (error) {
      notice(String(error), true);
      availableVersion = null;
      updating = false;
      showUpdateState();
    }
  };

  if (api) {
    window.__TAURI__.app.getVersion().then(version => {
      currentVersion = `· v${version}`;
      if (!updating) showUpdateState();
    });
    checkUpdates(false);
    setInterval(() => checkUpdates(false), day);
    window.addEventListener("focus", () => checkUpdates(false));
  }
  refresh();
  setInterval(refresh, 1200);
})();
