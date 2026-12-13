import "./style-strip.js";
import "./artwork.js";

// An explicit preview encodes once. The download link points at the same bytes.
const proof = document.getElementById("file-proof");
const surface = proof.querySelector("section");
const save = proof.querySelector("a");
const note = proof.querySelector("output");
let ticket = 0, requested = false;
save.addEventListener("click",()=>{
  requested = true;
  note.textContent="Download requested · "+save.download;
});
function clearProof() {
  ticket++;
  const url=save.href;
  if (url && requested) setTimeout(()=>URL.revokeObjectURL(url),60000);
  else if (url) URL.revokeObjectURL(url);
  requested=false;
  save.removeAttribute("href");
  save.hidden = true;
  surface.replaceChildren();
}
proof.addEventListener("close", () => {
  clearProof();
  document.querySelector(".ca-caret")?.focus();
});
document.addEventListener("click",async event=>{
  const button = event.target.closest("#ca-proof");
  if (!button) return;
  const {name,mime}=button.dataset;
  const dimensions=document.getElementById("ca-output").textContent;
  document.getElementById("ca-export-menu").hidePopover();
  clearProof();
  const id=ticket;
  document.getElementById("proof-title").textContent=name;
  note.textContent="Preparing file…";
  proof.showModal();
  try {
    await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
    if(id!==ticket || !proof.open) return;
    if(button.disabled || name!==button.dataset.name || mime!==button.dataset.mime ||
      dimensions!==document.getElementById("ca-output").textContent) {
      throw Error("The output changed. Close and preview again.");
    }
    const bytes=window.wasmBindings.preview_file();
    const blob=new Blob([bytes],{type:mime});
    save.href=URL.createObjectURL(blob);
    save.download=name;
    if (mime.startsWith("image/")) {
      const img=new Image();
      img.alt=name;
      surface.append(img);
      img.src=save.href;
      try {
        await img.decode();
      } catch {
        if(id!==ticket) return;
        surface.textContent="Preview unavailable. You can still download the encoded file.";
      }
      if(id!==ticket) return;
    } else {
      const text=document.createElement("pre");
      text.textContent=new TextDecoder().decode(bytes.subarray(0,16384));
      surface.append(text);
      if (bytes.length>16384) surface.append("Preview limited to the first 16 KiB.");
    }
    note.textContent=dimensions+" · "+bytes.length.toLocaleString()+" bytes";
    save.textContent="Download "+name.split(".").pop().toUpperCase();
    save.hidden=false;
  } catch(error) {
    if(id!==ticket) return;
    clearProof();
    note.textContent=error.message || String(error);
  }
});

function reset(range) {
  range.value=range.dataset.reset;
  range.dispatchEvent(new Event("input",{bubbles:true}));
  range.dispatchEvent(new Event("change",{bubbles:true}));
}
document.addEventListener("dblclick",e=>{
  if(e.target.matches("input[type=range][data-reset]")) reset(e.target);
});
document.addEventListener("keydown",e=>{
  if(!e.target.matches("input[type=range][data-reset]")) return;
  if(e.key==="Home" && e.altKey) {
    e.preventDefault();
    reset(e.target);
  }
});
