// SPDX-License-Identifier: AGPL-3.0-or-later

//! The Files space (0016 §6): a folder's tiles with their path, the tile
//! menus and dialogs, and the hidden element a thumbnail is made from. The
//! backend holds the folders and files; thumbnails load through `qvmedia`
//! routes as tiles come into view (player.js), and a new one is drawn by
//! player.js and handed back here as JPEG bytes.
use crate::icons::{Icon, Svg};
use crate::input::{Input, Kind as InputKind};
use crate::{focus_soon, ui};
use leptos::prelude::*;
use qv_ui_api::{
    Act, FileDialog, FileKind, Files, FilesDialog, PageBody, Picker, Ref, Screen, SpaceFile,
    SpaceFolder, ThumbMake, WsAct, WsField, Z,
};
use wasm_bindgen::JsCast;

fn ws(a: WsAct) {
    ui().act(Act::Ws(a));
}

pub(crate) fn kind_icon(k: FileKind) -> Icon {
    match k {
        FileKind::Image => Icon::Image,
        FileKind::Video => Icon::Video,
        FileKind::Audio => Icon::Music,
        FileKind::Text => Icon::Note,
        FileKind::Other => Icon::File,
    }
}

/// The Files page.
pub(crate) fn files(body: Memo<Option<PageBody>>, busy: Memo<bool>) -> impl IntoView {
    let f = Memo::new(move |_| {
        body.with(|b| match b {
            Some(PageBody::Files(f)) => Some((**f).clone()),
            _ => None,
        })
    });
    let get = move |g: fn(&Files) -> String| {
        Signal::derive(move || f.with(|f| f.as_ref().map(g).unwrap_or_default()))
    };
    let query = get(|f| f.query.to_string());
    let folder = Memo::new(move |_| f.with(|f| f.as_ref().and_then(|f| f.folder)));
    let path =
        Memo::new(move |_| f.with(|f| f.as_ref().map(|f| f.path.clone()).unwrap_or_default()));
    let folders =
        Memo::new(move |_| f.with(|f| f.as_ref().map(|f| f.folders.clone()).unwrap_or_default()));
    let files =
        Memo::new(move |_| f.with(|f| f.as_ref().map(|f| f.files.clone()).unwrap_or_default()));
    let more = Memo::new(move |_| f.with(|f| f.as_ref().is_some_and(|f| f.more)));
    let loading = Memo::new(move |_| f.with(|f| f.as_ref().is_some_and(|f| f.loading)));
    let error = Memo::new(move |_| f.with(|f| f.as_ref().and_then(|f| f.error.clone())));
    let thumbnails = Memo::new(move |_| f.with(|f| f.as_ref().is_some_and(|f| f.thumbnails)));
    let making = Memo::new(move |_| f.with(|f| f.as_ref().is_some_and(|f| f.making)));
    let dialog = Memo::new(move |_| f.with(|f| f.as_ref().and_then(|f| f.dialog.clone())));
    let dialog_shape = Memo::new(move |_| dialog.with(|d| d.as_ref().map(shape)));
    let make = Memo::new(move |_| f.with(|f| f.as_ref().and_then(|f| f.make.clone())));
    let picker =
        Memo::new(move |_| f.with(|f| f.as_ref().map_or(Picker::Portal, |f| f.picker.clone())));
    let searching = Memo::new(move |_| !query.get().trim().is_empty());
    let menu = RwSignal::new(None::<Ref>);
    let add_menu = RwSignal::new(false);
    let dragging = Memo::new(move |_| f.with(|f| f.as_ref().is_some_and(|f| f.dragging)));
    let choose = move || match picker.get_untracked() {
        Picker::Portal => ui().act(Act::Pick(qv_ui_api::Pick::AddFile(folder.get_untracked()))),
        // The backend adds them once they are chosen.
        Picker::Android(_) => ui().act(Act::AndroidPick(qv_ui_api::AndroidPick::OpenMany)),
        Picker::Typed => ws(WsAct::FileAdd(folder.get_untracked())),
    };
    let missing_thumbs = Memo::new(move |_| {
        files.with(|f| {
            f.iter().any(|f| {
                f.thumb.is_none()
                    && f.content.is_some()
                    && matches!(f.kind, FileKind::Image | FileKind::Video)
            })
        })
    });
    // Escape closes an open tile menu before it means Back.
    let keys = move |e: web_sys::KeyboardEvent| {
        if e.key() == "Escape" && menu.get_untracked().is_some() {
            e.stop_propagation();
            e.prevent_default();
            menu.set(None);
        }
    };
    view! {
        <div class="fspace" on:keydown=keys>
            <div class="tasks-head">
                <h1><Svg icon=Icon::Folder/>"Files"</h1>
                <div class="sp"></div>
                <label class="filter tasks-search">
                    <Svg icon=Icon::Search/>
                    <Input field=WsField::FileQuery label="Find a file" kind=InputKind::Line bare=true value=query placeholder="Find a file"/>
                </label>
            </div>
            <div class="files-bar">
                <nav class="files-path" aria-label="Folder path">
                    {move || {
                        let path = path.get();
                        let top = path.is_empty() && !searching.get();
                        let n = path.len();
                        view! {
                            <button class=if top { "crumb on" } else { "crumb" } disabled=top
                                on:click=move |_| ui().act(Act::Go(Screen::Files(None)))>
                                <Svg icon=Icon::Folder/>"Files"
                            </button>
                            {path.into_iter().enumerate().map(|(i, c)| {
                                let last = i + 1 == n;
                                let id = c.id;
                                view! {
                                    <span class="sep" aria-hidden="true">"›"</span>
                                    <button class=if last { "crumb on" } else { "crumb" } disabled=last
                                        on:click=move |_| ui().act(Act::Go(Screen::Files(Some(id))))>{c.title.to_string()}</button>
                                }
                            }).collect_view()}
                        }
                    }}
                </nav>
                <div class="sp"></div>
                <Show when=move || thumbnails.get() && missing_thumbs.get() && !searching.get()>
                    <button class="btn subtle" title="Make the missing thumbnails of this folder's photos and videos" disabled=move || busy.get() || making.get()
                        on:click=move |_| ws(WsAct::FileThumbs)><Svg icon=Icon::Image/><span class="wide">"Make thumbnails"</span></button>
                </Show>
                <button class="btn" disabled=move || busy.get() on:click=move |_| ws(WsAct::FileDialog(Some(FileDialog::NewFolder)))>
                    <Svg icon=Icon::Folder/><span>"New folder"</span>
                </button>
                // Files, a new text file, or a photo or recording taken in
                // the app (0016 §6.3).
                <div class="pop-anchor files-add">
                    <button class="btn primary" id="file-add" aria-haspopup="menu" disabled=move || busy.get()
                        aria-expanded=move || if add_menu.get() { "true" } else { "false" }
                        on:click=move |_| add_menu.update(|o| *o = !*o)>
                        <Svg icon=Icon::Plus/><span>"Add"</span><Svg icon=Icon::ChevronDown/>
                    </button>
                    <Show when=move || add_menu.get()>
                        <button class="pop-scrim" aria-label="Close menu" tabindex="-1" on:click=move |_| add_menu.set(false)></button>
                        <div class="menu pop task-menu fspace-menu" role="menu" on:click=move |_| add_menu.set(false)>
                            <button class="mi" role="menuitem" id="file-choose" on:click=move |_| choose()>
                                <Svg icon=Icon::File/>"Choose files…"<span class="sub">"Up to 2 GiB each"</span>
                            </button>
                            <button class="mi" role="menuitem" id="file-new-text" on:click=move |_| ws(WsAct::FileDialog(Some(FileDialog::Text(None))))>
                                <Svg icon=Icon::Note/>"New text file"
                            </button>
                            <hr/>
                            {crate::capture::KINDS.into_iter().map(|(k, label, icon)| view! {
                                <button class="mi" role="menuitem" id=format!("file-{}", crate::capture::kind_name(k))
                                    on:click=move |_| ws(WsAct::FileCapture(folder.get_untracked(), k))>
                                    <Svg icon/>{label}
                                </button>
                            }).collect_view()}
                            <div class="menu-note"><Svg icon=Icon::Shield/><span>"Photos and recordings stay in memory until they are encrypted into this vault."</span></div>
                        </div>
                    </Show>
                </div>
            </div>
            {move || matches!(picker.get(), Picker::Typed).then(|| view! {
                <Input field=WsField::Path label="File to add, or where to save a copy (full path)" kind=InputKind::Line/>
            })}
            <Show when=move || dragging.get()>
                <div class="files-drop" aria-live="polite">
                    <Svg icon=Icon::Plus large=true/>
                    <b>{move || {
                        let here = path.with(|p| p.last().map(|c| c.title.to_string()));
                        format!("Drop to add to {}", here.unwrap_or_else(|| "Files".to_owned()))
                    }}</b>
                </div>
            </Show>
            {move || error.get().map(|e| view! { <p class="banner warn">{e}</p> })}
            <Show when=move || more.get()>
                <p class="banner warn">"There are more than 2,000 folders or 5,000 files. Some are not shown."</p>
            </Show>
            <Show when=move || making.get()>
                <p class="banner files-making"><Svg icon=Icon::Image/>"Making thumbnails…"</p>
            </Show>
            // Keyed by everything a tile shows, so a tile that did not
            // change keeps its element and its loaded thumbnail (no flicker).
            <div class="file-grid" on:click=move |_| menu.set(None)>
                <For each=move || folders.get()
                    key=|r| (r.id, r.title.to_string(), r.items, r.place.as_ref().map(|p| p.to_string()), r.conflict)
                    children=move |r| folder_tile(r, busy, menu)/>
                <For each=move || files.get()
                    key=|r| (r.id, r.title.to_string(), r.size.clone(), r.content, r.thumb.as_ref().map(|t| (t.0.to_string(), t.1)), r.place.as_ref().map(|p| p.to_string()), r.conflict, r.editable)
                    children=move |r| file_tile(r, busy, menu, thumbnails, picker)/>
                {move || (folders.with(Vec::is_empty) && files.with(Vec::is_empty)).then(|| {
                    let text = if loading.get() {
                        "Loading…"
                    } else if searching.get() {
                        "Nothing here has that name."
                    } else {
                        "This folder is empty. Add a file or make a folder."
                    };
                    view! {
                        <div class="board-empty file-empty">
                            <Svg icon=Icon::Folder large=true/>
                            <p>{text}</p>
                        </div>
                    }
                })}
            </div>
            // Rebuilt only when another dialog opens: typing changes the
            // values, which the inputs read, never the dialog itself.
            {move || dialog_shape.get().map(|d| dialog_view(d, busy, dialog))}
            {move || make.get().map(maker)}
        </div>
    }
}

