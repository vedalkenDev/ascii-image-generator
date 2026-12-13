// A named recipe is one opaque editor string. Each name owns a separate key
// so saving in another tab cannot replace the whole collection or a quick save.
const PREFIX = "cosmic.named-recipe.";
const editor = document.getElementById("ca-studio");

export function applyRecipe(recipe) {
  window.wasmBindings.studio_apply(recipe, editor.dataset.layout ?? "", "", new Uint8Array(), 0, 0);
}

export function libraryRecipe(value, thumbnail = false) {
  const api = window.wasmBindings;
  if (value.startsWith(PREFIX)) return api.studio_canonical(localStorage.getItem(value));
  if (!value || value === "editor") return api.studio_canonical(editor.dataset.recipe);
  const columns = document.getElementById("ca-columns").valueAsNumber;
  return api.studio_recipe(Number(value), thumbnail ? Math.min(columns, 72) : columns);
}

export function connectRecipes(styleField) {
  const group = document.createElement("optgroup");
  group.label = "Named recipes";
  styleField.append(group);

  const details = document.createElement("details");
  details.id = "ca-recipes";
  details.className = "ca-advanced";
  details.innerHTML = `
    <summary>Named recipes</summary>
    <div>
      <form>
        <input id="ca-recipe-name" aria-label="Recipe name" placeholder="Recipe name" maxlength="60" autocomplete="off" required>
        <button class="ca-secondary" id="ca-recipe-save" type="submit">Save current</button>
      </form>
      <select id="ca-recipe-list" aria-label="Named recipe" hidden></select>
      <div hidden>
        <button class="ca-secondary" id="ca-recipe-apply" type="button">Apply</button>
        <button class="ca-secondary" id="ca-recipe-remove" type="button">Remove</button>
      </div>
      <p role="status" class="ca-help"></p>
    </div>`;
  const input = details.querySelector("input"), list = details.querySelector("select");
  const status = details.querySelector("[role=status]");

  function refresh(selected = list.value) {
    const previous = styleField.value;
    const keys = [];
    let damaged = false;
    try {
      for (const key of Object.keys(localStorage).filter(key => key.startsWith(PREFIX)).sort()) {
        try { libraryRecipe(key); keys.push(key); } catch { damaged = true; }
      }
    } catch {
      status.textContent = "Allow local storage to save recipes in this browser.";
      return;
    }
    const options = () => keys.map(key => new Option(key.slice(PREFIX.length), key));
    list.replaceChildren(...options());
    if (keys.includes(selected)) list.value = selected;
    list.hidden = list.nextElementSibling.hidden = !keys.length;
    group.replaceChildren(...options());
    group.hidden = !keys.length;
    if (previous.startsWith(PREFIX)) {
      styleField.value = keys.includes(previous) ? previous : "editor";
      styleField.dispatchEvent(new Event("change"));
    }
    status.textContent = damaged ? "Some recipes could not be read." : "Save multiple recipes per style in this browser.";
  }

  details.querySelector("form").onsubmit = event => {
    event.preventDefault();
    const name = input.value.trim().normalize("NFC"), key = PREFIX + name;
    if (!name) {
      status.textContent = "Enter a recipe name.";
      return input.focus();
    }
    try {
      if (localStorage.getItem(key) !== null) {
        status.textContent = "That name is taken. Choose another.";
        return input.select();
      }
      localStorage.setItem(key, libraryRecipe("editor"));
      refresh(key);
      input.value = "";
      status.textContent = `Saved “${name}”.`;
      list.focus();
    } catch {
      status.textContent = "Could not save. Check browser storage and try again.";
    }
  };
  details.querySelector("#ca-recipe-apply").onclick = () => {
    try {
      applyRecipe(libraryRecipe(list.value));
      status.textContent = `Applied “${list.selectedOptions[0].text}”.`;
    } catch {
      status.textContent = "Could not apply this recipe.";
    }
  };
  details.querySelector("#ca-recipe-remove").onclick = () => {
    const key = list.value, name = list.selectedOptions[0].text;
    if (!confirm(`Remove “${name}” from saved recipes?`)) return;
    try {
      localStorage.removeItem(key);
      refresh();
      status.textContent = `Removed “${name}”.`;
      (list.hidden ? input : list).focus();
    } catch {
      status.textContent = "Could not remove this recipe.";
    }
  };

  const panel = document.getElementById("ca-panel");
  function mount() {
    const quick = panel.querySelector("#ca-save-recipe");
    if (!quick || !window.wasmBindings || details.isConnected) return;
    observer.disconnect();
    (panel.querySelector("#ca-recipe-state") ?? quick.parentElement).after(details);
    refresh();
    window.addEventListener("storage", event => {
      if (!event.key || event.key.startsWith(PREFIX)) refresh();
    });
  }
  const observer = new MutationObserver(mount);
  observer.observe(panel, {childList:true, subtree:true});
  window.addEventListener("TrunkApplicationStarted", mount, {once:true});
  mount();
}
