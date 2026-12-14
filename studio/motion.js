import {render, encodeGifFrame} from "./render.js";
import {videoEncoder} from "./video-encoder.js";
import {compose} from "./print.js";

const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
const fps=10, frameCount=3*fps, frameMs=1000/fps;
// Opposing strips lock into place from the centre out, then unwind across the loop seam.
function reconstruct(phase) {
  const progress=Math.min(phase/14,(frameCount-1-phase)/7,1);
  if (progress===1) return;
  return Float32Array.from({length:48},(_,i)=>{
    const distance=Math.abs((i+.5)/48*2-1);
    const t=Math.max(0,Math.min(1,(progress-.55*distance)/.45));
    const travel=.15+.32*((i*17)%31)/31;
    return (i%2 ? -travel : travel)*(1-t*t*(3-2*t));
  });
}
const sourceOnly={name:"Source only",help:"Only movement from a video or camera plays."};
const movements = [
  {name:"Exposure wave",help:"A band of light travels down the image.",
    offset:(y,h,angle)=>46*Math.sin(y/h*2*Math.PI-angle)},
  {name:"Print flicker",help:"Brightness and grain flicker like an old print.",
    offset:(y,h,angle)=>14*Math.sin(angle*5)+10*Math.sin(y*.83+angle*7)},
  {name:"Reconstruct",help:"Rows slide into place from the centre out.",shifts:reconstruct},
  sourceOnly
];
export function motion({panel,canvas,project,report,download,action,guard}) {
  const preview = document.createElement("canvas");
  preview.id = "motion-preview";
  // Keep GIF readback on one raster path from the first frame through the loop seam.
  preview.getContext("2d",{willReadFrequently:true});
  canvas.after(preview);
  const video = document.createElement("video");
  video.muted = video.playsInline = video.loop = true;
  const buffer = document.createElement("canvas");
  const ctx = buffer.getContext("2d",{willReadFrequently:true});
  let url, camera, token=0, encoder, cancelSeek, disposed=false;
  panel.innerHTML = `
    <section id="motion-tools" aria-label="Motion">
      <div id="transport">
        <h3>Movement</h3>
      </div>
      <div id="movements" role="group" aria-label="Movement"></div>
      <p id="movement-help"></p>
      <section id="motion-export">
        <label>Long edge<select id="motion-size">
          <option value="1920">1920 px</option><option value="1280">1280 px</option><option value="960">960 px</option>
        </select></label>
        <p>Download · 3 seconds · 10 fps · Silent</p>
        <div id="record"></div>
      </section>
      <section id="motion-source">
        <h3>Source · <span>Still image</span></h3>
        <label>Video file<input type="file" accept="video/*"></label>
        <div id="live"></div>
        <p>Video and camera stay on this device and out of saved editions.</p>
      </section>
    </section>`;
  const input = panel.querySelector("input");
  const size = panel.querySelector("#motion-size");
  const sourceName = panel.querySelector("#motion-source span");
  const reduced=matchMedia("(prefers-reduced-motion: reduce)");
  let mode, exporting=false;
  const tiles=movements.map(movement=>{
    const button=action(movement.name,()=>choose(movement),panel.querySelector("#movements"));
    const tile=document.createElement("canvas");
    tile.setAttribute("aria-hidden","true");
    button.prepend(tile);
    button.title=movement.help;
    return tile;
  });
  function choose(movement) {
    mode=movement;
    panel.querySelector("#movement-help").textContent=mode.help;
    tiles.forEach((tile,i)=>tile.parentElement.setAttribute("aria-pressed",String(movements[i]===mode)));
  }
  choose(movements[0]);
  function release() {
    camera?.getTracks().forEach(t=>t.stop());
    camera = null;
    sourceName.textContent = "Still image";
    still.hidden = true;
    video.pause();
    video.srcObject = null;
    video.removeAttribute("src");
    if (url) URL.revokeObjectURL(url);
    url = null;
  }
  function stop() {
    token++;
    transport.textContent = "Play";
    transport.setAttribute("aria-pressed","false");
    cancelSeek?.();
    encoder?.close();
    encoder=null;
    exporting=false;
    video.pause();
    preview.hidden = true;
    canvas.hidden = false;
    for(const el of panel.querySelectorAll("button,input,select")) el.disabled=false;
  }
  function reset() {
    stop();
    release();
    input.value="";
    if (mode===sourceOnly) choose(movements[0]);
    report("Still selected. Camera off.");
  }
  function hidden() {
    if (document.hidden && camera) reset();
  }
  document.addEventListener("visibilitychange",hidden);
  window.addEventListener("pagehide",reset);
  preview.hidden=true;
  const live = panel.querySelector("#live");
  const still = action("Use still",reset,live);
  still.hidden = true;
  if (navigator.mediaDevices?.getUserMedia) action("Start camera",async()=>{
    reset();
    const id=token;
    const capture = await navigator.mediaDevices.getUserMedia({video:{width:{ideal:1920}},audio:false});
    if (disposed || document.hidden || token!==id) { capture.getTracks().forEach(t=>t.stop()); return; }
    camera = capture;
    sourceName.textContent = "Camera";
    video.srcObject = camera;
    try {
      await video.play();
    } catch(error) {
      if (token!==id) return;
      reset();
      throw error;
    }
    if (token!==id) return;
    choose(sourceOnly);
    await run("Play");
  },live);
  input.onchange = guard(async()=>{
    const file=input.files[0];
    if (!file) return;
    stop(); release();
    const id=token;
    url=URL.createObjectURL(file);
    video.src=url;
    choose(sourceOnly);
    try {
      await video.play();
      if (token!==id) return;
      video.pause();
      sourceName.textContent = file.name;
      still.hidden = false;
      report("Video ready. Choose Play or a download format.");
    } catch(error) {
      if (token!==id) return;
      release();
      throw error;
    }
  });

  async function frame(n,id,settings,side) {
    if (url && Number.isFinite(video.duration) && video.duration>0) {
      const t=(n/fps)%video.duration;
      if (video.seeking || Math.abs(video.currentTime-t)>.001) {
        await new Promise((resolve,reject)=>{
          // A download can interrupt playback and start its own seek in the same turn.
          cancelSeek=video.onseeked=()=>{
            cancelSeek=video.onseeked=video.onerror=null;
            resolve();
          };
          video.onerror=()=>{
            cancelSeek=video.onseeked=video.onerror=null;
            reject(Error("Could not seek in this video."));
          };
          video.currentTime=t;
        });
      }
    }
    if(id!==token) return;
    if (camera || url) ctx.drawImage(video,0,0,buffer.width,buffer.height);
    await draw(buffer,preview,mode,n,settings,side,()=>id===token);
  }

  async function draw(source,target,movement,n,settings,side,current) {
    const phase=n%frameCount;
    const angle=phase/frameCount*Math.PI*2;
    const {width:w,height:h}=source;
    const data=source.getContext("2d").getImageData(0,0,w,h).data;
    const layout={...settings.layout};
    if (movement.shifts) layout.rowShifts=movement.shifts(phase);
    if (movement.offset) {
      layout.seed+=phase;
      for(let y=0;y<h;y++) {
        const offset=movement.offset(y,h,angle);
        for(let i=y*w*4;i<(y+1)*w*4;i+=4) {
          data[i]+=offset; data[i+1]+=offset; data[i+2]+=offset;
        }
      }
    }
    const image=await render({data:new Uint8Array(data.buffer),w,h},settings.recipe,layout,side);
    try { if (current()) compose(target,image,layout,side,source); }
    finally { image.close(); }
  }

  async function samples() {
    const photo=project.source;
    const pixels=new Uint8ClampedArray(await photo.pixels.arrayBuffer());
    if (disposed) return;
    const scale=Math.min(1,240/Math.max(photo.w,photo.h));
    const small=new OffscreenCanvas(Math.max(1,Math.round(photo.w*scale)),Math.max(1,Math.round(photo.h*scale)));
    const context=small.getContext("2d",{willReadFrequently:true});
    const still=await createImageBitmap(new ImageData(pixels,photo.w,photo.h),{
      resizeWidth:small.width,resizeHeight:small.height
    });
    let previous;
    try {
      while (!disposed) {
        const live=video.readyState>=2 && (url || camera);
        const key=JSON.stringify([project.recipe,project.layout,!!live,url,reduced.matches]);
        const changed=previous!==key;
        if (!exporting && !document.hidden && tiles[0].offsetWidth && (changed || !reduced.matches)) {
          context.drawImage(live ? video : still,0,0,small.width,small.height);
          const n=reduced.matches ? 0 : Math.floor(performance.now()/frameMs);
          for (const [i,movement] of movements.entries()) {
            if (disposed || exporting) break;
            if (changed || movement!==sourceOnly || live)
              await draw(small,tiles[i],movement,n,project,160,()=>!disposed);
          }
          if (!exporting) previous=key;
        }
        await wait(reduced.matches ? 400 : 150);
      }
    } finally { still.close(); }
  }

  function previewSide() {
    const stage=canvas.parentElement;
    const pixels=Math.max(stage.clientWidth,stage.clientHeight)*devicePixelRatio;
    return Math.min(1920,Math.max(960,Math.ceil(pixels),+project.recipe.split("|")[2]*3));
  }

  async function run(format) {
    stop();
    const id=token, play=format==="Play";
    exporting=!play;
    panel.parentElement.scrollTop=0;
    report(play ? "Preparing preview…" : "Preparing "+format+"…");
    transport.textContent = "Stop";
    transport.setAttribute("aria-pressed","true");
    // Playback follows history. An export keeps the settings it started with.
    const settings=play ? project : {recipe:project.recipe,layout:{...project.layout}};
    const photo=project.source;
    const w=video.videoWidth||photo.w, h=video.videoHeight||photo.h;
    const side=+size.value;
    const scale=Math.min(1,(play ? 1920 : side)/Math.max(w,h));
    buffer.width=Math.max(1,Math.round(w*scale));
    buffer.height=Math.max(1,Math.round(h*scale));
    for (const el of panel.querySelectorAll("button,input,select")) {
      el.disabled = play ? !!camera && !!el.closest("#motion-source") : el!==transport;
    }
    const frames=[];
    try {
      const realtime = camera || (url && !(Number.isFinite(video.duration) && video.duration>0));
      if (realtime) await video.play();
      if (id!==token) return;
      if(!camera && !url) {
        const img=await createImageBitmap(new ImageData(new Uint8ClampedArray(await photo.pixels.arrayBuffer()),w,h));
        if (id!==token) { img.close(); return; }
        ctx.drawImage(img,0,0,buffer.width,buffer.height);
        img.close();
      }
      const startName=photo.name.replace(/\.[^.]+$/,"");
      const start=performance.now();
      for(let n=0;play || n<frameCount;n++) {
        if(id!==token) return;
        const tick=play ? Math.floor((performance.now()-start)/frameMs) : n;
        await frame(tick,id,settings,play ? previewSide() : side);
        if(id!==token) return;
        canvas.hidden=true; preview.hidden=false;
        if(format==="GIF") {
          const {width,height}=preview;
          const rgb=preview.getContext("2d").getImageData(0,0,width,height).data;
          const pixels=new Uint8Array(width*height);
          for(let i=0,j=0;i<rgb.length;i+=4,j++)
            pixels[j]=(rgb[i]&224)|((rgb[i+1]>>3)&28)|(rgb[i+2]>>6);
          const bytes=await encodeGifFrame(width,height,pixels,n===0,n===frameCount-1);
          frames.push(new Blob([bytes]));
        } else if (!play) {
          if (!encoder) {
            const next=await videoEncoder(format,preview,fps);
            if (id!==token) { next.close(); return; }
            encoder=next;
          }
          await encoder.add(n);
        }
        if(id!==token) return;
        report(play ? (camera?"Camera on · Stop to disconnect":"Playing locally") : format+" · "+(n+1)+" / "+frameCount);
        if (play || realtime) await wait(Math.max(0,start+(tick+1)*frameMs-performance.now()));
      }
      if(id!==token) return;
      const blob=format==="GIF" ? new Blob(frames,{type:"image/gif"}) : await encoder.finish(frameCount);
      if (id!==token) return;
      if (!blob?.size) throw Error("Could not encode the clip.");
      download(blob,startName+"-motion."+format.toLowerCase());
    } catch (error) {
      if (id===token) throw error;
    } finally {
      if(id===token) { stop(); if(camera) release(); }
    }
  }
  const transport=action("Play",()=>transport.getAttribute("aria-pressed")==="true" ? reset() : run("Play"),
    panel.querySelector("#transport"));
  transport.removeAttribute("aria-label");
  for(const format of ["GIF","WebM","MP4"]) {
    if (format!=="GIF" && (!window.VideoEncoder || !window.VideoFrame)) continue;
    action(format,()=>run(format),panel.querySelector("#record"));
  }
  samples().catch(error=>{ if (!disposed) report(error.message); });
  return () => {
    disposed = true;
    document.removeEventListener("visibilitychange",hidden);
    window.removeEventListener("pagehide",reset);
    stop();
    release();
    preview.remove();
    report("Still selected. Camera off.");
  };
}
