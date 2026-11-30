// SPDX-License-Identifier: AGPL-3.0-or-later

//! The in-app capture sheet (0009 §1.9, plan 0075): the app's own camera
//! and recorder, the same on every platform. `capture.js` runs the camera,
//! microphone and encoders for it and owns the shutter, record, stop and
//! switch buttons (they act at once, without a round trip) and the live
//! timer, levels and still; this draws the sheet from Rust's frame and sends
//! the other actions. The media nodes stay mounted for the sheet's life, so
//! the viewfinder never flickers when the phase changes. A recording under
//! review plays with the viewer's player (`player.js`) from Rust's sealed
//! memory through its own media route (plan 0075 D12).
use crate::icons::{Icon, Svg};
use crate::input::{Input, Kind};
use crate::shell::{act, field};
use crate::ui;
use leptos::html;
use leptos::prelude::*;
use qv_ui_api::{Act, CaptureKind, CapturePhase, Shell as S, WsAct, WsField};

pub(crate) fn kind_name(k: CaptureKind) -> &'static str {
    match k {
        CaptureKind::Photo => "photo",
        CaptureKind::Video => "video",
        CaptureKind::Audio => "audio",
    }
}

fn phase_name(p: CapturePhase) -> &'static str {
    match p {
        CapturePhase::Starting => "starting",
        CapturePhase::Live => "live",
        CapturePhase::Recording => "recording",
        CapturePhase::Review => "review",
        CapturePhase::Saving => "saving",
    }
}

/// The capture choices for an item (the FILES shelf menu and the
/// Attachments screen): photo, video, audio.
pub(crate) const KINDS: [(CaptureKind, &str, Icon); 3] = [
    (CaptureKind::Photo, "Take a photo", Icon::Camera),
    (CaptureKind::Video, "Record a video", Icon::Video),
    (CaptureKind::Audio, "Record audio", Icon::Mic),
];

/// A capture kind's file-tile tone (the FILES shelf's colors).
pub(crate) fn tone(k: CaptureKind) -> &'static str {
    match k {
        CaptureKind::Photo => "img",
        CaptureKind::Video => "vid",
        CaptureKind::Audio => "aud",
    }
}

/// The review player's controls: the viewer's (`player.js` wires them), with
/// no full screen. An audio review has its own large Play button instead.
fn controls(play: bool) -> impl IntoView {
    view! {
        <div class="v-ctl">
            {play.then(|| view! {
                <button class="v-cb v-play" id="capture-play" type="button" aria-label="Play" title="Play (Space)">
                    <span class="i-play"><Svg icon=Icon::Play/></span><span class="i-pause"><Svg icon=Icon::Pause/></span>
                </button>
            })}
            <input class="v-seek" type="range" min="0" max="1" step="any" value="0" aria-label="Seek"/>
            <span class="v-time"></span>
            <button class="v-cb v-mute" type="button" aria-label="Mute" title="Mute (M)">
                <span class="i-loud"><Svg icon=Icon::Volume/></span><span class="i-quiet"><Svg icon=Icon::Muted/></span>
            </button>
            <input class="v-volume" type="range" min="0" max="1" step="any" value="1" aria-label="Volume"/>
        </div>
    }
}

/// The audio review's bars; `app.css` gives each its resting height (the
/// page's CSP has no inline styles).
const BARS: usize = 36;

