// SPDX-License-Identifier: AGPL-3.0-or-later
// The viewer's media player (0003 §6.4, 0009 §1.8, plan 0057): the app's own
// controls on every platform and, on Linux, playback of verified media from
// memory. No dynamic code, no logging, no media bytes kept after playback.

// WebKitGTK buffers playing HTTP media to an unlinked file in /var/tmp, but
// not media appended through Media Source Extensions or played from a blob.
// On Linux the viewer gives media a data-qv-src capability instead of src.
// An MP4 streams into a MediaSource (WebKit's blob playback cannot play an
// MP4 whose index is at the end, and its replay after the end sticks): its
// index is read with range requests, then only the samples around the
// playback position are fetched and rewritten as fragments, so memory stays
// bounded whatever the file size (plan 0059). Other files, and an MP4 the
// engine cannot stream this way, are fetched whole into a blob (the app
// refuses those over 256 MiB). Images are read whole into a blob on every
// platform (loadImage). Everything is dropped with the preview.
const blobs=new WeakMap();
function dropBlob(media){
    const held=blobs.get(media);
    if(!held)return;
    blobs.delete(media);
    held.abort.abort();
    if(held.url)URL.revokeObjectURL(held.url);
    held.wipe();
}
function loadBlob(media,startPlaying=false,startAt=0){
    dropBlob(media);
    // A reused element must not keep playing the previous file.
    if(media.hasAttribute("src")){media.pause();media.removeAttribute("src");media.load();}
    const source=media.getAttribute("data-qv-src");
    if(!source||document.hidden)return;
    const type=media.getAttribute("data-qv-type")||"";
    const held={abort:new AbortController(),url:null,wipe(){}};
    blobs.set(media,held);
    const total=Number(media.getAttribute("data-qv-size")||0);
    // Replay is an explicit play request. Source replacement is async: a
    // close/lock or another load must not restore stale playback.
    const begin=()=>{if(startPlaying&&blobs.get(media)===held&&media.isConnected)media.play().catch(()=>{});};
    if(window.MediaSource&&(type==="video/mp4"||type==="audio/mp4")&&Number.isSafeInteger(total)&&total>0){
        streamMp4(media,held,source,type,total,startAt).then(begin,()=>{
            if(blobs.get(media)!==held)return;
            if(total<=MEMORY_MAX&&!held.attached)loadWhole(media,held,source,type,startAt,begin);
            else dropBlob(media);
        });
        return;
    }
    loadWhole(media,held,source,type,startAt,begin);
}
// The largest file fetched whole (the app refuses larger non-MP4 previews).
const MEMORY_MAX=256*1024*1024;
function loadWhole(media,held,source,type,startAt,begin){
    // The in-process scheme answers at most 64 KiB per request, so the
    // whole file is read range by range (plan 0071).
    const total=Number(media.getAttribute("data-qv-size")||0);
    (Number.isSafeInteger(total)&&total>0&&total<=MEMORY_MAX?fetchRange(source,held,0,total):Promise.reject(new Error("size")))
        .then(bytes=>{
            if(blobs.get(media)!==held||!media.isConnected){bytes.fill(0);return;}
            playFromMemory(media,held,bytes,type);
            // A seek after EOS uses a new decoder too. Before metadata loads,
            // currentTime sets its default start position without autoplay.
            if(startAt>0)media.currentTime=startAt;
            begin();
        })
        .catch(()=>{if(blobs.get(media)===held)dropBlob(media);});
}
// Images on every platform (plan 0072): an <img> asks once and the scheme
// answers at most 64 KiB, so the image is read range by range into a blob,
// at most 64 MiB (the viewer offers a saved copy for larger ones).
const IMAGE_MAX=64*1024*1024;
function loadImage(img){
    dropBlob(img);
    img.removeAttribute("src");
    img.removeAttribute("data-qv-failed");
    const source=img.getAttribute("data-qv-src");
    if(!source||document.hidden)return;
    const type=img.getAttribute("data-qv-type")||"";
    const total=Number(img.getAttribute("data-qv-size")||0);
    const held={abort:new AbortController(),url:null,wipe(){}};
    blobs.set(img,held);
    (Number.isSafeInteger(total)&&total>0&&total<=IMAGE_MAX?fetchRange(source,held,0,total):Promise.reject(new Error("size")))
        .then(bytes=>{
            if(blobs.get(img)!==held||!img.isConnected){bytes.fill(0);return;}
            held.url=URL.createObjectURL(new Blob([bytes],{type}));
            bytes.fill(0);
            img.src=held.url;
        })
        .catch(()=>{if(blobs.get(img)===held){dropBlob(img);img.setAttribute("data-qv-failed","true");}});
}
// PDF previews (0003 §6.4, plan 0086). Rust renders each page to PNG on the
// media scheme at `<base>/<page>/<width>` (width a multiple of 256, at most
// 4096); a page's size is known only from its first range. Pages load as they
// come near the view and drop their image again when far away, so renderer
// memory stays bounded. On zoom a page keeps its image until the sharper one
// has loaded (no blank page) and the point at the middle of the view (or
// under the pointer, for Ctrl+wheel) stays put. A turned view (plan 0088)
// renders each page at its box's height.
const PDF_STEP=256,PDF_WIDTH_MAX=4096,PDF_ZOOMS=[.5,.75,1,1.25,1.5,2,3,4];
const pdfViews=new WeakMap();
async function fetchSized(source,held,max){
    const response=await fetch(source,{cache:"no-store",credentials:"omit",referrerPolicy:"no-referrer",
        signal:held.abort.signal,headers:{Range:`bytes=0-${CHUNK-1}`}});
    const head=new Uint8Array(await response.arrayBuffer());
    const total=Number(/^bytes 0-\d+\/(\d+)$/.exec(response.headers.get("Content-Range")||"")?.[1]);
    if(response.status!==206||!Number.isSafeInteger(total)||total<=0||total>max||head.byteLength!==Math.min(CHUNK,total)){
        head.fill(0);throw new Error("range");
    }
    const out=new Uint8Array(total);
    out.set(head);head.fill(0);
    if(total>CHUNK){
        const rest=await fetchRange(source,held,CHUNK,total).catch(error=>{out.fill(0);throw error;});
        out.set(rest,CHUNK);rest.fill(0);
    }
    return out;
}
function pdfWidth(box,turned){
    const rect=box.getBoundingClientRect();
    const px=(turned?rect.height:rect.width)*(window.devicePixelRatio||1);
    return Math.min(PDF_WIDTH_MAX,Math.max(PDF_STEP,Math.ceil(px/PDF_STEP)*PDF_STEP));
}
function showPage(state,box){
    const img=box.querySelector("img");
    if(!img||document.hidden)return;
    const width=pdfWidth(box,Number(state.view.getAttribute("data-qv-turn")||0)%2===1);
    if(Number(box.getAttribute("data-qv-width")||0)>=width&&img.hasAttribute("src"))return;
    const pending=state.pending.get(box);
    if(pending?.width===width)return;
    pending?.abort.abort();
    const held={abort:new AbortController(),url:null,width,wipe(){}};
    state.pending.set(box,held);
    fetchSized(`${state.base}/${box.getAttribute("data-qv-page")}/${width}`,held,IMAGE_MAX)
        .then(bytes=>{
            if(state.pending.get(box)!==held){bytes.fill(0);return;}
            state.pending.delete(box);
            if(!img.isConnected||document.hidden){bytes.fill(0);return;}
            held.url=URL.createObjectURL(new Blob([bytes],{type:"image/png"}));
            bytes.fill(0);
            const old=blobs.get(img);
            blobs.set(img,held);
            // The old image shows until the new one has decoded.
            const swap=()=>{if(old&&old!==blobs.get(img)){old.abort.abort();if(old.url)URL.revokeObjectURL(old.url);}};
            img.addEventListener("load",swap,{once:true});
            img.addEventListener("error",swap,{once:true});
            img.src=held.url;
            box.setAttribute("data-qv-width",String(width));
            box.removeAttribute("data-qv-failed");
        })
        .catch(()=>{
            if(state.pending.get(box)!==held)return;
            state.pending.delete(box);
            if(!img.hasAttribute("src"))box.setAttribute("data-qv-failed","true");
        });
}
function hidePage(state,box){
    state.pending.get(box)?.abort.abort();
    state.pending.delete(box);
    const img=box.querySelector("img");
    if(img){dropBlob(img);img.removeAttribute("src");}
    box.removeAttribute("data-qv-width");
}
const pdfLevel=zoom=>{let level=0;PDF_ZOOMS.forEach((z,i)=>{if(Math.abs(z-zoom)<Math.abs(PDF_ZOOMS[level]-zoom))level=i;});return level;};
function wirePdf(view){
    const column=view.querySelector(".v-pdf-col");
    if(pdfViews.has(view)||!column)return;
    const state={view,base:view.getAttribute("data-qv-pdf")||"",pending:new Map(),near:new Set(),anchor:null,focus:null,asked:null,page:0,queued:false,timer:0};
    pdfViews.set(view,state);
    const boxes=column.getElementsByClassName("v-page");
    const near=new IntersectionObserver(entries=>{
        for(const entry of entries){
            if(entry.isIntersecting){state.near.add(entry.target);showPage(state,entry.target);}
            else{state.near.delete(entry.target);hidePage(state,entry.target);}
        }
    },{root:view,rootMargin:"150% 0px"});
    for(const box of boxes)near.observe(box);
    // A page near the view that loses its image some other way (app.js
    // clears viewer images when the form changes or a node is moved) asks
    // for it again; hidePage takes a page out of `near` first.
    let healing=false;
    new MutationObserver(records=>{
        if(healing||!records.some(r=>!r.target.hasAttribute("src")))return;
        healing=true;
        requestAnimationFrame(()=>{
            healing=false;
            for(const box of state.near)if(!box.querySelector("img")?.hasAttribute("src"))showPage(state,box);
        });
    }).observe(column,{subtree:true,attributes:true,attributeFilter:["src"]});
    // A point of the view as a place on a page: the page, how far down it,
    // and how far across the column; zoom puts that place back at the point.
    const anchorAt=(px,py)=>{
        const y=view.scrollTop+py;
        let lo=0,hi=boxes.length-1;
        while(lo<hi){const mid=(lo+hi+1)>>1;if(boxes[mid].offsetTop<=y)lo=mid;else hi=mid-1;}
        const box=boxes[lo];
        if(!box)return null;
        return {index:lo,y:(y-box.offsetTop)/Math.max(1,box.offsetHeight),
            x:(view.scrollLeft+px-column.offsetLeft)/Math.max(1,column.offsetWidth),px,py};
    };
    const restore=()=>{
        const a=state.focus||state.anchor;
        state.focus=null;
        const box=a&&boxes[a.index];
        if(!box)return;
        view.scrollTop=box.offsetTop+a.y*box.offsetHeight-a.py;
        view.scrollLeft=column.offsetLeft+a.x*column.offsetWidth-a.px;
    };
    // The page bar (items.rs): previous, next, and the page number field.
    const bar=view.closest(".viewer")?.querySelector(".v-pdf-bar");
    const field=bar?.querySelector(".v-pg-in"),prev=bar?.querySelector(".v-pg-prev"),next=bar?.querySelector(".v-pg-next");
    const last=boxes.length-1;
    // A page starts just below the top of the view (clear of the bar at
    // the foot when it fits).
    state.goTo=index=>{
        const box=boxes[Math.max(0,Math.min(last,index))];
        if(box)view.scrollTop=box.offsetTop-8;
    };
    const show=()=>{
        if(field&&document.activeElement!==field)field.value=String(state.page+1);
        if(prev)prev.disabled=state.page<=0;
        if(next)next.disabled=state.page>=last;
    };
    // The current page: the one at the middle of the view; the first at
    // the top and the last at the end.
    const track=()=>{
        state.queued=false;
        state.anchor=anchorAt(view.clientWidth/2,view.clientHeight/2);
        if(!state.anchor)return;
        state.page=view.scrollTop<=1?0:view.scrollTop+view.clientHeight>=view.scrollHeight-2?last:state.anchor.index;
        show();
    };
    view.addEventListener("scroll",()=>{if(!state.queued){state.queued=true;requestAnimationFrame(track);}},{passive:true});
    prev?.addEventListener("click",()=>state.goTo(state.page-1));
    next?.addEventListener("click",()=>state.goTo(state.page+1));
    if(field){
        field.addEventListener("focus",()=>field.select());
        field.addEventListener("input",()=>{const digits=field.value.replace(/\D/g,"");if(digits!==field.value)field.value=digits;});
        field.addEventListener("blur",show);
        // The field keeps its keys (digits and - must not zoom); Enter goes
        // to the page, Escape puts the current one back.
        field.addEventListener("keydown",event=>{
            if(event.ctrlKey||event.metaKey||event.altKey)return;
            event.stopPropagation();
            if(event.key==="Enter"){
                event.preventDefault();
                const n=parseInt(field.value,10);
                if(Number.isSafeInteger(n))state.goTo(n-1);
                view.focus();
            }else if(event.key==="Escape"){
                event.preventDefault();
                view.focus();
            }
        });
    }
    // Zoom, rotation or a new view size: put the anchored place back, then
    // ask for sharper images once the size settles. Fit page follows the
    // view's height (--vh).
    const height=()=>view.style.setProperty("--vh",`${view.clientHeight}px`);
    height();
    new ResizeObserver(height).observe(view);
    let width=column.offsetWidth,tall=column.offsetHeight;
    new ResizeObserver(()=>{
        if(column.offsetWidth===width&&column.offsetHeight===tall)return;
        width=column.offsetWidth;tall=column.offsetHeight;
        state.asked=null;
        restore();
        clearTimeout(state.timer);
        state.timer=setTimeout(()=>{for(const b of state.near)showPage(state,b);},150);
    }).observe(column);
    track();
    // A zoom level from here goes to the page as a `change` (items.rs);
    // it bubbles to Leptos's delegated listener.
    const zoomTo=level=>{
        view.setAttribute("data-qv-pinch",String(level));
        view.dispatchEvent(new Event("change",{bubbles:true}));
    };
    // Ctrl+wheel (a mouse notch or a touchpad's run of small steps) moves
    // one zoom level, keeping the place under the pointer.
    let wheel=0;
    view.addEventListener("wheel",event=>{
        if(!event.ctrlKey&&!event.metaKey)return;
        event.preventDefault();
        wheel+=event.deltaY*(event.deltaMode===1?40:event.deltaMode===2?400:1);
        if(Math.abs(wheel)<50)return;
        const step=wheel<0?1:-1;
        wheel=0;
        const now=state.asked??pdfLevel(Number(view.getAttribute("data-qv-zoom")||1));
        const level=Math.max(0,Math.min(PDF_ZOOMS.length-1,now+step));
        if(level===now)return;
        const rect=view.getBoundingClientRect();
        state.focus=anchorAt(event.clientX-rect.left,event.clientY-rect.top);
        state.asked=level;
        zoomTo(level);
    },{passive:false});
    // Pinch zoom on touch screens: the column scales while the fingers move;
    // on release the page gets the nearest zoom level.
    let pinch=null;
    const spread=touches=>Math.hypot(touches[0].clientX-touches[1].clientX,touches[0].clientY-touches[1].clientY);
    view.addEventListener("touchstart",event=>{
        if(event.touches.length===2)pinch={start:Math.max(1,spread(event.touches)),ratio:1};
    },{passive:true});
    view.addEventListener("touchmove",event=>{
        if(!pinch||event.touches.length!==2)return;
        event.preventDefault();
        pinch.ratio=Math.min(4,Math.max(.25,spread(event.touches)/pinch.start));
        column.style.transformOrigin=`50% ${view.scrollTop+view.clientHeight/2}px`;
        column.style.transform=`scale(${pinch.ratio})`;
    },{passive:false});
    const release=()=>{
        if(!pinch)return;
        const want=Number(view.getAttribute("data-qv-zoom")||1)*pinch.ratio;
        pinch=null;
        column.style.transform="";
        column.style.transformOrigin="";
        zoomTo(pdfLevel(want));
    };
    view.addEventListener("touchend",event=>{if(event.touches.length<2)release();});
    view.addEventListener("touchcancel",release);
}
// Keys scroll an open PDF, unless a control has them.
document.addEventListener("keydown",event=>{
    if(event.ctrlKey||event.metaKey||event.altKey||!(event.target instanceof Element))return;
    const view=document.querySelector(".viewer .v-pdf");
    if(!view||event.target.closest("button,input,textarea,select"))return;
    // Fitted to whole pages, the page keys move by a page.
    const state=pdfViews.get(view);
    const paging={PageDown:1,PageUp:-1," ":event.shiftKey?-1:1};
    if(state?.goTo&&view.classList.contains("fit-page")&&event.key in paging){
        event.preventDefault();state.goTo(state.page+paging[event.key]);return;
    }
    const page=view.clientHeight*.9;
    const moves={ArrowDown:[0,60],ArrowUp:[0,-60],PageDown:[0,page],PageUp:[0,-page]," ":[0,event.shiftKey?-page:page]};
    if(event.key in moves){event.preventDefault();view.scrollBy({left:moves[event.key][0],top:moves[event.key][1]});}
    else if(event.key==="Home"){event.preventDefault();view.scrollTo({top:0});}
    else if(event.key==="End"){event.preventDefault();view.scrollTo({top:view.scrollHeight});}
});
function loadSource(node){if(node instanceof HTMLImageElement)loadImage(node);else loadBlob(node);}
function loadBlobs(records){
    for(const record of records){
        if(record.type==="attributes"&&record.attributeName==="data-qv-src"){loadSource(record.target);continue;}
        for(const node of record.addedNodes){
            if(!(node instanceof Element))continue;
            if(node.matches("audio[data-qv-src],video[data-qv-src],img[data-qv-src]"))loadSource(node);
            for(const media of node.querySelectorAll("audio[data-qv-src],video[data-qv-src],img[data-qv-src]"))loadSource(media);
            if(node.matches("img[data-qv-lazy]"))lazy.observe(node);
            for(const img of node.querySelectorAll("img[data-qv-lazy]"))lazy.observe(img);
            if(node.matches(".thumb-maker"))watchMaker(node);
            for(const m of node.querySelectorAll(".thumb-maker"))watchMaker(m);
            if(node.matches(".v-pdf"))wirePdf(node);
            for(const view of node.querySelectorAll(".v-pdf"))wirePdf(view);
        }
    }
}

