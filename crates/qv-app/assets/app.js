// SPDX-License-Identifier: AGPL-3.0-or-later
// Compiled local cleanup policy; no dynamic code, input logging or secret cache.
function clearControls(){
    for(const input of document.querySelectorAll("input,textarea")){
        // Consent is controlled by the Rust epoch; do not silently change it.
        // Controlled fields mirror Rust state and are re-rendered from it.
        // Player sliders (seek, volume) hold no input (player.js).
        if(input.type==="checkbox"||input.type==="radio"||input.type==="range")continue;
        if(input.getAttribute("data-qv-controlled")==="true")continue;
        input.value="";
    }
    clearCardMirror();
}
// Revoke renderer playback/buffers (player.js) as well as Rust's streaming capability.
// Removed nodes are handled even if a page/test still holds a JS reference.
function stopMedia(root){
    const nodes=[];
    if(root instanceof Element&&root.matches("audio,video,img"))nodes.push(root);
    // Files tiles' thumbnails (0016 §6.4) go with their tiles.
    if(root.querySelectorAll)nodes.push(...root.querySelectorAll(root===document?"audio,video,.viewer img":"audio,video,.viewer img,img[data-qv-src]"));
    for(const node of nodes){
        if(node instanceof HTMLMediaElement){
            dropBlob(node);node.pause();node.removeAttribute("src");node.load();
            // Explicitly clear the default playback position too, after
            // detaching the source and resetting the decoder.
            if(node.readyState===0)node.currentTime=0;
        }
        else if(node instanceof HTMLImageElement){dropBlob(node);node.removeAttribute("src");}
    }
}
function revokeHiddenPreview(){
    if(document.hidden&&document.querySelector(".viewer")){
        stopMedia(document);
        document.getElementById("qv-preview-stop")?.dispatchEvent(new Event("input",{bubbles:true}));
    }
}
function clearRevealed(){
    for(const node of document.querySelectorAll(".phrase,.revealed"))node.textContent="";
}
// The renderer can reuse a control's DOM node across a Rust form reset. Observe
// the Rust epoch explicitly rather than assuming a re-render wipes its value.
let currentFormEpoch;
// HTML autofocus only applies at page load, and Rust-side focus needs eval,
// which the policy forbids: focus newly inserted autofocus controls here, and
// keep keyboard shortcuts working by focusing the app root when nothing is.
function focusInserted(records){
    for(const record of records)for(const node of record.addedNodes){
        if(!(node instanceof Element))continue;
        const target=node.matches("[autofocus]")?node:node.querySelector("[autofocus]");
        if(target&&!target.disabled){target.focus();return;}
    }
    if(document.activeElement===document.body)document.querySelector("[data-qv-epoch]")?.focus();
}
// A scrolling list loads its next page when its end comes near the viewport
// (plan 0072): the page marks that end with an enabled [data-qv-more].
let moreQueued=false;
function loadMore(){
    if(moreQueued)return;
    moreQueued=true;
    requestAnimationFrame(()=>{
        moreQueued=false;
        if(document.hidden)return;
        for(const button of document.querySelectorAll("[data-qv-more='true']:not([disabled])")){
            const box=button.getBoundingClientRect();
            if(button.getClientRects().length&&box.top<window.innerHeight+800&&box.bottom>-800)button.click();
        }
    });
}
document.addEventListener("scroll",loadMore,{capture:true,passive:true});
window.addEventListener("resize",loadMore,{passive:true});
const forms=new MutationObserver(records=>{
    for(const record of records)for(const node of record.removedNodes)stopMedia(node);
    const epoch=document.querySelector("[data-qv-epoch]")?.getAttribute("data-qv-epoch");
    if(epoch!==currentFormEpoch){currentFormEpoch=epoch;clearControls();stopMedia(document);}
    loadBlobs(records);
    wirePlayers();
    focusInserted(records);
    revokeHiddenPreview();
    autoPrompt();
    loadMore();
});
forms.observe(document,{subtree:true,childList:true,attributes:true,attributeFilter:["data-qv-epoch","data-qv-autoprompt","data-qv-src"]});
document.addEventListener("click",event=>{
    if(event.target instanceof Element&&event.target.closest("[data-qv-clear='true']"))clearControls();
},true);
// While the app is in the background the page is covered, and it stays
// covered on return until the frame after any pending update (such as the
// lock) is drawn, so a screen from before the lock never shows (plan 0045).
// Frames registered earlier (pending edits) run before ours.
function uncover(){
    requestAnimationFrame(()=>requestAnimationFrame(()=>{
        if(document.hidden)return;
        document.documentElement.classList.remove("qv-cover");
        autoPrompt();
    }));
}
// Hidden, typed inputs keep their value: Rust keeps the same one, and an
// emptied input would hide what Save or Unlock uses (plan 0077). Secret
// text is emptied at once; the page also stops drawing it until the window
// returns, and Rust ends a timed reveal.
document.addEventListener("visibilitychange",()=>{
    if(document.hidden){
        clearCardMirror();clearRevealed();stopMedia(document);
        revokeHiddenPreview();
        document.documentElement.classList.add("qv-cover");
    }
    else{uncover();autoPrompt();}
});
// Quick unlock opens by itself only once the locked screen is drawn and
// visible: Rust marks the button with the foreground entry it is for, and
// this clicks it once per entry, two frames after it appears (plan 0045).
let autoPrompted=null;
function autoPrompt(){
    if(document.hidden)return;
    const button=document.querySelector("#quick-unlock[data-qv-autoprompt]");
    if(!button)return;
    const entry=button.getAttribute("data-qv-autoprompt");
    if(entry===autoPrompted)return;
    autoPrompted=entry;
    requestAnimationFrame(()=>requestAnimationFrame(()=>{
        if(!document.hidden&&button.isConnected&&!button.disabled&&button.getAttribute("data-qv-autoprompt")===entry&&!document.documentElement.classList.contains("qv-cover"))button.click();
        else autoPrompted=null;
    }));
}
// A card number groups as it is typed (4-4-4-4, Amex 4-6-5), keeping the
// caret after the same digit. It runs before Rust reads the input; Rust
// ignores the spaces. Formatting only; nothing is kept here.
function groupCard(digits){
    const sizes=/^3[47]/.test(digits)?[4,6,5]:[4,4,4,4,3];
    const parts=[];let at=0;
    for(const n of sizes){if(at>=digits.length)break;parts.push(digits.slice(at,at+n));at+=n;}
    return parts.join(" ");
}
// While the card-number input has focus, the editor's card preview shows
// the same typed digits in place, the rest as dots. The copy comes from the
// input, never from Rust, and is wiped on blur, lock and hiding (0009 §1.8).
function cardMirror(el){
    return el.closest(".ie")?.querySelector(".ie-card .num.live")??null;
}
function clearCardMirror(){
    for(const node of document.querySelectorAll(".ie-card .num.live"))node.textContent="";
}
function showCardMirror(el){
    const live=cardMirror(el);
    if(!live)return;
    const digits=el.value.replace(/\D/g,"").slice(0,19);
    if(!digits){live.textContent="";return;}
    const total=Math.max(/^3[47]/.test(digits)?15:16,digits.length);
    live.textContent=groupCard(digits.padEnd(total,"\u2022"));
}
function isCardInput(el){
    return el instanceof HTMLInputElement&&el.getAttribute("data-qv-format")==="card";
}
document.addEventListener("focusin",event=>{if(isCardInput(event.target))showCardMirror(event.target);});
// A saved or start-box number filled in by Rust (plan 0078) shows too.
document.addEventListener("qv-fill",event=>{if(isCardInput(event.target)&&document.activeElement===event.target)showCardMirror(event.target);},true);
document.addEventListener("focusout",event=>{if(isCardInput(event.target))clearCardMirror();});
document.addEventListener("input",event=>{
    const el=event.target;
    if(!isCardInput(el))return;
    showCardMirror(el);
    const before=el.value.slice(0,el.selectionStart??el.value.length).replace(/\D/g,"").length;
    const formatted=groupCard(el.value.replace(/\D/g,"").slice(0,19));
    if(formatted===el.value)return;
    el.value=formatted;
    let caret=0,seen=0;
    while(caret<formatted.length&&seen<before){if(/\d/.test(formatted[caret]))seen++;caret++;}
    el.setSelectionRange(caret,caret);
},true);
// Pointer movement and scrolling count as activity for the inactivity lock.
// The webview bridge forwards only click, input, change, key and focus
// events, so report them as an empty input event on a hidden control, at
// most once a second. Nothing about the pointer (no position) is sent.
let lastActivity=0;
function activity(){
    const now=Date.now();
    if(now-lastActivity<1000)return;
    lastActivity=now;
    document.getElementById("qv-activity")?.dispatchEvent(new Event("input",{bubbles:true}));
}
for(const name of ["pointermove","wheel","scroll","touchstart"])document.addEventListener(name,activity,{capture:true,passive:true});
// A playing audio or video preview counts too (owner, 2026-11-15): media
// reports timeupdate only while it plays or seeks. It does not bubble, so
// listen in the capture phase.
document.addEventListener("timeupdate",activity,{capture:true,passive:true});
// Touch: holding an item row for 450 ms selects it, and holding the space
// tab opens the space menu (0016 §2.2; 0009 §1.8, plan 0045).
// The hold becomes a Ctrl-click on the row's open button, the input that
// starts a selection on desktop; the click after the release is swallowed.
// A move over 10 px, a scroll or a cancelled touch ends the hold.
let hold=null,heldAt=0;
function endHold(){if(hold){clearTimeout(hold.timer);hold=null;}}
document.addEventListener("pointerdown",event=>{
    endHold();
    if(event.pointerType!=="touch"||!(event.target instanceof Element))return;
    // A row's open button, or the space tab (held: the space menu).
    const open=event.target.closest(".row")?.querySelector(":scope>.open")??event.target.closest("#tab-space");
    if(!open||open.disabled||event.target.closest(".quick"))return;
    hold={x:event.clientX,y:event.clientY,timer:setTimeout(()=>{
        hold=null;heldAt=Date.now();
        open.dispatchEvent(new MouseEvent("click",{bubbles:true,cancelable:true,ctrlKey:true}));
    },450)};
},{capture:true,passive:true});
document.addEventListener("pointermove",event=>{
    if(hold&&Math.hypot(event.clientX-hold.x,event.clientY-hold.y)>10)endHold();
},{capture:true,passive:true});
for(const name of ["pointerup","pointercancel","scroll"])document.addEventListener(name,endHold,{capture:true,passive:true});
document.addEventListener("click",event=>{
    if(event.isTrusted&&heldAt&&Date.now()-heldAt<800){heldAt=0;event.preventDefault();event.stopImmediatePropagation();}
},true);
document.addEventListener("contextmenu",event=>{
    if(heldAt||hold){event.preventDefault();event.stopImmediatePropagation();}
},true);
// Escape (and Android Back, a synthetic Escape) goes to the focused element.
// A control that re-renders under the finger leaves focus on the body, where
// it reached nothing: a capture sheet ignored Back (owner report,
// 2026-11-30). Wherever focus is outside the open dialog, the key goes to
// the topmost one, as if it had focus; with none open, to the app.
document.addEventListener("keydown",event=>{
    if(event.key!=="Escape"||!(event.target instanceof Node))return;
    const modal=[...document.querySelectorAll("[aria-modal=true]")].pop();
    const to=modal??(document.querySelector(".qv")?.contains(event.target)?null:document.querySelector(".qv"));
    if(!to||to.contains(event.target))return;
    event.stopImmediatePropagation();event.preventDefault();
    to.dispatchEvent(new KeyboardEvent("keydown",{key:"Escape",code:"Escape",bubbles:true,cancelable:true}));
},true);
// Android Back is a synthetic Escape, which turns on keyboard focus rings:
// on a touch screen, drop the focus it leaves on a button (plan 0045).
const coarse=window.matchMedia("(pointer: coarse)");
document.addEventListener("keyup",event=>{
    if(event.key!=="Escape"||!coarse.matches)return;
    const el=document.activeElement;
    if(el instanceof HTMLButtonElement)el.blur();
},true);
// The on-screen keyboard shrinks the page (Android pads it by the keyboard),
// which would lift the phone tab bar onto the keyboard: while a field has
// focus on a touch screen and the page is at most 80% of its tallest height
// at this width, the root is marked and CSS hides the tab bar (plan 0062).
let tallest=0,tallWidth=0;
const keyboard=()=>{
    if(window.innerWidth!==tallWidth){tallWidth=window.innerWidth;tallest=0;}
    tallest=Math.max(tallest,window.innerHeight);
    const field=document.activeElement?.matches("input:not([type=checkbox]):not([type=radio]):not([type=range]),textarea,[contenteditable=true]");
    document.documentElement.toggleAttribute("data-ime",coarse.matches&&!!field&&window.innerHeight<=tallest*0.8);
};
window.addEventListener("resize",keyboard,{passive:true});
for(const name of ["focusin","focusout"])document.addEventListener(name,()=>setTimeout(keyboard,0),true);
// Caps Lock in a focused password field shows the app's own hint on every
// platform; WebKitGTK's black indicator is hidden in CSS (owner, plan 0062).
// The state is known only from key and pointer events.
let capsOn=false;
const capsHint=()=>{
    for(const el of document.querySelectorAll("[data-caps]"))el.removeAttribute("data-caps");
    const el=document.activeElement;
    if(capsOn&&el instanceof HTMLInputElement&&el.type==="password")el.closest(".pw,.field")?.setAttribute("data-caps","");
};
for(const name of ["keydown","keyup","pointerdown"])document.addEventListener(name,event=>{
    if(typeof event.getModifierState==="function")capsOn=event.getModifierState("CapsLock");
    capsHint();
},true);
for(const name of ["focusin","focusout"])document.addEventListener(name,()=>setTimeout(capsHint,0),true);
// Clipboard commands must go from Rust to the OS with bounded ownership:
// shown values copy through the app's clearing clipboard. Text the user
// selects in a plain field being edited may be copied or cut; password
// inputs never copy (plan 0069). A note's text puts its own plain text on
// the clipboard event, which this leaves in place (plan 0090).
const plainField=t=>t instanceof HTMLTextAreaElement||(t instanceof HTMLInputElement&&t.type!=="password");
for(const name of ["copy","cut"])document.addEventListener(name,event=>{if(!plainField(event.target))event.preventDefault()});
// A popover menu opens below its control; one that would run past the
// visible part of its scrolling pane (or the window) opens above the control
// when there is more room there, and scrolls inside when neither side fits.
// One that would run past the pane's right edge aligns to the control's
// right edge instead. A mutation observer's callback runs before the menu is
// first painted, so nothing jumps. Phone bottom sheets (fixed, no offset
// parent) and the list's row menus (items.rs `fit_menu`) are left as they are.
function popBounds(el){
    let top=0,bottom=window.innerHeight,right=window.innerWidth;
    for(let p=el.parentElement;p&&p!==document.body;p=p.parentElement){
        const style=getComputedStyle(p),clips=v=>/(auto|scroll|hidden|clip)/.test(v);
        if(!clips(style.overflowY)&&!clips(style.overflowX))continue;
        const r=p.getBoundingClientRect();
        if(clips(style.overflowY)){top=Math.max(top,r.top);bottom=Math.min(bottom,r.bottom);}
        if(clips(style.overflowX))right=Math.min(right,r.right);
    }
    return {top,bottom,right};
}
function fitPop(menu){
    const anchor=menu.parentElement;
    if(!anchor||menu.offsetParent===null||menu.closest(".row-menu,.card-menu"))return;
    anchor.removeAttribute("data-up");anchor.removeAttribute("data-end");
    menu.style.removeProperty("max-height");menu.style.removeProperty("overflow-y");
    const gap=12,bounds=popBounds(anchor),a=anchor.getBoundingClientRect();
    // Layout sizes: the opening animation scales the box.
    if(!menu.matches(".end,.mid")&&a.left+menu.offsetWidth>bounds.right-8)anchor.setAttribute("data-end","");
    const need=menu.offsetHeight+gap,below=bounds.bottom-a.bottom,above=a.top-bounds.top;
    if(need<=below)return;
    let room=below;
    if(above>below){anchor.setAttribute("data-up","");room=above;}
    if(need>room){menu.style.maxHeight=`${Math.max(120,Math.floor(room-gap))}px`;menu.style.overflowY="auto";}
}
new MutationObserver(records=>{
    for(const record of records)for(const node of record.addedNodes){
        if(!(node instanceof Element))continue;
        if(node.matches(".menu.pop"))fitPop(node);
        for(const menu of node.querySelectorAll(".menu.pop"))fitPop(menu);
    }
}).observe(document.documentElement,{childList:true,subtree:true});
