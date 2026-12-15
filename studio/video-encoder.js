// MIT-licensed npm distributions. See vendor/*-LICENSE.txt.
// mp4-muxer 5.2.2 and webm-muxer 5.1.4 (with final sample duration).
const formats = {
  MP4:{codec:"avc1.420033",track:"avc",load:()=>import("./vendor/mp4-muxer.js")},
  WebM:{codec:"vp8",track:"V_VP8",load:()=>import("./vendor/webm-muxer.js")}
};

export async function videoEncoder(format, canvas, fps) {
  const {codec,track,load}=formats[format];
  const width=canvas.width+(canvas.width%2), height=canvas.height+(canvas.height%2);
  const config={codec,width,height,framerate:fps,bitrate:12000000,latencyMode:"quality"};
  if (!window.VideoEncoder || !window.VideoFrame || !(await VideoEncoder.isConfigSupported(config)).supported)
    throw Error(format+" is unavailable at this size in this browser. Try GIF.");
  const {Muxer,ArrayBufferTarget}=await load();
  const target=new ArrayBufferTarget();
  const muxer=new Muxer({
    target,video:{codec:track,width,height,frameRate:fps},
    ...(format==="MP4" ? {fastStart:"in-memory"} : {})
  });
  const surface=width===canvas.width && height===canvas.height ? canvas : new OffscreenCanvas(width,height);
  const padding=surface===canvas ? null : surface.getContext("2d");
  const time=index=>Math.round(index*1000000/fps);
  let failure, count=0;
  const encoder=new VideoEncoder({
    output(chunk,meta) {
      try { muxer.addVideoChunk(chunk,meta); count++; }
      catch (error) { failure=error; }
    },
    error(error) { failure=error; }
  });
  const close=()=>{ if (encoder.state!=="closed") encoder.close(); };
  try { encoder.configure(config); }
  catch (error) { close(); throw error; }
  return {
    close,
    async add(index) {
      if (failure) throw failure;
      if (padding) {
        // Extend the edge pixels without resampling the glyphs.
        const {width:w,height:h}=canvas;
        padding.drawImage(canvas,0,0);
        if (width>w) padding.drawImage(canvas,w-1,0,1,h,w,0,1,h);
        if (height>h) padding.drawImage(surface,0,h-1,width,1,0,h,width,1);
      }
      const timestamp=time(index);
      const frame=new VideoFrame(surface,{timestamp,duration:time(index+1)-timestamp});
      try { encoder.encode(frame,{keyFrame:index===0}); }
      finally { frame.close(); }
      if (encoder.encodeQueueSize>3) await encoder.flush();
    },
    async finish(expected) {
      await encoder.flush();
      if (failure) throw failure;
      if (count!==expected) throw Error("The encoder dropped frames. Try a smaller size.");
      muxer.finalize();
      return new Blob([target.buffer],{type:"video/"+format.toLowerCase()});
    }
  };
}