/// The recording under review, played as the viewer plays a saved file
/// (0003 §6.4): on Linux from renderer memory through `player.js`
/// (`data-qv-src`), elsewhere straight from the media scheme. An audio
/// review fills the stage itself, with a large Play button over the bars
/// (owner report, 2026-11-30: a small card in a black box).
fn playback(
    kind: CaptureKind,
    src: String,
    mime: String,
    facts: (String, String, u64),
) -> impl IntoView {
    let (length, size, bytes) = facts;
    let bytes = bytes.to_string();
    let meta = format!("{length} · {size}");
    let linux = ui().platform() == qv_ui_api::Platform::Linux;
    let android = crate::android();
    if kind == CaptureKind::Video {
        let media = if linux {
            view! { <video data-qv-src=src data-qv-type=mime data-qv-size=bytes preload="auto" playsinline="true"></video> }.into_any()
        } else {
            view! { <video src=src preload="auto" playsinline="true"></video> }.into_any()
        };
        view! {
            <div class="cap-play v-video">
                <div class="v-player">{media}{controls(true)}</div>
                <span class="cap-meta">{meta}</span>
            </div>
        }
        .into_any()
    } else {
        let media = if linux {
            view! { <audio data-qv-src=src data-qv-type=mime data-qv-size=bytes preload="auto"></audio> }.into_any()
        } else if android {
            // A CORS request lets the bars follow the sound (plan 0061).
            view! { <audio src=src preload="metadata" crossorigin="anonymous"></audio> }.into_any()
        } else {
            view! { <audio src=src preload="metadata"></audio> }.into_any()
        };
        let bars = (0..BARS).map(|_| view! { <i></i> }).collect_view();
        view! {
            <div class="cap-play cap-listen">
                <div class="v-audio">
                    <div class="v-player">
                        {media}
                        <button class="cap-big v-play" id="capture-play" type="button" aria-label="Play" title="Play (Space)">
                            <span class="i-play"><Svg icon=Icon::Play large=true/></span><span class="i-pause"><Svg icon=Icon::Pause large=true/></span>
                        </button>
                        <div class="v-eq cap-eq" aria-hidden="true">{bars}</div>
                        {controls(false)}
                    </div>
                </div>
                <span class="cap-meta">{meta}</span>
            </div>
        }
        .into_any()
    }
}

/// Clicks a button `capture.js` owns (Space plays a reviewed recording).
fn press(selector: &str) {
    if let Some(button) = document()
        .query_selector(selector)
        .ok()
        .flatten()
        .and_then(|e| wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlElement>(e).ok())
    {
        button.click();
    }
}

