// SPDX-License-Identifier: AGPL-3.0-or-later
// In-app capture (0003 §6.5, 0008 §4, 0009 §1.9; plan 0075). Runs the
// camera, microphone and encoders for the open capture sheet (#qv-capture)
// and sends what they produce to Rust as it is produced, as binary bodies of
// the one command (prefix QVC1 and a 48-byte header, qv_ui_api::capture).
// Nothing is kept here beyond the piece in flight, which is zeroed once
// sent, and nothing becomes a blob the engine could page to disk:
// - recordings are encoded with WebCodecs (VideoEncoder, AudioEncoder);
//   Chromium engines (Android System WebView, WebView2) read the camera and
//   microphone with MediaStreamTrackProcessor; WebKitGTK, which lacks it,
//   draws the camera's frames on a canvas and taps the microphone with an
//   AudioWorklet (capture-worklet.js). MediaRecorder is not used: WebKitGTK's
//   can deadlock its web process when stopped (WEBKIT.md W14);
// - a photo is the current frame drawn on a canvas and encoded as a JPEG
//   data URL (a string, never a blob, and without EXIF metadata).
// Rust owns the sheet's state (data-qv-phase, data-qv-kind); this script
// owns the shutter, record, stop and switch buttons, the timer, the levels
// and the still. Camera frames, encoder buffers and these copies keep the
// best-effort cleanup limits of 0008 §4.4.
"use strict";
const CAP_MAX=65536,CAP_HEAD=48,CAP_PIECE=CAP_MAX-CAP_HEAD;
const CAP_OP={live:1,begin:2,track:3,sample:4,bytes:5,end:6,fail:7};
const CAP_KEY=1,CAP_FIRST=2,CAP_LAST=4,CAP_HIDDEN=8;
const CAP_JPEG=1,CAP_CODECS=2;
const CAP_H264=1,CAP_AAC=2,CAP_OPUS=3;
const CAP_DENIED=1,CAP_NO_DEVICE=2,CAP_BUSY=3,CAP_UNSUPPORTED=4,CAP_INTERRUPTED=5,CAP_OTHER=6;
// Bytes waiting for the bridge, at most; past it the recording stops.
const CAP_BACKLOG=32*1024*1024;
let capSession=null;

