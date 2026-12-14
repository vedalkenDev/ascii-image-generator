import {render, encodeGifFrame} from "./render.js";
import {compose} from "./print.js";

const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
const mediaTypes = {"WebM":"video/webm","MP4":"video/mp4"};
export function motion({panel,canvas,project,report,download,action,guard,autoplay}) {
  const preview = document.createElement("canvas");
  preview.id = "motion-preview";
  canvas.after(preview);
  const video = document.createElement("video");
  video.muted = video.playsInline = video.loop = true;
  const buffer = document.createElement("canvas");
  const ctx = buffer.getContext("2d",{willReadFrequently:true});
  let url, camera, token=0, recorder, stream, disposed=false;
  panel.innerHTML = `
    <section id="motion-tools" aria-label="Motion">
      <div id="transport">
        <label>Movement<select><option>Exposure wave</option><option>Print flicker</option><option>Source only</option></select></label>
      </div>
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
  const input = panel.querySelector("input"), mode = panel.querySelector("select");
  const size = panel.querySelector("#motion-size");
  const sourceName = panel.querySelector("#motion-source span");
  function describe() {
    panel.querySelector("#movement-help").textContent = [
      "A band of light travels down the image.",
      "Brightness and grain flicker like an old print.",
      "Only movement from a video or camera plays."
    ][mode.selectedIndex];
  }
  describe();
  mode.onchange = describe;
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
    if (recorder?.state==="recording") recorder.stop();
    stream?.getTracks().forEach(t=>t.stop());
    video.pause();
    preview.hidden = true;
    canvas.hidden = false;
    for(const el of panel.querySelectorAll("button,input,select")) el.disabled=false;
  }
  function reset() {
    stop();
    release();
    input.value="";
    if (mode.value==="Source only") { mode.selectedIndex=0; describe(); }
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
    mode.value="Source only";
    describe();
    await run("Play");
  },live);
  input.onchange = guard(async()=>{
    const file=input.files[0];
    if (!file) return;
    stop(); release();
    const id=token;
    url=URL.createObjectURL(file);
    video.src=url;
    mode.value="Source only";
    describe();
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
    const angle = n/30*Math.PI*2;
    if (url && Number.isFinite(video.duration) && video.duration>0) {
      const t=(n/10)%video.duration;
      if (Math.abs(video.currentTime-t)>.001) {
        await new Promise((resolve,reject)=>{
          video.onseeked=resolve;
          video.onerror=()=>reject(Error("Could not seek in this video."));
          video.currentTime=t;
        });
      }
    }
    if(id!==token) return;
    if (camera || url) ctx.drawImage(video,0,0,buffer.width,buffer.height);
    const {width:w,height:h}=buffer;
    const data=ctx.getImageData(0,0,w,h).data;
    if (mode.value!=="Source only") {
      for(let y=0;y<h;y++) {
        const offset=mode.value==="Exposure wave" ? 46*Math.sin(y/h*2*Math.PI-angle) :
          14*Math.sin(angle*5)+10*Math.sin(y*.83+angle*7);
        for(let i=y*w*4;i<(y+1)*w*4;i+=4) {
          data[i]+=offset; data[i+1]+=offset; data[i+2]+=offset;
        }
      }
    }
    const layout=mode.value==="Source only" ? settings.layout : {...settings.layout,seed:n+1};
    const image=await render({data:new Uint8Array(data.buffer),w,h},settings.recipe,layout,side);
    if (id===token) compose(preview,image,layout,side,buffer);
    image.close();
  }

  function previewSide() {
    const stage=canvas.parentElement;
    const pixels=Math.max(stage.clientWidth,stage.clientHeight)*devicePixelRatio;
    return Math.min(1920,Math.max(960,Math.ceil(pixels),+project.recipe.split("|")[2]*3));
  }

  // MediaRecorder timestamps frames by wall time. Finish rendering before
  // recording so a slow conversion cannot stretch the three-second clip.
  async function record(frames,format,id) {
    const screen=document.createElement("canvas");
    screen.width=preview.width;
    screen.height=preview.height;
    const context=screen.getContext("2d");
    stream=screen.captureStream(0);
    let track=stream.getVideoTracks()[0];
    if (!track.requestFrame) {
      track.stop();
      stream=screen.captureStream(10);
      track=null;
    }
    const mimeType=mediaTypes[format];
    recorder=new MediaRecorder(stream,{mimeType,videoBitsPerSecond:12000000});
    const chunks=[];
    const finished=new Promise(resolve=>{
      recorder.ondataavailable=e=>{if(e.data.size) chunks.push(e.data)};
      recorder.onstop=()=>resolve(new Blob(chunks,{type:mimeType}));
      recorder.onerror=()=>resolve(null);
    });
    report("Recording "+format+"…");
    let start;
    for (let i=0;i<frames.length;i++) {
      const bitmap=await createImageBitmap(frames[i]);
      frames[i]=null;
      if (i) await wait(Math.max(0,start+i*100-performance.now()));
      if (id!==token) { bitmap.close(); return; }
      if (!i) {
        recorder.start();
        start=performance.now();
      }
      context.drawImage(bitmap,0,0);
      bitmap.close();
      track?.requestFrame();
      await new Promise(resolve=>requestAnimationFrame(resolve));
      if (id!==token) return;
    }
    // Manual capture needs no new frames while the encoder drains its last sample.
    await wait(Math.max(0,start+frames.length*100-performance.now())+(track ? 100 : 0));
    if (id!==token) return;
    if (recorder.state==="recording") recorder.stop();
    return finished;
  }

  async function run(format) {
    stop();
    const id=token, play=format==="Play";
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
      for(let n=0;play || n<30;n++) {
        if(id!==token) return;
        const tick=play || realtime ? Math.floor((performance.now()-start)/100) : n;
        await frame(tick,id,settings,play ? previewSide() : side);
        if(id!==token) return;
        canvas.hidden=true; preview.hidden=false;
        if(format==="GIF") {
          const {width,height}=preview;
          const rgb=preview.getContext("2d").getImageData(0,0,width,height).data;
          const pixels=new Uint8Array(width*height);
          for(let i=0,j=0;i<rgb.length;i+=4,j++)
            pixels[j]=(rgb[i]&224)|((rgb[i+1]>>3)&28)|(rgb[i+2]>>6);
          const bytes=await encodeGifFrame(width,height,pixels,n===0,n===29);
          frames.push(new Blob([bytes]));
        } else if (!play) {
          const png=await new Promise(resolve=>preview.toBlob(resolve));
          if (!png) throw Error("Could not prepare the video frame.");
          frames.push(png);
        }
        if(id!==token) return;
        report(play ? (camera?"Camera on · Stop to disconnect":"Playing locally") : format+" · "+(n+1)+" / 30");
        if (play || realtime) await wait(Math.max(0,start+(tick+1)*100-performance.now()));
      }
      if(id!==token) return;
      const blob=format==="GIF" ? new Blob(frames,{type:"image/gif"}) : await record(frames,format,id);
      if (id!==token) return;
      if (!blob?.size) throw Error("Could not encode the clip.");
      download(blob,startName+"-motion."+format.toLowerCase());
    } finally {
      if(id===token) { stop(); if(camera) release(); }
    }
  }
  const transport=action("Play",()=>transport.getAttribute("aria-pressed")==="true" ? reset() : run("Play"),
    panel.querySelector("#transport"));
  transport.removeAttribute("aria-label");
  for(const format of ["GIF","WebM","MP4"]) {
    if(mediaTypes[format] && !window.MediaRecorder?.isTypeSupported(mediaTypes[format])) continue;
    action(format,()=>run(format),panel.querySelector("#record"));
  }
  if (autoplay) transport.click();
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
