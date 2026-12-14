export const sizes = {Original:0, "Album · 1∶1":1, "Poster · A series":Math.SQRT1_2,
  "Portrait · 4∶5":.8, "Story · 9∶16":9/16, "Wallpaper · 16∶9":16/9};

// The same canvas supplies the preview, file, thumbnail and motion frames.
export function compose(canvas, image, layout, side, original, size) {
  const ratio = sizes[layout.size] || image.width/image.height;
  const maxW = size?.width || side, maxH = size?.height || side;
  const w = Math.max(1, Math.round(Math.min(maxW,maxH*ratio)));
  const h = Math.max(1, Math.round(Math.min(maxH,maxW/ratio)));
  canvas.width = size?.width || w;
  canvas.height = size?.height || h;
  const ctx = canvas.getContext("2d");
  if (size?.width && !size.transparent) {
    ctx.fillStyle = layout.paper;
    ctx.fillRect(0,0,canvas.width,canvas.height);
  }
  if (size?.width) {
    ctx.translate(Math.floor((canvas.width-w)/2), Math.floor((canvas.height-h)/2));
    ctx.beginPath();
    ctx.rect(0,0,w,h);
    ctx.clip();
  }
  const unit = Math.min(w,h);
  const inset = unit * layout.margin / 100;
  const text = !!(layout.caption || layout.serial);
  const footer = text ? unit * .095 : 0;
  const width = w-2*inset, height = h-2*inset-footer;
  ctx.fillStyle = layout.paper;
  ctx.fillRect(0,0,w,h);
  ctx.save();
  ctx.beginPath();
  ctx.rect(inset,inset,width,height);
  ctx.clip();
  const fit = layout.fit === "Contain" ? Math.min : Math.max;
  const scale = fit(width/image.width,height/image.height)*layout.zoom;
  const iw = image.width*scale, ih = image.height*scale;
  ctx.imageSmoothingQuality = "high";
  const left=inset+(width-iw)*layout.x/100, top=inset+(height-ih)*layout.y/100;
  ctx.drawImage(image,left,top,iw,ih);
  if (original && layout.mask !== "Off") {
    const x=left+iw*layout.focusX/100, y=top+ih*layout.focusY/100;
    const r=Math.min(iw,ih)*layout.radius/100;
    const fade=ctx.createRadialGradient(x,y,.55*r,x,y,r);
    const centre=layout.mask==="Keep centre";
    fade.addColorStop(0,centre?"black":"transparent");
    fade.addColorStop(1,centre?"transparent":"black");
    ctx.globalCompositeOperation="destination-out";
    ctx.fillStyle=fade;
    ctx.fillRect(left,top,iw,ih);
    ctx.globalCompositeOperation="destination-over";
    ctx.drawImage(original,left,top,iw,ih);
    ctx.fillStyle=layout.paper;
    ctx.fillRect(0,0,w,h);
  }
  ctx.restore();
  ctx.fillStyle = ctx.strokeStyle = layout.ink;
  if (text) {
    const fonts = {Mono:'"IBM Plex Mono",monospace',Serif:"Georgia,serif",Sans:"Helvetica,Arial,sans-serif"};
    const pad = Math.max(inset, unit*.025), y = h-inset-footer*.48;
    ctx.textBaseline = "middle";
    ctx.font = "600 "+unit*.039+"px "+fonts[layout.type];
    ctx.fillText(layout.caption,pad,y,(w-2*pad)*(layout.serial ? .68 : 1));
    ctx.textAlign = "right";
    ctx.font = unit*.02+'px "IBM Plex Mono",monospace';
    ctx.fillText(layout.serial,w-pad,y,(w-2*pad)*.29);
  }
  if (layout.marks) {
    ctx.lineWidth = Math.max(1,unit/1300);
    const r = unit*.009, gap = Math.max(inset/2,r*1.7);
    for (const x of [gap,w-gap]) for (const y of [gap,h-gap]) {
      ctx.beginPath();
      ctx.arc(x,y,r*.68,0,2*Math.PI);
      ctx.moveTo(x-r,y); ctx.lineTo(x+r,y);
      ctx.moveTo(x,y-r); ctx.lineTo(x,y+r);
      ctx.stroke();
    }
  }
}