// Files thumbnails (0016 §6.4). A tile's stored thumbnail loads, like a
// preview image, once the tile comes near the view; the page drops it when
// hidden and loads it again on return.
const lazy=new IntersectionObserver(entries=>{
    for(const entry of entries){
        if(!entry.isIntersecting)continue;
        const img=entry.target;
        lazy.unobserve(img);
        const src=img.getAttribute("data-qv-lazy");
        if(src)img.setAttribute("data-qv-src",src);
    }
},{rootMargin:"400px"});
document.addEventListener("visibilitychange",()=>{
    for(const img of document.querySelectorAll("img.file-img[data-qv-src]")){
        if(document.hidden){dropBlob(img);img.removeAttribute("src");}
        else if(!img.hasAttribute("src"))loadImage(img);
    }
});
// A new thumbnail: the hidden maker element loads the content as the viewer
// would (in renderer memory), the image or the video's first frame is drawn
// at most `data-qv-edge` pixels on its longest side and encoded as JPEG,
// smaller until it fits `data-qv-max` bytes. The page gets the base64 in
// `data-qv-thumb` with a `change` event (empty: failed); the canvas and the
// loaded content are dropped at once.
const makers=new WeakSet();
function watchMaker(node){
    if(makers.has(node))return;
    makers.add(node);
    if(node instanceof HTMLImageElement){
        node.addEventListener("load",()=>requestAnimationFrame(()=>drawThumb(node)),{once:true});
    }else{
        // A frame a moment in: engines may not paint the very first one
        // into a canvas, and many videos open on black.
        // Some engines paint only frames that played, so the muted, unseen
        // element plays briefly and pauses there.
        node.addEventListener("loadeddata",()=>{
            const d=node.duration;
            const at=Number.isFinite(d)&&d>0?Math.min(0.5,d/4):0;
            let drawn=false;
            const draw=()=>{
                if(drawn)return;
                drawn=true;node.pause();
                requestAnimationFrame(()=>requestAnimationFrame(()=>drawThumb(node)));
            };
            const tick=()=>{if(node.currentTime>=at)draw();else if(!drawn)node.requestVideoFrameCallback?.(tick);};
            node.addEventListener("timeupdate",()=>{if(node.currentTime>=at)draw();});
            setTimeout(draw,5000);
            node.muted=true;
            node.play().then(()=>node.requestVideoFrameCallback?.(tick),draw);
        },{once:true});
    }
    node.addEventListener("error",()=>thumbDone(node,""),{once:true});
    // A load that never finishes (refused, too large, unsupported) fails.
    setTimeout(()=>thumbDone(node,""),25000);
}
function drawThumb(node){
    const w=node.naturalWidth||node.videoWidth,h=node.naturalHeight||node.videoHeight;
    const edge=Number(node.getAttribute("data-qv-edge")||320),max=Number(node.getAttribute("data-qv-max")||32768);
    if(!w||!h){thumbDone(node,"");return;}
    const scale=Math.min(1,edge/Math.max(w,h));
    const canvas=document.createElement("canvas");
    canvas.width=Math.max(1,Math.round(w*scale));canvas.height=Math.max(1,Math.round(h*scale));
    let out="";
    try{
        const g=canvas.getContext("2d");
        g.drawImage(node,0,0,canvas.width,canvas.height);
        // A video frame the engine could not draw comes out all black.
        if(node instanceof HTMLVideoElement){
            const px=g.getImageData(0,0,canvas.width,canvas.height).data;
            let lit=false;
            for(let i=0;i<px.length&&!lit;i+=4*61)lit=px[i]>8||px[i+1]>8||px[i+2]>8;
            px.fill(0);
            if(!lit)throw new Error("blank");
        }
        for(const quality of [0.72,0.55,0.4]){
            const url=canvas.toDataURL("image/jpeg",quality);
            const comma=url.indexOf(",");
            const b64=url.slice(comma+1);
            if(/^data:image\/(jpeg|png);base64$/.test(url.slice(0,comma))&&Math.floor(b64.length*3/4)<=max){out=b64;break;}
        }
        g.clearRect(0,0,canvas.width,canvas.height);
    }catch{out="";}
    canvas.width=0;canvas.height=0;
    thumbDone(node,out);
}
function thumbDone(node,out){
    if(!node.isConnected||node.hasAttribute("data-qv-done"))return;
    node.setAttribute("data-qv-done","true");
    dropBlob(node);
    if(node instanceof HTMLMediaElement){node.pause();node.removeAttribute("src");node.load();}
    else node.removeAttribute("src");
    node.setAttribute("data-qv-thumb",out);
    node.dispatchEvent(new Event("change"));
}
function playBlob(media,held,bytes,type){
    media.removeAttribute("data-qv-ranges");
    media.setAttribute("data-qv-playback","file");
    held.url=URL.createObjectURL(new Blob([bytes],{type}));
    bytes.fill(0);
    media.src=held.url;
}
function playFromMemory(media,held,bytes,type){
    let plan=null;
    if(window.MediaSource&&(type==="video/mp4"||type==="audio/mp4")){
        try{plan=fragmentMp4(bytes,type);}catch{plan=null;}
        if(plan&&!MediaSource.isTypeSupported(plan.type))plan=null;
    }
    if(!plan){playBlob(media,held,bytes,type);return;}
    // Wiped once appended, or when the preview closes first (best effort).
    held.wipe=()=>{bytes.fill(0);for(const part of plan.parts)part.fill(0);};
    const source=new MediaSource();
    media.setAttribute("data-qv-playback","stream");
    media.removeAttribute("data-qv-ranges");
    held.url=URL.createObjectURL(source);
    source.addEventListener("sourceopen",async()=>{
        URL.revokeObjectURL(held.url);held.url=null;
        try{
            const buffer=source.addSourceBuffer(plan.type);
            for(const part of plan.parts){
                if(blobs.get(media)!==held)return;
                await new Promise((done,fail)=>{
                    buffer.addEventListener("updateend",done,{once:true});
                    buffer.addEventListener("error",fail,{once:true});
                    buffer.appendBuffer(part);
                });
                // appendBuffer copied it; wipe ours (best effort).
                part.fill(0);
            }
            if(blobs.get(media)===held&&source.readyState==="open")source.endOfStream();
        }catch{
            // The engine refused the fragments: play the file itself instead.
            if(blobs.get(media)===held){media.removeAttribute("src");media.load();playBlob(media,held,bytes,type);}
        }finally{held.wipe();}
    },{once:true});
    media.src=held.url;
}

