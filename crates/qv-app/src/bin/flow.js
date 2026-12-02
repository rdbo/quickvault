// SPDX-License-Identifier: AGPL-3.0-or-later
const pause=ms=>new Promise(r=>setTimeout(r,ms));
async function until(test){for(let i=0;i<400;i++){if(test())return;await pause(100)}throw new Error("synthetic deadline")}
function input(id,value){const el=document.getElementById(id);if(!el)throw new Error("synthetic field absent");el.value=value;el.dispatchEvent(new Event("input",{bubbles:true}))}
const $=s=>document.querySelector(s);
function byId(id){const el=document.getElementById(id);if(!el)throw new Error("synthetic control absent");return el}
function title(){return ($(".detail h1, .page h1")?.textContent||"")}
function button(text){return Array.from(document.querySelectorAll("button")).find(b=>b.textContent.trim().startsWith(text)&&!b.disabled)}
// Clicks go only where a real pointer could: an enabled control that is not
// inert, has a box, and is the topmost element at its centre. Plain .click()
// alone reaches covered or inert controls that a person cannot.
function reachable(el){if(el.disabled||el.closest("[inert]"))return false;el.scrollIntoView({block:"center",inline:"center"});const r=el.getBoundingClientRect();if(r.width<1||r.height<1)return false;const hit=document.elementFromPoint(r.left+r.width/2,r.top+r.height/2);return !!hit&&(hit===el||el.contains(hit))}
async function press(find,what){let el;try{await until(()=>{el=find();return !!el&&reachable(el)})}catch{throw new Error("synthetic control unreachable: "+what)}el.click()}
async function tap(id){await press(()=>document.getElementById(id),id)}
async function click(text){await press(()=>button(text),text)}
function notice(){return Array.from(document.querySelectorAll(".notice")).map(n=>n.textContent).join("|")}
async function unlocked(){await until(()=>!!$(".shell")&&!$(".busy-toast"))}
async function lockVault(){await tap("lock");await until(()=>!!$("#password"))}
// Navigating starts a new form epoch and Rust drops clicks from the old one,
// so the row is clicked only once the page shows the new epoch.
function formEpoch(){return $("[data-qv-epoch]")?.getAttribute("data-qv-epoch")}
async function openItem(text){const before=formEpoch();await tap("nav-all");
 const row=()=>Array.from(document.querySelectorAll(".row")).find(r=>r.querySelector(".row-title")?.textContent.includes(text));
 await until(()=>formEpoch()!==before&&!!row());
 await press(()=>row()?.querySelector(".item-open"),"item row");await until(()=>title().includes(text))}
// The window hiding and coming back, as the engine reports it (plan 0077).
async function windowHidden(hidden){if(hidden)Object.defineProperty(document,"hidden",{configurable:true,get:()=>true});else delete document.hidden;
 document.dispatchEvent(new Event("visibilitychange",{bubbles:true}));if(!hidden)await until(()=>!document.documentElement.classList.contains("qv-cover"))}