/// A tile's menu button and menu.
fn tile_menu(
    id: Ref,
    busy: Memo<bool>,
    menu: RwSignal<Option<Ref>>,
    items: impl Fn() -> AnyView + Send + Sync + 'static,
) -> impl IntoView {
    view! {
        <div class="pop-anchor file-more">
            <button class="icon-btn task-more" aria-label="More" aria-haspopup="menu" disabled=move || busy.get()
                on:click=move |e: web_sys::MouseEvent| { e.stop_propagation(); menu.update(|m| *m = if *m == Some(id) { None } else { Some(id) }); }>
                <Svg icon=Icon::More/>
            </button>
            <Show when=move || menu.get() == Some(id)>
                <button class="pop-scrim" aria-label="Close menu" tabindex="-1" on:click=move |e: web_sys::MouseEvent| { e.stop_propagation(); menu.set(None); }></button>
                <div class="menu pop task-menu fspace-menu" role="menu" on:click=move |e: web_sys::MouseEvent| { e.stop_propagation(); menu.set(None); }>
                    {items()}
                </div>
            </Show>
        </div>
    }
}

/// The menu items every folder and file has.
fn common_items(id: Ref) -> impl IntoView {
    view! {
        <button class="mi" role="menuitem" on:click=move |_| ws(WsAct::FileDialog(Some(FileDialog::Rename(id))))><Svg icon=Icon::Edit/>"Rename"</button>
        <button class="mi" role="menuitem" on:click=move |_| ws(WsAct::FileDialog(Some(FileDialog::Move(id))))><Svg icon=Icon::Move/>"Move to…"</button>
        <hr/>
        <button class="mi danger" role="menuitem" on:click=move |_| ws(WsAct::FileDelete(id))><Svg icon=Icon::Trash/>"Move to the trash"</button>
    }
}