// Buffered MP4 playback (plan 0059): about 30 s ahead of the playback
// position is appended, data more than 30 s behind is removed, and a seek
// outside what is buffered starts again at the fragment before its target (a
// video fragment always starts at a keyframe). One range request covers the
// samples of several fragments, at most 32 MiB.
const AHEAD=30,BEHIND=30,WINDOW_BYTES=32*1024*1024,MOOV_MAX=64*1024*1024;
// One request per 64 KiB, the scheme's largest answer (plan 0071).
const CHUNK=64*1024;
async function fetchRange(source,held,start,end){
    const out=new Uint8Array(end-start);
    for(let at=start;at<end;){
        const last=Math.min(at+CHUNK,end);
        const response=await fetch(source,{cache:"no-store",credentials:"omit",referrerPolicy:"no-referrer",
            signal:held.abort.signal,headers:{Range:`bytes=${at}-${last-1}`}});
        if(response.status!==206){out.fill(0);throw new Error("range");}
        const bytes=new Uint8Array(await response.arrayBuffer());
        if(bytes.byteLength!==last-at){bytes.fill(0);out.fill(0);throw new Error("range");}
        out.set(bytes,at-start);bytes.fill(0);at=last;
    }
    return out;
}
// Walks the top-level boxes with small reads and returns the `moov` box.
async function readMoov(source,held,total){
    let at=0;
    for(let n=0;n<64&&at+8<=total;n++){
        const head=await fetchRange(source,held,at,Math.min(at+16,total));
        const view=new DataView(head.buffer);
        let size=view.getUint32(0),length=8;
        const type=fourcc(view,4);
        if(size===1){
            if(head.byteLength<16||view.getUint32(8)!==0)throw new Error("mp4");
            size=view.getUint32(12);length=16;
        }else if(size===0)size=total-at;
        head.fill(0);
        if(size<length||at+size>total)throw new Error("mp4");
        if(type==="moov"){
            if(size>MOOV_MAX)throw new Error("mp4");
            return fetchRange(source,held,at,at+size);
        }
        at+=size;
    }
    throw new Error("mp4");
}
function appendPart(buffer,part){
    return new Promise((done,fail)=>{
        buffer.addEventListener("updateend",done,{once:true});
        buffer.addEventListener("error",fail,{once:true});
        buffer.appendBuffer(part);
    });
}
function removeRange(buffer,start,end){
    return new Promise((done,fail)=>{
        buffer.addEventListener("updateend",done,{once:true});
        buffer.addEventListener("error",fail,{once:true});
        buffer.remove(start,end);
    });
}
// The first fragment to append for playback from `time`: for every track,
// its last fragment starting at or before `time`.
function fragmentFor(plan,time){
    let first=plan.runs.length;
    for(const track of plan.tracks){
        let at=-1;
        plan.runs.forEach((run,i)=>{if(run.track===track&&(at<0||run.start<=time))at=i;});
        if(at>=0)first=Math.min(first,at);
    }
    return first;
}
function buffered(buffer,time){
    const r=buffer.buffered;
    for(let i=0;i<r.length;i++)if(time>=r.start(i)&&time<r.end(i))return true;
    return false;
}
// Resolves once the MediaSource plays from `startAt`; rejects before the
// media element is touched, so the caller can fall back.
async function streamMp4(media,held,source,type,total,startAt){
    const moov=await readMoov(source,held,total);
    let plan;
    try{plan=planMp4(moov,total,type);}finally{moov.fill(0);}
    if(!MediaSource.isTypeSupported(plan.type))throw new Error("mp4");
    if(blobs.get(media)!==held)throw new Error("stale");
    const live=()=>blobs.get(media)===held&&media.isConnected;
    // A fragment's first frame is presented a little after its decode time
    // (B-frames), so start one second earlier to cover `startAt` itself.
    const first=fragmentFor(plan,Math.max(0,startAt-1));
    // Until the first fragments are in, the position is `startAt`: WebKit
    // buffers nothing for a seek made before any media data (plan 0059).
    const st={next:first,first,turn:0,busy:false,window:null,seq:1,pending:startAt>0?startAt:null};
    held.attached=true;
    const ms=new MediaSource();
    media.setAttribute("data-qv-playback","stream");
    // Fetched in ranges, never whole (the validation flow checks this).
    media.setAttribute("data-qv-ranges","");
    held.url=URL.createObjectURL(ms);
    let buffer=null;
    const pump=async()=>{
        if(st.busy||!buffer||!live())return;
        st.busy=true;
        try{
            while(live()&&st.next<plan.runs.length){
                const turn=st.turn;
                const time=st.pending??media.currentTime;
                if(plan.runs[st.next].start>time+AHEAD)break;
                const from=st.next;
                let to=from,lo=Infinity,hi=0;
                while(to<plan.runs.length&&plan.runs[to].start<=time+AHEAD){
                    const run=plan.runs[to],l=Math.min(lo,run.lo),h=Math.max(hi,run.hi);
                    if(to>from&&h-l>WINDOW_BYTES)break;
                    lo=l;hi=h;to++;
                }
                const bytes=await fetchRange(source,held,lo,hi);
                st.window=bytes;
                try{
                    for(let i=from;i<to&&live();i++){
                        const part=fragment({base:lo,bytes},plan.runs[i],st.seq++);
                        try{await appendPart(buffer,part);}finally{part.fill(0);}
                    }
                }finally{bytes.fill(0);st.window=null;}
                // A seek moved the read position while this window loaded.
                if(st.turn!==turn)continue;
                st.next=to;
                if(st.pending!==null){
                    const r=buffer.buffered;
                    media.currentTime=r.length?Math.max(st.pending,r.start(0)):st.pending;
                    st.pending=null;
                }
                // Drop what lies well behind the playback position.
                const behind=media.currentTime-BEHIND;
                if(buffer.buffered.length&&buffer.buffered.start(0)<behind)await removeRange(buffer,0,behind);
            }
            if(live()&&st.next>=plan.runs.length&&ms.readyState==="open"&&!buffer.updating)ms.endOfStream();
        }catch{
            if(blobs.get(media)===held)dropBlob(media);
        }finally{st.busy=false;}
    };
    // A seek outside what is buffered moves the read position to the
    // fragment before the target and appends there, in this MediaSource:
    // the old data is removed only afterwards, so the buffer is never
    // emptied (WebKitGTK presents no frames after its buffer is emptied and
    // refilled, W5). A fresh MediaSource instead would blank the picture
    // until its first frame (plan 0072). Positions this source will still
    // reach by reading ahead (including its own starting seek) need nothing.
    const restart=()=>{
        if(!buffer||!live())return;
        const time=media.currentTime;
        if(buffered(buffer,time))return;
        const from=plan.runs[st.first]?.start??0;
        const next=st.next<plan.runs.length?plan.runs[st.next].start:Infinity;
        if(time>=from&&time<=next+AHEAD)return;
        st.first=st.next=fragmentFor(plan,Math.max(0,time-1));st.turn++;
        // Before any data the start position is still pending (W5).
        if(st.pending!==null)st.pending=time;
        pump();
    };
    held.wipe=()=>{
        if(st.window)st.window.fill(0);
        media.removeEventListener("timeupdate",pump);
        media.removeEventListener("seeking",restart);
    };
    await new Promise((resolve,reject)=>{
        ms.addEventListener("sourceopen",async()=>{
            URL.revokeObjectURL(held.url);held.url=null;
            try{
                buffer=ms.addSourceBuffer(plan.type);
                await appendPart(buffer,plan.init);
                if(Number.isFinite(plan.duration)&&plan.duration>0)ms.duration=plan.duration;
                media.addEventListener("timeupdate",pump);
                media.addEventListener("seeking",restart);
                resolve();
                pump();
            }catch(e){reject(e);}
        },{once:true});
        media.src=held.url;
    });
}