#[component]
pub(crate) fn CaptureSheet(s: Memo<Option<S>>) -> impl IntoView {
    let c = field(s, None, |s| s.capture.as_deref().cloned());
    let token =
        Memo::new(move |_| c.with(|c| c.as_ref().map(|c| c.token.clone()).unwrap_or_default()));
    let kind = Memo::new(move |_| c.with(|c| c.as_ref().map_or(CaptureKind::Photo, |c| c.kind)));
    let phase =
        Memo::new(move |_| c.with(|c| c.as_ref().map_or(CapturePhase::Starting, |c| c.phase)));
    let note = Memo::new(move |_| c.with(|c| c.as_ref().and_then(|c| c.note.clone())));
    let failed = Memo::new(move |_| c.with(|c| c.as_ref().is_some_and(|c| c.failed)));
    let review = Memo::new(move |_| c.with(|c| c.as_ref().and_then(|c| c.review.clone())));
    let name =
        Memo::new(move |_| c.with(|c| c.as_ref().map(|c| c.name.to_string()).unwrap_or_default()));
    let title = Memo::new(move |_| {
        c.with(|c| {
            c.as_ref()
                .map(|c| c.entry_title.to_string())
                .unwrap_or_default()
        })
    });
    let busy = field(s, false, |s| s.busy);
    let confirming = RwSignal::new(false);
    let root = NodeRef::<html::Div>::new();
    // Keys go to the sheet: Escape (and Android Back) must reach it.
    Effect::new(move |_| {
        if let Some(el) = root.get() {
            let _ = el.focus();
        }
    });
    let kept = move || {
        matches!(
            phase.get(),
            CapturePhase::Recording | CapturePhase::Review | CapturePhase::Saving
        )
    };
    // Each part changes only when its condition flips (no flicker).
    let reviewing = Memo::new(move |_| {
        !failed.get() && matches!(phase.get(), CapturePhase::Review | CapturePhase::Saving)
    });
    let starting = Memo::new(move |_| phase.get() == CapturePhase::Starting && !failed.get());
    let card = Memo::new(move |_| reviewing.get() && kind.get() != CaptureKind::Photo);
    // The player is made once per review route, so saving keeps it playing.
    let played = Memo::new(move |_| {
        if !card.get() {
            return None;
        }
        review.with(|r| {
            r.as_ref()
                .and_then(|r| Some((r.src.as_ref()?.to_string(), r.mime.clone())))
        })
    });
    let shown_note = Memo::new(move |_| if failed.get() { None } else { note.get() });
    let close = move || ui().act(Act::Ws(WsAct::CaptureClose));
    let close_click = move |_| {
        if kept() {
            confirming.set(true);
        } else {
            close();
        }
    };
    let keys = move |e: web_sys::KeyboardEvent| {
        // Space plays and pauses the review, unless a control has the key.
        if e.key() == " " && played.get_untracked().is_some() && !confirming.get_untracked() {
            let control = e
                .target()
                .and_then(|t| wasm_bindgen::JsCast::dyn_into::<web_sys::Element>(t).ok())
                .and_then(|t| t.closest("button,input,textarea,select").ok().flatten());
            if control.is_none() {
                e.prevent_default();
                press("#qv-capture .cap-play .v-play");
            }
            return;
        }
        if e.key() != "Escape" {
            return;
        }
        e.stop_propagation();
        e.prevent_default();
        // Escape and Android Back act as the close button: a recording or a
        // review asks before it is discarded (owner report, 2026-11-30).
        if confirming.get_untracked() {
            confirming.set(false);
        } else if kept() {
            confirming.set(true);
        } else {
            close();
        }
    };
    let noun = move || match kind.get() {
        CaptureKind::Photo => "Photo",
        CaptureKind::Video => "Video",
        CaptureKind::Audio => "Audio",
    };
    let thing = move || match kind.get() {
        CaptureKind::Photo => "photo",
        CaptureKind::Video => "video",
        CaptureKind::Audio => "recording",
    };
    let device = move || match kind.get() {
        CaptureKind::Audio => "Opening the microphone…",
        _ => "Opening the camera…",
    };
    let class = move || {
        let mut c = format!(
            "cap k-{} p-{}",
            kind_name(kind.get()),
            phase_name(phase.get())
        );
        if failed.get() {
            c.push_str(" failed");
        }
        c
    };
    let shutter_action = move || match (kind.get(), phase.get()) {
        (CaptureKind::Photo, _) => "shutter",
        (_, CapturePhase::Recording) => "stop",
        _ => "record",
    };
    let shutter_label = move || match (kind.get(), phase.get()) {
        (CaptureKind::Photo, _) => "Take the photo",
        (_, CapturePhase::Recording) => "Stop recording",
        _ => "Start recording",
    };
    let shutter_ready = move || {
        !failed.get()
            && matches!(phase.get(), CapturePhase::Live | CapturePhase::Recording)
            && !(kind.get() == CaptureKind::Photo && phase.get() == CapturePhase::Recording)
    };
    let modes = move || {
        KINDS
            .into_iter()
            .map(|(k, _, icon)| {
                let label = match k {
                    CaptureKind::Photo => "Photo",
                    CaptureKind::Video => "Video",
                    CaptureKind::Audio => "Audio",
                };
                view! {
                    <button role="tab" id=format!("capture-mode-{}", kind_name(k))
                        class=move || if kind.get() == k { "on" } else { "" }
                        aria-selected=move || if kind.get() == k { "true" } else { "false" }
                        disabled=move || phase.get() == CapturePhase::Recording
                        on:click=move |_| { if kind.get_untracked() != k { ui().act(Act::Ws(WsAct::CaptureMode(k))); } }>
                        <Svg icon/>{label}
                    </button>
                }
            })
            .collect_view()
    };
    view! {
        <div node_ref=root class=class id="qv-capture" data-qv-capture=move || token.get()
            data-qv-kind=move || kind_name(kind.get()) data-qv-phase=move || phase_name(phase.get())
            data-qv-failed=move || if failed.get() { "true" } else { "false" }
            role="dialog" aria-modal="true" aria-label=move || format!("{} for {}", noun(), title.get())
            tabindex="-1" on:keydown=keys>
            <div class="cap-top">
                <button class="cap-x" id="capture-close" aria-label="Close" on:click=close_click><Svg icon=Icon::Close large=true/></button>
                <div class="cap-title"><b>{noun}</b><span>{move || format!("Adds to “{}”", title.get())}</span></div>
                <span class="cap-mem" title="Nothing is written to disk until it is encrypted into this vault."><Svg icon=Icon::Shield/>"Kept in memory"</span>
            </div>
            <div class="cap-stage">
                // Mounted for the sheet's life; capture.js attaches the stream.
                <video id="qv-cap-view" class="cap-view" autoplay=true playsinline=true muted=true aria-hidden="true"></video>
                <canvas id="qv-cap-still" class="cap-still" aria-label="The photo"></canvas>
                <div class="cap-audio" aria-hidden="true">
                    <canvas id="qv-cap-levels" class="cap-levels"></canvas>
                    <span class="cap-mic"><Svg icon=Icon::Mic large=true/></span>
                </div>
                <div class="cap-flash" id="qv-cap-flash" aria-hidden="true"></div>
                <div class="cap-rec" role="status"><i></i><span id="qv-cap-time">"0:00"</span><span id="qv-cap-size" class="cap-size"></span></div>
                {move || starting.get().then(|| view! {
                    <div class="cap-msg quiet"><span class="cap-spin" aria-hidden="true"></span><p>{device}</p></div>
                })}
                {move || failed.get().then(|| view! {
                    <div class="cap-msg" role="alert">
                        <span class="cap-warn"><Svg icon=Icon::Warn large=true/></span>
                        <p>{move || note.get().unwrap_or_default()}</p>
                        <div class="cap-acts">
                            <button class="btn" id="capture-again" on:click=act(WsAct::CaptureRetake)><Svg icon=Icon::Refresh/>"Try again"</button>
                        </div>
                    </div>
                })}
                {move || played.get().map(|(src, mime)| {
                    let facts = review
                        .get_untracked()
                        .map(|r| (r.length, r.size, r.bytes))
                        .unwrap_or_default();
                    playback(kind.get_untracked(), src, mime, facts)
                })}
                // Without a playback route (no random token), its facts.
                {move || (card.get() && played.get().is_none()).then(|| view! {
                    <div class="cap-card">
                        <span class=move || format!("cap-tile k-{}", kind_name(kind.get()))><Svg icon=if kind.get_untracked() == CaptureKind::Video { Icon::Video } else { Icon::Mic } large=true/></span>
                        <b>{move || review.get().map(|r| r.length).unwrap_or_default()}</b>
                        <span>{move || review.get().map(|r| r.size).unwrap_or_default()}</span>
                    </div>
                })}
                {move || shown_note.get().map(|n| view! {
                    <div class="cap-note" role="status"><Svg icon=Icon::Warn/><span>{n}</span></div>
                })}
            </div>
            <div class="cap-bottom">
                {move || if !reviewing.get() {
                    view! {
                        <div class="cap-modes" role="tablist" aria-label="What to take">{modes}</div>
                        <div class="cap-row">
                            <span></span>
                            <button class="cap-shutter" id="capture-shutter" data-qv-cap=shutter_action aria-label=shutter_label
                                disabled=move || !shutter_ready()><i></i></button>
                            // Shown by capture.js when there is more than one camera.
                            <button class="cap-flip" id="capture-flip" data-qv-cap="flip" hidden=true aria-label="Switch camera" title="Switch camera"><Svg icon=Icon::Refresh large=true/></button>
                        </div>
                    }.into_any()
                } else {
                    let saving = move || phase.get() == CapturePhase::Saving || busy.get();
                    view! {
                        <div class="cap-review">
                            <Input field=WsField::CaptureName label="Name" kind=Kind::Line placeholder=name.get_untracked() disabled=Signal::derive(saving)/>
                            <div class="cap-acts">
                                <button class="btn" id="capture-retake" disabled=saving on:click=act(WsAct::CaptureRetake)>
                                    <Svg icon=Icon::Refresh/>{move || if kind.get() == CaptureKind::Photo { "Retake" } else { "Record again" }}
                                </button>
                                <button class="btn primary" id="capture-save" disabled=saving on:click=act(WsAct::CaptureSave)>
                                    {move || if saving() {
                                        "Saving…".into_any()
                                    } else {
                                        view! { <Svg icon=Icon::Check/>{move || if kind.get() == CaptureKind::Photo { "Use photo" } else { "Save" }} }.into_any()
                                    }}
                                </button>
                            </div>
                        </div>
                    }.into_any()
                }}
            </div>
            {move || confirming.get().then(|| view! {
                <div class="cap-confirm" role="alertdialog" aria-label="Discard">
                    <div class="cap-confirm-card">
                        <b>{move || format!("Discard this {}?", thing())}</b>
                        <p>"It has not been saved. Nothing of it stays on this device."</p>
                        <div class="cap-acts">
                            <button class="btn" id="capture-keep" autofocus=true on:click=move |_| confirming.set(false)>"Keep"</button>
                            <button class="btn danger" id="capture-discard" on:click=move |_| { confirming.set(false); close(); }>"Discard"</button>
                        </div>
                    </div>
                </div>
            })}
        </div>
    }
}
