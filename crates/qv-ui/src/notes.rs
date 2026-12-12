// SPDX-License-Identifier: AGPL-3.0-or-later

//! The Notes space (0016 §7): note cards (pinned first) with search and a
//! card menu, and the note page, whose title and text go to Rust as they
//! are typed and are saved there. Cards and the open note come from the
//! frame; the page keeps only which menu is open.
use crate::icons::{Icon, Svg};
use crate::input::{Input, Kind};
use crate::tasks::{short_date, swatch_row};
use crate::ui;
use leptos::prelude::*;
use qv_ui_api::{
    Act, ItemRef, Note, NoteCard, NoteState, Notes, PageBody, Ref, Screen, WsAct, WsField,
};
use wasm_bindgen::JsCast;

fn ws(a: WsAct) {
    ui().act(Act::Ws(a));
}

/// The Notes page: search, New note, and the cards.
pub(crate) fn notes(body: Memo<Option<PageBody>>, busy: Memo<bool>) -> impl IntoView {
    let n = Memo::new(move |_| {
        body.with(|b| match b {
            Some(PageBody::Notes(n)) => Some((**n).clone()),
            _ => None,
        })
    });
    let get = move |f: fn(&Notes) -> Vec<NoteCard>| {
        Memo::new(move |_| n.with(|n| n.as_ref().map(f).unwrap_or_default()))
    };
    let pinned = get(|n| n.pinned.clone());
    let others = get(|n| n.others.clone());
    let query = Signal::derive(move || {
        n.with(|n| n.as_ref().map(|n| n.query.to_string()).unwrap_or_default())
    });
    let more = Memo::new(move |_| n.with(|n| n.as_ref().is_some_and(|n| n.more)));
    let loading = Memo::new(move |_| n.with(|n| n.as_ref().is_some_and(|n| n.loading)));
    let error = Memo::new(move |_| n.with(|n| n.as_ref().and_then(|n| n.error.clone())));
    let total = Memo::new(move |_| pinned.with(Vec::len) + others.with(Vec::len));
    let menu = RwSignal::new(None::<Ref>);
    let grid = move |cards: Memo<Vec<NoteCard>>| {
        view! {
            <div class="note-grid">
                <For each=move || cards.get() key=|c| (c.id, c.title.to_string(), c.start.to_string(), c.colour, c.pinned, c.modified.clone(), c.conflict)
                    children=move |c| card_view(c, busy, menu)/>
            </div>
        }
    };
    view! {
        <div class="nspace">
            <div class="tasks-head notes-head">
                <h1><Svg icon=Icon::Note/>"Notes"</h1>
                <span class="count">{move || match total.get() { 0 => String::new(), 1 => "1 note".to_owned(), n => format!("{n} notes") }}</span>
                <div class="sp"></div>
                <label class="filter notes-search">
                    <Svg icon=Icon::Search/>
                    <Input field=WsField::NoteQuery label="Find a note" kind=Kind::Line bare=true value=query placeholder="Find a note"/>
                </label>
                <button class="btn primary" id="note-new" disabled=move || busy.get() on:click=move |_| ws(WsAct::NoteNew)>
                    <Svg icon=Icon::Plus/>"New note"
                </button>
            </div>
            {move || error.get().map(|e| view! { <p class="banner warn">{e}</p> })}
            <Show when=move || more.get()>
                <p class="banner warn">"There are more than 2,000 notes. The list shows the first 2,000 by title."</p>
            </Show>
            <Show when=move || !pinned.with(Vec::is_empty)>
                <h2 class="notes-sec"><Svg icon=Icon::Pin/>"Pinned"</h2>
                {grid(pinned)}
                <Show when=move || !others.with(Vec::is_empty)>
                    <h2 class="notes-sec">"Others"</h2>
                </Show>
            </Show>
            {grid(others)}
            <Show when=move || total.get() == 0>
                <p class="notes-empty">{move || if loading.get() {
                    "Loading…"
                } else if query.with(|q| !q.trim().is_empty()) {
                    "No notes match."
                } else {
                    "No notes yet. Start one with New note."
                }}</p>
            </Show>
        </div>
    }
}

