import {sizes} from "./print.js";
import {treatments} from "./render.js";

const ranges = {margin:[0,25],zoom:[1,3],x:[0,100],y:[0,100],strength:[.55,1.6],
  seed:[1,2147483647],radius:[5,95],focusX:[0,100],focusY:[0,100]};
const enums = {size:Object.keys(sizes),fit:["Cover","Contain"],effect:treatments,
  type:["Mono","Serif","Sans"],mask:["Off","Keep centre","Keep edges"]};
const styleKeys = ["effect","strength","seed","mask","radius","focusX","focusY"];
const invalid = () => { throw Error("This project or style is damaged or unsupported."); };

export function pack({recipe,layout,source,crop},style) {
  const meta = style
    ? {recipe,layout:Object.fromEntries(styleKeys.map(k=>[k,layout[k]]))}
    : {recipe,layout,crop,name:source.name,w:source.w,h:source.h};
  const header = new TextEncoder().encode(JSON.stringify(meta));
  const size = new DataView(new ArrayBuffer(4));
  size.setUint32(0,header.length);
  return new Blob([style?"CAS1":"CAP1",size,header,style?"":source.pixels]);
}

export async function unpack(file,defaults,canonical) {
  const magic = await file.slice(0,4).text();
  const style = magic==="CAS1";
  if ((!style && magic!=="CAP1") || file.size<9) invalid();
  const n = new DataView(await file.slice(4,8).arrayBuffer()).getUint32(0);
  if (n>16384 || n+8>file.size) invalid();
  let meta;
  try { meta=JSON.parse(await file.slice(8,n+8).text()); } catch { invalid(); }
  if (typeof meta?.recipe!=="string" || !meta.layout) invalid();
  const recipe=canonical(meta.recipe);
  const layout={};
  for(const k of style?styleKeys:Object.keys(defaults)) {
    const v=meta.layout[k];
    if(typeof v!==typeof defaults[k]) invalid();
    if(enums[k] && !enums[k].includes(v)) invalid();
    if(ranges[k] && !(v>=ranges[k][0] && v<=ranges[k][1])) invalid();
    if((k==="ink"||k==="paper") && !/^#[0-9a-f]{6}$/i.test(v)) invalid();
    if((k==="caption" && v.length>72)||(k==="serial" && v.length>24)) invalid();
    layout[k]=v;
  }
  const pixels=file.slice(n+8);
  if(style) {
    if(pixels.size) invalid();
    return {recipe,layout};
  }
  const {w,h,name}=meta;
  if(typeof name!=="string" || name.length>1024 ||
    ![w,h].every(x=>Number.isInteger(x)&&x>0&&x<=2048) || pixels.size!==w*h*4) invalid();
  const {crop}=meta;
  if(crop!==undefined) {
    if(!Array.isArray(crop)||crop.length!==4||!crop.every(Number.isInteger)) invalid();
    const [x,y,width,height]=crop;
    if(x<0||y<0||width<1||height<1||x+width>w||y+height>h) invalid();
  }
  return {recipe,layout,crop,source:{w,h,name,pixels},exports:[]};
}
