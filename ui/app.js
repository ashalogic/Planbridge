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
  refresh();
  setInterval(refresh, 1200);
})();