/// One card: it opens the note; ⋯, a right-click or a long press opens its
/// menu (color, pin, trash).
fn card_view(c: NoteCard, busy: Memo<bool>, menu: RwSignal<Option<Ref>>) -> impl IntoView {
    let id = c.id;
    let colour = c.colour;
    let pinned = c.pinned;
    let class = match colour {
        Some(h) => format!("note-card labelled {}", crate::editor::hue_class(h)),
        None => "note-card".to_owned(),
    };
    let class = if c.conflict {
        format!("{class} conflict")
    } else {
        class
    };
    let open = move || {
        if !busy.get_untracked() {
            ui().act(Act::Go(Screen::Note(Some(id))));
        }
    };
    let title = c.title.to_string();
    let start = c.start.to_string();
    // A note without a title shows its text alone (0016 §7.2).
    let label = if !title.is_empty() {
        title.clone()
    } else {
        start
            .lines()
            .next()
            .filter(|l| !l.is_empty())
            .unwrap_or("Untitled note")
            .to_owned()
    };
    let untitled = title.is_empty() && start.is_empty();
    view! {
        <article class=move || if menu.get() == Some(id) { format!("{class} open") } else { class.clone() }
            tabindex="0" aria-label=label
            on:click=move |_| open()
            on:keydown=move |e: web_sys::KeyboardEvent| {
                if e.key() == "Enter" && e.target() == e.current_target() {
                    e.prevent_default();
                    open();
                }
            }
            on:contextmenu=move |e: web_sys::MouseEvent| { e.prevent_default(); menu.set(Some(id)); }>
            {(!title.is_empty() || untitled || pinned).then(|| view! {
                <div class="note-card-head">
                    {if untitled {
                        view! { <b class="note-title none">"Untitled note"</b> }.into_any()
                    } else if title.is_empty() {
                        view! { <span class="sp"></span> }.into_any()
                    } else {
                        view! { <b class="note-title">{title.clone()}</b> }.into_any()
                    }}
                    {pinned.then(|| view! { <span class="note-pin" title="Pinned"><Svg icon=Icon::Pin/></span> })}
                </div>
            })}
            {(!start.is_empty()).then(|| view! { <p class="note-start">{start}</p> })}
            <div class="note-foot">
                <span>{short_date(&c.modified)}</span>
                {c.conflict.then(|| view! { <span class="badge">"Conflict"</span> })}
                <div class="sp"></div>
                // The menu keeps its clicks: one that closes it must not open the
                // note as well.
                <div class="pop-anchor" on:click=|e: web_sys::MouseEvent| e.stop_propagation()
                    on:keydown=|e: web_sys::KeyboardEvent| e.stop_propagation()>
                    <button class="note-more icon-btn" aria-label="Note menu" aria-haspopup="menu"
                        aria-expanded=move || if menu.get() == Some(id) { "true" } else { "false" } disabled=move || busy.get()
                        on:click=move |_| menu.update(|m| *m = if *m == Some(id) { None } else { Some(id) })>
                        <Svg icon=Icon::More/>
                    </button>
                    <Show when=move || menu.get() == Some(id)>
                        <button class="pop-scrim" aria-label="Close menu" tabindex="-1" on:click=move |_| menu.set(None)></button>
                        <div class="menu pop note-menu" role="menu"
                            on:keydown=move |e: web_sys::KeyboardEvent| { if e.key() == "Escape" { e.stop_propagation(); menu.set(None); } }>
                            <div class="label">"COLOR"</div>
                            {swatch_row(move || colour, busy, move |h| { menu.set(None); ws(WsAct::NoteColour(id, h)); })}
                            <hr/>
                            <button class="mi" role="menuitem" on:click=move |_| { menu.set(None); ws(WsAct::NotePin(id, !pinned)); }>
                                <Svg icon=Icon::Pin/>{if pinned { "Unpin" } else { "Pin" }}
                            </button>
                            <button class="mi" role="menuitem" on:click=move |_| { menu.set(None); ui().act(Act::Go(Screen::Note(Some(id)))); }>
                                <Svg icon=Icon::Edit/>"Open"
                            </button>
                            <hr/>
                            <button class="mi danger" role="menuitem" on:click=move |_| { menu.set(None); ws(WsAct::Delete(ItemRef::Entry(id))); }>
                                <Svg icon=Icon::Trash/>"Move to the trash"
                            </button>
                        </div>
                    </Show>
                </div>
            </div>
        </article>
    }
}