// Lossless MP4 → fragmented MP4 conversion for a MediaSource. It reads the
// sample tables of the audio and video tracks and rewrites the same coded
// samples as an init segment plus ~1 s fragments; nothing is re-encoded.
// Every offset is checked against the file; anything unexpected throws and
// the caller falls back.
const MAX_SAMPLES=1<<21;
function fragmentMp4(bytes,type){
    const plan=planMp4(bytes,bytes.byteLength,type);
    const parts=[plan.init];
    plan.runs.forEach((run,i)=>parts.push(fragment({base:0,bytes},run,i+1)));
    return{type:plan.type,parts};
}
// The init segment and every fragment's samples, from `bytes` holding the
// `moov` box (alone, or within the whole file) of a file `length` long.
function planMp4(bytes,length,type){
    const view=new DataView(bytes.buffer,bytes.byteOffset,bytes.byteLength);
    const top=boxes(view,0,bytes.byteLength);
    const moov=only(top,"moov");
    const inMoov=boxes(view,moov.body,moov.end);
    const mvhd=only(inMoov,"mvhd");
    const tracks=[];
    for(const trak of inMoov.filter(b=>b.type==="trak")){
        const track=readTrack(view,bytes,trak,length);
        if(track)tracks.push(track);
    }
    if(!tracks.length)throw new Error("mp4");
    const video=tracks.some(t=>t.handler==="vide");
    if(type==="audio/mp4"&&video)throw new Error("mp4");
    const init=concat(
        box("ftyp",ascii("iso5"),u32(512),ascii("iso5iso6mp41")),
        box("moov",raw(bytes,mvhd),...tracks.map(t=>initTrack(bytes,t)),
            box("mvex",...tracks.map(t=>full("trex",0,0,u32(t.id),u32(1),u32(0),u32(0),u32(0))))));
    const fragments=[];
    for(const track of tracks)for(const run of runs(track))fragments.push(run);
    fragments.sort((a,b)=>a.start-b.start);
    const codecs=tracks.map(t=>t.codec).join(",");
    let duration=0;
    for(const t of tracks){let sum=0;for(let i=0;i<t.samples.count;i++)sum+=t.samples.duration[i];duration=Math.max(duration,sum/t.scale);}
    return{type:`${video?"video":"audio"}/mp4; codecs="${codecs}"`,init,runs:fragments,tracks,duration};
}
function boxes(view,start,end){
    const out=[];
    let at=start;
    while(at+8<=end){
        let size=view.getUint32(at),head=8;
        const type=String.fromCharCode(view.getUint8(at+4),view.getUint8(at+5),view.getUint8(at+6),view.getUint8(at+7));
        if(size===1){
            if(at+16>end||view.getUint32(at+8)!==0)throw new Error("mp4");
            size=view.getUint32(at+12);head=16;
        }else if(size===0)size=end-at;
        if(size<head||at+size>end||out.length>=4096)throw new Error("mp4");
        out.push({type,start:at,body:at+head,end:at+size});
        at+=size;
    }
    return out;
}
function only(list,type){
    const found=list.filter(b=>b.type===type);
    if(found.length!==1)throw new Error("mp4");
    return found[0];
}
function find(list,type){return list.find(b=>b.type===type)??null;}
function readTrack(view,bytes,trak,length){
    const inTrak=boxes(view,trak.body,trak.end);
    const tkhd=only(inTrak,"tkhd");
    const mdia=only(inTrak,"mdia");
    const inMdia=boxes(view,mdia.body,mdia.end);
    const hdlr=only(inMdia,"hdlr");
    const handler=fourcc(view,hdlr.body+8);
    if(handler!=="vide"&&handler!=="soun")return null;
    const mdhd=only(inMdia,"mdhd");
    const scale=view.getUint32(mdhd.body+(view.getUint8(mdhd.body)===1?20:12));
    const minf=only(inMdia,"minf");
    const inMinf=boxes(view,minf.body,minf.end);
    const stbl=only(inMinf,"stbl");
    const inStbl=boxes(view,stbl.body,stbl.end);
    const stsd=only(inStbl,"stsd");
    // A track without samples (such as an empty audio track) is left out.
    const stsz=only(inStbl,"stsz");
    if(view.getUint32(stsz.body+8)===0)return null;
    if(!scale||view.getUint32(stsd.body+4)!==1)throw new Error("mp4");
    const entry=boxes(view,stsd.body+8,stsd.end)[0];
    if(!entry)throw new Error("mp4");
    const codec=codecOf(view,entry,handler);
    const id=view.getUint32(tkhd.body+(view.getUint8(tkhd.body)===1?20:12));
    const samples=sampleTable(view,length,inStbl);
    // Each track starts at 0 (the first presented sample), as FFmpeg's
    // fragmenting does: WebKit stalls when it seeks into a gap at the start,
    // so an edit list's few milliseconds of encoder delay are not applied.
    let decode=0,earliest=Infinity;
    for(let i=0;i<samples.count;i++){earliest=Math.min(earliest,decode+samples.composition[i]);decode+=samples.duration[i];}
    const shift=-earliest;
    if(!Number.isSafeInteger(shift)||Math.abs(shift)>0x3fffffff)throw new Error("mp4");
    return{id,handler,scale,codec,samples,shift,trak,inTrak,mdia,inMdia,minf,inMinf,stsd};
}
function sampleTable(view,length,inStbl){
    const stsz=only(inStbl,"stsz");
    const fixed=view.getUint32(stsz.body+4),count=view.getUint32(stsz.body+8);
    if(count>MAX_SAMPLES||(!fixed&&stsz.body+12+count*4>stsz.end))throw new Error("mp4");
    const size=new Uint32Array(count);
    for(let i=0;i<count;i++)size[i]=fixed||view.getUint32(stsz.body+12+i*4);
    const offset=new Float64Array(count);
    const stco=find(inStbl,"stco"),co64=find(inStbl,"co64");
    const chunks=stco??co64;
    if(!chunks||(stco&&co64))throw new Error("mp4");
    const chunkCount=view.getUint32(chunks.body+4),wide=!!co64;
    if(chunks.body+8+chunkCount*(wide?8:4)>chunks.end)throw new Error("mp4");
    const stsc=only(inStbl,"stsc");
    const runs=view.getUint32(stsc.body+4);
    if(runs===0||stsc.body+8+runs*12>stsc.end)throw new Error("mp4");
    let sample=0;
    for(let r=0;r<runs&&sample<count;r++){
        const at=stsc.body+8+r*12;
        const first=view.getUint32(at),per=view.getUint32(at+4);
        const last=r+1<runs?view.getUint32(at+12)-1:chunkCount;
        if(first<1||last>chunkCount||(last<first-1))throw new Error("mp4");
        for(let chunk=first;chunk<=last&&sample<count;chunk++){
            let at2=wide?u64(view,chunks.body+8+(chunk-1)*8):view.getUint32(chunks.body+8+(chunk-1)*4);
            for(let k=0;k<per&&sample<count;k++){
                if(at2+size[sample]>length)throw new Error("mp4");
                offset[sample]=at2;at2+=size[sample];sample++;
            }
        }
    }
    if(sample!==count)throw new Error("mp4");
    const duration=new Uint32Array(count);
    const stts=only(inStbl,"stts");
    const timed=view.getUint32(stts.body+4);
    if(stts.body+8+timed*8>stts.end)throw new Error("mp4");
    sample=0;
    for(let e=0;e<timed&&sample<count;e++){
        const n=view.getUint32(stts.body+8+e*8),delta=view.getUint32(stts.body+12+e*8);
        for(let k=0;k<n&&sample<count;k++)duration[sample++]=delta;
    }
    // A missing last delta repeats the previous one.
    for(;sample<count;sample++)duration[sample]=sample?duration[sample-1]:0;
    const composition=new Int32Array(count);
    const ctts=find(inStbl,"ctts");
    if(ctts){
        const n=view.getUint32(ctts.body+4);
        if(ctts.body+8+n*8>ctts.end)throw new Error("mp4");
        sample=0;
        for(let e=0;e<n&&sample<count;e++){
            const k=view.getUint32(ctts.body+8+e*8),value=view.getInt32(ctts.body+12+e*8);
            for(let j=0;j<k&&sample<count;j++)composition[sample++]=value;
        }
    }
    let sync=null;
    const stss=find(inStbl,"stss");
    if(stss){
        const n=view.getUint32(stss.body+4);
        if(stss.body+8+n*4>stss.end)throw new Error("mp4");
        sync=new Uint8Array(count);
        for(let e=0;e<n;e++){const s=view.getUint32(stss.body+8+e*4);if(s>=1&&s<=count)sync[s-1]=1;}
    }
    return{count,size,offset,duration,composition,sync};
}
// Fragments of about one second; a video fragment starts at a sync sample.
function runs(track){
    const{count,duration,sync}=track.samples;
    const out=[];
    let first=0,time=0,start=0;
    for(let i=0;i<=count;i++){
        const cut=i===count||(i>first&&time-start>=track.scale&&(!sync||sync[i]));
        if(cut){
            let lo=Infinity,hi=0;
            for(let k=first;k<i;k++){lo=Math.min(lo,track.samples.offset[k]);hi=Math.max(hi,track.samples.offset[k]+track.samples.size[k]);}
            out.push({track,first,end:i,decode:start,start:start/track.scale,lo,hi});first=i;start=time;
        }
        if(i<count)time+=duration[i];
    }
    return out;
}
// One fragment; `src.bytes` holds the file from offset `src.base`.
function fragment(src,run,sequence){
    const{track,first,end}=run,s=track.samples,n=end-first;
    let length=0;
    for(let i=first;i<end;i++)length+=s.size[i];
    const trunSize=20+n*16;
    const moofSize=8+16+8+16+20+trunSize;
    const out=new Uint8Array(moofSize+8+length);
    const view=new DataView(out.buffer);
    let at=0;
    const put32=v=>{view.setUint32(at,v>>>0);at+=4;};
    const tag=t=>{for(let i=0;i<4;i++)out[at++]=t.charCodeAt(i);};
    put32(moofSize);tag("moof");
    put32(16);tag("mfhd");put32(0);put32(sequence);
    put32(8+16+20+trunSize);tag("traf");
    // default-base-is-moof
    put32(16);tag("tfhd");put32(0x020000);put32(track.id);
    put32(20);tag("tfdt");put32(0x01000000);put32(Math.floor(run.decode/2**32));put32(run.decode%2**32);
    // version 1: signed composition offsets; per-sample duration, size, flags, offset
    put32(trunSize);tag("trun");put32(0x01000f01);put32(n);put32(moofSize+8);
    for(let i=first;i<end;i++){
        put32(s.duration[i]);put32(s.size[i]);
        put32(!s.sync||s.sync[i]?0x02000000:0x01010000);
        view.setInt32(at,s.composition[i]+track.shift);at+=4;
    }
    put32(8+length);tag("mdat");
    for(let i=first;i<end;i++){
        const from=s.offset[i]-src.base;
        if(from<0||from+s.size[i]>src.bytes.byteLength)throw new Error("mp4");
        out.set(src.bytes.subarray(from,from+s.size[i]),at);at+=s.size[i];
    }
    return out;
}
function initTrack(bytes,t){
    // The original track, header and sample description, with empty sample
    // tables; the edit list and other boxes are dropped.
    const empty=[full("stts",0,0,u32(0)),full("stsc",0,0,u32(0)),full("stsz",0,0,u32(0),u32(0)),full("stco",0,0,u32(0))];
    const minf=t.inMinf.filter(b=>b.type!=="stbl").map(b=>raw(bytes,b));
    const mdia=t.inMdia.filter(b=>b.type==="mdhd"||b.type==="hdlr").map(b=>raw(bytes,b));
    return box("trak",raw(bytes,only(t.inTrak,"tkhd")),
        box("mdia",...mdia,box("minf",...minf,box("stbl",raw(bytes,t.stsd),...empty))));
}
// RFC 6381 codec names for the sample entry, as MediaSource requires.
function codecOf(view,entry,handler){
    const kind=fourcc(view,entry.start+4);
    const hex=v=>v.toString(16).padStart(2,"0");
    if(handler==="vide"){
        const config=boxes(view,entry.body+78,entry.end);
        if(kind==="avc1"||kind==="avc3"){
            const c=only(config,"avcC").body;
            return `${kind}.${hex(view.getUint8(c+1))}${hex(view.getUint8(c+2))}${hex(view.getUint8(c+3))}`;
        }
        if(kind==="hvc1"||kind==="hev1"){
            const c=only(config,"hvcC").body;
            const b=view.getUint8(c+1),flags=view.getUint32(c+2);
            let reversed=0;
            for(let i=0;i<32;i++)if(flags&(1<<i))reversed|=1<<(31-i);
            const constraints=[];
            for(let i=0;i<6;i++)constraints.push(view.getUint8(c+6+i));
            while(constraints.length&&!constraints[constraints.length-1])constraints.pop();
            return [`${kind}.${["","A","B","C"][b>>6]}${b&31}`,(reversed>>>0).toString(16),`${b&32?"H":"L"}${view.getUint8(c+12)}`,...constraints.map(v=>v.toString(16).toUpperCase())].join(".");
        }
        if(kind==="vp09"){
            const c=only(config,"vpcC").body;
            const two=v=>String(v).padStart(2,"0");
            return `vp09.${two(view.getUint8(c+4))}.${two(view.getUint8(c+5))}.${two(view.getUint8(c+6)>>4)}`;
        }
        if(kind==="av01"){
            const c=only(config,"av1C").body;
            const a=view.getUint8(c+1),b=view.getUint8(c+2);
            const depth=b&64?(b&32?12:10):8;
            return `av01.${a>>5}.${String(a&31).padStart(2,"0")}${b&128?"H":"M"}.${String(depth).padStart(2,"0")}`;
        }
        throw new Error("mp4");
    }
    if(kind==="Opus")return "opus";
    if(kind==="fLaC")return "flac";
    if(kind!=="mp4a")throw new Error("mp4");
    // QuickTime sound descriptions v1/v2 have 16/36 more bytes before the boxes.
    const version=view.getUint16(entry.body+8);
    const extra=version===1?16:version===2?36:0;
    const esds=only(boxes(view,entry.body+28+extra,entry.end),"esds");
    return esdsCodec(view,esds.body+4,esds.end);
}
function esdsCodec(view,at,end){
    const tag=want=>{
        if(at>=end||view.getUint8(at)!==want)throw new Error("mp4");
        at++;let size=0;
        for(let i=0;i<4;i++){const b=view.getUint8(at++);size=size*128+(b&127);if(!(b&128))break;}
        if(at+size>end)throw new Error("mp4");
        return size;
    };
    tag(3);
    const flags=view.getUint8(at+2);at+=3;
    if(flags&128)at+=2;
    if(flags&64)at+=1+view.getUint8(at);
    if(flags&32)at+=2;
    tag(4);
    const object=view.getUint8(at);at+=13;
    if(object!==0x40)return `mp4a.${object.toString(16).toUpperCase()}`;
    tag(5);
    let profile=view.getUint8(at)>>3;
    if(profile===31)profile=32+((view.getUint16(at)>>5)&63);
    return `mp4a.40.${profile}`;
}
function fourcc(view,at){return String.fromCharCode(view.getUint8(at),view.getUint8(at+1),view.getUint8(at+2),view.getUint8(at+3));}
function u64(view,at){const v=view.getUint32(at)*2**32+view.getUint32(at+4);if(!Number.isSafeInteger(v))throw new Error("mp4");return v;}
function u32(v){const out=new Uint8Array(4);new DataView(out.buffer).setUint32(0,v>>>0);return out;}
function ascii(text){return Uint8Array.from(text,c=>c.charCodeAt(0));}
function raw(bytes,b){return bytes.subarray(b.start,b.end);}
function concat(...parts){
    const out=new Uint8Array(parts.reduce((n,p)=>n+p.length,0));
    let at=0;
    for(const p of parts){out.set(p,at);at+=p.length;}
    return out;
}
function box(type,...parts){
    const body=concat(...parts);
    const out=new Uint8Array(8+body.length);
    new DataView(out.buffer).setUint32(0,out.length);
    out.set(ascii(type),4);out.set(body,8);
    return out;
}
function full(type,version,flags,...parts){return box(type,u32(version<<24|flags),...parts);}

