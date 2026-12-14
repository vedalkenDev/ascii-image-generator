export const treatments = ["Editor","Photocopy","Riso","Dot matrix","Thermal","Teletext"];
export function renderModules() {
  return {
    js:document.querySelector('link[rel=modulepreload][href*="ascii-image-generator"]').href,
    wasm:document.querySelector('link[type="application/wasm"]').href,
  };
}

// Keep one render in flight. A new slider position supersedes queued full-size work.
let worker, cachedSource, active;
const queue = [];
function pump() {
  if (active || !queue.length) return;
  active = queue.shift();
  const {task} = active;
  try {
    if (!worker) {
      worker = new Worker(new URL("worker.js",import.meta.url),{type:"module"});
      worker.onmessage = ({data}) => {
        if (data.error) {
          cachedSource = null;
          active.reject(Error(data.error));
        } else active.resolve(data.result);
        active = null;
        pump();
      };
      worker.onerror = () => dispose();
    }
    const modules = renderModules();
    const source = task.source;
    worker.postMessage({...task,modules,source:cachedSource===source ? null : source},
      task.gif ? [task.gif.pixels.buffer] : []);
    if (source) cachedSource = source;
  } catch (error) {
    active.reject(error);
    active = null;
    pump();
  }
}
export function dispose() {
  worker?.terminate();
  worker = cachedSource = null;
  if (active) queue.push(active);
  active = null;
  for (const job of queue.splice(0)) job.reject(Error("Rendering stopped."));
}
function request(task) {
  return new Promise((resolve,reject) => {
    if (task.finish) {
      const i = queue.findIndex(job=>job.task.finish);
      if (i>=0) queue.splice(i,1)[0].resolve(null);
    }
    queue.push({task,resolve,reject});
    pump();
  });
}
export function render(source,recipe,layout,side,finish=false) {
  return request({source,recipe,layout:{...layout},side,finish});
}
export function encodeGifFrame(width,height,pixels,first,last) {
  return request({gif:{width,height,pixels,first,last}});
}

export async function printPixels(data,w,h,recipe,layout,side,engine) {
  if (layout.effect==="Editor") {
    const png = engine.studio_render(data,w,h,recipe,side,layout.reconstruct);
    return createImageBitmap(new Blob([png],{type:"image/png"}));
  }
  const raw = new OffscreenCanvas(w,h);
  raw.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(data.buffer),w,h),0,0);
  const scale = side/Math.max(w,h);
  const c = new OffscreenCanvas(Math.max(1,Math.round(w*scale)),Math.max(1,Math.round(h*scale)));
  const ctx = c.getContext("2d");
  const W = c.width, H = c.height;
  ctx.fillStyle="#fff";
  ctx.fillRect(0,0,W,H);
  ctx.drawImage(raw,0,0,W,H);
  const image = ctx.getImageData(0,0,W,H), px = image.data;
  let seed = layout.seed|0;
  function random() {
    seed = (Math.imul(1664525,seed)+1013904223)>>>0;
    return seed/4294967296;
  }
  const luma = i => (px[i]*.213+px[i+1]*.715+px[i+2]*.072)/255;
  const power = layout.strength;
  const pitch = Math.max(2, Math.round(side/Math.min(400,+recipe.split("|")[2])));
  if (layout.effect==="Dot matrix" || layout.effect==="Teletext") {
    const dots = layout.effect==="Dot matrix";
    const step = dots ? Math.max(3,pitch) : Math.max(3,pitch*2);
    ctx.fillStyle = dots ? "#efe9d6" : "#0b1014";
    ctx.fillRect(0,0,W,H);
    for(let y=0;y<H;y+=step) for(let x=0;x<W;x+=step) {
      const i = (y*W+x)*4;
      if(dots) {
        const r = step*.48*Math.pow(1-luma(i),.75/power);
        ctx.fillStyle="#1b2037";
        ctx.beginPath(); ctx.arc(x+step/2,y+step/2,r,0,Math.PI*2); ctx.fill();
      } else {
        const level = 130/power;
        const channel = index => px[i+index]>level?240:12;
        ctx.fillStyle = 'rgb('+channel(0)+','+channel(1)+','+channel(2)+')';
        ctx.fillRect(x,y,step,step);
      }
    }
  } else {
    const tones = new Float32Array(W*H);
    for(let i=0;i<tones.length;i++) tones[i]=luma(i*4);
    for(let y=0;y<H;y++) {
      const heat = random()*.07;
      for(let x=0;x<W;x++) {
        const j=y*W+x, i=j*4, v=tones[j];
        let r,g,b;
        if(layout.effect==="Photocopy") {
          const edge=v-tones[j-(x?1:0)];
          const value = (v-.49)*power*4+.5+edge*2+(random()-.5)*.34;
          r=g=b=12+230*Math.max(0,Math.min(1,value));
        } else if(layout.effect==="Riso") {
          const freq=2*Math.PI/pitch;
          const a = Math.sin((x+y*.4)*freq)*Math.cos((y-x*.4)*freq);
          const z = Math.sin((x-y*.6)*freq)*Math.cos((y+x*.6)*freq);
          const blue = (1-px[i]/255)*power > .48+a*.48 ? 1:0;
          const off=(j-Math.min(x,pitch))*4;
          const red = (1-px[off+2]/255)*power > .48+z*.48 ? 1:0;
          const grain=random()*13;
          r=250-208*blue-9*red-grain;
          g=242-90*blue-152*red-grain;
          b=210-36*blue-139*red-grain;
        } else {
          const black = v < .48*power+heat;
          const error = (v-(black?0:1))/16;
          if(x+1<W) tones[j+1]+=error*7;
          if(y+1<H) {
            if(x) tones[j+W-1]+=error*3;
            tones[j+W]+=error*5;
            if(x+1<W) tones[j+W+1]+=error;
          }
          r=black ? 30+heat*650 : 242;
          g=r+3; b=r+5;
        }
        px[i]=r; px[i+1]=g; px[i+2]=b;
      }
    }
    ctx.putImageData(image,0,0);
  }
  // Raster treatments have no letters. Keep their original sliding bands.
  if (layout.reconstruct<1) {
    const print=c.transferToImageBitmap();
    const bands=48;
    for (let i=0;i<bands;i++) {
      const y=Math.round(i*H/bands), height=Math.round((i+1)*H/bands)-y;
      if (!height) continue;
      const distance=Math.abs((i+.5)/bands*2-1);
      const t=Math.max(0,Math.min(1,(layout.reconstruct-.55*distance)/.45));
      const travel=.15+.32*((i*17)%31)/31;
      const shift=Math.fround((i%2 ? -travel : travel)*(1-t*t*(3-2*t)));
      const x=(Math.round(shift*W)+W)%W;
      ctx.drawImage(print,0,y,W,height,x,y,W,height);
      if (x) ctx.drawImage(print,0,y,W,height,x-W,y,W,height);
    }
    print.close();
  }
  return c.transferToImageBitmap();
}
