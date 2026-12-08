// Send to ASCII: toolbar popup.

const api = globalThis.browser ?? globalThis.chrome;
const manifest = api.runtime.getManifest();
const GENERATOR_ORIGINS = [manifest.host_permissions[0]];
const $ = (id) => document.getElementById(id);

$("version").textContent = `v${manifest.version}`;

const ask = (message) => api.runtime.sendMessage(message).catch(() => null);

$("pick").addEventListener("click", async () => {
  const result = await ask({ type: "start-pick" });
  if (result?.ok) window.close();
  else render({ state: "error", message: result?.error ?? "Could not start pick mode here." });
});

$("open").addEventListener("click", async () => {
  await ask({ type: "open" });
  window.close();
});

// Firefox lets people withhold site access at install; without it the
// bridge never runs on the generator page.
async function checkAccess() {
  const ok = await api.permissions.contains({ origins: GENERATOR_ORIGINS }).catch(() => true);
  $("access").hidden = ok;
}

$("grant").addEventListener("click", async () => {
  await api.permissions.request({ origins: GENERATOR_ORIGINS }).catch(() => false);
  checkAccess();
});

async function allowAndRetry(hosts) {
  const origins = hosts.map((h) => `*://${h}/*`);
  // Must run inside the click: browsers only show the prompt for a gesture.
  const granted = await api.permissions.request({ origins }).catch(() => false);
  if (!granted) {
    render({ ...(await ask({ type: "status" })), note: "Access was not granted, so nothing changed." });
    return;
  }
  render({ state: "pending", stage: "reading", name: current?.name });
  await ask({ type: "retry" });
}

function button(label, onClick) {
  const b = document.createElement("button");
  b.type = "button";
  b.textContent = label;
  b.addEventListener("click", onClick);
  return b;
}

function size(n) {
  if (!n) return "";
  return n < 1048576 ? `${Math.max(1, Math.round(n / 1024))} KB` : `${(n / 1048576).toFixed(1)} MB`;
}

let current = null;

function render(status) {
  current = status;
  const box = $("status");
  const actions = $("status-actions");
  actions.replaceChildren();
  const blocked = (status?.blocked ?? []).filter(Boolean).slice(0, 2);
  const name = status?.name ?? "the image";
  let title = "";
  let body = "";

  switch (status?.state) {
    case "pending":
      if (status.stage === "reading") {
        title = `Reading ${name}`;
      } else if (status.stage === "waiting") {
        title = `Waiting for the generator`;
        body = status.message || "It will pick the image up as soon as the page finishes loading.";
      } else {
        title = `Handing over ${name}`;
        body = "The generator tab is opening it.";
      }
      actions.append(button("Cancel", async () => render(await ask({ type: "cancel" }))));
      break;
    case "sent":
      title = `Sent ${name}`;
      body = [size(status.size), "now in the generator"].filter(Boolean).join(" · ");
      if (status.capture) {
        body = "The site would not share the original file, so this is a screen capture of it.";
        if (blocked.length) {
          actions.append(button(`Allow ${blocked[0]} and send the original`, () => allowAndRetry(blocked)));
        }
      }
      break;
    case "error":
      title = "Not sent";
      body = status.message ?? "Something went wrong.";
      if (blocked.length && status.retry?.length) {
        actions.append(button(`Allow ${blocked[0]} and retry`, () => allowAndRetry(blocked)));
      }
      break;
    default:
      if (status?.message) title = status.message;
  }
  if (status?.note) body = status.note;

  box.hidden = !title;
  box.dataset.state = status?.state ?? "idle";
  $("status-title").textContent = title;
  $("status-body").textContent = body;
  box.setAttribute("role", status?.state === "error" ? "alert" : "status");
}

api.storage.onChanged.addListener((changes, area) => {
  if (area === "session" && changes.status) render(changes.status.newValue);
});

(async () => {
  const commands = await api.commands.getAll().catch(() => []);
  const shortcut = commands.find((c) => c.name === "start-pick")?.shortcut;
  if (shortcut) {
    $("shortcut").textContent = shortcut;
    $("shortcut").hidden = false;
  }
  render(await ask({ type: "status" }));
  checkAccess();
  $("pick").focus();
})();