function capTokenBytes(hex){
    if(!/^[0-9a-f]{32}$/.test(hex))return null;
    const t=new Uint8Array(16);
    for(let i=0;i<16;i++)t[i]=parseInt(hex.substr(i*2,2),16);
    return t;
}
// One body: the header (qv_ui_api::capture) and the payload. The sequence
// number is taken here, in send order.
function capEncode(c,op,f,payload){
    const n=payload?payload.byteLength:0;
    if(n>CAP_PIECE)throw new Error("piece");
    const out=new Uint8Array(CAP_HEAD+n),view=new DataView(out.buffer);
    out.set([0x51,0x56,0x43,0x31]);out.set(c.token,4);
    view.setUint32(20,c.seq>>>0,true);c.seq=(c.seq+1)>>>0;
    out[24]=op;out[25]=f.track||0;out[26]=f.flags||0;out[27]=f.format||0;
    view.setBigInt64(28,BigInt(Math.round(f.time||0)),true);
    view.setUint32(36,(f.a||0)>>>0,true);view.setUint32(40,(f.b||0)>>>0,true);
    if(n)out.set(payload,CAP_HEAD);
    return out;
}
// The reply: "ok", or the error's name (too_large, malformed, not_found…).
function capReply(r){
    let bytes=null;
    if(r instanceof ArrayBuffer)bytes=new Uint8Array(r);
    else if(r instanceof Uint8Array)bytes=r;
    else if(Array.isArray(r))bytes=Uint8Array.from(r);
    if(!bytes)return "malformed";
    const text=new TextDecoder().decode(bytes);
    if(text==='"ok"')return "ok";
    try{const v=JSON.parse(text);if(v&&typeof v.error==="string")return v.error;}catch{}
    return "malformed";
}
// Queues one body; bodies go out one at a time, in order. The payload is
// copied now and every copy is zeroed once sent.
function capSend(c,op,f={},payload=null){
    const copy=payload&&payload.byteLength?new Uint8Array(payload):null;
    const n=copy?copy.byteLength:0;
    c.backlog+=n;
    const sent=c.chain.then(async()=>{
        if(c.dead){copy?.fill(0);return "stale";}
        const body=capEncode(c,op,f,copy);
        copy?.fill(0);
        try{
            const internals=window.__TAURI_INTERNALS__;
            if(!internals)return "unavailable";
            return capReply(await internals.invoke("qv",body));
        }catch{return "unavailable";}
        finally{body.fill(0);c.backlog-=n;}
    });
    c.chain=sent.then(()=>{},()=>{});
    return sent;
}
function capTz(){return 1440-new Date().getTimezoneOffset();}
function capFailCode(e){
    switch(e&&e.name){
        case "NotAllowedError":case "SecurityError":return CAP_DENIED;
        case "NotFoundError":case "OverconstrainedError":return CAP_NO_DEVICE;
        case "NotReadableError":case "AbortError":return CAP_BUSY;
        case "TypeError":case "NotSupportedError":return CAP_UNSUPPORTED;
        default:return CAP_OTHER;
    }
}
function capHuman(n){
    if(n<1000)return `${n} B`;
    if(n<1e6)return `${(n/1e3).toFixed(0)} kB`;
    return `${(n/1e6).toFixed(n<1e7?1:0)} MB`;
}
function capOpen(root){
    const hex=root.getAttribute("data-qv-capture")||"";
    const token=capTokenBytes(hex);
    if(!token)return null;
    return {hex,token,seq:0,dead:false,gen:0,kind:root.getAttribute("data-qv-kind"),phase:"",
        stream:null,opening:false,announced:false,chain:Promise.resolve(),backlog:0,rec:null,
        cams:[],deviceId:"",facing:"environment",levels:null,timer:0,
        view:document.getElementById("qv-cap-view"),still:document.getElementById("qv-cap-still")};
}
function capConstraints(c){
    const camera=extra=>c.deviceId?{deviceId:{exact:c.deviceId},...extra}:{facingMode:{ideal:c.facing},...extra};
    const voice={echoCancellation:true,noiseSuppression:true,autoGainControl:true};
    if(c.kind==="photo")return {video:camera({width:{ideal:4096},height:{ideal:3072}}),audio:false};
    // Engines with MediaStreamTrackProcessor (phones, Windows) encode in
    // hardware: about 1080p. WebKitGTK copies each frame through a canvas
    // and encodes in software: about 720p keeps that in real time. Ideal
    // sizes only, so no camera fails them (a phone held upright swaps width
    // and height).
    if(c.kind==="video"){
        const [w,h]=typeof MediaStreamTrackProcessor==="function"?[1920,1080]:[1280,720];
        return {video:camera({width:{ideal:w},height:{ideal:h},frameRate:{ideal:30,max:30}}),audio:voice};
    }
    return {video:false,audio:voice};
}
async function capStart(c){
    const gen=++c.gen;
    // Opening lasts until the sheet is ready to record (see capWarm).
    c.opening=true;c.announced=false;
    const media=navigator.mediaDevices;
    if(!media||typeof media.getUserMedia!=="function"){c.opening=false;capFail(c,CAP_UNSUPPORTED);return;}
    let stream;
    try{stream=await media.getUserMedia(capConstraints(c));}
    catch(e){c.opening=false;if(!c.dead&&gen===c.gen)capFail(c,capFailCode(e));return;}
    if(c.dead||gen!==c.gen||document.hidden||!["starting","live"].includes(c.phase)){
        c.opening=false;
        for(const t of stream.getTracks())t.stop();
        return;
    }
    c.stream=stream;
    const current=()=>!c.dead&&c.stream===stream&&gen===c.gen;
    for(const t of stream.getTracks())t.addEventListener("ended",()=>{
        if(c.stream!==stream||c.dead)return;
        if(c.rec)capStop(c.rec,0);
        capFail(c,CAP_INTERRUPTED);
    });
    if(c.kind!=="audio"&&c.view){
        c.view.srcObject=stream;c.view.muted=true;
        c.view.play().catch(()=>{});
    }
    if(c.kind==="audio")capLevels(c,stream);
    // The encoders warm while the first frame comes.
    const warmed=capWarm(c);
    if(c.kind!=="audio"&&c.view){
        // Live means a frame to take: the shutter waits for the first one.
        // A stream that shows nothing is attached once more, then reported.
        let shown=await capFirstFrame(c.view);
        if(!current())return;
        if(!shown){
            c.view.srcObject=null;c.view.srcObject=stream;
            c.view.play().catch(()=>{});
            shown=await capFirstFrame(c.view);
            if(!current())return;
        }
        if(!shown){c.opening=false;capFail(c,CAP_INTERRUPTED);return;}
    }
    await capCameras(c);
    await warmed;
    if(!current())return;
    c.opening=false;
    c.announced=true;
    capSend(c,CAP_OP.live);
}
// Encoders and the sound tap are made while the sheet opens: WebKitGTK
// blocks its page for seconds the first time it makes them, which after a
// tap on record would delay recording and swallow a quick Stop. Live
// therefore means ready to record at once.
async function capWarm(c){
    capCool(c);
    if(c.kind==="photo"||typeof VideoEncoder!=="function"||typeof AudioEncoder!=="function")return;
    const warm={vconfig:null,aconfig:null,context:null,shared:false};
    c.warm=warm;
    const tracks=typeof MediaStreamTrackProcessor==="function";
    const video=c.kind==="video"?c.stream.getVideoTracks()[0]:null;
    const audio=c.stream.getAudioTracks()[0]||null;
    const warmVideo=async()=>{
        if(!video)return;
        // The track's size: the shown frame is that size (and the canvas copy is).
        const s=video.getSettings();
        const w=s.width||1280,h=s.height||720;
        const base={width:w&~1,height:h&~1,bitrate:capBitrate(w,h),framerate:30,avc:{format:"avc"},latencyMode:"realtime"};
        for(const codec of ["avc1.640028","avc1.4d0028","avc1.42e028","avc1.42e01f"]){
            try{if((await VideoEncoder.isConfigSupported({...base,codec})).supported){warm.vconfig={...base,codec};break;}}catch{}
        }
        if(warm.vconfig){
            const e=new VideoEncoder({output(){},error(){}});
            try{e.configure(warm.vconfig);}finally{e.close();}
        }
    };
    const warmAudio=async()=>{
        if(!audio||tracks)return;
        const Context=window.AudioContext||window.webkitAudioContext;
        if(!Context||typeof AudioWorkletNode!=="function")return;
        // Audio already has a context for its levels: one output is enough
        // (opening one can take seconds without a sound server).
        const context=c.levels?.context||new Context();
        warm.context=context;
        warm.shared=context===c.levels?.context;
        await context.audioWorklet.addModule("capture-worklet.js");
        for(const codec of ["mp4a.40.2","opus"]){
            const config={codec,sampleRate:context.sampleRate,numberOfChannels:1,bitrate:128000};
            try{if((await AudioEncoder.isConfigSupported(config)).supported){warm.aconfig=config;break;}}catch{}
        }
        if(warm.aconfig){
            const e=new AudioEncoder({output(){},error(){}});
            try{e.configure(warm.aconfig);}finally{e.close();}
        }
    };
    try{await Promise.all([warmVideo(),warmAudio()]);}catch{}
    // Cooled meanwhile (closed, another kind): drop what was made.
    if(c.warm!==warm&&warm.context&&!warm.shared){try{warm.context.close();}catch{}}
}
function capCool(c){
    if(c.warm?.context&&!c.warm.shared){try{c.warm.context.close();}catch{}}
    c.warm=null;
}
// Resolves once the element shows a frame (true), or after 8 s (whether it does).
function capFirstFrame(view){
    const ready=()=>view.readyState>=2&&view.videoWidth>0;
    return new Promise(resolve=>{
        if(ready()){resolve(true);return;}
        const events=["loadeddata","resize","playing","timeupdate"];
        let timer=0;
        const check=()=>{if(ready())done(true);};
        const done=ok=>{clearTimeout(timer);for(const e of events)view.removeEventListener(e,check);resolve(ok);};
        for(const e of events)view.addEventListener(e,check);
        timer=setTimeout(()=>done(ready()),8000);
    });
}
function capFail(c,code){
    capStopStream(c);
    capSend(c,CAP_OP.fail,{format:code});
}
function capStopStream(c){
    // A start still in progress belongs to the old generation and stops itself.
    c.gen++;
    c.opening=false;
    capCool(c);
    if(c.levels){
        cancelAnimationFrame(c.levels.raf);
        try{c.levels.source.disconnect();}catch{}
        try{c.levels.context.close();}catch{}
        c.levels.data.fill(0);
        c.levels=null;
    }
    if(c.stream){for(const t of c.stream.getTracks())t.stop();c.stream=null;}
    if(c.view){try{c.view.pause();}catch{}c.view.srcObject=null;}
    c.announced=false;
}
// The cameras to switch between, and whether this one mirrors (a front
// camera, or a computer's only camera, faces the user).
async function capCameras(c){
    c.cams=[];
    if(c.kind!=="audio"){
        try{c.cams=(await navigator.mediaDevices.enumerateDevices()).filter(d=>d.kind==="videoinput"&&d.deviceId);}catch{}
        const settings=c.stream?.getVideoTracks()[0]?.getSettings?.()||{};
        c.deviceId=settings.deviceId||c.deviceId;
        const facing=settings.facingMode||"";
        const mirror=facing==="user"||(!facing&&c.cams.length<2);
        c.view?.classList.toggle("mirror",mirror);
    }
    capShowFlip(c);
}
function capShowFlip(c){
    const button=document.querySelector("#qv-capture [data-qv-cap=flip]");
    if(button)button.hidden=c.cams.length<2||!!c.rec;
}
function capFlip(c){
    if(c.rec||c.cams.length<2)return;
    const i=c.cams.findIndex(d=>d.deviceId===c.deviceId);
    c.deviceId=c.cams[(i+1)%c.cams.length].deviceId;
    capStopStream(c);
    capStart(c);
}
// Live levels for audio: an analyser on the microphone, nothing played.
function capLevels(c,stream){
    const canvas=document.getElementById("qv-cap-levels");
    const Context=window.AudioContext||window.webkitAudioContext;
    if(!canvas||!Context||!stream.getAudioTracks().length)return;
    let context;
    try{context=new Context();}catch{return;}
    const source=context.createMediaStreamSource(stream);
    const analyser=context.createAnalyser();
    analyser.fftSize=1024;
    source.connect(analyser);
    const state={context,source,analyser,data:new Float32Array(analyser.fftSize),history:new Array(48).fill(0),raf:0,last:0};
    const draw=t=>{
        if(c.dead||c.levels!==state)return;
        state.raf=requestAnimationFrame(draw);
        if(t-state.last<55)return;
        state.last=t;
        analyser.getFloatTimeDomainData(state.data);
        let sum=0;
        for(const v of state.data)sum+=v*v;
        const level=Math.min(1,Math.pow(Math.sqrt(sum/state.data.length)*5,0.7));
        state.history.push(level);state.history.shift();
        capPaint(canvas,state.history,c.phase==="recording");
    };
    state.raf=requestAnimationFrame(draw);
    c.levels=state;
}
function capPaint(canvas,history,recording){
    const ratio=window.devicePixelRatio||1,w=canvas.clientWidth,h=canvas.clientHeight;
    if(!w||!h)return;
    if(canvas.width!==Math.round(w*ratio)||canvas.height!==Math.round(h*ratio)){canvas.width=Math.round(w*ratio);canvas.height=Math.round(h*ratio);}
    const g=canvas.getContext("2d");
    g.setTransform(ratio,0,0,ratio,0,0);g.clearRect(0,0,w,h);
    const n=history.length,gap=4,bar=Math.max(2,(w-gap*(n-1))/n);
    g.fillStyle=recording?"#ff5c5c":"rgba(238,242,243,.5)";
    for(let i=0;i<n;i++){
        const bh=Math.max(4,history[i]*h),x=i*(bar+gap),y=(h-bh)/2,r=Math.min(bar/2,bh/2);
        g.beginPath();
        g.moveTo(x+r,y);g.arcTo(x+bar,y,x+bar,y+bh,r);g.arcTo(x+bar,y+bh,x,y+bh,r);g.arcTo(x,y+bh,x,y,r);g.arcTo(x,y,x+bar,y,r);
        g.fill();
    }
}
function capTimer(c,r){
    const time=document.getElementById("qv-cap-time"),size=document.getElementById("qv-cap-size");
    const tick=()=>{
        const s=Math.floor((performance.now()-r.start)/1000);
        if(time)time.textContent=`${Math.floor(s/60)}:${String(s%60).padStart(2,"0")}`;
        if(size)size.textContent=r.size?capHuman(r.size):"";
    };
    tick();
    clearInterval(c.timer);
    c.timer=setInterval(tick,250);
}
function capCheck(c,r,reply){
    if(reply==="ok"||c.rec!==r||!r.on)return;
    // The bound is reached: keep what fits. Anything else: Rust dropped it.
    if(reply==="too_large")capStop(r,0);
    else capAbandon(r);
}
// A photo: the live frame, as a JPEG data URL decoded here.
async function capShoot(c){
    if(c.rec||c.phase!=="live"||!c.stream||!c.view||!c.still)return;
    const r={kind:"photo",on:true,c};
    c.rec=r;
    if(!await capFirstFrame(c.view)||c.dead||c.rec!==r){if(c.rec===r)c.rec=null;return;}
    const w=c.view.videoWidth,h=c.view.videoHeight;
    c.still.width=w;c.still.height=h;
    c.still.getContext("2d").drawImage(c.view,0,0,w,h);
    // The photo is this frame: it holds over the viewfinder at once, and the
    // page paints it and the flash before the JPEG encoding below blocks
    // the thread (owner report 2026-11-30: the view kept moving after the
    // tap). A hidden page paints nothing, so the wait is bounded.
    c.still.setAttribute("data-qv-shot","");
    const flash=document.getElementById("qv-cap-flash");
    if(flash){flash.classList.remove("on");void flash.offsetWidth;flash.classList.add("on");}
    await new Promise(resolve=>{requestAnimationFrame(()=>setTimeout(resolve,0));setTimeout(resolve,100);});
    if(c.dead||c.rec!==r){if(c.rec===r)c.rec=null;capUnshoot(c);return;}
    const url=c.still.toDataURL("image/jpeg",0.92);
    const text=atob(url.slice(url.indexOf(",")+1));
    const bytes=new Uint8Array(text.length);
    for(let i=0;i<text.length;i++)bytes[i]=text.charCodeAt(i);
    capSend(c,CAP_OP.begin,{format:CAP_JPEG,a:capTz()});
    let ok=true;
    for(let at=0;at<bytes.length&&ok;at+=CAP_PIECE)ok=(await capSend(c,CAP_OP.bytes,{},bytes.subarray(at,at+CAP_PIECE)))==="ok";
    bytes.fill(0);
    if(ok)await capSend(c,CAP_OP.end);
    if(c.rec===r)c.rec=null;
    // Not kept (a refused piece): back to the live view.
    if(!ok)capUnshoot(c);
}
// The held photo leaves the viewfinder (retake, a dropped photo, closing).
function capUnshoot(c){
    if(!c.still)return;
    c.still.removeAttribute("data-qv-shot");
    c.still.width=0;c.still.height=0;
}
async function capRecord(c){
    if(c.rec||c.phase!=="live"||!c.stream)return;
    try{c.levels?.context.resume();}catch{}
    const codecs=typeof VideoEncoder==="function"&&typeof AudioEncoder==="function"&&typeof AudioData==="function"&&typeof VideoFrame==="function";
    if(!codecs){capFail(c,CAP_UNSUPPORTED);return;}
    capRecordCodecs(c);
}
function capBitrate(w,h){return w*h>1280*720?5_000_000:2_500_000;}
// WebCodecs: frames and sound in, encoded chunks out to Rust; no blob.
async function capRecordCodecs(c){
    const video=c.kind==="video"?c.stream.getVideoTracks()[0]||null:null;
    const audio=c.stream.getAudioTracks()[0]||null;
    if((c.kind==="video"&&!video)||(c.kind==="audio"&&!audio)){capFail(c,CAP_NO_DEVICE);return;}
    const r={kind:"codecs",on:true,c,start:performance.now(),size:0,readers:[],sent:[false,false],
        gate:!video,video:null,audio:null,vconfig:null,aconfig:null,timer:0,context:null,tap:null,canvas:null};
    c.rec=r;
    capShowFlip(c);
    const warm=c.warm;
    if(video){
        r.vconfig=warm?.vconfig||null;
        if(!r.vconfig||!r.vconfig.width||!r.vconfig.height){if(c.rec===r)c.rec=null;capFail(c,CAP_UNSUPPORTED);return;}
        r.video=new VideoEncoder({output:(chunk,meta)=>capEmit(r,0,chunk,meta),error:()=>capStop(r,0)});
        r.video.configure(r.vconfig);
    }
    capSend(c,CAP_OP.begin,{format:CAP_CODECS,a:capTz()});
    capTimer(c,r);
    if(video){
        if(typeof MediaStreamTrackProcessor==="function")capPumpVideo(r,video);
        else capDrawVideo(r);
    }
    if(audio){
        if(typeof MediaStreamTrackProcessor==="function")capPumpAudio(r,audio);
        else{
            // The warmed context and its worklet now belong to the recording.
            const context=warm?.context||null,config=warm?.aconfig||null;
            r.shared=!!warm?.shared;
            if(warm)warm.context=null;
            capTapAudio(r,audio,context,config);
        }
    }
}
// A frame is due every ~33 ms; a busy encoder drops one rather than queue
// camera frames. A key frame every 2 seconds.
function capKey(r,timestamp){
    const key=timestamp-(r.lastKey??-Infinity)>=2_000_000;
    if(key)r.lastKey=timestamp;
    return key;
}
async function capPumpVideo(r,track){
    let reader;
    try{reader=new MediaStreamTrackProcessor({track}).readable.getReader();}catch{capStop(r,0);return;}
    r.readers.push(reader);
    while(r.on){
        let next;
        try{next=await reader.read();}catch{break;}
        if(next.done)break;
        const frame=next.value;
        try{
            if(r.on&&r.video.state==="configured"&&r.video.encodeQueueSize<3){
                r.video.encode(frame,{keyFrame:capKey(r,frame.timestamp)});
                // Sound starts with the first frame, so both start together.
                r.gate=true;
            }
        }catch{capStop(r,0);}
        finally{frame.close();}
    }
}
// WebKitGTK: the shown frame, copied through a canvas (a frame taken from
// the camera's element itself does not encode there, WEBKIT.md W15).
function capDrawVideo(r){
    const c=r.c,w=r.vconfig.width,h=r.vconfig.height;
    const canvas=document.createElement("canvas");
    canvas.width=w;canvas.height=h;
    const g=canvas.getContext("2d");
    r.canvas=canvas;
    const draw=()=>{
        if(!r.on||!c.view||r.video.state!=="configured")return;
        if(r.video.encodeQueueSize>2)return;
        try{
            g.drawImage(c.view,0,0,w,h);
            const timestamp=Math.round((performance.now()-r.start)*1000);
            const frame=new VideoFrame(canvas,{timestamp});
            try{r.video.encode(frame,{keyFrame:capKey(r,timestamp)});}finally{frame.close();}
            r.gate=true;
        }catch{capStop(r,0);}
    };
    draw();
    r.timer=setInterval(draw,33);
}
async function capPumpAudio(r,track){
    let reader;
    try{reader=new MediaStreamTrackProcessor({track}).readable.getReader();}catch{capStop(r,0);return;}
    r.readers.push(reader);
    while(r.on){
        let next;
        try{next=await reader.read();}catch{break;}
        if(next.done)break;
        const data=next.value;
        try{
            if(r.on&&r.gate){
                if(!r.audio&&!await capAudioEncoder(r,data.sampleRate,Math.min(2,data.numberOfChannels))){capStop(r,0);continue;}
                if(r.on&&r.audio.state==="configured"&&data.numberOfChannels===r.aconfig.numberOfChannels)r.audio.encode(data);
            }
        }catch{capStop(r,0);}
        finally{data.close();}
    }
}
// WebKitGTK: the microphone's samples from an AudioWorklet (one channel),
// as AudioData timed by the samples counted. Nothing is played.
async function capTapAudio(r,track,context,config){
    if(!context||!config||typeof AudioWorkletNode!=="function"){if(context&&!r.shared)context.close();capStop(r,0);return;}
    r.context=context;
    try{
        r.aconfig=config;
        r.audio=new AudioEncoder({output:(chunk,meta)=>capEmit(r,1,chunk,meta),error:()=>capStop(r,0)});
        r.audio.configure(config);
        await context.resume();
        if(!r.on)return;
    }catch{capStop(r,0);return;}
    const source=context.createMediaStreamSource(new MediaStream([track]));
    const tap=new AudioWorkletNode(context,"qv-capture-tap",{numberOfInputs:1,numberOfOutputs:0,channelCount:1,channelCountMode:"explicit"});
    r.tap={source,tap};
    let frames=0;
    tap.port.onmessage=event=>{
        const samples=event.data;
        if(!(samples instanceof Float32Array))return;
        try{
            if(r.on&&r.gate&&r.audio.state==="configured"){
                const data=new AudioData({format:"f32",sampleRate:context.sampleRate,numberOfFrames:samples.length,numberOfChannels:1,
                    timestamp:Math.round(frames*1e6/context.sampleRate),data:samples});
                frames+=samples.length;
                try{r.audio.encode(data);}finally{data.close();}
            }
        }catch{capStop(r,0);}
        finally{samples.fill(0);}
    };
    source.connect(tap);
}
async function capAudioEncoder(r,rate,channels){
    for(const codec of ["mp4a.40.2","opus"]){
        const config={codec,sampleRate:rate,numberOfChannels:channels,bitrate:128000};
        try{
            if(!(await AudioEncoder.isConfigSupported(config)).supported)continue;
            r.aconfig=config;
            r.audio=new AudioEncoder({output:(chunk,meta)=>capEmit(r,1,chunk,meta),error:()=>capStop(r,0)});
            r.audio.configure(config);
            return true;
        }catch{}
    }
    return false;
}
// One encoded chunk: its track's configuration first, then the chunk in
// pieces. The copies are zeroed once queued (capSend copies).
function capEmit(r,track,chunk,meta){
    const c=r.c;
    if(c.dead||c.rec!==r)return;
    if(!r.sent[track]){
        const config=meta&&meta.decoderConfig;
        if(!config)return;
        let description=new Uint8Array(0);
        const d=config.description;
        if(d)description=d instanceof ArrayBuffer?new Uint8Array(d.slice(0)):new Uint8Array(d.buffer.slice(d.byteOffset,d.byteOffset+d.byteLength));
        if(track===0)capSend(c,CAP_OP.track,{track,format:CAP_H264,a:config.codedWidth||r.vconfig.width,b:config.codedHeight||r.vconfig.height},description);
        else capSend(c,CAP_OP.track,{track,format:r.aconfig.codec==="opus"?CAP_OPUS:CAP_AAC,a:config.sampleRate||r.aconfig.sampleRate,b:config.numberOfChannels||r.aconfig.numberOfChannels},description);
        description.fill(0);
        r.sent[track]=true;
    }
    const bytes=new Uint8Array(chunk.byteLength);
    chunk.copyTo(bytes);
    r.size+=bytes.length;
    const key=track===0&&chunk.type==="key"?CAP_KEY:0;
    for(let at=0;at<bytes.length;at+=CAP_PIECE){
        let flags=key;
        if(at===0)flags|=CAP_FIRST;
        if(at+CAP_PIECE>=bytes.length)flags|=CAP_LAST;
        capSend(c,CAP_OP.sample,{track,flags,time:chunk.timestamp,a:bytes.length,b:chunk.duration||0},bytes.subarray(at,at+CAP_PIECE)).then(reply=>capCheck(c,r,reply));
    }
    bytes.fill(0);
    if(c.backlog>CAP_BACKLOG)capStop(r,0);
}
// The sources stop; the encoders' last chunks still go out.
function capRelease(r){
    clearInterval(r.timer);
    for(const reader of r.readers){try{reader.cancel();}catch{}}
    if(r.tap){try{r.tap.source.disconnect();}catch{}r.tap.tap.port.onmessage=null;r.tap=null;}
    // A context shared with the levels closes with the stream.
    if(r.context&&!r.shared){try{r.context.close();}catch{}}
    r.context=null;
    if(r.canvas){r.canvas.width=0;r.canvas.height=0;r.canvas=null;}
}
// Stop recording and keep it: Rust writes the file from what arrived.
async function capStop(r,flags){
    if(!r.on)return;
    r.on=false;
    const c=r.c;
    clearInterval(c.timer);
    if(r.kind!=="codecs")return;
    capRelease(r);
    try{if(r.video&&r.video.state==="configured")await r.video.flush();}catch{}
    try{if(r.audio&&r.audio.state==="configured")await r.audio.flush();}catch{}
    try{r.video?.close();}catch{}
    try{r.audio?.close();}catch{}
    if(c.dead||c.rec!==r)return;
    capSend(c,CAP_OP.end,{flags,time:(performance.now()-r.start)*1000});
    c.rec=null;
    capShowFlip(c);
}
// Stop recording and keep nothing (Rust already dropped it, or the sheet closed).
function capAbandon(r){
    r.on=false;
    const c=r.c;
    clearInterval(c.timer);
    if(c.rec===r)c.rec=null;
    if(r.kind==="codecs"){
        capRelease(r);
        try{r.video?.close();}catch{}
        try{r.audio?.close();}catch{}
    }
}
function capTeardown(c){
    c.dead=true;
    if(c.rec)capAbandon(c.rec);
    capStopStream(c);
    clearInterval(c.timer);
    capUnshoot(c);
    c.token.fill(0);
}
// Follows the sheet Rust draws: a new sheet, its kind and its phase.
function capSync(){
    const root=document.getElementById("qv-capture");
    const hex=root?.getAttribute("data-qv-capture")||"";
    if(capSession&&(!root||capSession.hex!==hex)){capTeardown(capSession);capSession=null;}
    if(!root)return;
    if(!capSession){capSession=capOpen(root);if(!capSession)return;}
    const c=capSession;
    c.view=document.getElementById("qv-cap-view")||c.view;
    c.still=document.getElementById("qv-cap-still")||c.still;
    const kind=root.getAttribute("data-qv-kind"),phase=root.getAttribute("data-qv-phase");
    const failed=root.getAttribute("data-qv-failed")==="true";
    const previous=c.phase;
    c.phase=phase;
    if(kind!==c.kind){c.kind=kind;c.deviceId="";capStopStream(c);}
    // Back to the viewfinder (retake, or a dropped recording): no old still,
    // unless a photo is being taken right now.
    if(phase==="starting"||phase==="live"){
        if(previous==="review"||(!c.rec&&c.still?.hasAttribute("data-qv-shot")))capUnshoot(c);
        if(phase==="starting"&&previous!=="starting")c.announced=false;
        if(!document.hidden&&!failed){
            if(!c.stream&&!c.opening)capStart(c);
            else if(c.stream&&!c.opening&&!c.announced&&!c.rec){c.announced=true;capSend(c,CAP_OP.live);}
        }
    }
    // The camera and microphone are off while a capture is reviewed.
    if(phase==="review"||phase==="saving")capStopStream(c);
    capShowFlip(c);
}
new MutationObserver(capSync).observe(document.documentElement,{subtree:true,childList:true,attributes:true,
    attributeFilter:["data-qv-capture","data-qv-kind","data-qv-phase","data-qv-failed"]});
// Hidden: camera and microphone off at once; a recording keeps what it has
// and a reviewed one stops playing (it waits in the review, 0009 §1.9).
document.addEventListener("visibilitychange",()=>{
    const c=capSession;
    if(!c)return;
    if(document.hidden){
        if(c.rec&&c.rec.on&&c.rec.kind!=="photo")capStop(c.rec,CAP_HIDDEN);
        capStopStream(c);
        for(const media of document.querySelectorAll("#qv-capture .cap-play audio,#qv-capture .cap-play video"))media.pause();
    }else capSync();
});
// The buttons this script owns act at once.
document.addEventListener("click",event=>{
    const button=event.target instanceof Element?event.target.closest("#qv-capture [data-qv-cap]"):null;
    const c=capSession;
    if(!button||!c||button.disabled)return;
    event.preventDefault();
    switch(button.getAttribute("data-qv-cap")){
        case "shutter":capShoot(c);break;
        case "record":capRecord(c);break;
        case "stop":if(c.rec&&c.rec.kind!=="photo")capStop(c.rec,0);break;
        case "flip":capFlip(c);break;
    }
},true);
