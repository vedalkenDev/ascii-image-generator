import { connectLookImport, shareLook } from "./share-look.js";
import { preview } from "./previews.js";

// A named recipe is one opaque editor string. Each name owns a separate key
// so saving in another tab cannot replace the whole collection or a quick save.
const PREFIX = "cosmic.named-recipe.";
const QUICK = "cosmic-archive.recipe.";
const isLook = key => key.startsWith(PREFIX) || key.startsWith(QUICK);
const editor = document.getElementById("ca-studio");

export function applyRecipe(recipe) {
  let layout = editor.dataset.layout ?? "";
  // A press renders the photo directly. Reveal the chosen look in the same history step.
  if (layout && !document.getElementById("studio").hidden) {
    layout = JSON.stringify({...JSON.parse(layout), effect:"Editor"});
  }
  window.wasmBindings.studio_apply(recipe, layout, "", new Uint8Array(), 0, 0);
}

export function libraryRecipe(value, thumbnail = false) {
  const api = window.wasmBindings;
  if (isLook(value)) return api.studio_canonical(localStorage.getItem(value));
  if (!value || value === "editor") return api.studio_canonical(editor.dataset.recipe);
  const columns = document.getElementById("ca-columns").valueAsNumber;
  return api.studio_recipe(Number(value), thumbnail ? Math.min(columns, 72) : columns);
}

