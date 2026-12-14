const clamp = (n, max) => Math.max(0, Math.min(n, max));

document.addEventListener("click", event => {
  if (event.target.id !== "ca-crop") return;
  const editor = document.getElementById("ca-studio");
  const {picture, fullWidth, fullHeight, crop} = editor.dataset;
  const W = +fullWidth, H = +fullHeight;
  const dialog = document.createElement("dialog");
  dialog.id = "crop-dialog";
  dialog.setAttribute("aria-labelledby","crop-title");
  dialog.innerHTML = `
    <header><h2 id="crop-title">Crop image</h2><output></output></header>
    <div class="crop-stage">
      <div class="crop-image">
        <canvas></canvas>
        <div class="crop-box" tabindex="0" role="group" aria-label="Move crop" aria-describedby="crop-help">
          <button data-corner="nw" aria-label="Resize top left"></button>
          <button data-corner="ne" aria-label="Resize top right"></button>
          <button data-corner="sw" aria-label="Resize bottom left"></button>
          <button data-corner="se" aria-label="Resize bottom right"></button>
        </div>
      </div>
    </div>
    <p id="crop-help">Drag inside to move or pull a corner to resize. Arrow keys adjust the selection.</p>
    <div class="crop-options">
      <label>Ratio <select>
        <option value="0">Free</option><option value="1">1:1</option>
        <option value="${4/3}">4:3</option><option value="0.8">4:5</option>
        <option value="${16/9}">16:9</option><option value="0.5625">9:16</option>
      </select></label>
      <button id="crop-reset">Full frame</button>
    </div>
    <footer><button id="crop-cancel">Cancel</button><button id="crop-apply">Apply crop</button></footer>`;
  const find = selector => dialog.querySelector(selector);
  const canvas = find("canvas"), image = find(".crop-image"), box = find(".crop-box");
  const ratio = find("select"), size = find("output");
  canvas.width = W;
  canvas.height = H;
  const pixels = window.wasmBindings.studio_original();
  canvas.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(pixels.buffer),W,H),0,0);
  image.style.width = `min(100%, ${100*W/H}cqh)`;
  let rect;
  function draw(x,y,w,h) {
    rect = {x,y,w,h};
    Object.assign(box.style,{left:100*x/W+"%",top:100*y/H+"%",width:100*w/W+"%",height:100*h/H+"%"});
    size.value = w+" × "+h+" px";
  }
  function adjust(start,corner,dx,dy) {
    const {x,y,w,h} = start;
    if (!corner) return draw(clamp(x+dx,W-w),clamp(y+dy,H-h),w,h);
    const left = corner.includes("w"), top = corner.includes("n");
    const maxW = left ? x+w : W-x, maxH = top ? y+h : H-y;
    let width = w+(left ? -dx : dx), height = h+(top ? -dy : dy);
    const r = +ratio.value;
    if (r) {
      width = Math.min((width*r+height)*r/(r*r+1),maxW,maxH*r);
      height = width/r;
    }
    width = Math.max(1,Math.round(clamp(width,maxW)));
    height = Math.max(1,Math.round(clamp(height,maxH)));
    draw(left ? x+w-width : x,top ? y+h-height : y,width,height);
  }
  ratio.onchange = () => {
    const r = +ratio.value;
    if (!r) return;
    const w = Math.max(1,Math.round(Math.min(rect.w,rect.h*r)));
    const h = Math.max(1,Math.round(Math.min(rect.h,rect.w/r)));
    draw(rect.x+Math.floor((rect.w-w)/2),rect.y+Math.floor((rect.h-h)/2),w,h);
  };
  box.onpointerdown = event => {
    if (!event.isPrimary || event.button !== 0) return;
    event.preventDefault();
    const start = rect, bounds = image.getBoundingClientRect();
    box.setPointerCapture(event.pointerId);
    box.onpointermove = move => {
      if (move.pointerId !== event.pointerId) return;
      adjust(start,event.target.dataset.corner,Math.round((move.clientX-event.clientX)*W/bounds.width),
        Math.round((move.clientY-event.clientY)*H/bounds.height));
    };
  };
  box.onlostpointercapture = () => box.onpointermove = null;
  box.onkeydown = event => {
    const delta = {ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,-1],ArrowDown:[0,1]}[event.key];
    if (!delta) return;
    event.preventDefault();
    const step = event.shiftKey ? 10 : 1;
    adjust(rect,event.target.dataset.corner,delta[0]*step,delta[1]*step);
  };
  find("#crop-reset").onclick = () => {
    ratio.value = "0";
    draw(0,0,W,H);
  };
  find("#crop-cancel").onclick = () => dialog.close();
  find("#crop-apply").onclick = () => {
    const {x,y,w,h} = rect;
    window.wasmBindings.studio_crop(+picture,x,y,w,h);
    dialog.close();
  };
  const observer = new MutationObserver(() => dialog.close());
  observer.observe(editor,{attributeFilter:["data-picture"]});
  dialog.onclose = () => {
    observer.disconnect();
    dialog.remove();
  };
  draw(...(crop ? crop.split(",").map(Number) : [0,0,W,H]));
  document.body.append(dialog);
  dialog.showModal();
});