async function dismissErrors(){for(const t of document.querySelectorAll(".toast.bad")){const b=Array.from(t.querySelectorAll("button")).find(b=>b.textContent==="Dismiss");if(b)await press(()=>b,"Dismiss")}await until(()=>!$(".toast.bad"))}
const password="K4L!c8vP2zR9qT7W6nM5";
const hostile="Synthetic <img src=x onerror=window.flowBad=1>";
let passed=false;let stage=0;
try{
 // First run: protection review and the explicit reduced-protection acknowledgement.
 stage=1;await until(()=>!!$("#welcome-create"));
 // The chip shows only while a reduced status awaits acknowledgement.
 let clipboard=null;
 if($("#protection-chip")){
  await tap("protection-chip");await until(()=>!!$("#protection-status"));
  clipboard=byId("protection-status").textContent.includes("Clipboard clearingAvailable");
  await tap("protection-ack");await until(()=>!$("#protection-status"));
 }
 await tap("welcome-create");
 stage=2;await until(()=>!!$("#vault-name"));
 input("vault-name","Synthetic vault");await tap("create-next");input("password",password);
 // The live rating arrives once typing pauses (0010 §4.2, plan 0072).
 stage=21;await until(()=>/bits/.test($("#password-meter")?.textContent||""));
 input("repeat",password);await tap("create-submit");
 stage=3;await until(()=>!!$("#phrase-show"));await tap("phrase-show");
 const words=Array.from(document.querySelectorAll(".phrase .w")).map(w=>w.textContent.trim());
 if(words.length!==24)throw new Error("synthetic phrase length");
 // Hidden, the phrase is not drawn; it is drawn again on return (plan 0077).
 stage=31;await windowHidden(true);await until(()=>!$(".phrase .w"));await windowHidden(false);
 await until(()=>Array.from(document.querySelectorAll(".phrase .w")).map(w=>w.textContent.trim()).join(" ")===words.join(" "));
 await until(()=>!byId("phrase-written").disabled);await tap("phrase-written");await until(()=>!!$("#word-0"));
 const positions=Array.from(document.querySelectorAll(".hint")).find(el=>el.textContent.startsWith("Word positions:")).textContent.match(/\d+/g).map(Number);
 positions.forEach((position,index)=>input(`word-${index}`,words[position-1]));await tap("phrase-confirm");
 stage=4;await unlocked();
 // New entry with a generated protected password and hostile title text.
 await tap("list-new");await until(()=>!!$("#start-login"));await tap("start-login");await until(()=>!!$("#ws-title"));
 input("ws-title",hostile);input("ws-field-value-0","alice@example.test");input("ws-field-value-2","https://example.invalid/login");
 await tap("gen-1");await until(()=>($("#gen-value")?.textContent||"").length>=8&&!byId("gen-use").disabled);
 // "Use it" puts the value into the field's masked input (plan 0078).
 const generated=byId("gen-value").textContent;await tap("gen-use");await until(()=>$("#ws-replacement-1")?.value===generated&&!$("#gen-value"));
 if(byId("ws-replacement-1").type!=="password")throw new Error("synthetic generated value unmasked");
 if(document.body.textContent.includes(generated))throw new Error("synthetic generated value shown");
 // Two-factor code (plan 0073): the login's slot opens the sheet; a setup key
 // as sites print it is checked on a pause and shows today's code; neither
 // the key nor its URI reaches the page.
 stage=41;await tap("totp-setup");await until(()=>!!$("#totp-sheet")&&!!$("#ws-totp-input"));
 stage=43;if(byId("ws-totp-input").type!=="password")throw new Error("synthetic setup key unmasked");
 if(!byId("totp-add").disabled)throw new Error("synthetic empty setup accepted");
 stage=44;input("ws-totp-input","not a key!");await until(()=>!!$("#totp-invalid"));
 stage=45;input("ws-totp-input","gezd gnbv gy3t qojq gezd gnbv gy3t qojq");
 await until(()=>/^\d{3} \d{3}$/.test($("#totp-now .code")?.textContent||"")&&!byId("totp-add").disabled);
 stage=46;await tap("totp-add");await until(()=>!$("#totp-sheet")&&/^\d{3} \d{3}$/.test($(".ie-totp .code")?.textContent||""));
 stage=47;if(/gezd|otpauth/i.test(document.body.textContent)||Array.from(document.querySelectorAll("input,textarea")).some(i=>/gezd/i.test(i.value)))throw new Error("synthetic setup key shown");
 await tap("entry-save");stage=5;await until(()=>title().startsWith("Synthetic <img"));await unlocked();
 stage=48;await until(()=>/^\d{3} \d{3}$/.test($(".fld .totp .code")?.textContent||""));
 if($("#show-code")||/gezd|otpauth/i.test(document.body.textContent))throw new Error("synthetic code behind a reveal or key shown");
 stage=51;if($(".shell img")||window.flowBad)throw new Error("synthetic markup executed");
 stage=52;if(!Array.from(document.querySelectorAll(".fld .masked")).some(v=>v.textContent==="••••••••"))throw new Error("synthetic protected value shown");
 stage=53;await press(()=>$('[aria-label="Reveal for 30 seconds"]'),"reveal");await until(()=>($(".field-value.revealed")?.textContent||"").length>=8);
 stage=54;await press(()=>$('.fld [aria-label="Hide"]'),"hide");await until(()=>!$(".field-value.revealed"));
 // Hidden, a reveal ends and no code is drawn; on return the field shows
 // masked, not blank, and the code is back (owner report, plan 0077).
 stage=56;await press(()=>$('[aria-label="Reveal for 30 seconds"]'),"reveal");await until(()=>($(".field-value.revealed")?.textContent||"").length>=8);
 await windowHidden(true);await until(()=>!$(".revealed")&&!!$('[aria-label="Reveal for 30 seconds"]'));
 await windowHidden(false);await until(()=>/^\d{3} \d{3}$/.test($(".fld .totp .code")?.textContent||""));
 if($(".field-value.revealed")||!Array.from(document.querySelectorAll(".fld .masked")).some(v=>v.textContent==="••••••••"))throw new Error("synthetic reveal not masked on return");
 // A row's menu at the list's end opens above the row, inside the list (owner, 2026-11-20).
 stage=55;{const rows=$(".rows");const row=Array.from(rows.querySelectorAll(".row")).pop();rows.style.paddingTop=Math.max(0,rows.clientHeight-row.offsetHeight-20)+"px";
  row.dispatchEvent(new MouseEvent("contextmenu",{bubbles:true,cancelable:true}));await until(()=>!!$(".row-menu .menu"));
  const m=$(".row-menu .menu").getBoundingClientRect(),r=row.getBoundingClientRect(),b=rows.getBoundingClientRect();
  if(m.bottom>r.top+1||m.top<b.top-1)throw new Error("synthetic row menu out of view");
  // It copies the entry's two-factor code (owner, 2026-11-20).
  if(!Array.from(document.querySelectorAll(".row-menu .mi")).some(b=>b.textContent==="Copy “Two-factor code”"))throw new Error("synthetic row menu has no code");
  // An open menu stays above a notice such as "Copied" (owner, 2026-11-21).
  const t=document.createElement("div"),n=document.createElement("div");t.className="toasts";n.className="toast";t.appendChild(n);$(".shell").parentElement.appendChild(t);const z=e=>+getComputedStyle(e).zIndex;
  t.style.left=m.left+"px";t.style.top=m.top+"px";t.style.bottom="auto";t.style.transform="none";n.style.width=m.width+"px";n.style.height=m.height+"px";
  if(!document.elementFromPoint(m.left+m.width/2,m.top+m.height/2)?.closest(".row-menu"))throw new Error("synthetic notice above an open menu");
  $(".row>.pop-scrim").click();await until(()=>!$(".row-menu"));rows.style.paddingTop="";
  if(z(t)<=40)throw new Error("synthetic notice below the page");t.remove();}
 stage=6;await press(()=>$('.fld [aria-label="Copy"]'),"copy");
 const copied=()=>Array.from(document.querySelectorAll(".toast")).some(t=>t.textContent.startsWith("Copied"));
 if(clipboard===null)await until(()=>copied()||!!$(".error"));else if(clipboard)await until(copied);else await until(()=>!!$(".error"));
 await dismissErrors();
 stage=61;await tap("entry-edit");await until(()=>!!$("#ws-title"));input("ws-title","Edited engine entry");await tap("entry-save");await until(()=>title()==="Edited engine entry");await unlocked();
 await tap("entry-history");await until(()=>!!$(".history-row"));await press(()=>$(".history-row"),"history row");await until(()=>!!$("#restore-version"));await tap("restore-version");
 await until(()=>notice().includes("Restored as a new version."));await until(()=>title().startsWith("Synthetic <img"));await unlocked();
 // Attachments through the typed fallback (fixtures never open a desktop dialog).
 stage=62;const root=byId("validation-result").getAttribute("data-fixture-root");
 await tap("entry-menu");await until(()=>!!$("#menu-attachments"));await tap("menu-attachments");await until(()=>title()==="Files");
 await until(()=>!!$("#ws-path"));input("ws-path",root+"/source.bin");input("ws-attach-name","engine-canary.bin");await tap("add-attachment");
 await until(()=>!!$(".notice")||!!$(".error"));if($(".error"))throw new Error("attachment input refused");
 await until(()=>!!button("Save a copy…"));input("ws-path",root+"/output.bin");await click("Save a copy…");await until(()=>!!$("#confirm-continue"));await tap("confirm-continue");await until(()=>notice().includes("File saved.")||!!$(".error"))
 await dismissErrors();
 // In-app capture (plan 0075) with WebKit's synthetic camera and microphone:
 // a photo, an audio and a video recording become attachments that preview.
 stage=90;await press(()=>$(".sub-back"),"back");await until(()=>title().startsWith("Synthetic <img")&&!!$("#shelf-add"));
 const phase=()=>$("#qv-capture")?.getAttribute("data-qv-phase");
 for(const [kind,done] of [["photo","Photo added."],["audio","Recording added."],["video","Video added."]]){
  stage=91;await tap("shelf-add");await until(()=>!!$("#add-"+kind));await tap("add-"+kind);
  stage=92;await until(()=>phase()==="live"&&!byId("capture-shutter").disabled);
  if(kind!=="photo"){await tap("capture-shutter");await until(()=>phase()==="recording");await pause(1600);}
  stage=93;await tap("capture-shutter");await until(()=>phase()==="review"&&!!$("#capture-save"));
  // A recording plays in the review from Rust's sealed memory (plan 0075
  // D12): the player reads its length through the media route.
  if(kind!=="photo"){stage=96;await until(()=>{const m=$(".cap-play "+(kind==="video"?"video":"audio")+"[data-qv-src]");return !!m&&Number.isFinite(m.duration)&&m.duration>1&&!!$(".cap-play .v-player[data-qv-ready]");});}
  stage=94;await tap("capture-save");await until(()=>!$("#qv-capture")&&notice().includes(done));
 }
 stage=95;await press(()=>Array.from(document.querySelectorAll(".shelf-tile:not(.add)")).find(t=>/^Video .*\.mp4$/.test(t.querySelector("b")?.textContent||"")),"video tile");
 await until(()=>!!$(".viewer video[data-qv-src]"));await tap("viewer-close");await until(()=>!$(".viewer"));
 // Each file has its own menu (plan 0075 D13): removing names the file.
 const photoFile=()=>Array.from(document.querySelectorAll(".shelf-file")).find(f=>/^Photo .*\.jpg$/.test(f.querySelector(".shelf-tile b")?.textContent||""));
 stage=97;await press(()=>photoFile()?.querySelector(".st-more"),"file menu");await until(()=>!!$("#file-remove")&&!!$("#file-save")&&!!$("#file-open"));
 await tap("file-remove");await until(()=>!!$("#confirm-continue")&&/^Photo .*\.jpg$/.test($(".dialog-subject")?.textContent||"")&&byId("confirm-continue").textContent.trim()==="Remove");
 await tap("confirm-continue");await until(()=>notice().startsWith("File removed.")&&!photoFile());
 stage=63;await tap("nav-settings");await until(()=>!!$("#settings-archives"));await tap("settings-archives");await until(()=>title()==="Archives");
 input("ws-path",root+"/exports");await tap("export-archive");await until(()=>($(".report")?.textContent||"").includes("Archive published:"));
 const archive=$(".report").textContent.match(/Archive published: ([a-f0-9]+)/)?.[1];if(!archive)throw new Error("synthetic archive id");
 input("ws-path",root+"/exports/"+archive+".qvsnap");await tap("merge-archive");await until(()=>/Archive merged|already accepted/.test($(".report")?.textContent||""));
 // LAN sync window: code, QR, navigation locked, cancel clears secrets.
 stage=64;await tap("nav-devices");await until(()=>title()==="Sync");await tap("show-code");
 await until(()=>(byIdOpt("lan-code")?.textContent||"").length===31);
 if(!$("#lan-qr path")||$("#lan-qr rect")?.getAttribute("fill")!=="white")throw new Error("synthetic code QR absent");
 if($(".side .nav:not([disabled])")||$(".tabbar button:not([disabled])"))throw new Error("synthetic nav enabled during a window");
 await tap("lan-cancel");await until(()=>!!$("#lan-dismiss"));
 if($("#lan-code"))throw new Error("synthetic code remained");
 if($("#lan-qr"))throw new Error("synthetic code QR remained");
 await tap("lan-dismiss");await until(()=>!$(".lan")&&!$("#lan-receipt"));
 stage=65;await until(()=>!!$("#show-code")&&!$("#show-code").disabled);await tap("show-code");
 await until(()=>(byIdOpt("lan-code")?.textContent||"").length===31);
 input("validation-result","LAN-PEER");
 stage=66;
 await until(()=>!!$("#lan-codes-match")&&$(".lan .notice")?.textContent==="Synthetic peer compared the code.");
 if(!/^\d{3} \d{3}$/.test(byIdOpt("lan-sas")?.textContent||""))throw new Error("synthetic comparison code absent");
 await tap("lan-codes-match");
 await until(()=>!!$("#lan-password"));
 input("lan-password",password);await tap("lan-password-submit");
 stage=67;
 // The docked receipt replaced the old modal; wait for its result content.
 await until(()=>!!$("#lan-dismiss")&&(!!$("#lan-receipt.bad")||$("#lan-receipt-title")?.textContent==="The receiving device confirmed complete receipt."));
 if($("#lan-receipt.bad")||$("#lan-receipt-title")?.textContent!=="The receiving device confirmed complete receipt.")throw new Error("synthetic join failed");
 if($("#lan-code")||$("#lan-sas"))throw new Error("synthetic code secrets remained");
 stage=68;
 await until(()=>$("#validation-result")?.getAttribute("data-peer-opened")==="true");
 await tap("lan-dismiss");await until(()=>!$(".lan")&&!$("#lan-receipt"));
 // A card's security code keeps what was typed through Show, Hide and the
 // window hiding; the card number too (owner report, plan 0077). After the
 // LAN stages, whose peer expects the vault's one entry.
 stage=57;{const before=formEpoch();await tap("nav-all");await until(()=>formEpoch()!==before&&!!$("#list-new"));}
 await tap("list-new");await until(()=>!!$("#start-card"));await tap("start-card");await until(()=>!!$("#ws-title")&&!!$("#ws-replacement-3"));
 input("ws-title","Synthetic card");input("ws-replacement-1","4111 1111 1111 1111");
 {const cvv=byId("ws-replacement-3");input("ws-replacement-3","987");const box=cvv.closest(".ie-box");
  const kept=()=>byId("ws-replacement-3")===cvv&&cvv.value==="987";
  // Adding a field keeps the other rows and what is typed in them; the new
  // PIN keeps its value when shown too.
  await tap("add-field");await press(()=>Array.from(document.querySelectorAll(".ie-quick button")).find(b=>b.textContent==="PIN"),"PIN");
  await until(()=>!!$("#ws-replacement-4"));if(!kept())throw new Error("synthetic typed value lost on add");
  {const pin=byId("ws-replacement-4");input("ws-replacement-4","4321");
   await press(()=>pin.closest(".ie-box").querySelector('[aria-label="Show for 30 seconds"]'),"show PIN");await until(()=>pin.type==="text");
   if(byId("ws-replacement-4")!==pin||pin.value!=="4321"||!kept())throw new Error("synthetic shown PIN wiped");}
  await press(()=>box.querySelector('[aria-label="Show for 30 seconds"]'),"show");await until(()=>cvv.type==="text");
  if(!kept())throw new Error("synthetic shown value wiped");
  await press(()=>box.querySelector('[aria-label="Hide"]'),"hide");await until(()=>cvv.type==="password");
  if(!kept())throw new Error("synthetic hidden value wiped");
  stage=58;await press(()=>box.querySelector('[aria-label="Show for 30 seconds"]'),"show");await until(()=>cvv.type==="text");
  await windowHidden(true);await until(()=>cvv.type==="password");await windowHidden(false);
  if(!kept()||byId("ws-replacement-1").value.replace(/\D/g,"")!=="4111111111111111")throw new Error("synthetic typed value lost on hide");}
 await tap("entry-save");await until(()=>title()==="Synthetic card");await unlocked();
 stage=59;{const code=()=>Array.from(document.querySelectorAll(".fld")).find(f=>f.textContent.includes("Security code"));
  await press(()=>code()?.querySelector('[aria-label="Reveal for 30 seconds"]'),"reveal code");await until(()=>code()?.querySelector(".field-value.revealed")?.textContent==="987");
  await press(()=>code()?.querySelector('[aria-label="Hide"]'),"hide code");await until(()=>!$(".field-value.revealed"));}
 // Saved values are edited in place: empty inputs showing dots until a
 // field is focused, which loads its value; nothing else loads (plan 0078).
 stage=60;await tap("entry-edit");await until(()=>!!$("#ws-replacement-3")&&!!$("#ws-replacement-1"));
 {const cvv=byId("ws-replacement-3"),num=byId("ws-replacement-1");
  if(cvv.value||num.value||cvv.placeholder!=="\u2022\u2022\u2022\u2022\u2022\u2022\u2022\u2022"||!num.placeholder.endsWith("1111"))throw new Error("synthetic saved value prefilled");
  if($(".ie-change"))throw new Error("synthetic change button");
  cvv.focus();cvv.dispatchEvent(new FocusEvent("focusin",{bubbles:true}));
  await until(()=>cvv.value==="987");if(cvv.type!=="password"||num.value)throw new Error("synthetic load unmasked or too wide");
  input("ws-replacement-3","9876");
  num.focus();num.dispatchEvent(new FocusEvent("focusin",{bubbles:true}));await until(()=>num.value==="4111 1111 1111 1111");}
 await tap("entry-save");await until(()=>title()==="Synthetic card");await unlocked();
 {const code=()=>Array.from(document.querySelectorAll(".fld")).find(f=>f.textContent.includes("Security code"));
  await press(()=>code()?.querySelector('[aria-label="Reveal for 30 seconds"]'),"reveal code");await until(()=>code()?.querySelector(".field-value.revealed")?.textContent==="9876");
  await press(()=>code()?.querySelector('[aria-label="Hide"]'),"hide code");await until(()=>!$(".field-value.revealed"));}
 // Trash and restore.
 await openItem("Synthetic <img");
 stage=7;await tap("entry-menu");await until(()=>!!$("#menu-delete"));await tap("menu-delete");await until(()=>notice().startsWith("Moved to the trash"));
 if(!$("#toast-undo"))throw new Error("synthetic undo absent");
 await tap("nav-trash");await until(()=>title()==="Trash");await until(()=>!!button("Restore"));await click("Restore");
 await until(()=>!!Array.from(document.querySelectorAll(".muted")).find(m=>m.textContent==="The trash is empty."));
 stage=8;await tap("nav-generator");await until(()=>title()==="Generator");await tap("generate");
 await until(()=>($("#generated")?.textContent||"").length>=8);
 stage=83;{const shown=byId("generated").textContent;await windowHidden(true);await until(()=>!$("#generated"));
  await windowHidden(false);await until(()=>$("#generated")?.textContent===shown);}
 // The lock control and Settings agree on screen-lock detection; neither
 // advertises it when unavailable (0008 §1.4), and there is no banner.
 stage=82;await tap("nav-settings");await until(()=>!!$("#settings-autolock"));
 {const idle=!!$("#lock.idle-only"),row=byId("settings-autolock").textContent;
  if(idle!==row.includes("Idle only")||(idle&&row.includes("when the screen locks"))||Array.from(document.querySelectorAll(".banner")).some(b=>b.textContent.includes("Automatic locking")))throw new Error("synthetic lock capability misreported")}
 // A save racing a lock never leaves revealed or phrase text behind.
 stage=81;await openItem("Synthetic <img");await tap("entry-edit");await until(()=>!!$("#add-note")||!!$("#ws-notes"));if(!$("#ws-notes"))await tap("add-note");await until(()=>!!$("#ws-notes"));input("ws-notes","synthetic save-lock race");await tap("entry-save");await tap("lock");
 stage=9;await until(()=>!!$("#password"));
 if($(".phrase")||$(".revealed"))throw new Error("synthetic reveal remained");
 await until(()=>!byId("unlock-submit").disabled&&!byId("password").disabled);
 input("password","incorrect");await tap("unlock-submit");
 await until(()=>!!$(".err"));
 if($("#password").value)throw new Error("synthetic input remained");
 await until(()=>!byId("unlock-submit").disabled);input("password",password);await tap("unlock-submit");
 stage=10;await unlocked();
 await tap("nav-all");await until(()=>!!$(".row-title"));
 if(!Array.from(document.querySelectorAll(".row-title")).some(t=>t.textContent===hostile))throw new Error("synthetic entry missing after reopen");
 await lockVault();
 await tap("vault-menu");await until(()=>!!$("#menu-recover"));await tap("menu-recover");await until(()=>!!$("#phrase"));
 input("phrase",words.join(" "));await tap("recover-submit");
 stage=11;await unlocked();
 await until(()=>notice().includes("recovery phrase"));
 await lockVault();
 passed=true;
}catch{}
function byIdOpt(id){return document.getElementById(id)}
await until(()=>!!document.getElementById("validation-result"));input("validation-result",passed?"PASS":`FAIL:${stage}`);