/// Right-click, or a long press on a touch screen, opens the tile's menu.
fn on_context(id: Ref, menu: RwSignal<Option<Ref>>) -> impl Fn(web_sys::MouseEvent) {
    move |e: web_sys::MouseEvent| {
        e.prevent_default();
        menu.set(Some(id));
    }
}

fn folder_tile(r: SpaceFolder, busy: Memo<bool>, menu: RwSignal<Option<Ref>>) -> impl IntoView {
    let id = r.id;
    let sub = match (r.items, r.place.as_ref()) {
        (_, Some(p)) => format!("In {}", p.as_str()),
        (0, None) => "Empty".to_owned(),
        (1, None) => "1 item".to_owned(),
        (n, None) => format!("{n} items"),
    };
    view! {
        <div class="file-tile folder" on:contextmenu=on_context(id, menu)>
            <button class="file-open" aria-label=format!("Open folder {}", r.title.as_str()) disabled=move || busy.get()
                on:click=move |_| ui().act(Act::Go(Screen::Files(Some(id))))>
                <span class="file-thumb" aria-hidden="true"><Svg icon=Icon::Folder large=true/></span>
                <b>{r.title.to_string()}</b>
                <small>{sub}{r.conflict.then_some(" · conflict")}</small>
            </button>
            {tile_menu(id, busy, menu, move || view! {
                <button class="mi" role="menuitem" on:click=move |_| ui().act(Act::Go(Screen::Files(Some(id))))><Svg icon=Icon::Folder/>"Open"</button>
                {common_items(id)}
            }.into_any())}
        </div>
    }
}

