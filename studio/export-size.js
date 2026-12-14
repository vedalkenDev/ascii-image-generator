// The Editor mounts these controls after Wasm starts. Move the same inputs
// into a modal so they stay usable even inside the Library's modal dialog.
const app = document.getElementById("ca-app");
const dialog = document.createElement("dialog");
dialog.id = "png-settings";
dialog.setAttribute("aria-label", "Export size");
dialog.innerHTML = `<p class="ca-help"></p><output aria-live="polite"></output>
  <button type="button" class="ca-secondary">Done</button>`;
app.append(dialog);
const output = dialog.querySelector("output");
const help = dialog.querySelector("p");
const controls = () => document.getElementById("ca-size");
dialog.querySelector("button").onclick = () => dialog.close();
dialog.onclose = () => {
  document.getElementById("ca-output").before(controls(), document.getElementById("ca-alpha"));
};

export function exportSize() {
  const value = controls()?.dataset.png;
  return value ? JSON.parse(value) : null;
}

export function sizeButton(before, onChange) {
  const button = document.createElement("button");
  button.type = "button";
  button.setAttribute("aria-haspopup", "dialog");
  before.before(button);
  const finish = before.id === "save";
  button.onclick = () => {
    help.textContent = finish
      ? "Fits the complete design. Transparency affects only padding outside the paper."
      : "Each PNG uses this size and the selected look.";
    help.before(controls(), document.getElementById("ca-alpha"));
    dialog.showModal();
  };
  function update() {
    const size = exportSize();
    const label = !size ? "Check size" : size.edge ? size.edge+" px" : size.width+" × "+size.height;
    button.textContent = size ? "Size · "+label : label;
    button.disabled = !controls();
    output.textContent = size ? label+(size.print ? " px · 300 ppi" : size.edge ? " long edge" : " px")
      : controls()?.dataset.error || "";
    onChange(size);
  }
  new MutationObserver(records => {
    if (records.some(record => record.target.id === "ca-size")) update();
  }).observe(app, {subtree:true, attributeFilter:["data-png","data-error"]});
  update();
  return button;
}
