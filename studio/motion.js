import {render, encodeGif} from "./render.js";
import {compose} from "./print.js";

const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
const mediaTypes = {"WebM":"video/webm","MP4":"video/mp4"};
export function motion({panel,canvas,project,report,download,action,guard}) {
  const preview = document.createElement("canvas");
  preview.id = "motion-preview";
  canvas.after(preview);
  const video = document.createElement("video");
  video.muted = video.playsInline = video.loop = true;
  const buffer = document.createElement("canvas");
  const ctx = buffer.getContext("2d",{willReadFrequently:true});
  let url, camera, token=0, recorder, stream, disposed=false;
  panel.innerHTML = `
    <h2>Motion</h2><p>Animate this still or process a short video locally. Clips are silent. Camera and video frames stay out of the archive.</p>
    <label>Video file<input type="file" accept="video/*"></label>
    <div id="live"></div>
    <label>Movement<select><option>Exposure wave</option><option>Print flicker</option><option>Source only</option></select></label>
    <p>Three seconds at 10 frames per second. Up to 640 px on the long edge.</p>
    <div id="record"></div>
    <p id="motion-note">Save edition and Download PNG use the still.</p>`;
  const input = panel.querySelector("input"), mode = panel.querySelector("select");
  function release() {
    camera?.getTracks().forEach(t=>t.stop());
    camera = null;
    video.pause();
    video.srcObject = null;
    video.removeAttribute("src");
    if (url) URL.revokeObjectURL(url);
    url = null;
  }
  function stop() {
    token++;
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
    report("Still selected. Camera off.");
  }
  function hidden() {
    if (document.hidden && camera) reset();
  }
  document.addEventListener("visibilitychange",hidden);
  window.addEventListener("pagehide",reset);
  preview.hidden=true;
  const live = panel.querySelector("#live");
  action("Use still",reset,live);
  if (navigator.mediaDevices?.getUserMedia) action("Start camera",async()=>{
    reset();
    const id=token;
    const capture = await navigator.mediaDevices.getUserMedia({video:{width:{ideal:640}},audio:false});
    if (disposed || document.hidden || token!==id) { capture.getTracks().forEach(t=>t.stop()); return; }
    camera = capture;
    video.srcObject = camera;
    try {
      await video.play();
      mode.value="Source only";
      await run("Play");
    } catch(error) { reset(); throw error; }
  },live);
  input.onchange = guard(async()=>{
    const file=input.files[0];
    if (!file) return;
    stop(); release();
    url=URL.createObjectURL(file);
    video.src=url;
    mode.value="Source only";
    try { await video.play(); video.pause(); report("Video ready. Choose Play or a file format."); }
    catch(error) { release(); throw error; }
  });

  async function frame(n,id,settings) {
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
    const recipe=settings.recipe.split("|");
    recipe[2]=Math.min(128,+recipe[2]);
    const layout=mode.value==="Source only" ? settings.layout : {...settings.layout,seed:n+1};
    const image=await render({data:new Uint8Array(data.buffer),w,h},recipe.join("|"),layout,640);
    if (id===token) compose(preview,image,layout,640,buffer);
    image.close();
  }

  async function run(format) {
    stop();
    const id=token, play=format==="Play";
    // Playback follows history. An export keeps the settings it started with.
    const settings=play ? project : {recipe:project.recipe,layout:{...project.layout}};
    const photo=project.source;
    const w=video.videoWidth||photo.w, h=video.videoHeight||photo.h;
    const scale=Math.min(1,640/Math.max(w,h));
    buffer.width=Math.max(1,Math.round(w*scale));
    buffer.height=Math.max(1,Math.round(h*scale));
    for (const el of panel.querySelectorAll("button,input,select")) {
      el.disabled = el!==cancel && !(play && el.closest("#record") && el.textContent!=="Play");
    }
    let frames, finished, capture;
    try {
      const realtime = camera || (url && !(Number.isFinite(video.duration) && video.duration>0));
      if (realtime) await video.play();
      if (id!==token) return;
      if(!camera && !url) {
        const img=await createImageBitmap(new ImageData(new Uint8ClampedArray(await photo.pixels.arrayBuffer()),w,h));
        ctx.drawImage(img,0,0,buffer.width,buffer.height);
        img.close();
      }
      const startName=photo.name.replace(/\.[^.]+$/,"");
      for(let n=0;play || n<30;n++) {
        if(id!==token) return;
        const begin=performance.now();
        await frame(n,id,settings);
        if(id!==token) return;
        if(!n) {
          canvas.hidden=true; preview.hidden=false;
          if(format==="GIF") frames=new Uint8Array(preview.width*preview.height*30);
          if(mediaTypes[format]) {
            stream=preview.captureStream(0);
            capture=stream.getVideoTracks()[0];
            if (!capture.requestFrame) {
              capture.stop();
              capture=null;
              stream=preview.captureStream(10);
            }
            recorder=new MediaRecorder(stream,{mimeType:mediaTypes[format]});
            const chunks=[];
            finished=new Promise((resolve,reject)=>{
              recorder.ondataavailable=e=>{if(e.data.size) chunks.push(e.data)};
              recorder.onstop=()=>resolve(new Blob(chunks,{type:mediaTypes[format]}));
              recorder.onerror=()=>reject(Error("Video encoder failed"));
            });
            recorder.start();
          }
        }
        if (capture) {
          // The track samples on the next paint. Present every completed
          // frame even when conversion and the display run at different rates.
          capture.requestFrame();
          await new Promise(resolve=>requestAnimationFrame(resolve));
          if(id!==token) return;
        }
        if(frames) {
          const {width,height}=preview;
          const rgb=preview.getContext("2d").getImageData(0,0,width,height).data;
          for(let i=0,j=n*width*height;i<rgb.length;i+=4,j++)
            frames[j]=(rgb[i]&224)|((rgb[i+1]>>3)&28)|(rgb[i+2]>>6);
        }
        report(play ? (camera?"Camera on · Stop to disconnect":"Playing locally") : format+" · "+(n+1)+" / 30");
        if (!frames || realtime) await wait(Math.max(0,100-(performance.now()-begin)));
      }
      if(id!==token) return;
      let blob;
      if(frames) blob=new Blob([await encodeGif(preview.width,preview.height,frames)],{type:"image/gif"});
      else { recorder.stop(); blob=await finished; }
      if(id===token && blob.size) download(blob,startName+"-motion."+format.toLowerCase());
    } finally {
      if(id===token) { stop(); if(camera) release(); }
    }
  }
  const cancel=action("Stop",reset,live);
  for(const format of ["Play","GIF","WebM","MP4"]) {
    if(mediaTypes[format] && !window.MediaRecorder?.isTypeSupported(mediaTypes[format])) continue;
    action(format,()=>run(format),panel.querySelector("#record"));
  }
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