fn file_tile(
    r: SpaceFile,
    busy: Memo<bool>,
    menu: RwSignal<Option<Ref>>,
    thumbnails: Memo<bool>,
    picker: Memo<Picker>,
) -> impl IntoView {
    let id = r.id;
    let content = r.content;
    let icon = kind_icon(r.kind);
    let sub = match r.place.as_ref() {
        Some(p) => format!("{} · in {}", r.size, p.as_str()),
        None => r.size.clone(),
    };
    let thumb = r.thumb.clone();
    let has_thumb = thumb.is_some();
    let open = move |_| {
        if let Some(c) = content {
            ws(WsAct::Preview(c));
        }
    };
    let save = move || {
        if let Some(c) = content {
            ui().act(match picker.get_untracked() {
                Picker::Portal => Act::Pick(qv_ui_api::Pick::SaveAttachment(c)),
                // Saved once the destination is chosen.
                Picker::Android(_) => Act::AndroidPick(qv_ui_api::AndroidPick::SaveCopy(c)),
                // To the typed path.
                Picker::Typed => Act::Ws(WsAct::SaveAttachment(c)),
            });
        }
    };
    let editable = r.editable;
    let title = r.title.to_string();
    view! {
        <div class="file-tile" on:contextmenu=on_context(id, menu)>
            <button class="file-open" aria-label=format!("Open {title}") disabled=move || busy.get() || content.is_none() on:click=open>
                <span class=if has_thumb { "file-thumb has-img" } else { "file-thumb" } aria-hidden="true">
                    {move || match thumb.clone().filter(|_| thumbnails.get()) {
                        // player.js loads it once the tile is near the view.
                        Some((src, size)) => view! {
                            <img class="file-img" data-qv-lazy=src.to_string() data-qv-type="image/jpeg" data-qv-size=size.to_string() alt="" draggable="false"/>
                        }.into_any(),
                        None => view! { <Svg icon large=true/> }.into_any(),
                    }}
                </span>
                <b>{title.clone()}</b>
                <small>{sub}{r.conflict.then_some(" · conflict")}</small>
            </button>
            {tile_menu(id, busy, menu, move || view! {
                {content.map(|c| view! {
                    <button class="mi" role="menuitem" on:click=move |_| ws(WsAct::Preview(c))><Svg icon=Icon::Eye/>"Open"</button>
                    <button class="mi" role="menuitem" on:click=move |_| save()><Svg icon=Icon::Download/>"Save a copy…"</button>
                })}
                {editable.then(|| view! {
                    <button class="mi" role="menuitem" on:click=move |_| ws(WsAct::FileDialog(Some(FileDialog::Text(Some(id)))))><Svg icon=Icon::Note/>"Edit text"</button>
                })}
                {common_items(id)}
            }.into_any())}
        </div>
    }
}