// The player's controls are rendered by the app (Rust); this wires them to
// the media element: play/pause, seek, time, mute and volume. Only playback
// state is shown; nothing is sent anywhere.
const wired=new WeakSet();
// A drag from a control can synthesize a click on the common ancestor of
// press and release (the viewer's backdrop). Consume that one gesture before
// the page receives it. Keep no element reference after the preview is removed.
let playerPress=false;
document.addEventListener("pointerdown",event=>{
    playerPress=event.target instanceof Element&&!!event.target.closest(".v-player");
},{capture:true,passive:true});
document.addEventListener("pointercancel",()=>{playerPress=false;},{capture:true,passive:true});
document.addEventListener("click",event=>{
    const fromPlayer=playerPress;playerPress=false;
    if(fromPlayer&&event.detail>0&&event.target instanceof Element&&
        event.target.closest(".viewer")&&!event.target.closest(".v-player")){
        event.preventDefault();event.stopImmediatePropagation();
    }
},true);
function clock(seconds){
    if(!Number.isFinite(seconds))return "0:00";
    const s=Math.floor(seconds),h=Math.floor(s/3600),m=Math.floor(s/60)%60,r=String(s%60).padStart(2,"0");
    return h?`${h}:${String(m).padStart(2,"0")}:${r}`:`${m}:${r}`;
}
// The audio card's bars follow the playing sound (plan 0061) where the engine
// routes media through Web Audio cleanly: only an element that requested its
// source with CORS (Android) is routed. WebKitGTK's routing drops about a
// second of sound when it starts and adds silence after each pause, and a
// cross-origin source without CORS would play silence, so Linux and Windows
// keep the CSS loop. A routed element is heard only through the context, so
// routing waits until the context runs; anything refused keeps the loop.
let audio=null;
const levels=new WeakMap();
function startAudio(){
    if(!audio&&window.AudioContext){try{audio=new AudioContext();}catch{audio=null;}}
    return audio?audio.resume().catch(()=>{}):null;
}
function routeAudio(media){
    const held=levels.get(media);
    // An element routes once; one routed into a closed context stays silent.
    if(held)return held.context===audio?held:null;
    if(!audio||audio.state!=="running")return null;
    if(media.crossOrigin!=="anonymous")return null;
    let analyser=null;
    try{
        analyser=audio.createAnalyser();
        analyser.fftSize=2048;analyser.smoothingTimeConstant=0.7;
        // Connected first, so a refused source node leaves the element as it was.
        analyser.connect(audio.destination);
        audio.createMediaElementSource(media).connect(analyser);
        const bins=new Uint8Array(analyser.frequencyBinCount),hz=audio.sampleRate/analyser.fftSize;
        // Log-spaced bands from 50 Hz to 14 kHz, at least one bin each.
        const edges=[];
        for(let i=0;i<=24;i++)edges.push(Math.max(i?edges[i-1]+1:1,Math.round(50*Math.pow(280,i/24)/hz)));
        const routed={context:audio,analyser,bins,edges};
        levels.set(media,routed);
        return routed;
    }catch{analyser?.disconnect();return null;}
}
// Closing the last routed preview closes the context, releasing the audio
// device; the next Play click makes another.
function idleAudio(media){
    const routed=levels.get(media);
    if(!routed||media.isConnected)return;
    routed.bins.fill(0);
    if(!audio||routed.context!==audio)return;
    if([...document.querySelectorAll("audio,video")].some(m=>levels.get(m)?.context===audio))return;
    audio.close().catch(()=>{});audio=null;
}
function wirePlayer(player){
    if(wired.has(player))return;
    const media=player.querySelector("audio,video");
    const play=player.querySelector(".v-play"),seek=player.querySelector(".v-seek");
    const time=player.querySelector(".v-time"),mute=player.querySelector(".v-mute"),volume=player.querySelector(".v-volume");
    if(!media||!play||!seek||!time)return;
    wired.add(player);
    let dragging=false,frame=0,idle=0,click=0;
    const ready=()=>media.readyState>=1&&Number.isFinite(media.duration);
    const eq=media instanceof HTMLAudioElement&&!matchMedia("(prefers-reduced-motion: reduce)").matches
        ?player.closest(".v-audio")?.querySelector(".v-eq"):null;
    const bars=eq?[...eq.children]:[];
    // The disc turns with the playback position (a turn per 6 s), so it is
    // still while paused and follows the slider while seeking (owner request).
    const disc=eq?player.closest(".v-audio")?.querySelector(".v-disc"):null;
    // It eases toward the position's angle, so a slider drag turns it
    // smoothly. A jump drops whole turns first: it spins at most about one
    // turn more, in the seek's direction.
    let angle=null,target=0,spinFrame=0,spunAt=0;
    const spin=now=>{
        let delta=target-angle;
        if(Math.abs(delta)>360){angle+=Math.sign(delta)*360*Math.floor(Math.abs(delta)/360);delta=target-angle;}
        angle+=delta*(1-Math.exp(-Math.min(now-spunAt,100)/90));
        spunAt=now;
        if(Math.abs(target-angle)<0.05)angle=target;
        disc.style.transform=`rotate(${angle%360}deg)`;
        spinFrame=angle===target?0:requestAnimationFrame(spin);
    };
    const turn=position=>{
        target=position*60;
        if(angle===null){angle=target;disc.style.transform=`rotate(${angle%360}deg)`;return;}
        if(!spinFrame){spunAt=performance.now();spinFrame=requestAnimationFrame(spin);}
    };
    // A reused card starts on the CSS loop until this element is routed.
    if(eq&&levels.get(media)?.context!==audio){eq.removeAttribute("data-live");for(const bar of bars)bar.style.removeProperty("height");}
    // Stopping glides the bars down from where they are: a removed animation
    // or a dropped inline height would snap them to rest (owner request).
    let settling=0;
    const settle=()=>{
        for(const bar of bars)bar.style.height=getComputedStyle(bar).height;
        eq.removeAttribute("data-playing");
        void eq.offsetHeight;
        eq.setAttribute("data-settling","");
        for(const bar of bars)bar.style.removeProperty("height");
        clearTimeout(settling);
        settling=setTimeout(()=>eq.removeAttribute("data-settling"),500);
    };
    const drawBars=()=>{
        const routed=eq?.hasAttribute("data-live")?levels.get(media):null;
        if(!routed)return;
        const{analyser,bins,edges}=routed;
        if(media.paused){bins.fill(0);for(const bar of bars)bar.style.removeProperty("height");return;}
        analyser.getByteFrequencyData(bins);
        bars.forEach((bar,i)=>{
            let peak=0;
            for(let b=edges[i];b<edges[i+1]&&b<bins.length;b++)peak=Math.max(peak,bins[b]);
            bar.style.height=`${12+88*Math.pow(peak/255,1.6)}%`;
        });
    };
    const draw=()=>{
        const duration=ready()?media.duration:0;
        if(!dragging){seek.max=String(duration||1);seek.value=String(Math.min(media.currentTime,duration||0));}
        seek.style.setProperty("--p",`${duration?100*Number(seek.value)/duration:0}%`);
        time.textContent=`${clock(dragging?Number(seek.value):media.currentTime)} / ${clock(duration)}`;
        if(disc)turn(dragging?Number(seek.value):media.currentTime);
        drawBars();
    };
    const tick=()=>{draw();frame=media.paused?0:requestAnimationFrame(tick);};
    const state=()=>{
        if(ready())player.setAttribute("data-qv-ready","");else player.removeAttribute("data-qv-ready");
        const playing=!media.paused&&!media.ended;
        player.setAttribute("data-state",playing?"playing":"paused");
        if(eq?.hasAttribute("data-playing")&&!playing)settle();else eq?.toggleAttribute("data-playing",playing);
        play.setAttribute("aria-label",playing?"Pause":"Play");
        play.title=playing?"Pause (Space)":"Play (Space)";
        if(mute){const quiet=media.muted||media.volume===0;player.toggleAttribute("data-muted",quiet);mute.setAttribute("aria-label",quiet?"Unmute":"Mute");mute.title=quiet?"Unmute (M)":"Mute (M)";}
        // Muted shows 0; unmuting returns to the kept volume (owner request).
        if(volume){const level=media.muted?0:media.volume;volume.value=String(level);volume.style.setProperty("--p",`${100*level}%`);}
        if(playing&&!frame)frame=requestAnimationFrame(tick);
        draw();
    };
    // While a video plays, its controls hide after a still pointer.
    const wake=()=>{
        clearTimeout(idle);player.removeAttribute("data-idle");
        if(!(media instanceof HTMLVideoElement)||media.paused)return;
        idle=setTimeout(()=>{
            const focused=document.activeElement?.closest(".v-ctl");
            if(!media.paused&&!(focused&&player.contains(focused)))player.setAttribute("data-idle","");
        },2500);
    };
    const toggle=()=>{
        if(!ready())return;
        // WebKitGTK's retained MSE decoder can skip the first GOP on replay
        // after EOS. Rebuild from the still-live capability rather than seek
        // that exhausted source or keep a plaintext cache. Ordinary resume
        // continues using the current source.
        if(media.ended&&media.hasAttribute("data-qv-src")){loadBlob(media,true);return;}
        if(media.paused||media.ended)media.play().catch(()=>{});else media.pause();
    };
    // The context starts inside the Play click (engines require a gesture);
    // the element is routed once it plays and the context runs.
    const listen=()=>{if(eq&&!media.paused&&routeAudio(media))eq.setAttribute("data-live","");};
    const pressPlay=()=>{
        if(eq&&media.crossOrigin==="anonymous"&&levels.get(media)?.context!==audio)startAudio()?.then(listen);
        toggle();
    };
    for(const name of ["play","pause","ended","emptied","loadedmetadata","durationchange","volumechange","seeked","timeupdate"])media.addEventListener(name,state);
    for(const name of ["play","pause","ended"])media.addEventListener(name,wake);
    if(eq){
        media.addEventListener("playing",listen);
        for(const name of ["pause","ended","emptied"])media.addEventListener(name,()=>idleAudio(media));
    }
    play.addEventListener("click",pressPlay);
    // Android: the player element itself goes full screen; leaving it (the
    // button, Back, closing the preview) is the engine's fullscreenchange.
    const fs=player.querySelector(".v-fs[data-qv-fs='element']");
    if(fs){
        const label=()=>{const on=document.fullscreenElement===player;fs.setAttribute("aria-label",on?"Exit full screen":"Full screen");fs.title=on?"Exit full screen":"Full screen";};
        fs.addEventListener("click",()=>{
            if(document.fullscreenElement===player)document.exitFullscreen().catch(()=>{});
            else player.requestFullscreen?.().catch(()=>{});
        });
        player.addEventListener("fullscreenchange",label);
    }
    // A tap that only brings hidden controls back does not also play/pause.
    let woke=false;
    player.addEventListener("pointerdown",()=>{woke=player.hasAttribute("data-idle");},{capture:true,passive:true});
    if(media instanceof HTMLVideoElement){
        // A double click goes full screen, so a single click waits.
        media.addEventListener("click",()=>{clearTimeout(click);if(woke){woke=false;return;}click=setTimeout(toggle,220);});
        media.addEventListener("dblclick",()=>{clearTimeout(click);player.querySelector(".v-fs")?.click();});
    }
    seek.addEventListener("input",()=>{dragging=true;draw();});
    seek.addEventListener("change",()=>{
        dragging=false;
        if(ready()){
            // Capture the target before load() resets the control and ended
            // state. Selecting a frame after EOS must keep the player paused.
            const position=Math.max(0,Math.min(media.duration,Number(seek.value)));
            if(Number.isFinite(position)){
                if(media.ended&&media.hasAttribute("data-qv-src")){
                    // Selecting the end again must not clear the ended flag.
                    if(position<media.duration)loadBlob(media,false,position);
                }else media.currentTime=position;
            }
        }
        draw();
    });
    mute?.addEventListener("click",()=>{if(media.muted||media.volume===0){media.muted=false;if(media.volume===0)media.volume=1;}else media.muted=true;});
    volume?.addEventListener("input",()=>{media.volume=Number(volume.value);media.muted=media.volume===0;});
    for(const name of ["pointermove","pointerdown","keydown","focusin"])player.addEventListener(name,wake,{passive:true});
    state();
}
function wirePlayers(){for(const player of document.querySelectorAll(".v-player"))wirePlayer(player);}
// Space or K plays and pauses, M mutes and F toggles full screen while a
// player is open, unless a control or a field has the key.
document.addEventListener("keydown",event=>{
    if(event.ctrlKey||event.metaKey||event.altKey||!(event.target instanceof Element))return;
    const player=document.querySelector(".viewer .v-player");
    if(!player||event.target.closest("button,input,textarea,select"))return;
    const key=event.key.toLowerCase();
    const press=selector=>{const el=player.querySelector(selector)??document.querySelector(selector);if(el){event.preventDefault();el.click();}};
    if(key===" "||key==="k")press(".v-play");
    else if(key==="m")press(".v-mute");
    else if(key==="f")press(".v-fs");
});
