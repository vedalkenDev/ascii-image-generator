import {fragment, isLookHash, limit, readLink, readLook} from "./look-format.js";
import {preview} from "./previews.js";

const editor = document.getElementById("ca-studio");

function open(title, content) {
  const previous = document.getElementById("ca-look-dialog");
  previous?.close();
  previous?.remove();
  const dialog = document.createElement("dialog");
  dialog.id = "ca-look-dialog";
  dialog.setAttribute("aria-labelledby", "ca-look-title");
  dialog.innerHTML = `<header><h2 id="ca-look-title"></h2><button type="button" class="ca-secondary" autofocus>Cancel</button></header>
    ${content}<p role="status"></p>`;
  dialog.querySelector("h2").textContent = title;
  dialog.querySelector("button").onclick = () => dialog.close();
  dialog.onclose = () => dialog.remove();
  document.body.append(dialog);
  dialog.showModal();
  return dialog;
}

export function shareLook(recipe) {
  const payload = fragment(recipe);
  const link = location.origin + location.pathname + payload;
  const dialog = open("Share look", `
    <p>This shares your editor settings${recipe.includes("|brush=") ? ", including the Focus brush pattern" : ""}. Your picture, crop, look name and print layout stay here.</p>
    <input aria-label="Look link" readonly>
    <div><button id="ca-copy-look">Copy link</button>
      <a download="look.cosmic-look">Download look file</a></div>`);
  const field = dialog.querySelector("input");
  field.value = link;
  field.onclick = () => field.select();
  dialog.querySelector("a").href = "data:text/plain;charset=utf-8," + encodeURIComponent(payload);
  const status = dialog.querySelector("[role=status]");
  dialog.querySelector("#ca-copy-look").onclick = async () => {
    try {
      await navigator.clipboard.writeText(link);
      status.textContent = "Link copied.";
    } catch {
      field.focus();
      field.select();
      status.textContent = "Copy the selected link manually.";
    }
  };
}

export function connectLookImport(button, apply, save) {
  function review(recipe) {
    const dialog = open("Preview look", `
      <figure><img alt="Look on your current picture"><span>Preparing preview…</span></figure>
      <p id="ca-look-summary"></p>
      <button id="ca-look-apply">Apply</button>
      <form><input aria-label="Local look name" placeholder="Look name" maxlength="60" required autocomplete="off">
        <button class="ca-secondary">Save locally</button></form>`);
    const card = dialog.querySelector("figure");
    const [,style,cols] = recipe.split("|");
    const name = document.querySelector(`[data-glyph="${CSS.escape(style)}"] .ca-name`)?.textContent;
    dialog.querySelector("#ca-look-summary").textContent = `${name || style} · ${cols} columns`;
    const action = dialog.querySelector("#ca-look-apply");
    function update() {
      action.disabled = editor.disabled;
      preview(card, editor.dataset.source, recipe);
    }
    const changes = new MutationObserver(update);
    changes.observe(editor, {attributeFilter:["data-source","disabled"]});
    dialog.addEventListener("close", () => {
      changes.disconnect();
      preview(card, null);
    });
    update();
    action.onclick = () => {
      try {
        apply(recipe);
        dialog.close();
        document.querySelector("#inbox[open]")?.close();
      } catch {
        dialog.querySelector("[role=status]").textContent = "Could not apply this look.";
      }
    };
    dialog.querySelector("form").onsubmit = event => {
      event.preventDefault();
      if (save(dialog.querySelector("input"), dialog.querySelector("[role=status]"), recipe)) dialog.close();
    };
  }

  function importLook(message = "") {
    const dialog = open("Import look", `
      <form><input aria-label="Paste look link" placeholder="Paste look link" required autocomplete="off">
        <button>Preview</button></form>
      <button class="ca-secondary" id="ca-look-file">Choose look file</button>
      <input type="file" accept=".cosmic-look" hidden>`);
    const status = dialog.querySelector("[role=status]");
    status.textContent = message;
    const field = dialog.querySelector("input");
    field.focus();
    dialog.querySelector("form").onsubmit = event => {
      event.preventDefault();
      try {
        review(readLink(field.value, window.wasmBindings.studio_canonical));
      } catch {
        status.textContent = "Invalid or unsupported look link.";
      }
    };
    const file = dialog.querySelector("[type=file]");
    dialog.querySelector("#ca-look-file").onclick = () => file.click();
    file.onchange = async () => {
      const item = file.files[0];
      if (!item) return;
      file.value = "";
      try {
        if (item.size > limit) throw Error();
        const value = await item.text();
        if (dialog.open) review(readLook(value, window.wasmBindings.studio_canonical));
      } catch {
        status.textContent = "Choose a valid .cosmic-look file.";
      }
    };
  }
  button.onclick = () => importLook();

  function arrive() {
    const hash = location.hash;
    if (!isLookHash(hash) || !editor.dataset.recipe || editor.disabled || !window.wasmBindings) return;
    history.replaceState(history.state, "", location.pathname + location.search);
    try {
      review(readLook(hash, window.wasmBindings.studio_canonical));
    } catch {
      importLook("Invalid or unsupported look link.");
    }
  }
  window.addEventListener("hashchange", arrive);
  window.addEventListener("TrunkApplicationStarted", arrive, {once:true});
  new MutationObserver(arrive).observe(editor, {attributeFilter:["data-recipe","disabled"]});
  arrive();
}