/// A dialog without its input values: what decides its layout.
fn shape(d: &FilesDialog) -> FilesDialog {
    let mut d = d.clone();
    match &mut d {
        FilesDialog::NewFolder { name } | FilesDialog::Rename { name, .. } => *name = Z::default(),
        FilesDialog::Text { name, text, .. } => {
            *name = Z::default();
            *text = Z::default();
        }
        FilesDialog::Move { .. } => {}
    }
    d
}

fn dialog_view(d: FilesDialog, busy: Memo<bool>, live: Memo<Option<FilesDialog>>) -> impl IntoView {
    let close = move || ws(WsAct::FileDialog(None));
    // The inputs' values, from the current frame.
    let name_of = move || {
        live.with(|d| match d {
            Some(
                FilesDialog::NewFolder { name }
                | FilesDialog::Rename { name, .. }
                | FilesDialog::Text { name, .. },
            ) => name.to_string(),
            _ => String::new(),
        })
    };
    let text_of = move || {
        live.with(|d| match d {
            Some(FilesDialog::Text { text, .. }) => text.to_string(),
            _ => String::new(),
        })
    };
    let keys = move |e: web_sys::KeyboardEvent| {
        if e.key() == "Escape" {
            e.stop_propagation();
            e.prevent_default();
            close();
        }
    };
    let body = match d {
        FilesDialog::NewFolder { .. } => {
            focus_soon("folder-name");
            let value = Signal::derive(name_of);
            view! {
                <h3>"New folder"</h3>
                <form on:submit=move |e: web_sys::SubmitEvent| { e.prevent_default(); ws(WsAct::FolderNew); }>
                    <Input field=WsField::FolderName label="Name" kind=InputKind::Line value placeholder="Folder name"/>
                    <div class="actions">
                        <button type="button" class="btn subtle" on:click=move |_| close()>"Cancel"</button>
                        <button type="submit" class="btn primary" id="folder-create" disabled=move || busy.get()>"Create"</button>
                    </div>
                </form>
            }
            .into_any()
        }
        FilesDialog::Rename { id, title, .. } => {
            focus_soon("file-name");
            let value = Signal::derive(name_of);
            view! {
                <h3>"Rename"</h3>
                <p class="dialog-subject">{title.to_string()}</p>
                <form on:submit=move |e: web_sys::SubmitEvent| { e.prevent_default(); ws(WsAct::FileRename(id)); }>
                    <Input field=WsField::FileName label="New name" kind=InputKind::Line value/>
                    <div class="actions">
                        <button type="button" class="btn subtle" on:click=move |_| close()>"Cancel"</button>
                        <button type="submit" class="btn primary" id="file-rename" disabled=move || busy.get()>"Rename"</button>
                    </div>
                </form>
            }
            .into_any()
        }
        FilesDialog::Text { id, max, .. } => {
            focus_soon(if id.is_some() { "file-text" } else { "file-name" });
            let value = Signal::derive(name_of);
            let initial = live.with_untracked(|d| match d {
                Some(FilesDialog::Text { text, .. }) => text.len(),
                _ => 0,
            });
            let body = Signal::derive(text_of);
            // The text's size as typed, so an over-long text cannot be
            // saved short (the input bound drops it).
            let bytes = RwSignal::new(initial);
            let over = move || bytes.get() > max;
            view! {
                <h3>{if id.is_some() { "Edit text" } else { "New text file" }}</h3>
                <form class="text-form" on:submit=move |e: web_sys::SubmitEvent| { e.prevent_default(); if !over() { ws(WsAct::FileTextSave); } }
                    on:input=move |e: web_sys::Event| {
                        if e.target().and_then(|t| t.dyn_into::<web_sys::HtmlTextAreaElement>().ok()).is_some() {
                            bytes.set(event_target_value(&e).len());
                        }
                    }
                    on:keydown=move |e: web_sys::KeyboardEvent| {
                        // Ctrl+S saves, like the item editor.
                        if (e.ctrl_key() || e.meta_key()) && e.key().eq_ignore_ascii_case("s") {
                            e.prevent_default();
                            e.stop_propagation();
                            if !over() { ws(WsAct::FileTextSave); }
                        }
                    }>
                    <Input field=WsField::FileName label="Name" kind=InputKind::Line value/>
                    <Input field=WsField::FileText label="Text" kind=InputKind::Multi value=body class="file-text-area"/>
                    <p class=move || if over() { "text-size warn" } else { "text-size" }>
                        {move || format!("{} of {} KB", bytes.get().div_ceil(1024), max / 1024)}
                    </p>
                    <div class="actions">
                        <button type="button" class="btn subtle" on:click=move |_| close()>"Cancel"</button>
                        <button type="submit" class="btn primary" id="file-text-save" disabled=move || busy.get() || over()>"Save"</button>
                    </div>
                </form>
            }
            .into_any()
        }
        FilesDialog::Move { id, title, to } => view! {
            <h3>"Move to…"</h3>
            <p class="dialog-subject">{title.to_string()}</p>
            <div class="move-list" role="list">
                <button class="move-to" role="listitem" disabled=move || busy.get() on:click=move |_| ws(WsAct::FileMove(id, None))>
                    <Svg icon=Icon::Folder/><span>"Files (top level)"</span>
                </button>
                {to.into_iter().map(|c| {
                    let dest = c.id;
                    view! {
                        <button class="move-to" role="listitem" disabled=move || busy.get() on:click=move |_| ws(WsAct::FileMove(id, Some(dest)))>
                            <Svg icon=Icon::Folder/><span>{c.title.to_string()}</span>
                        </button>
                    }
                }).collect_view()}
            </div>
            <div class="actions">
                <button class="btn subtle" on:click=move |_| close()>"Cancel"</button>
            </div>
        }
        .into_any(),
    };
    view! {
        <div class="layer">
            <button class="scrim" aria-label="Cancel" on:click=move |_| close()></button>
            <div class="dialog files-dialog" role="dialog" aria-modal="true" aria-label="Files" on:keydown=keys>
                {body}
            </div>
        </div>
    }
}