export function connectRecipes(styleField) {
  const group = document.createElement("optgroup");
  group.label = "Saved looks";
  styleField.append(group);

  const fieldset = document.createElement("fieldset");
  fieldset.id = "ca-recipes";
  fieldset.className = "ca-group";
  fieldset.innerHTML = `
    <legend>Saved looks</legend>
    <div>
      <form>
        <input id="ca-recipe-name" aria-label="Look name" placeholder="Look name" maxlength="60" autocomplete="off" required>
        <button class="ca-secondary" id="ca-recipe-save" type="submit">Save look</button>
      </form>
      <div class="ca-look-actions">
        <button class="ca-secondary" type="button" id="ca-share-look">Share current look</button>
        <button class="ca-secondary" type="button" id="ca-import-look">Import look</button>
      </div>
      <div id="ca-recipe-list"></div>
      <p role="status" class="ca-help"></p>
    </div>`;
  const input = fieldset.querySelector("input"), list = fieldset.querySelector("#ca-recipe-list");
  const status = fieldset.querySelector("[role=status]");

  function updatePreviews() {
    for (const button of list.querySelectorAll(".ca-look")) {
      preview(button, editor.dataset.source, button.dataset.recipe);
      button.setAttribute("aria-current", String(button.dataset.recipe === editor.dataset.recipe));
    }
  }

  function choice(key, {name, recipe}) {
    const tile = document.createElement("div");
    tile.innerHTML = `
      <button type="button" class="ca-secondary ca-look">
        <span aria-hidden="true"><img alt=""><small>Preview unavailable</small></span>
        <strong></strong>
      </button>`;
    const button = tile.querySelector("button");
    button.value = key;
    button.dataset.recipe = recipe;
    button.querySelector("strong").textContent = name;
    button.setAttribute("aria-label", `Apply ${name}`);
    button.onclick = () => {
      try {
        applyRecipe(libraryRecipe(key));
        status.textContent = `Applied “${name}”.`;
      } catch {
        status.textContent = "Could not apply this look.";
      }
    };
    const actions = document.createElement("div");
    actions.className = "ca-look-actions";
    const share = document.createElement("button");
    share.type = "button";
    share.className = "ca-secondary";
    share.textContent = "Share";
    share.setAttribute("aria-label", `Share ${name}`);
    share.onclick = () => shareLook(recipe);
    actions.append(share);
    tile.append(actions);
    if (key.startsWith(PREFIX)) {
      const remove = document.createElement("button");
      remove.type = "button";
      remove.className = "ca-secondary ca-look-remove";
      remove.textContent = "Remove";
      remove.setAttribute("aria-label", `Remove ${name}`);
      remove.onclick = () => {
        if (!confirm(`Remove “${name}” from saved looks?`)) return;
        try {
          localStorage.removeItem(key);
          refresh();
          status.textContent = `Removed “${name}”.`;
          (list.querySelector(".ca-look") || input).focus();
        } catch {
          status.textContent = "Could not remove this look.";
        }
      };
      actions.append(remove);
    }
    return tile;
  }

  function refresh() {
    const previous = styleField.value;
    const looks = new Map();
    let damaged = false;
    try {
      for (const key of Object.keys(localStorage).filter(isLook).sort()) {
        try {
          const recipe = libraryRecipe(key);
          if (key.startsWith(QUICK)) {
            const slug = recipe.split("|")[1];
            if (key !== QUICK + slug) { damaged = true; continue; }
            const name = panel.querySelector(`[data-glyph="${slug}"] .ca-name`).textContent;
            looks.set(key, {name:`${name} (quick save)`, recipe});
          } else {
            looks.set(key, {name:key.slice(PREFIX.length), recipe});
          }
        } catch { damaged = true; }
      }
    } catch {
      status.textContent = "Allow local storage to save looks in this browser.";
      return;
    }
    const existing = new Map();
    for (const button of list.querySelectorAll(".ca-look")) {
      if (looks.get(button.value)?.recipe === button.dataset.recipe) existing.set(button.value, button.parentElement);
      else preview(button, null);
    }
    list.replaceChildren(...Array.from(looks, ([key, look]) => existing.get(key) || choice(key, look)));
    updatePreviews();
    group.replaceChildren(...Array.from(looks, ([key, {name}]) => new Option(name, key)));
    group.hidden = !looks.size;
    if (isLook(previous)) {
      styleField.value = looks.has(previous) ? previous : "editor";
      styleField.dispatchEvent(new Event("change"));
    }
    status.textContent = damaged ? "Some looks could not be read." : "";
  }

  function save(input, feedback, recipe) {
    const name = input.value.trim().normalize("NFC"), key = PREFIX + name;
    if (!name) {
      feedback.textContent = "Enter a look name.";
      return input.focus();
    }
    try {
      if (localStorage.getItem(key) !== null) {
        feedback.textContent = "That name is taken. Choose another.";
        return input.select();
      }
      localStorage.setItem(key, recipe ?? libraryRecipe("editor"));
      refresh();
      input.value = "";
      status.textContent = `Saved “${name}”.`;
      if (recipe) return true;
      [...list.querySelectorAll(".ca-look")].find(button => button.value === key)?.focus();
    } catch {
      feedback.textContent = "Could not save. Check browser storage and try again.";
    }
  }
  fieldset.querySelector("form").onsubmit = event => {
    event.preventDefault();
    save(input, status);
  };
  fieldset.querySelector("#ca-share-look").onclick = () => {
    try {
      shareLook(libraryRecipe("editor"));
    } catch {
      status.textContent = "Could not share this look.";
    }
  };
  connectLookImport(fieldset.querySelector("#ca-import-look"), applyRecipe, save);
  new MutationObserver(updatePreviews).observe(editor, {attributeFilter:["data-source", "data-recipe"]});

  const panel = document.getElementById("ca-panel");
  let destination;
  function mount() {
    const slot = panel.querySelector("#ca-looks");
    if (!slot || !window.wasmBindings || fieldset.isConnected) return;
    observer.disconnect();
    (destination || slot).append(fieldset);
    refresh();
    window.addEventListener("storage", event => {
      if (!event.key || isLook(event.key)) refresh();
    });
  }
  const observer = new MutationObserver(mount);
  observer.observe(panel, {childList:true, subtree:true});
  window.addEventListener("TrunkApplicationStarted", mount, {once:true});
  mount();
  return target => {
    destination = target;
    if (!fieldset.isConnected) return;
    (target || panel.querySelector("#ca-looks")).append(fieldset);
    if (target) refresh();
  };
}