/// The note page: title and text typed straight into Rust, which saves
/// them; pin, color and delete above.
pub(crate) fn note(body: Memo<Option<PageBody>>) -> impl IntoView {
    let n = Memo::new(move |_| {
        body.with(|b| match b {
            Some(PageBody::Note(n)) => Some((**n).clone()),
            _ => None,
        })
    });
    // Memos: a frame that changes only the save state leaves the fields be.
    let field = move |f: fn(&Note) -> String| {
        Memo::new(move |_| n.with(|n| n.as_ref().map(f).unwrap_or_default()))
    };
    let title = field(|n| n.title.to_string());
    let text = field(|n| n.text.to_string());
    let stored = Memo::new(move |_| n.with(|n| n.as_ref().is_some_and(|n| n.id.is_some())));
    let state = Memo::new(move |_| n.with(|n| n.as_ref().map_or(NoteState::Empty, |n| n.state)));
    let pinned = Memo::new(move |_| n.with(|n| n.as_ref().is_some_and(|n| n.pinned)));
    let colour = Memo::new(move |_| n.with(|n| n.as_ref().and_then(|n| n.colour)));
    let read_only = Memo::new(move |_| n.with(|n| n.as_ref().and_then(|n| n.read_only.clone())));
    let max = n.with_untracked(|n| n.as_ref().map_or(32 * 1024, |n| n.max));
    // The opening: a new note starts in its title, an existing one in its
    // text (once per opening, not on every frame).
    let opening = Memo::new(move |_| n.with(|n| n.as_ref().map(|n| (n.opening, n.id.is_some()))));
    Effect::new(move |_| {
        if let Some((_, existing)) = opening.get()
            && read_only.get_untracked().is_none()
        {
            crate::focus_soon(if existing { "note-text" } else { "note-title" });
        }
    });
    // The text's size as typed (an over-long value never reaches Rust):
    // near the bound, it shows.
    let bytes = RwSignal::new(0usize);
    Effect::new(move |_| {
        opening.track();
        bytes.set(text.with_untracked(String::len));
    });
    let near = move || bytes.get() * 5 >= max * 4;
    let over = move || bytes.get() > max;
    let palette = RwSignal::new(false);
    let none = Memo::new(|_| false);
    let hue = move || match colour.get() {
        Some(h) => format!("note-sheet labelled {}", crate::editor::hue_class(h)),
        None => "note-sheet".to_owned(),
    };
    view! {
        <div class="note-page">
            <div class="note-bar">
                <button class="btn subtle note-back" on:click=move |_| ui().act(Act::Back)><Svg icon=Icon::Back/>"Notes"</button>
                <span class="note-state" role="status" aria-live="polite">{move || match state.get() {
                    NoteState::Empty => "",
                    NoteState::Saved => "Saved",
                    NoteState::Saving => "Saving…",
                    NoteState::Failed => "Not saved",
                }}</span>
                <div class="sp"></div>
                <Show when=move || read_only.with(Option::is_none)>
                    <button class=move || if pinned.get() { "icon-btn note-tool on" } else { "icon-btn note-tool" }
                        title=move || if pinned.get() { "Unpin" } else { "Pin" }
                        aria-label=move || if pinned.get() { "Unpin" } else { "Pin" }
                        aria-pressed=move || if pinned.get() { "true" } else { "false" }
                        on:click=move |_| ws(WsAct::NoteEditPin(!pinned.get_untracked()))>
                        <Svg icon=Icon::Pin/>
                    </button>
                    <div class="pop-anchor">
                        <button class="icon-btn note-tool" id="note-colour" title="Color" aria-label="Color" aria-haspopup="menu"
                            aria-expanded=move || if palette.get() { "true" } else { "false" }
                            on:click=move |_| palette.update(|p| *p = !*p)>
                            <span class=move || match colour.get() {
                                Some(h) => format!("note-dot {}", crate::editor::hue_class(h)),
                                None => "note-dot none".to_owned(),
                            }></span>
                        </button>
                        <Show when=move || palette.get()>
                            <button class="pop-scrim" aria-label="Close menu" tabindex="-1" on:click=move |_| palette.set(false)></button>
                            <div class="menu pop note-menu" role="menu"
                                on:keydown=move |e: web_sys::KeyboardEvent| { if e.key() == "Escape" { e.stop_propagation(); palette.set(false); } }>
                                <div class="label">"COLOR"</div>
                                {swatch_row(move || colour.get(), none, move |h| {
                                    palette.set(false);
                                    ws(WsAct::NoteEditColour(h));
                                    // The menu took focus with it: back to its button.
                                    crate::focus_soon("note-colour");
                                })}
                            </div>
                        </Show>
                    </div>
                </Show>
                <button class="icon-btn note-tool danger" id="note-delete"
                    title=move || if stored.get() { "Move to the trash" } else { "Discard" }
                    aria-label=move || if stored.get() { "Move to the trash" } else { "Discard" }
                    on:click=move |_| ws(WsAct::NoteEditDelete)>
                    <Svg icon=Icon::Trash/>
                </button>
            </div>
            {move || read_only.get().map(|m| view! { <p class="banner warn">{m}</p> })}
            <div class=hue on:input=move |e: web_sys::Event| {
                if e.target().and_then(|t| t.dyn_into::<web_sys::HtmlTextAreaElement>().ok()).is_some() {
                    bytes.set(event_target_value(&e).len());
                }
            }>
                {move || if read_only.with(Option::is_some) {
                    view! {
                        <h1 class="note-ro-title">{move || title.get()}</h1>
                        <pre class="note-ro">{move || text.get()}</pre>
                    }.into_any()
                } else {
                    view! {
                        <Input field=WsField::NoteTitle label="Title" kind=Kind::Line bare=true value=title placeholder="Title" class="note-title-in"/>
                        <Input field=WsField::NoteText label="Note" kind=Kind::Multi bare=true value=text placeholder="Note" class="note-text-in"/>
                        <Show when=near>
                            <p class=move || if over() { "text-size warn" } else { "text-size" }>
                                {move || format!("{} of {} KB", bytes.get().div_ceil(1024), max / 1024)}
                            </p>
                        </Show>
                    }.into_any()
                }}
            </div>
        </div>
    }
}