/// The hidden element player.js loads the content into and draws the
/// thumbnail from; it reports back with a `change` event carrying the
/// JPEG's base64 in `data-qv-thumb` (empty: failed).
fn maker(m: ThumbMake) -> impl IntoView {
    let file = m.file;
    let done = move |e: web_sys::Event| {
        let Some(el) = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        else {
            return;
        };
        match el.get_attribute("data-qv-thumb").filter(|b| !b.is_empty()) {
            Some(b64) => ui().thumbnail(file, &b64),
            None => ws(WsAct::FileThumbFailed(file)),
        }
        el.remove_attribute("data-qv-thumb").ok();
    };
    let src = m.src.to_string();
    let size = m.size.to_string();
    let edge = m.edge.to_string();
    let max = m.max.to_string();
    let linux = ui().platform() == qv_ui_api::Platform::Linux;
    if m.video && !linux {
        // A CORS request keeps the canvas readable (own origin only).
        view! {
            <video class="thumb-maker" src=src crossorigin="anonymous" muted=true preload="auto" playsinline="true"
                data-qv-edge=edge data-qv-max=max aria-hidden="true" on:change=done></video>
        }
        .into_any()
    } else if m.video {
        view! {
            <video class="thumb-maker" data-qv-src=src data-qv-type=m.mime data-qv-size=size muted=true preload="auto" playsinline="true"
                data-qv-edge=edge data-qv-max=max aria-hidden="true" on:change=done></video>
        }
        .into_any()
    } else {
        view! {
            <img class="thumb-maker" data-qv-src=src data-qv-type=m.mime data-qv-size=size alt=""
                data-qv-edge=edge data-qv-max=max aria-hidden="true" on:change=done/>
        }
        .into_any()
    }
}
