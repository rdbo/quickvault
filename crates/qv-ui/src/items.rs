// SPDX-License-Identifier: AGPL-3.0-or-later

//! Vault items: the list beside the detail, the
//! entry card (click a field to copy, 30 s reveals), move, history,
//! attachments and the full-window viewer. Protected values appear only
//! through a reveal; forms never prefill them.
use crate::icons::{Icon, Svg, glyph, svg};
use crate::input::{Input, Kind};
use crate::shell::{PageNavBar, act, field, go, report_card, unreadable};
use crate::{editor, ui};
use leptos::prelude::*;
use qv_ui_api::{
    Act, BarPop, CopyKey, DetailInner, EntryBody as Body, FieldLine as F, ItemRef, ListKind,
    MenuField, Picker, RowCopy, Screen, Shell as S, UiOp, WsAct, WsField,
};
use std::collections::BTreeSet;
use wasm_bindgen::JsCast;

/// The largest image the viewer reads into renderer memory (0003 §6.4).
const IMAGE_MAX: u64 = 64 * 1024 * 1024;
/// PDF zoom levels; [`PDF_FIT`] fits the page column (plans 0086, 0087).
/// player.js keeps the same list for pinch zoom.
const PDF_ZOOMS: [f32; 8] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0];
/// The level that fits the page column.
const PDF_FIT: usize = 2;

const MASK: &str = "••••••••";

fn ui_op(op: UiOp) {
    ui().act(Act::Ui(op));
}

/// Opens a row's menu above the row when the list has no room for it below,
/// so the last rows' menus stay in view; a menu taller than either side
/// scrolls. It runs before the menu is first painted, so nothing jumps. A
/// phone's bottom-sheet menu (fixed, no offset parent) is left as it is.
fn fit_menu(menu: NodeRef<leptos::html::Div>) {
    const GAP: f64 = 12.0;
    menu.on_load(|el| {
        let (true, Some(wrap), Ok(Some(row))) = (
            el.offset_parent().is_some(),
            el.parent_element(),
            el.closest(".row"),
        ) else {
            return;
        };
        let screen = web_sys::window()
            .and_then(|w| w.inner_height().ok())
            .and_then(|h| h.as_f64())
            .unwrap_or(f64::MAX);
        let (top, bottom) = match el.closest(".rows") {
            Ok(Some(list)) => {
                let r = list.get_bounding_client_rect();
                (r.top().max(0.0), r.bottom().min(screen))
            }
            _ => (0.0, screen),
        };
        let row = row.get_bounding_client_rect();
        // The layout height: the opening animation scales the box.
        let need = f64::from(el.offset_height()) + GAP;
        let (above, below) = (row.top() - top, bottom - row.bottom());
        if need <= below {
            return;
        }
        let room = if above > below {
            let _ = wrap.set_attribute("data-up", "");
            above
        } else {
            below
        };
        if need > room {
            let _ = el.set_attribute(
                "style",
                &format!(
                    "max-height:{}px;overflow-y:auto",
                    (room - GAP).max(120.0).floor()
                ),
            );
        }
    });
}

/// The list beside a vault detail.
#[component]
pub(crate) fn ListPane(s: Memo<Option<S>>) -> impl IntoView {
    let l = field(s, None, |s| match &s.content {
        qv_ui_api::Content::Vault { list, .. } => Some((**list).clone()),
        _ => None,
    });
    let lf = move |f: fn(&qv_ui_api::ListPane) -> String| {
        Memo::new(move |_| l.with(|l| l.as_ref().map(f).unwrap_or_default()))
    };
    let get = move || l.get();
    let title = lf(|l| l.title.to_string());
    let filter = lf(|l| l.filter.clone());
    let placeholder = lf(|l| l.placeholder.clone());
    let query = lf(|l| l.query.to_string());
    let form = Memo::new(move |_| l.with(|l| l.as_ref().is_some_and(|l| l.form)));
    let in_selection = Memo::new(move |_| l.with(|l| l.as_ref().is_some_and(|l| l.in_selection)));
    let stale = Memo::new(move |_| l.with(|l| l.as_ref().is_some_and(|l| l.stale)));
    let chosen =
        Memo::new(move |_| l.with(|l| l.as_ref().map(|l| l.chosen.clone()).unwrap_or_default()));
    let current = Memo::new(move |_| l.with(|l| l.as_ref().and_then(|l| l.current)));
    let sections =
        Memo::new(move |_| l.with(|l| l.as_ref().map(|l| l.sections.clone()).unwrap_or_default()));
    let row_menu = Memo::new(move |_| l.with(|l| l.as_ref().and_then(|l| l.row_menu.clone())));
    let copy_menu = Memo::new(move |_| l.with(|l| l.as_ref().and_then(|l| l.copy_menu.clone())));
    let autofocus = Memo::new(move |_| l.with(|l| l.as_ref().is_some_and(|l| l.autofocus)));
    // Plan 0044: the selection anchor for Shift-click ranges.
    let anchor = RwSignal::new(None::<String>);
    let order =
        move || l.with_untracked(|l| l.as_ref().map(|l| l.order.clone()).unwrap_or_default());
    let set_selection = move |set: Option<BTreeSet<String>>| {
        ui().act(Act::Selection(set.map(|s| s.into_iter().collect())))
    };
    let selecting = move || l.with_untracked(|l| l.as_ref().is_some_and(|l| l.in_selection));
    let click = move |rid: String, id: qv_ui_api::Ref| {
        move |e: web_sys::MouseEvent| {
            let from = anchor.get_untracked();
            let current =
                selecting().then(|| chosen.get_untracked().into_iter().collect::<BTreeSet<_>>());
            if e.shift_key() && (current.is_some() || from.is_some()) {
                let mut set = current.unwrap_or_default();
                let order = order();
                let at = |x: &str| order.iter().position(|(i, _)| i == x);
                if let (Some(a), Some(b)) = (from.as_deref().and_then(at), at(&rid)) {
                    for (i, _) in &order[a.min(b)..=a.max(b)] {
                        set.insert(i.clone());
                    }
                } else {
                    set.insert(rid.clone());
                }
                set_selection(Some(set));
            } else if current.is_some() || e.ctrl_key() || e.meta_key() {
                let mut set = current.clone().unwrap_or_default();
                if !set.remove(&rid) {
                    set.insert(rid.clone());
                }
                anchor.set(Some(rid.clone()));
                // Ctrl-clicking the last one off ends a Ctrl-started selection.
                let keep = !set.is_empty() || current.is_some() && !(e.ctrl_key() || e.meta_key());
                set_selection(keep.then_some(set));
            } else {
                anchor.set(Some(rid.clone()));
                ui().act(Act::Select(Screen::Entry(id)));
            }
        }
    };
    // Escape closes the row menu or a bar popover here; ending the
    // selection is the root shortcut's job.
    let keys = move |e: web_sys::KeyboardEvent| {
        let ctrl = e.ctrl_key() || e.meta_key();
        let menus = l.with_untracked(|l| {
            l.as_ref()
                .is_some_and(|l| l.row_menu.is_some() || l.bar_pop.is_some())
        });
        if e.key() == "Escape" && menus {
            e.stop_propagation();
            e.prevent_default();
            if row_menu.get_untracked().is_some() {
                ui_op(UiOp::RowMenu(None));
            } else {
                ui_op(UiOp::BarPop(None));
            }
        } else if selecting() && ctrl && (e.key() == "a" || e.key() == "A") {
            e.stop_propagation();
            e.prevent_default();
            set_selection(Some(order().into_iter().map(|(i, _)| i).collect()));
        }
    };
    let start_selecting = move |_| {
        ui_op(UiOp::RowMenu(None));
        set_selection(Some(BTreeSet::new()));
    };
    let quick = move |id: qv_ui_api::Ref, secret: bool| {
        move |e: web_sys::MouseEvent| {
            e.stop_propagation();
            ui().act(Act::QuickCopy(id, secret));
        }
    };
    let group_actions = move |g: qv_ui_api::Ref, button_id: &'static str| {
        let open = Memo::new(move |_| l.with(|l| l.as_ref().is_some_and(|l| l.group_menu)));
        let close_then = move |a: Act| {
            move |_| {
                ui_op(UiOp::GroupMenu(false));
                ui().act(a.clone());
            }
        };
        view! {
            <div class="pop-anchor">
                <button class="icon-btn" id=button_id aria-label="Group actions" title="Group actions" disabled=move || form.get()
                    on:click=move |_| ui_op(UiOp::GroupMenu(!open.get_untracked()))>
                    <Svg icon=Icon::More large=true/>
                </button>
                <Show when=move || open.get()>
                    <button class="pop-scrim" aria-label="Close menu" tabindex="-1" on:click=move |_| ui_op(UiOp::GroupMenu(false))></button>
                    <div class="menu pop end" role="menu">
                        <button class="mi" on:click=close_then(Act::Ws(WsAct::NewGroup(g)))><Svg icon=Icon::Folder/>"New subgroup"</button>
                        <button class="mi" on:click=close_then(Act::Ws(WsAct::RenameGroup(g)))><Svg icon=Icon::Edit/>"Rename group"</button>
                        <button class="mi" id=format!("{button_id}-colour") on:click=close_then(Act::Ws(WsAct::RenameGroup(g)))><Svg icon=Icon::Palette/>"Change color"</button>
                        <button class="mi" on:click=close_then(Act::Go(Screen::Move(ItemRef::Group(g), None)))><Svg icon=Icon::Move/>"Move group"</button>
                        <hr/>
                        <button class="mi danger" on:click=close_then(Act::Ws(WsAct::Delete(ItemRef::Group(g))))><Svg icon=Icon::Trash/>"Delete group"</button>
                    </div>
                </Show>
            </div>
        }
    };
    let selbar = move || {
        let order = order();
        let picked: Vec<qv_ui_api::Ref> = order
            .iter()
            .filter(|(id, _)| chosen.get().contains(id))
            .map(|(_, r)| *r)
            .collect();
        let all_ids: BTreeSet<String> = order.iter().map(|(i, _)| i.clone()).collect();
        let all_on = !all_ids.is_empty() && picked.len() == all_ids.len();
        let n = picked.len();
        let none = n == 0;
        let bar_pop = l.with(|l| l.as_ref().and_then(|l| l.bar_pop));
        let leave = move || {
            ui_op(UiOp::BarPop(None));
            set_selection(None);
        };
        let p1 = picked.clone();
        let p2 = picked.clone();
        let p3 = picked.clone();
        let colour = move |h: Option<u8>| {
            let p = p2.clone();
            move |_| {
                ui().act(Act::Ws(WsAct::ColourMany(p.clone(), h)));
                leave();
            }
        };
        let choices = l.with(|l| l.as_ref().and_then(|l| l.move_choices.clone()));
        view! {
            <div class="selbar" role="toolbar" aria-label="Selection">
                <button class="icon-btn" id="sel-exit" aria-label="Leave selection" title="Leave selection (Esc)" on:click=move |_| leave()><Svg icon=Icon::Close/></button>
                <b class="sel-n">{if none { "Select items".to_owned() } else { format!("{n} selected") }}</b>
                <button class=if all_on { "icon-btn on" } else { "icon-btn" } id="sel-all"
                    title=if all_on { "Clear the selection" } else { "Select this page (Ctrl A)" }
                    aria-label=if all_on { "Clear the selection" } else { "Select this page" }
                    on:click=move |_| set_selection(Some(if all_on { BTreeSet::new() } else { all_ids.clone() }))>
                    <Svg icon=Icon::All/>
                </button>
                <div class="pop-anchor">
                    <button class="icon-btn" id="sel-colour" aria-label="Color" title="Color" disabled=none
                        on:click=move |_| ui_op(UiOp::BarPop(if bar_pop == Some(BarPop::Colour) { None } else { Some(BarPop::Colour) }))>
                        <Svg icon=Icon::Palette/>
                    </button>
                    {(bar_pop == Some(BarPop::Colour)).then(|| view! {
                        <button class="pop-scrim" aria-label="Close menu" tabindex="-1" on:click=move |_| ui_op(UiOp::BarPop(None))></button>
                        <div class="menu pop end" role="menu" aria-label="Color">
                            <div class="label">"COLOR"</div>
                            <div class="ie-swatches">
                                {(0..12u8).map(|h| view! { <button class=editor::hue_class(h) id=format!("sel-colour-{h}") aria-label=format!("Color {}", h + 1) on:click=colour(Some(h))></button> }).collect_view()}
                            </div>
                            <hr/>
                            <button class="mi" id="sel-colour-auto" on:click=colour(None)><Svg icon=Icon::Refresh/>"Automatic"</button>
                        </div>
                    })}
                </div>
                <div class="pop-anchor">
                    <button class="icon-btn" id="sel-move" aria-label="Move" title="Move to a group" disabled=none
                        on:click=move |_| ui_op(UiOp::BarPop(if bar_pop == Some(BarPop::Move) { None } else { Some(BarPop::Move) }))>
                        <Svg icon=Icon::Move/>
                    </button>
                    {(bar_pop == Some(BarPop::Move)).then(|| view! {
                        <button class="pop-scrim" aria-label="Close menu" tabindex="-1" on:click=move |_| ui_op(UiOp::BarPop(None))></button>
                        <div class="menu pop end" role="menu">
                            <div class="label">"MOVE TO"</div>
                            {choices.map(|c| editor::group_choices(c, move |g| { ui().act(Act::Ws(WsAct::MoveMany(p3.clone(), g))); leave(); }))}
                        </div>
                    })}
                </div>
                <button class="icon-btn danger" id="sel-trash" aria-label="Move to the trash" title="Move to the trash" disabled=none
                    on:click=move |_| { ui().act(Act::Ws(WsAct::TrashMany(p1.clone()))); leave(); }><Svg icon=Icon::Trash/></button>
            </div>
        }
    };
    let menu_buttons = move |id: qv_ui_api::Ref, fields: Vec<MenuField>, close: UiOp| {
        fields
            .into_iter()
            .map(|f| {
                let close = close.clone();
                view! {
                    <button class="mi" role="menuitem" on:click=move |e: web_sys::MouseEvent| {
                        e.stop_propagation();
                        ui_op(close.clone());
                        ui().act(Act::Ws(WsAct::Copy(if f.code { CopyKey::Totp(id, f.field) } else { CopyKey::Field(id, f.field) })));
                    }>
                        <Svg icon=f.icon/>{format!("Copy “{}”", f.name.as_str())}
                    </button>
                }
            })
            .collect_view()
    };
    let row_view = move |row: qv_ui_api::Row| {
        let rid = row.rid.clone();
        let id = row.id;
        let rid_on = rid.clone();
        let rid_menu = rid.clone();
        let rid_copy = rid.clone();
        let on = Memo::new(move |_| chosen.get().contains(&rid_on));
        let menu_open = Memo::new(move |_| row_menu.get().is_some_and(|(r, _)| r == rid_menu));
        let copy_open = Memo::new(move |_| copy_menu.get().is_some_and(|(r, _)| r == rid_copy));
        let class = move || match (
            in_selection.get() && on.get(),
            current.get() == Some(id) && !in_selection.get(),
        ) {
            (true, _) => "row sel",
            (false, true) => "row on",
            _ => "row",
        };
        let title = row.title.to_string();
        let label_title = title.clone();
        let rid_ctx = rid.clone();
        let rid_click = rid.clone();
        let rid_select = rid.clone();
        let copy = row.copy;
        let card = row.card;
        let colour = row.colour;
        let hue = row.hue.clone();
        let g = row.glyph.clone();
        view! {
            <div class=class
                on:contextmenu=move |e: web_sys::MouseEvent| { e.prevent_default(); if !form.get_untracked() && !in_selection.get_untracked() { ui_op(UiOp::RowMenu(Some(rid_ctx.clone()))); } }>
                <button class="open item-open"
                    aria-label=move || if in_selection.get() { format!("Select {label_title}") } else { format!("Open {label_title}") }
                    aria-pressed=move || if in_selection.get() { if on.get() { "true" } else { "false" } } else { "" }
                    disabled=move || form.get() on:click=click(rid_click.clone(), id)></button>
                {move || if in_selection.get() {
                    view! { <i class=move || if on.get() { "tile tick on" } else { "tile tick" }><Svg icon=Icon::Check large=true/></i> }.into_any()
                } else {
                    view! { <span class=format!("tile {hue}")>{glyph(&g)}</span> }.into_any()
                }}
                <span class="t"><b class="row-title">{title.clone()}</b><span>{row.sub.to_string()}</span></span>
                {row.conflict.then(|| view! { <span class="cbadge">"conflict"</span> })}
                <Show when=move || !in_selection.get()>
                    {match copy {
                        RowCopy::None => ().into_any(),
                        RowCopy::Menu => {
                            let rid = rid.clone();
                            view! {
                                <span class=move || if copy_open.get() { "quick open" } else { "quick" }>
                                    <button aria-label=if card { "Copy a card detail" } else { "Copy a field" } title="Copy…" aria-haspopup="menu"
                                        aria-expanded=move || if copy_open.get() { "true" } else { "false" } disabled=move || form.get()
                                        on:click={ let rid = rid.clone(); move |e: web_sys::MouseEvent| { e.stop_propagation(); ui_op(UiOp::CopyMenu(if copy_open.get_untracked() { None } else { Some(rid.clone()) })); } }>
                                        <Svg icon=Icon::Copy/>
                                    </button>
                                </span>
                                {move || copy_open.get().then(|| {
                                    let fields = copy_menu.get().map(|(_, f)| f).unwrap_or_default();
                                    view! {
                                        <button class="pop-scrim" aria-label="Close menu" tabindex="-1" on:click=move |e: web_sys::MouseEvent| { e.stop_propagation(); ui_op(UiOp::CopyMenu(None)); }></button>
                                        <div class="card-menu">
                                            <div class="menu pop end" role="menu" aria-label="Copy" node_ref={ let m = NodeRef::new(); fit_menu(m); m }>{menu_buttons(id, fields, UiOp::CopyMenu(None))}</div>
                                        </div>
                                    }
                                })}
                            }.into_any()
                        }
                        RowCopy::Secret => view! {
                            <span class="quick"><button aria-label="Copy the password" title="Copy password" disabled=move || form.get() on:click=quick(id, true)><Svg icon=Icon::Key/></button></span>
                        }.into_any(),
                        RowCopy::Pair { user, secret } => view! {
                            <span class="quick">
                                {user.then(|| view! { <button aria-label="Copy the username" title="Copy username" disabled=move || form.get() on:click=quick(id, false)><Svg icon=Icon::User/></button> })}
                                {secret.then(|| view! { <button aria-label="Copy the password" title="Copy password" disabled=move || form.get() on:click=quick(id, true)><Svg icon=Icon::Key/></button> })}
                            </span>
                        }.into_any(),
                    }}
                </Show>
                {move || menu_open.get().then(|| {
                    let fields = row_menu.get().map(|(_, f)| f).unwrap_or_default();
                    let copies = copy != RowCopy::None || !fields.is_empty();
                    let close = || ui_op(UiOp::RowMenu(None));
                    let rid = rid_select.clone();
                    view! {
                        <button class="pop-scrim" aria-label="Close menu" tabindex="-1" on:click=move |_| close()
                            on:contextmenu=move |e: web_sys::MouseEvent| { e.prevent_default(); e.stop_propagation(); close(); }></button>
                        <div class="row-menu">
                            <div class="menu pop end" role="menu" aria-label=title.clone() node_ref={ let m = NodeRef::new(); fit_menu(m); m }>
                                <button class="mi" role="menuitem" id="row-open" on:click=move |_| { close(); ui().act(Act::Select(Screen::Entry(id))); }><Svg icon=Icon::Right/>"Open"</button>
                                {match copy {
                                    RowCopy::None => ().into_any(),
                                    RowCopy::Pair { user, secret } => view! {
                                        {user.then(|| view! { <button class="mi" role="menuitem" on:click=move |e| { close(); quick(id, false)(e) }><Svg icon=Icon::User/>"Copy “Username”"</button> })}
                                        {secret.then(|| view! { <button class="mi" role="menuitem" id="row-copy-password" on:click=move |e| { close(); quick(id, true)(e) }><Svg icon=Icon::Key/>"Copy “Password”"</button> })}
                                    }.into_any(),
                                    RowCopy::Secret => view! {
                                        <button class="mi" role="menuitem" id="row-copy-password" on:click=move |e| { close(); quick(id, true)(e) }><Svg icon=Icon::Key/>"Copy “Password”"</button>
                                    }.into_any(),
                                    RowCopy::Menu => ().into_any(),
                                }}
                                // A Menu row's fields, or only its two-factor code.
                                {menu_buttons(id, fields, UiOp::RowMenu(None))}
                                {copies.then(|| view! { <hr/> })}
                                <div class="label">"COLOR"</div>
                                <div class="ie-swatches">
                                    {(0..12u8).map(|n| view! {
                                        <button class=if colour == Some(n) { format!("on {}", editor::hue_class(n)) } else { editor::hue_class(n).to_owned() } aria-label=format!("Color {}", n + 1)
                                            on:click=move |_| { close(); ui().act(Act::Ws(WsAct::ColourMany(vec![id], Some(n)))); }></button>
                                    }).collect_view()}
                                </div>
                                <button class="mi" role="menuitem" on:click=move |_| { close(); ui().act(Act::Ws(WsAct::ColourMany(vec![id], None))); }><Svg icon=Icon::Refresh/>"Automatic color"</button>
                                <hr/>
                                <button class="mi" role="menuitem" on:click=move |_| { close(); ui().act(Act::Go(Screen::Move(ItemRef::Entry(id), None))); }><Svg icon=Icon::Move/>"Move to group…"</button>
                                <button class="mi" role="menuitem" id="row-select" on:click={ let rid = rid.clone(); move |_| { close(); anchor.set(Some(rid.clone())); set_selection(Some(BTreeSet::from([rid.clone()]))); } }><Svg icon=Icon::Check/>"Select"</button>
                                <hr/>
                                <button class="mi danger" role="menuitem" id="row-trash" on:click=move |_| { close(); ui().act(Act::Ws(WsAct::TrashMany(vec![id]))); }><Svg icon=Icon::Trash/>"Move to trash"</button>
                            </div>
                        </div>
                    }
                })}
            </div>
        }
    };
    view! {
        // `fade-in` plays when the list mounts again after a tool page.
        <section class=move || if in_selection.get() { "list selecting fade-in" } else { "list fade-in" } aria-label="Items" on:keydown=keys>
            <div class="phone-head">
                <div class="ph-row">
                    <h2>{move || title.get()}</h2>
                    {move || get().and_then(|l| l.group.filter(|_| !l.in_selection)).map(|g| group_actions(g, "group-menu-phone"))}
                    // Android selects by holding a row (plan 0045).
                    {move || get().filter(|l| l.count > 0 && !l.in_selection && !crate::android()).map(|_| view! {
                        <button class="link" id="list-select-phone" disabled=move || form.get() on:click=start_selecting>"Select"</button>
                    })}
                    {move || get().and_then(|l| l.vault).map(|v| view! {
                        <button class=format!("vault-avatar tile {}", v.hue) id="vault-chip" disabled=move || form.get() aria-haspopup="dialog"
                            aria-label=format!("Vault {}. Switch vault", v.name.as_str()) title=v.name.to_string()
                            on:click=move |_| open_sheet()>
                            {v.initial.clone()}
                        </button>
                    })}
                </div>
            </div>
            {move || if in_selection.get() {
                selbar().into_any()
            } else {
                view! {
                    <div class="list-head">
                        <h2>{move || title.get()}</h2>
                        <span class="count">{move || get().map(|l| l.count.to_string())}</span>
                        <span class="sp"></span>
                        {move || get().and_then(|l| l.group).map(|g| group_actions(g, "group-menu"))}
                        {move || get().filter(|l| l.count > 0).map(|_| view! {
                            <button class="icon-btn" id="list-select" aria-label="Select items" title="Select items (Ctrl-click, Shift-click)" disabled=move || form.get() on:click=start_selecting><Svg icon=Icon::Check/></button>
                        })}
                        <button class="icon-btn acc" id="list-new" aria-label="New item" title="New item (Ctrl N)" disabled=move || form.get()
                            on:click=move |_| { if let Some(g) = get().and_then(|l| l.new_in) { ui().act(Act::Ws(WsAct::NewEntry(g))); } }><Svg icon=Icon::Plus/></button>
                    </div>
                }.into_any()
            }}
            <PageNavBar nav=Signal::derive(move || get().and_then(|l| l.page))/>
            <label class="filter"><Svg icon=Icon::Search/>
                {move || {
                    // The filter is rebuilt only when the list's label changes.
                    let label = filter.get();
                    view! {
                        <Input field=WsField::Query label=label kind=Kind::Line value=Signal::derive(move || query.get())
                            disabled=Signal::derive(move || form.get()) bare=true autofocus=autofocus.get_untracked()
                            placeholder=placeholder.get_untracked()/>
                    }
                }}
            </label>
            {move || get().and_then(|l| l.chips.clone()).map(|(chips, new_group)| view! {
                <div class="subgroups root-groups" role="group" aria-label="Groups">
                    {chips.into_iter().map(|c| view! {
                        <button class=if c.on { "chip on" } else { "chip" } disabled=move || form.get() aria-pressed=if c.on { "true" } else { "false" } on:click=go(c.target.clone())>
                            <span class=format!("dot {}", c.hue)></span>{c.name.to_string()}
                        </button>
                    }).collect_view()}
                    {new_group.map(|r| view! { <button class="chip add" id="chip-new-group" disabled=move || form.get() on:click=act(WsAct::NewGroup(r))><Svg icon=Icon::Plus/>"New group"</button> })}
                </div>
            })}
            {move || get().filter(|l| !l.subgroups.is_empty()).map(|l| view! {
                <div class="subgroups">
                    {l.subgroups.into_iter().map(|c| view! { <button class="chip" disabled=move || form.get() on:click=go(c.target.clone())><Svg icon=Icon::Folder/>{c.name.to_string()}</button> }).collect_view()}
                </div>
            })}
            {move || get().filter(|l| l.conflicts > 0 && !l.in_selection).map(|l| view! {
                <button class="conflict-note" id="list-conflicts" disabled=move || form.get() on:click=go(Screen::Conflicts)>
                    <Svg icon=Icon::Conflicts/>
                    <span class="sp">{if l.conflicts == 1 { "1 item has conflicting versions".to_owned() } else { format!("{} items have conflicting versions", l.conflicts) }}</span>
                    <b>"Resolve"</b>
                </button>
            })}
            <div class=move || if stale.get() { "rows stale" } else { "rows" } id="rows">
                {move || get().filter(|l| l.count == 0).map(|l| view! {
                    <div class=if l.loaded { "empty" } else { "empty late" }><div>
                        <div class="big">{svg(l.empty.1)}</div>
                        {l.empty.0.clone()}
                    </div></div>
                })}
                {move || sections.get().into_iter().map(|s| view! {
                    <div class="sect">{s.letter.clone()}</div>
                    {s.rows.into_iter().map(row_view).collect_view()}
                }).collect_view()}
                {move || get().filter(|l| l.kind == ListKind::All && l.recovered > 0).map(|l| view! {
                    <button class="link m8" on:click=go(Screen::Recovered)>{format!("Recovered items whose group is missing ({})", l.recovered)}</button>
                })}
            </div>
        </section>
    }
}

thread_local! {
    static SHEET: std::cell::Cell<Option<RwSignal<bool>>> = const { std::cell::Cell::new(None) };
}

/// Registers the shell's vault sheet signal.
pub(crate) fn sheet_signal(s: RwSignal<bool>) {
    SHEET.with(|c| c.set(Some(s)));
}
/// Opens the phone vault sheet.
pub(crate) fn open_sheet() {
    if let Some(s) = SHEET.with(std::cell::Cell::get) {
        s.set(true);
    }
}

/// The detail pane.
#[component]
pub(crate) fn Detail(s: Memo<Option<S>>) -> impl IntoView {
    let d = field(s, None, |s| match &s.content {
        qv_ui_api::Content::Vault { detail, .. } => Some((**detail).clone()),
        _ => None,
    });
    let closed = Memo::new(move |_| d.with(|d| d.as_ref().is_some_and(|d| d.closed)));
    let report = Memo::new(move |_| d.with(|d| d.as_ref().and_then(|d| d.report.clone())));
    // The screen kind: the inner view is rebuilt only when it changes.
    let kind = Memo::new(move |_| {
        d.with(|d| {
            d.as_ref().map_or(0u8, |d| match &d.inner {
                DetailInner::Empty => 0,
                DetailInner::Unreadable(_) => 1,
                DetailInner::Entry(_) => 2,
                DetailInner::EditEntry(_) => 3,
                DetailInner::EditGroup(_) => 4,
                DetailInner::Move(_) => 5,
                DetailInner::History(_) => 6,
                DetailInner::Version(_) => 7,
                DetailInner::Attachments(_) => 8,
            })
        })
    });
    let inner = Memo::new(move |_| d.with(|d| d.as_ref().map(|d| d.inner.clone())));
    let live = field(s, Default::default(), |s| s.live);
    view! {
        <section class=move || if closed.get() { "detail closed" } else { "detail" } aria-label="Item">
            {move || report.get().map(|r| view! { <div class="detail-inner pb0">{report_card(r)}</div> })}
            {move || match kind.get() {
                1 => view! { {move || match inner.get() { Some(DetailInner::Unreadable(m)) => unreadable(m).into_any(), _ => ().into_any() }} }.into_any(),
                2 => view! { <EntryScreen inner live/> }.into_any(),
                3 => view! { <editor::EditEntry inner/> }.into_any(),
                4 => view! { <editor::EditGroup inner/> }.into_any(),
                5 => view! { <MoveScreen inner/> }.into_any(),
                6 => view! { <HistoryScreen inner/> }.into_any(),
                7 => view! { <VersionScreen inner live/> }.into_any(),
                8 => view! { <AttachmentsScreen inner/> }.into_any(),
                _ => view! {
                    <div class="empty"><div>
                        <div class="big"><Svg icon=Icon::Key/></div>
                        "Select an item to see it here."
                    </div></div>
                }.into_any(),
            }}
        </section>
    }
}

fn back_bar(close: bool) -> impl IntoView {
    view! {
        <div class="phone-bar">
            <button class="icon-btn back" aria-label=if close { "Cancel" } else { "Back" } on:click=move |_| ui().act(Act::Back)>
                <Svg icon=if close { Icon::Close } else { Icon::Back } large=true/>
            </button>
        </div>
    }
}

/// A two-factor code with a ring for its own period (plan 0073). The code
/// is drawn only while the window is visible, and drawn again on return
/// (0008 §4.3, plan 0077).
pub(crate) fn code_view(c: Signal<Option<qv_ui_api::Code>>) -> impl IntoView {
    let u = ui();
    let left = move || c.with(|c| c.as_ref().map_or(0, |c| c.left));
    let period = move || c.with(|c| c.as_ref().map_or(30, |c| c.period.max(1)));
    view! {
        <span class="totp" aria-live="off">
            {move || u.visible().then(|| view! {
                <span class="code revealed">{move || c.with(|c| c.as_ref().map(|c| c.code.to_string()).unwrap_or_default())}</span>
            })}
            <span class=move || if left() <= 5 { "totp-left soon" } else { "totp-left" } title=move || format!("New code in {} s", left())>
                <svg class="revealring" viewBox="0 0 22 22" aria-hidden="true">
                    <circle class="track" cx="11" cy="11" r="10"></circle>
                    <circle class="left" cx="11" cy="11" r="10" stroke-dasharray="62.8"
                        stroke-dashoffset=move || format!("{:.1}", 62.8 - 62.8 * f64::from(left()) / f64::from(period()))></circle>
                </svg>
                <span class="n">{left}</span>
            </span>
        </span>
    }
}

/// One field of an entry.
fn field_line(
    f: F,
    live: Memo<qv_ui_api::Live>,
    code: Signal<Option<qv_ui_api::Code>>,
) -> impl IntoView {
    let left = move || live.get().reveal_left.min(30);
    let ring = move || {
        view! {
            <span class="hide-ring">
                <svg class="revealring" viewBox="0 0 22 22" aria-hidden="true">
                    <circle class="track" cx="11" cy="11" r="10"></circle>
                    <circle class="left" cx="11" cy="11" r="10" stroke-dasharray="62.8"
                        stroke-dashoffset=move || format!("{:.1}", 62.8 - 62.8 * (left() as f64) / 30.0)></circle>
                </svg>
                <Svg icon=Icon::EyeOff/>
            </span>
        }
    };
    let name = f.name.to_string();
    let value = if f.totp {
        match &f.code {
            None => view! { <span class="v masked">"No code: set it up again in Edit"</span> }
                .into_any(),
            Some(_) => code_view(code).into_any(),
        }
    } else if let Some(v) = &f.value {
        view! { <pre class="v field-value">{v.to_string()}</pre> }.into_any()
    } else if let Some(s) = f.shown.clone() {
        // Rust ends the reveal when the window hides (plan 0077); until its
        // frame arrives the value is simply not drawn.
        let u = ui();
        view! {
            {move || u.visible().then(|| view! { <pre class="v field-value revealed">{s.to_string()}</pre> })}
        }
        .into_any()
    } else {
        view! { <span class="v masked field-value">{MASK}</span> }.into_any()
    };
    let acts = if f.totp {
        // The code shows without a reveal; a click copies it (plan 0073).
        ().into_any()
    } else if f.protected {
        if f.shown.is_some() {
            view! { <button class="icon-btn" aria-label="Hide" title=move || format!("Hide · {} s left", left()) on:click=act(WsAct::Hide)>{ring()}</button> }.into_any()
        } else {
            view! { <button class="icon-btn" aria-label="Reveal for 30 seconds" title="Reveal for 30 s" on:click=act(WsAct::Reveal(f.reveal.clone()))><Svg icon=Icon::Eye/></button> }.into_any()
        }
    } else {
        ().into_any()
    };
    let copy = f.copy.clone();
    view! {
        <div class="fld">
            {copy.clone().map(|k| view! { <button class="copy-hit" aria-label=format!("Copy {name}") title="Click to copy" on:click=act(WsAct::Copy(k))></button> })}
            <div class="body">
                <span class="k">{f.name.to_string()}<small>{f.kind_name.clone()}</small></span>
                {value}
            </div>
            <div class="acts">
                {acts}
                {copy.map(|k| view! { <button class="icon-btn" aria-label="Copy" title="Copy" on:click=act(WsAct::Copy(k))><Svg icon=Icon::Copy/></button> })}
            </div>
        </div>
    }
}

/// A card's face, never its number.
pub(crate) fn card_face(c: &qv_ui_api::CardFace, hue: &str) -> impl IntoView + use<> {
    view! {
        <div class=format!("ie-card {hue}") role="img" aria-label="Card preview">
            <div class="row1"><span class="emv"></span><span class="ie-brand">{c.brand.clone()}</span></div>
            <div class="num live" aria-hidden="true"></div>
            <div class="num">{c.number.clone()}</div>
            <div class="row2">
                <div class="min0"><small>"Card holder"</small><b>{if c.name.is_empty() { "Your name".to_owned() } else { c.name.to_string() }}</b></div>
                <div class="r"><small>"Expires"</small><b>{if c.expiry.is_empty() { "MM/YY".to_owned() } else { c.expiry.to_string() }}</b></div>
            </div>
        </div>
    }
}

fn qr_svg(q: &qv_ui_api::Qr) -> impl IntoView + use<> {
    let u = ui();
    let (side, path) = (q.side, q.path.clone());
    move || {
        u.visible().then(|| view! {
            <svg class="ie-qrcode revealed" xmlns="http://www.w3.org/2000/svg" viewBox=format!("0 0 {0} {0}", side)
                width="168" height="168" shape-rendering="crispEdges" role="img" aria-label="Wi‑Fi join QR code">
                <rect width="100%" height="100%" fill="white"></rect>
                <path d=path.to_string() fill="black"></path>
            </svg>
        })
    }
}

/// An entry's fields and notes, current or historical.
fn entry_body(
    b: Body,
    live: Memo<qv_ui_api::Live>,
    codes: Memo<Vec<Option<qv_ui_api::Code>>>,
) -> impl IntoView {
    let entry = b.entry;
    let left = move || live.get().reveal_left.min(30);
    view! {
        <div class="hero">
            <span class=format!("tile {}", b.tile)>{glyph(&b.glyph)}</span>
            <div class="min0">
                <h1>{b.title.to_string()}</h1>
                <div class="meta">
                    {b.url.clone().map(|u| view! { <span class="pill link"><Svg icon=Icon::Globe/>{u.to_string()}</span> })}
                    {(!b.type_hint.is_empty()).then(|| view! { <span class="pill"><Svg icon=b.kind_icon/>{b.type_hint.to_string()}</span> })}
                    {b.group.clone().map(|(g, h)| view! { <span class="pill"><span class=format!("dot {h}")></span>{g.to_string()}</span> })}
                </div>
            </div>
        </div>
        {(b.versions > 1).then(|| view! {
            <div class="banner"><Svg icon=Icon::Conflicts/>
                <span class="sp">{format!("This entry has {} conflicting versions; one is shown. Choose one before copying or editing.", b.versions)}</span>
                <button class="btn" id="entry-resolve" on:click=go(Screen::ConflictRecord(b.record.clone()))>"Compare and resolve"</button>
            </div>
        })}
        {b.expires.clone().map(|x| view! { <div class="banner"><Svg icon=Icon::Clock/><span>{format!("Expires {x}")}</span></div> })}
        {b.card.clone().map(|c| view! { <div class="ie-face">{card_face(&c, &b.tile)}</div> })}
        {b.wifi.clone().map(|qr| view! {
            <div class="card ie-join">
                {match qr {
                    Some(q) => view! {
                        {qr_svg(&q)}
                        <div class="min0">
                            <b>"Scan to join"</b>
                            <span>{move || format!("Point the phone's camera at the code. It hides in {} s.", left())}</span>
                            <button class="btn subtle" id="wifi-join-hide" on:click=act(WsAct::Hide)><Svg icon=Icon::EyeOff/>"Hide"</button>
                        </div>
                    }.into_any(),
                    None => view! {
                        <span class="ie-qr"><Svg icon=Icon::Qr large=true/></span>
                        <div class="min0">
                            <b>"Join code"</b>
                            <span>"Phones scan it to join this network. It contains the password and shows for 30 seconds."</span>
                            <button class="btn" id="wifi-join" on:click=act(WsAct::Reveal(qv_ui_api::RevealKey::WifiJoin(entry)))><Svg icon=Icon::Qr/>"Show join code"</button>
                        </div>
                    }.into_any(),
                }}
            </div>
        })}
        {(!b.fields.is_empty()).then(|| view! {
            <div class="card fields">{b.fields.iter().cloned().enumerate().map(|(i, f)| {
                let code = Signal::derive(move || codes.with(|c| c.get(i).cloned().flatten()));
                field_line(f, live, code)
            }).collect_view()}</div>
        })}
        {b.notes.clone().map(|n| view! {
            <div class="card">
                <div class="card-h">"NOTES"
                    // Browser copies are cancelled; notes copy through the
                    // app's clipboard, which clears itself (plan 0063).
                    {b.current.then(|| view! { <button class="link" id="notes-copy" on:click=act(WsAct::Copy(CopyKey::Notes(entry)))><Svg icon=Icon::Copy/>"Copy"</button> })}
                </div>
                <pre class="notes">{n.to_string()}</pre>
            </div>
        })}
    }
}

/// The item page's FILES shelf (0009 §1.8; plan 0075 D13): a tile per file
/// that opens it, each with its own menu (the ⋯ button, or a right-click or
/// long press): Open, Save a copy…, Remove…; and an Add tile for a file, a
/// photo or a recording.
fn files_shelf(
    id: qv_ui_api::Ref,
    editable: bool,
    direct: bool,
    files: Vec<qv_ui_api::FileTile>,
    menu: RwSignal<Option<u8>>,
    file_menu: RwSignal<Option<qv_ui_api::Ref>>,
) -> impl IntoView {
    let count = files.len();
    // Saving goes through the system dialog, or the Files screen picks the
    // destination first (a typed path, Android's document picker).
    let save = move |file: qv_ui_api::Ref| {
        if direct {
            Act::Pick(qv_ui_api::Pick::SaveAttachment(file))
        } else {
            Act::Go(Screen::Attachments(id))
        }
    };
    let choose = move || {
        if direct {
            Act::Pick(qv_ui_api::Pick::AddAttachment(id))
        } else {
            Act::Go(Screen::Attachments(id))
        }
    };
    view! {
        <div class="shelf">
            <div class="shelf-h"><span>"FILES"</span>{(count > 0).then(|| view! { <span class="shelf-n">{count}</span> })}</div>
            <div class="shelf-row">
                {files.into_iter().map(|a| {
                    let fid = a.id;
                    let name = a.name.to_string();
                    let open = move || file_menu.get() == Some(fid);
                    let then = move |act: Act| move |_| { file_menu.set(None); ui().act(act.clone()); };
                    let facts = if a.conflicted { "conflict".to_owned() } else { a.size.clone() };
                    view! {
                        <div class="shelf-file pop-anchor" class:open=open>
                            <button class=format!("shelf-tile {}", a.tone) disabled=a.conflicted title=name.clone()
                                aria-label=format!("Open {name}") on:click=act(WsAct::Preview(fid))
                                on:contextmenu=move |e: web_sys::MouseEvent| { e.prevent_default(); file_menu.set(Some(fid)); }>
                                <span class="st-glyph"><Svg icon=a.icon large=true/></span>
                                <b>{name.clone()}</b>
                                <small>{facts.clone()}</small>
                            </button>
                            <button class="st-more" type="button" disabled=a.conflicted aria-haspopup="menu"
                                aria-expanded=move || if open() { "true" } else { "false" }
                                aria-label=format!("Actions for {name}") title="Open, save or remove"
                                on:click=move |_| file_menu.update(|m| *m = if *m == Some(fid) { None } else { Some(fid) })>
                                <Svg icon=Icon::More/>
                            </button>
                            {move || open().then(|| view! {
                                <button class="pop-scrim" aria-label="Close menu" tabindex="-1" on:click=move |_| file_menu.set(None)></button>
                                <div class="menu pop file-menu" role="menu" aria-label=name.clone()>
                                    <div class="menu-h"><b>{name.clone()}</b><span>{facts.clone()}</span></div>
                                    <button class="mi" role="menuitem" id="file-open" on:click=then(Act::Ws(WsAct::Preview(fid)))><Svg icon=Icon::Eye/>"Open"</button>
                                    <button class="mi" role="menuitem" id="file-save" on:click=then(save(fid))><Svg icon=Icon::Download/>"Save a copy…"</button>
                                    {editable.then(|| view! {
                                        <hr/>
                                        <button class="mi danger" role="menuitem" id="file-remove" on:click=then(Act::Ws(WsAct::RemoveAttachment(fid)))><Svg icon=Icon::Trash/>"Remove…"</button>
                                    })}
                                </div>
                            })}
                        </div>
                    }
                }).collect_view()}
                {editable.then(|| view! {
                    // A file, or a photo or recording taken in the app (plan 0075).
                    <div class="pop-anchor shelf-add">
                        <button class="shelf-tile add" id="shelf-add" aria-haspopup="menu"
                            aria-expanded=move || if menu.get() == Some(2) { "true" } else { "false" }
                            on:click=move |_| menu.update(|m| *m = if *m == Some(2) { None } else { Some(2) })>
                            <span class="st-glyph"><Svg icon=Icon::Plus large=true/></span>
                            <b>"Add"</b>
                            <small>"File, photo or recording"</small>
                        </button>
                        {move || (menu.get() == Some(2)).then(|| view! {
                            <button class="pop-scrim" aria-label="Close menu" tabindex="-1" on:click=move |_| menu.set(None)></button>
                            <div class="menu pop" role="menu">
                                <button class="mi" role="menuitem" id="add-file" on:click=move |_| { menu.set(None); ui().act(choose()); }>
                                    <Svg icon=Icon::File/>"Choose a file…"<span class="sub">"Up to 2 GiB"</span>
                                </button>
                                <hr/>
                                {crate::capture::KINDS.into_iter().map(|(k, label, icon)| view! {
                                    <button class="mi" role="menuitem" id=format!("add-{}", crate::capture::kind_name(k))
                                        on:click=move |_| { menu.set(None); ui().act(Act::Ws(WsAct::CaptureOpen(id, k))); }>
                                        <Svg icon/>{label}
                                    </button>
                                }).collect_view()}
                                <div class="menu-note"><Svg icon=Icon::Shield/><span>"Photos and recordings stay in memory until they are encrypted into this vault."</span></div>
                            </div>
                        })}
                    </div>
                })}
            </div>
        </div>
    }
}

#[component]
fn EntryScreen(inner: Memo<Option<DetailInner>>, live: Memo<qv_ui_api::Live>) -> impl IntoView {
    // Which ⋯ opened the menu (0 phone bar, 1 desktop toolbar, 2 the FILES
    // shelf's Add tile).
    let menu = RwSignal::new(None::<u8>);
    // The FILES shelf file whose menu is open.
    let file_menu = RwSignal::new(None::<qv_ui_api::Ref>);
    // Codes tick every second in a signal of their own; the body memo sees
    // them blank, so the screen is not rebuilt per tick (plan 0073).
    let codes = Memo::new(move |_| {
        inner.with(|i| match i {
            Some(DetailInner::Entry(e)) => e.body.fields.iter().map(|f| f.code.clone()).collect(),
            _ => Vec::new(),
        })
    });
    let e = Memo::new(move |_| {
        inner.with(|i| match i {
            Some(DetailInner::Entry(e)) => {
                let mut e = (**e).clone();
                for f in &mut e.body.fields {
                    if let Some(c) = f.code.as_mut() {
                        c.code = qv_ui_api::Z::from("");
                        c.left = 0;
                    }
                }
                Some(e)
            }
            _ => None,
        })
    });
    let entry_menu = move |v: &qv_ui_api::EntryScreen| {
        let id = v.entry;
        let item = ItemRef::Entry(id);
        let deleted = v.deleted;
        let n = v.attachments;
        let close_then = move |a: Act| {
            move |_| {
                menu.set(None);
                ui().act(a.clone());
            }
        };
        view! {
            <button class="pop-scrim" aria-label="Close menu" tabindex="-1" on:click=move |_| menu.set(None)></button>
            <div class="menu pop end" role="menu">
                <button class="mi" id="menu-history" on:click=close_then(Act::Go(Screen::History(id)))><Svg icon=Icon::History/>"History"</button>
                <button class="mi" id="menu-attachments" on:click=close_then(Act::Go(Screen::Attachments(id)))><Svg icon=Icon::Attach/>"Files"<span class="sub">{n.to_string()}</span></button>
                {(!deleted).then(|| view! {
                    <button class="mi" id="menu-move" on:click=close_then(Act::Go(Screen::Move(item, None)))><Svg icon=Icon::Move/>"Move to group…"</button>
                    // A task linked to this item (0016 §3.3).
                    <button class="mi" id="menu-task" on:click=close_then(Act::Ws(WsAct::TaskForEntry(id)))><Svg icon=Icon::Tasks/>"Add a task"</button>
                    <hr/>
                    <button class="mi danger" id="menu-delete" on:click=close_then(Act::Ws(WsAct::Delete(item)))><Svg icon=Icon::Trash/>"Move to trash"</button>
                })}
            </div>
        }
    };
    move || {
        e.get().map(|v| {
            let id = v.entry;
            let editable = v.editable;
            let files = v.files.clone();
            let direct = v.direct_files;
            let show_shelf = editable || !files.is_empty();
            let v1 = v.clone();
            let v2 = v.clone();
            view! {
                <div class="phone-bar">
                    <button class="icon-btn back" aria-label="Back" on:click=move |_| ui().act(Act::Back)><Svg icon=Icon::Back large=true/></button>
                    <span class="sp"></span>
                    {editable.then(|| view! { <button class="icon-btn" aria-label="Edit" on:click=act(WsAct::EditEntry(id))><Svg icon=Icon::Edit large=true/></button> })}
                    <div class="pop-anchor">
                        <button class="icon-btn" aria-label="More actions" on:click=move |_| menu.update(|m| *m = if *m == Some(0) { None } else { Some(0) })><Svg icon=Icon::More large=true/></button>
                        {move || (menu.get() == Some(0)).then(|| entry_menu(&v1))}
                    </div>
                </div>
                <div class="detail-inner fade-in">
                    {v.deleted.then(|| view! {
                        <div class="banner"><Svg icon=Icon::Trash/><span class="sp">"This item is in the trash."</span>
                            <button class="btn" on:click=act(WsAct::Restore(ItemRef::Entry(id)))><Svg icon=Icon::Restore/>"Restore"</button>
                        </div>
                    })}
                    <div class="toolbar desk-only tool-end">
                        {editable.then(|| view! { <button class="btn" id="entry-edit" on:click=act(WsAct::EditEntry(id))><Svg icon=Icon::Edit/>"Edit"</button> })}
                        <div class="pop-anchor">
                            <button class="icon-btn" id="entry-menu" aria-label="More actions" title="More" on:click=move |_| menu.update(|m| *m = if *m == Some(1) { None } else { Some(1) })><Svg icon=Icon::More large=true/></button>
                            {move || (menu.get() == Some(1)).then(|| entry_menu(&v2))}
                        </div>
                    </div>
                    {entry_body(v.body.clone(), live, codes)}
                    // Its open tasks, from the Tasks space (0016 §3.3).
                    {(!v.tasks.is_empty()).then(|| {
                        let tasks = v.tasks.clone();
                        view! {
                            <div class="entry-tasks">
                                <div class="shelf-h"><span>"TASKS"</span><span class="n">{tasks.len().to_string()}</span>
                                    <span class="sp"></span>
                                    {editable.then(|| view! { <button class="link" on:click=act(WsAct::TaskForEntry(id))>"Add a task"</button> })}
                                </div>
                                {tasks.into_iter().map(|t| view! {
                                    <button class="entry-task" title="Open in Tasks" on:click=move |_| ui().act(Act::Space(qv_ui_api::Space::Tasks))>
                                        <Svg icon=Icon::Tasks/>
                                        <span class="t">{t.title.to_string()}</span>
                                        {t.due.clone().map(|d| view! { <small>{d}</small> })}
                                    </button>
                                }).collect_view()}
                            </div>
                        }
                    })}
                    {show_shelf.then(|| files_shelf(id, editable, direct, files, menu, file_menu))}
                    <div class="foot">
                        <span>{format!("Modified {} · created {}", v.modified, v.created)}</span>
                        <button class="link" id="entry-history" on:click=go(Screen::History(id))>"History"</button>
                    </div>
                </div>
            }
        })
    }
}

#[component]
fn MoveScreen(inner: Memo<Option<DetailInner>>) -> impl IntoView {
    let m = Memo::new(move |_| {
        inner.with(|i| match i {
            Some(DetailInner::Move(m)) => Some(m.clone()),
            _ => None,
        })
    });
    move || {
        m.get().map(|m| {
            let item = m.item;
            let here = m.here;
            view! {
                {back_bar(true)}
                <div class="detail-inner fade-in">
                    <h1 class="title-sm">"Move to a group"</h1>
                    <div class="toolbar mb">
                        {m.crumbs.into_iter().map(|(g, name)| view! { <button class="chip" on:click=go(Screen::Move(item, Some(g)))><Svg icon=Icon::Folder/>{name.to_string()}</button> }).collect_view()}
                    </div>
                    <div class="card">
                        {m.empty.clone().map(|t| view! { <div class="set-row"><span class="l"><span>{t.to_string()}</span></span></div> })}
                        {m.groups.into_iter().map(|(g, name)| view! {
                            <button class="set-row" on:click=go(Screen::Move(item, Some(g)))>
                                <span class="si"><Svg icon=Icon::Folder/></span><span class="l"><b>{name.to_string()}</b></span><Svg icon=Icon::Right/>
                            </button>
                        }).collect_view()}
                    </div>
                    <PageNavBar nav=m.page.clone()/>
                    <div class="actions">
                        <button class="btn subtle" on:click=move |_| ui().act(Act::Back)>"Cancel"</button>
                        <button class="btn primary" id="move-here" on:click=act(WsAct::MoveTo(item, here))>"Move here"</button>
                    </div>
                </div>
            }
        })
    }
}

fn sub_back() -> impl IntoView {
    // Desktop has no phone bar: the item's sub-pages get a back link (plan 0054).
    view! { <button class="sub-back desk-only" on:click=move |_| ui().act(Act::Back)><Svg icon=Icon::Back/>"Back"</button> }
}

#[component]
fn HistoryScreen(inner: Memo<Option<DetailInner>>) -> impl IntoView {
    let h = Memo::new(move |_| {
        inner.with(|i| match i {
            Some(DetailInner::History(h)) => Some(h.clone()),
            _ => None,
        })
    });
    move || {
        h.get().map(|h| {
            let entry = h.entry;
            view! {
                {back_bar(false)}
                <div class="detail-inner fade-in">
                    {sub_back()}
                    <div class="hero"><span class="tile h6"><Svg icon=Icon::History large=true/></span><div><h1>"History"</h1><p class="muted">"Earlier versions kept for this item. Restoring creates a new version."</p></div></div>
                    {h.rows.is_empty().then(|| view! { <div class="empty">"No earlier versions are kept."</div> })}
                    <div class="timeline">
                        {h.rows.into_iter().map(|r| view! {
                            <div class="tl-i">
                                <button class="history-row" on:click=go(Screen::HistoryVersion(entry, r.version.clone()))>
                                    <b>{r.modified.clone()}</b>
                                    <span>{r.changed.to_string()}{r.conflict.then_some(" · concurrent")}</span>
                                </button>
                            </div>
                        }).collect_view()}
                    </div>
                    <div class="actions">
                        <button class="btn subtle" on:click=move |_| ui().act(Act::Back)>"Back"</button>
                        <button class="btn danger-text" on:click=act(WsAct::PurgeHistory(entry))><Svg icon=Icon::Trash/>"Purge history…"</button>
                    </div>
                </div>
            }
        })
    }
}

#[component]
fn VersionScreen(inner: Memo<Option<DetailInner>>, live: Memo<qv_ui_api::Live>) -> impl IntoView {
    let v = Memo::new(move |_| {
        inner.with(|i| match i {
            Some(DetailInner::Version(v)) => Some((**v).clone()),
            _ => None,
        })
    });
    move || {
        v.get().map(|v| {
            let entry = v.entry;
            let version = v.version.clone();
            let version2 = version.clone();
            view! {
                {back_bar(false)}
                <div class="detail-inner fade-in">
                    {sub_back()}
                    <div class="banner"><Svg icon=Icon::History/><span>"An earlier version. Restoring creates a new version; nothing is overwritten."</span></div>
                    {entry_body(v.body.clone(), live, Memo::new(|_| Vec::new()))}
                    <div class="actions">
                        <button class="btn subtle" on:click=move |_| ui().act(Act::Back)>"Back"</button>
                        {v.conflicted.then(|| view! { <button class="btn" on:click=act(WsAct::RestoreHistory(entry, version.clone(), true))>"Restore and resolve conflict"</button> })}
                        <button class="btn primary" id="restore-version" on:click=act(WsAct::RestoreHistory(entry, version2.clone(), false))><Svg icon=Icon::Restore/>"Restore this version"</button>
                    </div>
                </div>
            }
        })
    }
}

/// Choose a file through the system picker, then add it; a typed path
/// appears only without a picker.
pub(crate) fn file_picker(picker: Picker, entry: qv_ui_api::Ref) -> impl IntoView {
    match picker {
        // Android's document picker answers one choice at a time: a file to
        // add, or where a copy is saved (then Save a copy on that file).
        Picker::Android(picked) => view! {
            <div class="actions start">
                <button class="btn" on:click=move |_| ui().act(Act::AndroidPick(qv_ui_api::AndroidPick::Open))><Svg icon=Icon::File/>"Choose a file…"</button>
                <button class="btn primary" on:click=act(WsAct::AddAttachment(entry))><Svg icon=Icon::Plus/>"Add file"</button>
                <button class="btn" on:click=move |_| ui().act(Act::AndroidPick(qv_ui_api::AndroidPick::Create))><Svg icon=Icon::Folder/>"Choose where to save…"</button>
            </div>
            {picked.map(|n| view! { <p class="hint">{format!("Chosen: {}", n.as_str())}</p> })}
            <p class="hint">"To save a copy, choose where to save it first, then tap Save a copy on the file."</p>
        }
        .into_any(),
        Picker::Portal => view! {
            <div class="actions start">
                <button class="btn primary" id="add-attachment" on:click=move |_| ui().act(Act::Pick(qv_ui_api::Pick::AddAttachment(entry)))><Svg icon=Icon::Plus/>"Choose a file…"</button>
            </div>
        }
        .into_any(),
        Picker::Typed => view! {
            <Input field=WsField::Path label="File to add, or where to save a copy (full path)" kind=Kind::Line/>
            <div class="actions start">
                <button class="btn primary" id="add-attachment" on:click=act(WsAct::AddAttachment(entry))><Svg icon=Icon::Plus/>"Add file"</button>
            </div>
        }
        .into_any(),
    }
}

#[component]
fn AttachmentsScreen(inner: Memo<Option<DetailInner>>) -> impl IntoView {
    let a = Memo::new(move |_| {
        inner.with(|i| match i {
            Some(DetailInner::Attachments(a)) => Some(a.clone()),
            _ => None,
        })
    });
    let rows =
        Memo::new(move |_| a.with(|a| a.as_ref().map(|a| a.rows.clone()).unwrap_or_default()));
    let entry = Memo::new(move |_| a.with(|a| a.as_ref().map(|a| a.entry)));
    let picker = Memo::new(move |_| a.with(|a| a.as_ref().map(|a| a.picker.clone())));
    view! {
        {back_bar(false)}
        <div class="detail-inner fade-in">
            {sub_back()}
            <div class="hero"><span class="tile h1"><Svg icon=Icon::Attach large=true/></span><div><h1>"Files"</h1><p class="muted">"Encrypted in this vault, up to 2 GiB each. QuickVault shows images, PDFs, audio, video and text itself and never opens a file in another app."</p></div></div>
            <div class="files">
                {move || rows.get().is_empty().then(|| view! {
                    <div class="files-empty"><Svg icon=Icon::Attach large=true/><b>"No files yet"</b><span>"Add one below, or take a photo or recording."</span></div>
                })}
                {move || {
                    let portal = matches!(picker.get(), Some(Picker::Portal));
                    rows.get().into_iter().map(|a| {
                        let id = a.id;
                        let name = a.name.to_string();
                        let save = if portal {
                            Act::Pick(qv_ui_api::Pick::SaveAttachment(id))
                        } else {
                            Act::Ws(WsAct::SaveAttachment(id))
                        };
                        view! {
                            <div class="file-row">
                                <span class=format!("fr-glyph {}", a.tone)><Svg icon=a.icon large=true/></span>
                                <div class="fr-l">
                                    <b class="fr-name">{name.clone()}</b>
                                    <span>{format!("{} · {}", a.mime.as_str(), a.size_label)}{a.conflicted.then_some(" · conflict")}</span>
                                </div>
                                <div class="fr-acts">
                                    <button class="btn" disabled=a.conflicted aria-label=format!("Open {name}") on:click=act(WsAct::Preview(id))><Svg icon=Icon::Eye/>"Open"</button>
                                    <button class="btn" disabled=a.conflicted aria-label=format!("Save a copy of {name}") on:click=move |_| ui().act(save.clone())><Svg icon=Icon::Download/>"Save a copy…"</button>
                                    <button class="btn remove" disabled=a.conflicted aria-label=format!("Remove {name}") on:click=act(WsAct::RemoveAttachment(id))><Svg icon=Icon::Trash/>"Remove"</button>
                                </div>
                            </div>
                        }
                    }).collect_view()
                }}
            </div>
            <div class="group-t">"ADD A FILE"</div>
            {move || picker.get().zip(entry.get()).map(|(p, e)| file_picker(p, e))}
            <details class="muted mt">
                <summary>"Name and type for the next file (optional)"</summary>
                <Input field=WsField::AttachName label="Name" kind=Kind::Line/>
                <Input field=WsField::AttachMime label="MIME type" kind=Kind::Line/>
            </details>
            // Or take one in the app, kept in memory until saved (plan 0075).
            {move || entry.get().map(|e| view! {
                <div class="group-t">"OR TAKE ONE NOW"</div>
                <div class="cap-offer">
                    {crate::capture::KINDS.into_iter().map(|(k, label, icon)| view! {
                        <button class=format!("shelf-tile {}", crate::capture::tone(k)) id=format!("attach-{}", crate::capture::kind_name(k))
                            on:click=move |_| ui().act(Act::Ws(WsAct::CaptureOpen(e, k)))>
                            <span class="st-glyph"><Svg icon large=true/></span><b>{label}</b>
                        </button>
                    }).collect_view()}
                </div>
                <p class="hint">"Kept in memory, never written to disk, until it is encrypted into this vault."</p>
            })}
        </div>
    }
}

/// The full-window attachment viewer (0003 §6.4, 0009 §1.8; plan 0044).
#[component]
pub(crate) fn Viewer(s: Memo<Option<S>>) -> impl IntoView {
    let v = field(s, None, |s| s.viewer.as_deref().cloned());
    let actual = RwSignal::new(false);
    let wrap = RwSignal::new(true);
    // A PDF's zoom level (an index into PDF_ZOOMS) over fit width or fit
    // page, and its quarter turns; back to Fit, upright, for each file.
    let zoom = RwSignal::new(PDF_FIT);
    let fit_page = RwSignal::new(false);
    let turn = RwSignal::new(0u8);
    let key = Memo::new(move |_| v.with(|v| v.as_ref().map(|v| v.key.clone())));
    Effect::new(move |_| {
        key.track();
        zoom.set(PDF_FIT);
        fit_page.set(false);
        turn.set(0);
    });
    let is_pdf = Memo::new(move |_| v.with(|v| v.as_ref().is_some_and(|v| v.kind == "pdf")));
    // Find (plan 0087). Its matches stay out of `shown`, which builds the
    // pages: a new result must not rebuild the page boxes and reload their
    // images, only the highlights.
    let shown = Memo::new(move |_| {
        v.with(|v| {
            v.clone().map(|mut v| {
                if let Some(pdf) = v.pdf.as_mut() {
                    pdf.find = None;
                }
                v
            })
        })
    });
    let found = Memo::new(move |_| {
        v.with(|v| {
            v.as_ref()
                .and_then(|v| v.pdf.as_ref())
                .and_then(|p| p.find.clone())
        })
    });
    let find_open = RwSignal::new(false);
    // A query typed and not answered yet ("Searching…").
    let asked = RwSignal::new(false);
    Effect::new(move |_| {
        found.track();
        asked.set(false);
    });
    // Closing Find gives the keys back to the pages.
    let close_find = move || {
        find_open.set(false);
        asked.set(false);
        focus_pages();
    };
    // The serial of the last result when the bar opened: older results
    // belong to an earlier query and stay hidden.
    let find_from = RwSignal::new(0u64);
    let current = RwSignal::new(0usize);
    let hits = Memo::new(move |_| {
        found.with(|f| {
            f.as_ref()
                .filter(|f| find_open.get() && f.serial > find_from.get())
                .cloned()
        })
    });
    // Matches by page: (match index, boxes).
    let by_page = Memo::new(move |_| {
        hits.with(|f| {
            let mut pages = HitsByPage::new();
            for (i, hit) in f.iter().flat_map(|f| f.hits.iter()).enumerate() {
                pages
                    .entry(hit.page)
                    .or_default()
                    .push((i, hit.rects.clone()));
            }
            pages
        })
    });
    let open_find = move || {
        if !find_open.get_untracked() {
            find_from.set(found.with_untracked(|f| f.as_ref().map_or(0, |f| f.serial)));
            find_open.set(true);
        } else if let Some(Ok(input)) = document()
            .get_element_by_id("pdf-query")
            .map(|input| input.dyn_into::<web_sys::HtmlInputElement>())
        {
            let _ = input.focus();
            input.select();
        }
    };
    let step_match = move |d: isize| {
        let n = hits.with_untracked(|f| f.as_ref().map_or(0, |f| f.hits.len()));
        if n > 0 {
            current.update(|c| *c = (*c as isize + d).rem_euclid(n as isize) as usize);
        }
    };
    // A new result starts at its first match; the current match is
    // scrolled to the middle of the pages.
    Effect::new(move |_| {
        let serial = hits.with(|f| f.as_ref().map(|f| f.serial));
        if serial.is_some() {
            current.set(0);
        }
    });
    Effect::new(move |_| {
        let at = current.get();
        if hits.with(|f| f.as_ref().is_none_or(|f| f.hits.is_empty())) {
            return;
        }
        request_animation_frame(move || {
            let doc = document();
            let (Some(view), Ok(Some(hit))) = (
                doc.query_selector(".viewer .v-pdf").ok().flatten(),
                doc.query_selector(&format!(".viewer [data-qv-hit=\"{at}\"]")),
            ) else {
                return;
            };
            let (r, box_) = (
                hit.get_bounding_client_rect(),
                view.get_bounding_client_rect(),
            );
            view.scroll_by_with_x_and_y(
                r.left() + r.width() / 2.0 - box_.left() - box_.width() / 2.0,
                r.top() + r.height() / 2.0 - box_.top() - box_.height() / 2.0,
            );
        });
    });
    Effect::new(move |_| {
        key.track();
        find_open.set(false);
    });
    let zoom_by = move |d: i8| {
        zoom.update(|z| {
            *z = z
                .saturating_add_signed(isize::from(d))
                .min(PDF_ZOOMS.len() - 1)
        });
    };
    // Window full screen for video (WebKitGTK's native video full screen
    // draws black, plan 0057); leaving the viewer restores the window.
    let full = RwSignal::new(false);
    let set_full = move |on: bool| {
        ui().window(qv_ui_api::WindowOp::Fullscreen(on));
        full.set(on);
    };
    on_cleanup(move || {
        if full.get_untracked() {
            ui().window(qv_ui_api::WindowOp::Fullscreen(false));
        }
    });
    let close = move || ui().act(Act::Ws(WsAct::ClosePreview));
    let many = Memo::new(move |_| v.with(|v| v.as_ref().is_some_and(|v| v.count > 1)));
    // A file of an archive is shown (plan 0089).
    let in_file = Memo::new(move |_| {
        v.with(|v| {
            v.as_ref()
                .and_then(|v| v.archive.as_ref())
                .is_some_and(|a| a.open.is_some())
        })
    });
    // Escape leaves full screen, then Find, then the viewer. The viewer is
    // modal: the app's search shortcuts never open behind it.
    let keys = move |e: web_sys::KeyboardEvent| match e.key().as_str() {
        "Escape" if full.get_untracked() => {
            e.stop_propagation();
            e.prevent_default();
            set_full(false);
        }
        "Escape" if find_open.get_untracked() => {
            e.stop_propagation();
            e.prevent_default();
            close_find();
        }
        // A file opened from an archive goes back to its listing first.
        "Escape" if in_file.get_untracked() => {
            e.stop_propagation();
            e.prevent_default();
            ui().act(Act::Ws(WsAct::ArchiveBack));
        }
        "Escape" => {
            e.stop_propagation();
            e.prevent_default();
            close();
        }
        "ArrowLeft" if many.get_untracked() => {
            e.stop_propagation();
            ui().act(Act::Ws(WsAct::PreviewStep(-1)));
        }
        "ArrowRight" if many.get_untracked() => {
            e.stop_propagation();
            ui().act(Act::Ws(WsAct::PreviewStep(1)));
        }
        "+" | "=" if is_pdf.get_untracked() && !in_field(&e) => {
            e.prevent_default();
            zoom_by(1);
        }
        "-" if is_pdf.get_untracked() && !in_field(&e) => {
            e.prevent_default();
            zoom_by(-1);
        }
        "0" if is_pdf.get_untracked() && !in_field(&e) => {
            e.prevent_default();
            zoom.set(PDF_FIT);
        }
        "r" | "R"
            if is_pdf.get_untracked()
                && !in_field(&e)
                && !(e.ctrl_key() || e.meta_key() || e.alt_key()) =>
        {
            e.prevent_default();
            turn.update(|t| *t = (*t + if e.shift_key() { 3 } else { 1 }) % 4);
        }
        "f" | "F" | "k" | "K" if e.ctrl_key() || e.meta_key() => {
            e.stop_propagation();
            e.prevent_default();
            if is_pdf.get_untracked() && e.key().eq_ignore_ascii_case("f") {
                open_find();
            }
        }
        // Next and previous match, as in browsers.
        "F3" if is_pdf.get_untracked() => {
            e.stop_propagation();
            e.prevent_default();
            if find_open.get_untracked() {
                step_match(if e.shift_key() { -1 } else { 1 });
            } else {
                open_find();
            }
        }
        "g" | "G" if (e.ctrl_key() || e.meta_key()) && find_open.get_untracked() => {
            e.stop_propagation();
            e.prevent_default();
            step_match(if e.shift_key() { -1 } else { 1 });
        }
        _ => {}
    };
    let stop = |e: web_sys::MouseEvent| e.stop_propagation();
    let step = move |d: i8| {
        move |e: web_sys::MouseEvent| {
            e.stop_propagation();
            ui().act(Act::Ws(WsAct::PreviewStep(d)));
        }
    };
    let controls = move |video: bool| {
        let android = crate::android();
        view! {
            <div class="v-ctl" on:keydown=move |e: web_sys::KeyboardEvent| {
                if matches!(e.key().as_str(), "ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown" | "Home" | "End" | "PageUp" | "PageDown") { e.stop_propagation(); }
            }>
                <button class="v-cb v-play" type="button" aria-label="Play" title="Play (Space)">
                    <span class="i-play"><Svg icon=Icon::Play/></span><span class="i-pause"><Svg icon=Icon::Pause/></span>
                </button>
                <input class="v-seek" type="range" min="0" max="1" step="any" value="0" aria-label="Seek"/>
                <span class="v-time"></span>
                <button class="v-cb v-mute" type="button" aria-label="Mute" title="Mute (M)">
                    <span class="i-loud"><Svg icon=Icon::Volume/></span><span class="i-quiet"><Svg icon=Icon::Muted/></span>
                </button>
                <input class="v-volume" type="range" min="0" max="1" step="any" value="1" aria-label="Volume"/>
                {(video && !android).then(|| view! {
                    <button class="v-cb v-fs" id="viewer-full" type="button"
                        aria-label=move || if full.get() { "Exit full screen" } else { "Full screen" }
                        title=move || if full.get() { "Exit full screen (F)" } else { "Full screen (F)" }
                        on:click=move |e: web_sys::MouseEvent| { e.stop_propagation(); set_full(!full.get_untracked()); }>
                        {move || if full.get() { svg(Icon::Shrink).into_any() } else { svg(Icon::Expand).into_any() }}
                    </button>
                })}
                // Android: the player itself goes full screen (player.js).
                {(video && android).then(|| view! {
                    <button class="v-cb v-fs" id="viewer-full" type="button" data-qv-fs="element" aria-label="Full screen" title="Full screen">
                        <span class="i-expand"><Svg icon=Icon::Expand/></span><span class="i-shrink"><Svg icon=Icon::Shrink/></span>
                    </button>
                })}
            </div>
        }
    };
    move || {
        shown.get().map(|p| {
            let linux = ui().platform() == qv_ui_api::Platform::Linux;
            let android = crate::android();
            let id = p.id;
            let entry = p.entry;
            let name = p.name.to_string();
            let direct = p.direct_save;
            let pick_save = p.pick_save;
            let archive = p.archive.clone();
            let open_file = archive.as_ref().and_then(|a| a.open);
            // A file of an archive saves through the save dialog or Android's
            // picker; where neither exists, Add to Files is the way out.
            let can_save = open_file.is_none() || direct || android;
            let save = move |e: web_sys::MouseEvent| {
                e.stop_propagation();
                if let Some(i) = open_file {
                    if direct {
                        ui().act(Act::Pick(qv_ui_api::Pick::SaveArchiveFile(id, i)));
                    } else {
                        ui().act(Act::AndroidPick(qv_ui_api::AndroidPick::SaveArchiveFile(id, i)));
                    }
                } else if pick_save {
                    ui().act(Act::AndroidPick(qv_ui_api::AndroidPick::SaveCopy(id)));
                } else if direct {
                    ui().act(Act::Pick(qv_ui_api::Pick::SaveAttachment(id)));
                } else {
                    // Android and portal-less desktops save from the files screen.
                    ui().act(Act::Go(Screen::Attachments(entry)));
                }
            };
            let src = p.src.as_ref().map(|s| s.to_string()).unwrap_or_default();
            let mime = p.mime.clone();
            let size = p.size.to_string();
            let stage = if let Some(a) = archive.as_ref().filter(|a| a.problem.is_some()) {
                let (title, text) = match a.problem {
                    Some(qv_ui_api::ArchiveProblem::Split) => ("This is one part of a split archive", "QuickVault can't open split archives. Save a copy to open it in another app."),
                    _ => ("This archive can't be opened", "It may be damaged or use features QuickVault doesn't support. Save a copy to open it in another app."),
                };
                view! {
                    <div class="v-none" on:click=stop>
                        <div class="v-none-glyph"><Svg icon=Icon::Archive large=true/></div>
                        <b>{title}</b>
                        <span>{text}</span>
                    </div>
                }.into_any()
            } else if archive.as_ref().is_some_and(|a| a.too_large) {
                view! {
                    <div class="v-none" on:click=stop>
                        <div class="v-none-glyph"><Svg icon=Icon::File large=true/></div>
                        <b>"Too large to preview here"</b>
                        <span>"QuickVault previews files in archives up to 64 MB. Save a copy, or add the archive to Files."</span>
                    </div>
                }.into_any()
            } else if let Some(a) = archive.clone().filter(|a| p.kind == "archive" && a.open.is_none()) {
                archive_stage(id, a, direct, android)
            } else if let Some(desc) = p.image_load.clone() {
                view! {
                    <div class="v-none" on:click=stop>
                        <div class="v-none-glyph"><Svg icon=Icon::File large=true/></div>
                        <b>"Load this image?"</b>
                        <span>{desc}</span>
                        <button class="btn primary" id="viewer-load-image" on:click=act(WsAct::LoadPreview(id))>"Load image"</button>
                    </div>
                }.into_any()
            } else {
                match (p.kind.as_str(), p.src.is_some(), p.text.clone()) {
                    ("image", true, _) if p.size > IMAGE_MAX => view! {
                        <div class="v-none" on:click=stop>
                            <div class="v-none-glyph"><Svg icon=Icon::File large=true/></div>
                            <b>"This image is too large to preview"</b>
                            <span>"QuickVault previews images up to 64 MB. Save a copy to open it in another app."</span>
                        </div>
                    }.into_any(),
                    ("image", true, _) => {
                        let alt = name.clone();
                        // An <img> asks the media scheme once and gets at most
                        // 64 KiB, so player.js reads the image range by range
                        // into a blob (0003 §6.4, plan 0072).
                        view! {
                            <div class=move || if actual.get() { "v-img actual" } else { "v-img" }>
                                <img data-qv-src=src.clone() data-qv-type=mime.clone() data-qv-size=size.clone() alt=alt draggable="false" on:click=move |e: web_sys::MouseEvent| { e.stop_propagation(); actual.update(|a| *a = !*a); }/>
                            </div>
                        }.into_any()
                    }
                    ("audio", true, _) => view! {
                        <div class="v-audio" on:click=stop>
                            <div class="v-disc"><div class="v-disc-label"><Svg icon=Icon::File large=true/></div></div>
                            <div class="v-eq" aria-hidden="true">{(0..24).map(|_| view! { <i></i> }).collect_view()}</div>
                            <b class="v-track">{name.clone()}</b>
                            <div class="v-player">
                                // WebKitGTK buffers playing HTTP media to disk, so on
                                // Linux player.js plays it from memory (plans 0057, 0059).
                                {if linux {
                                    view! { <audio data-qv-src=src.clone() data-qv-type=mime.clone() data-qv-size=size.clone() preload="auto"></audio> }.into_any()
                                } else if android {
                                    // A CORS request lets the level bars read the sound (plan 0061).
                                    view! { <audio src=src.clone() preload="metadata" crossorigin="anonymous"></audio> }.into_any()
                                } else {
                                    view! { <audio src=src.clone() preload="metadata"></audio> }.into_any()
                                }}
                                {controls(false)}
                            </div>
                        </div>
                    }.into_any(),
                    ("video", true, _) => view! {
                        <div class="v-video" on:click=stop>
                            <div class="v-player">
                                {if linux {
                                    view! { <video data-qv-src=src.clone() data-qv-type=mime.clone() data-qv-size=size.clone() preload="auto" playsinline="true"></video> }.into_any()
                                } else {
                                    view! { <video src=src.clone() preload="auto" playsinline="true"></video> }.into_any()
                                }}
                                {controls(true)}
                            </div>
                        </div>
                    }.into_any(),
                    ("pdf", _, _) => match p.pdf.clone() {
                        Some(pdf) if pdf.problem.is_none() && pdf.base.is_some() => {
                            let base = pdf.base.as_ref().map(|b| b.to_string()).unwrap_or_default();
                            let shown = pdf.sizes.len();
                            let total = pdf.total;
                            // Fit page sizes the column by the first page's shape.
                            let (w0, h0) = pdf.sizes.first().map_or((1.0, 1.0), |&(w, h)| (f32::from(w.max(1)), f32::from(h.max(1))));
                            let digits = shown.to_string().len();
                            // Pages are boxes of the page's shape, so nothing moves
                            // when their images arrive; player.js loads the images
                            // of pages near the view (plan 0086). A turned page's
                            // box takes the turned shape and its sheet (image and
                            // highlights) turns inside it (plan 0088).
                            view! {
                                <div class=move || if fit_page.get() { "v-pdf fit-page" } else { "v-pdf" } tabindex="0" data-qv-pdf=base
                                    data-qv-zoom=move || PDF_ZOOMS[zoom.get()].to_string()
                                    data-qv-turn=move || turn.get().to_string()
                                    // The CSP drops inline style attributes; `style:`
                                    // sets the property through the CSSOM (plan 0087).
                                    style:--z=move || PDF_ZOOMS[zoom.get()].to_string()
                                    style:--ar=move || if turn.get() % 2 == 1 { (h0 / w0).to_string() } else { (w0 / h0).to_string() }
                                    on:click=stop
                                    // Pinch and Ctrl+wheel zoom end here (player.js).
                                    on:change=move |e: web_sys::Event| {
                                        e.stop_propagation();
                                        let level = event_target::<web_sys::Element>(&e)
                                            .get_attribute("data-qv-pinch")
                                            .and_then(|l| l.parse::<usize>().ok());
                                        if let Some(level) = level.filter(|l| *l < PDF_ZOOMS.len()) {
                                            zoom.set(level);
                                        }
                                    }>
                                    <div class="v-pdf-col">
                                        {pdf.sizes.iter().enumerate().map(|(i, &(w, h))| {
                                            let (w, h) = (w.max(1), h.max(1));
                                            view! {
                                                <div class="v-page" data-qv-page=i.to_string() data-qv-n=(i + 1).to_string()
                                                    style:aspect-ratio=move || if turn.get() % 2 == 1 { format!("{h} / {w}") } else { format!("{w} / {h}") }
                                                    style:--k=(f32::from(w) / f32::from(h)).to_string()>
                                                    <div class="v-sheet">
                                                        <img alt=format!("Page {}", i + 1) draggable="false"/>
                                                        {move || page_hits(by_page, current, i, w, h)}
                                                    </div>
                                                    <span class="v-page-failed">{format!("Page {} couldn't be shown", i + 1)}</span>
                                                </div>
                                            }
                                        }).collect_view()}
                                        {(total > shown).then(|| view! {
                                            <p class="v-pdf-cut">{format!("Showing the first {shown} of {total} pages. Save a copy to see them all.")}</p>
                                        })}
                                    </div>
                                </div>
                                // Pages and zoom, over the foot of the pages. player.js
                                // wires the page buttons and field and keeps them current.
                                <div class="v-pdf-bar" role="toolbar" aria-label="Pages and zoom" on:click=stop>
                                    <button class="v-btn icon v-pg-prev" id="viewer-page-prev" type="button" aria-label="Previous page" title="Previous page"><Svg icon=Icon::Up/></button>
                                    <label class="v-pg">
                                        <input class="v-pg-in" id="viewer-page" type="text" inputmode="numeric" autocomplete="off" spellcheck="false"
                                            aria-label="Page number" maxlength=digits.to_string() value="1" style:width=format!("{}ch", digits.max(2) + 1)/>
                                        <span>{format!("of {}", grouped(shown))}</span>
                                    </label>
                                    <button class="v-btn icon v-pg-next" id="viewer-page-next" type="button" aria-label="Next page" title="Next page"><Svg icon=Icon::ChevronDown/></button>
                                    <div class="v-zoom" role="group" aria-label="Zoom">
                                        <span class="v-sep"></span>
                                        <button class="v-btn icon" id="viewer-zoom-out" type="button" aria-label="Zoom out" title="Zoom out (−, Ctrl+scroll)" disabled=move || zoom.get() == 0
                                            on:click=move |_| zoom_by(-1)>"−"</button>
                                        <button class="v-btn" id="viewer-zoom-fit" type="button" title="Back to fit (0)"
                                            on:click=move |_| zoom.set(PDF_FIT)>
                                            {move || if zoom.get() == PDF_FIT { "Fit".to_owned() } else { format!("{}%", (PDF_ZOOMS[zoom.get()] * 100.0).round()) }}
                                        </button>
                                        <button class="v-btn icon" id="viewer-zoom-in" type="button" aria-label="Zoom in" title="Zoom in (+, Ctrl+scroll)" disabled=move || zoom.get() + 1 == PDF_ZOOMS.len()
                                            on:click=move |_| zoom_by(1)>"+"</button>
                                    </div>
                                    <span class="v-sep"></span>
                                    <button class=move || if fit_page.get() { "v-btn icon on" } else { "v-btn icon" } id="viewer-fit-page" type="button"
                                        aria-label="Fit page" title="Fit page" aria-pressed=move || if fit_page.get() { "true" } else { "false" }
                                        on:click=move |_| { fit_page.update(|f| *f = !*f); zoom.set(PDF_FIT); }><Svg icon=Icon::FitPage/></button>
                                    <button class="v-btn icon" id="viewer-rotate" type="button" aria-label="Rotate clockwise" title="Rotate (R)"
                                        on:click=move |_| turn.update(|t| *t = (*t + 1) % 4)><Svg icon=Icon::Rotate/></button>
                                </div>
                            }.into_any()
                        }
                        pdf => {
                            let (title, text) = match pdf.and_then(|p| p.problem) {
                                Some(qv_ui_api::PdfProblem::TooLarge) => ("This PDF is too large to preview", "QuickVault previews PDFs up to 64 MB. Save a copy to open it in another app."),
                                Some(qv_ui_api::PdfProblem::Protected) => ("This PDF is password-protected", "QuickVault can't open protected PDFs yet. Save a copy to open it in another app."),
                                _ => ("This PDF can't be shown", "It may be damaged or use features QuickVault doesn't support. Save a copy to open it in another app."),
                            };
                            view! {
                                <div class="v-none" on:click=stop>
                                    <div class="v-none-glyph"><Svg icon=Icon::File large=true/></div>
                                    <b>{title}</b>
                                    <span>{text}</span>
                                </div>
                            }.into_any()
                        }
                    },
                    ("text", _, Some(text)) => view! {
                        <div class="v-text" on:click=stop>
                            <div class="v-text-meta"><span>{format!("{} lines", p.lines)}</span>{p.cut.then(|| view! { <span class="v-cut">"Showing the first 1 MB"</span> })}</div>
                            <pre class=move || if wrap.get() { "v-pre wrap" } else { "v-pre" }>{text.to_string()}</pre>
                        </div>
                    }.into_any(),
                    _ => view! {
                        <div class="v-none" on:click=stop>
                            <div class="v-none-glyph"><Svg icon=Icon::File large=true/></div>
                            <b>"No preview for this kind of file"</b>
                            <span>"QuickVault shows images, PDFs, audio, video and text. Other files never open here; save a copy to use them in another app."</span>
                        </div>
                    }.into_any(),
                }
            };
            let is_image = p.kind == "image";
            let is_text = p.kind == "text";
            let pages = p.pdf.as_ref().is_some_and(|pdf| pdf.problem.is_none());
            let index = p.index;
            let count = p.count;
            view! {
                // A click anywhere on the dark backdrop closes the preview.
                <div class=move || if full.get() { format!("viewer full tone-{}", p.tone) } else { format!("viewer tone-{}", p.tone) }
                    role="dialog" aria-modal="true" aria-label=format!("Preview of {name}") tabindex="-1" autofocus=true
                    on:keydown=keys on:click=move |_| close()>
                    <div class="v-top">
                        {archive.as_ref().filter(|a| a.open.is_some()).map(|a| {
                            let label = format!("Back to {}", a.name.as_str());
                            view! {
                                <button class="v-btn icon" id="viewer-back" type="button" aria-label=label.clone() title=format!("{label} (Esc)")
                                    on:click=move |e: web_sys::MouseEvent| { e.stop_propagation(); ui().act(Act::Ws(WsAct::ArchiveBack)); }><Svg icon=Icon::Back/></button>
                            }
                        })}
                        <span class="v-badge"><Svg icon=p.icon/></span>
                        <div class="v-title"><b>{p.name.to_string()}</b><span>{format!("{} · {}", p.kind_name, p.size_label)}{(count > 1).then(|| format!(" · {} of {}", index + 1, count))}</span></div>
                        <span class="sp"></span>
                        {is_image.then(|| view! {
                            <button class="v-btn" id="viewer-zoom" title=move || if actual.get() { "Fit to window" } else { "Actual size" }
                                on:click=move |e: web_sys::MouseEvent| { e.stop_propagation(); actual.update(|a| *a = !*a); }>
                                {move || if actual.get() { "Fit" } else { "1:1" }}
                            </button>
                        })}
                        {pages.then(|| view! {
                            <button class=move || if find_open.get() { "v-btn icon on" } else { "v-btn icon" } id="viewer-find" aria-label="Find in this PDF" title="Find (Ctrl+F)"
                                on:click=move |e: web_sys::MouseEvent| { e.stop_propagation(); if find_open.get_untracked() { close_find() } else { open_find() } }><Svg icon=Icon::Search/></button>
                        })}
                        {is_text.then(|| view! {
                            <button class=move || if wrap.get() { "v-btn on" } else { "v-btn" } id="viewer-wrap" aria-pressed=move || if wrap.get() { "true" } else { "false" }
                                on:click=move |e: web_sys::MouseEvent| { e.stop_propagation(); wrap.update(|w| *w = !*w); }>"Wrap"</button>
                        })}
                        {can_save.then(|| view! {
                            <button class="v-btn" id="viewer-save" on:click=save><Svg icon=Icon::Archive/><span class="v-lbl">"Save a copy"</span></button>
                        })}
                        <button class="v-btn icon" id="viewer-close" aria-label="Close preview" title="Close (Esc)" on:click=move |e: web_sys::MouseEvent| { e.stop_propagation(); close(); }><Svg icon=Icon::Close large=true/></button>
                    </div>
                    {move || (pages && find_open.get()).then(|| {
                        let count = move || hits.with(|f| match f {
                            _ if asked.get() => "Searching…".to_owned(),
                            None => String::new(),
                            Some(f) if f.hits.is_empty() => "No matches".to_owned(),
                            Some(f) => format!(
                                "{} of {}{}",
                                grouped(current.get() + 1),
                                grouped(f.hits.len()),
                                if f.capped { "+" } else { "" }
                            ),
                        });
                        let none = move || hits.with(|f| f.as_ref().is_none_or(|f| f.hits.is_empty()));
                        view! {
                            // Keys typed here stay here: arrows, + and - edit the
                            // query, Escape closes only the bar.
                            <div class="v-find" role="search" on:click=stop
                                on:input=move |e: web_sys::Event| asked.set(!event_target_value(&e).is_empty())
                                on:keydown=move |e: web_sys::KeyboardEvent| {
                                e.stop_propagation();
                                let ctrl = e.ctrl_key() || e.meta_key();
                                match e.key().as_str() {
                                    "Escape" => { e.prevent_default(); close_find(); }
                                    "Enter" | "F3" => { e.prevent_default(); step_match(if e.shift_key() { -1 } else { 1 }); }
                                    "g" | "G" if ctrl => { e.prevent_default(); step_match(if e.shift_key() { -1 } else { 1 }); }
                                    "f" | "F" if ctrl => { e.prevent_default(); open_find(); }
                                    "k" | "K" if ctrl => e.prevent_default(),
                                    _ => {}
                                }
                            }>
                                <Svg icon=Icon::Search/>
                                <Input field=WsField::PdfQuery label="Find in this PDF" kind=Kind::Line bare=true autofocus=true rate=true placeholder="Find in this PDF"/>
                                <span class="v-find-count" aria-live="polite">{count}</span>
                                <button class="v-btn icon" id="viewer-find-prev" aria-label="Previous match" title="Previous match (Shift+Enter)" disabled=none
                                    on:click=move |_| step_match(-1)>"↑"</button>
                                <button class="v-btn icon" id="viewer-find-next" aria-label="Next match" title="Next match (Enter)" disabled=none
                                    on:click=move |_| step_match(1)>"↓"</button>
                                <button class="v-btn icon" id="viewer-find-close" aria-label="Close find" title="Close (Esc)"
                                    on:click=move |e: web_sys::MouseEvent| { e.stop_propagation(); close_find(); }><Svg icon=Icon::Close/></button>
                            </div>
                        }
                    })}
                    <div class="v-stage">
                        {(count > 1).then(|| view! { <button class="v-nav prev" aria-label="Previous file" on:click=step(-1)><Svg icon=Icon::Back large=true/></button> })}
                        {stage}
                        {(count > 1).then(|| view! { <button class="v-nav next" aria-label="Next file" on:click=step(1)><Svg icon=Icon::Right large=true/></button> })}
                    </div>
                    {(count > 1).then(|| view! {
                        <div class="v-dots" aria-hidden="true">{(0..count.min(12)).map(|i| view! { <i class=if i == index { "on" } else { "" }></i> }).collect_view()}</div>
                    })}
                    <div class="v-foot"><Svg icon=Icon::Shield/>"Decrypted in memory only. Nothing is written to disk unless you save a copy."</div>
                </div>
            }
        })
    }
}

/// An archive's listing in the viewer: one folder at a time, a path back,
/// Add to Files (plan 0089).
/// An archive's folder: its path, summary, Add to Files and the rows. A
/// file row saves to disk where a save dialog (`direct`) or Android's
/// picker exists.
fn archive_stage(
    id: qv_ui_api::Ref,
    a: qv_ui_api::ArchiveView,
    direct: bool,
    android: bool,
) -> AnyView {
    let folder = move |to: u32| {
        move |e: web_sys::MouseEvent| {
            e.stop_propagation();
            ui().act(Act::Ws(WsAct::ArchiveFolder(id, to)));
        }
    };
    let at_top = a.path.is_empty();
    let empty = a.rows.is_empty();
    let last = a.path.len();
    view! {
        <div class="v-arch" on:click=|e: web_sys::MouseEvent| e.stop_propagation()>
            <div class="v-arch-head">
                <nav class="v-arch-path" aria-label="Folders in the archive">
                    <button class="v-crumb" type="button" aria-current=at_top.then_some("location") on:click=folder(0)>
                        <Svg icon=Icon::Archive/><span>{a.name.to_string()}</span>
                    </button>
                    {a.path.iter().enumerate().map(|(n, (to, part))| view! {
                        <span class="v-crumb-sep" aria-hidden="true">"›"</span>
                        <button class="v-crumb" type="button" aria-current=(n + 1 == last).then_some("location") on:click=folder(*to)>
                            <span>{part.to_string()}</span>
                        </button>
                    }).collect_view()}
                </nav>
                <span class="v-arch-sum">{a.summary.clone()}</span>
                <button class="v-btn" id="viewer-add-files" type="button" title="Add this archive's folders and files to Files"
                    on:click=move |e: web_sys::MouseEvent| { e.stop_propagation(); ui().act(Act::Ws(WsAct::ArchiveToFiles(id))); }>
                    <Svg icon=Icon::Folder/><span class="v-lbl">"Add to Files"</span>
                </button>
            </div>
            <ul class="v-arch-list" aria-label="Contents">
                {a.rows.iter().map(|r| {
                    let row = r.id;
                    let (icon, detail, ok) = match (r.folder, r.state) {
                        (true, _) => (Icon::Folder, r.detail.clone(), true),
                        (false, qv_ui_api::ArchiveState::Ok) => (crate::files::kind_icon(r.kind), r.detail.clone(), true),
                        (false, qv_ui_api::ArchiveState::Protected) => (Icon::Lock, "Password-protected".to_owned(), false),
                        (false, qv_ui_api::ArchiveState::Unsupported) => (crate::files::kind_icon(r.kind), "Can't be opened here".to_owned(), false),
                    };
                    let is_folder = r.folder;
                    let savable = !is_folder && ok && (direct || android);
                    let label = format!("Save {} to disk", r.name.as_str());
                    let save = move |e: web_sys::MouseEvent| {
                        e.stop_propagation();
                        ui().act(if direct {
                            Act::Pick(qv_ui_api::Pick::SaveArchiveFile(id, row))
                        } else {
                            Act::AndroidPick(qv_ui_api::AndroidPick::SaveArchiveFile(id, row))
                        });
                    };
                    view! {
                        <li class="v-arch-item">
                            <button class=if is_folder { "v-arch-row folder" } else { "v-arch-row" } type="button" disabled=!ok
                                on:click=move |e: web_sys::MouseEvent| {
                                    e.stop_propagation();
                                    ui().act(Act::Ws(if is_folder { WsAct::ArchiveFolder(id, row) } else { WsAct::ArchiveOpen(id, row) }));
                                }>
                                <span class="v-arch-ico"><Svg icon/></span>
                                <span class="v-arch-name">{r.name.to_string()}</span>
                                <span class="v-arch-detail">{detail}</span>
                            </button>
                            {savable.then(|| view! {
                                <button class="v-btn icon v-arch-save" type="button" aria-label=label title="Save to disk" on:click=save><Svg icon=Icon::Download/></button>
                            })}
                        </li>
                    }
                }).collect_view()}
                {empty.then(|| view! { <li class="v-arch-empty">"This folder is empty."</li> })}
            </ul>
            {(a.more > 0 || a.hidden > 0 || a.cut).then(|| view! {
                <p class="v-arch-note">
                    {(a.more > 0).then(|| format!("{} more items in this folder aren't listed. ", grouped(a.more)))}
                    {(a.hidden > 0).then(|| if a.hidden == 1 { "1 item isn't shown (a link or an unsafe name). ".to_owned() } else { format!("{} items aren't shown (links or unsafe names). ", grouped(a.hidden)) })}
                    {a.cut.then_some("The archive is too large to list in full.")}
                </p>
            })}
        </div>
    }
    .into_any()
}

/// Whether a key went to a text field (it keeps its keys).
fn in_field(e: &web_sys::KeyboardEvent) -> bool {
    e.target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        .and_then(|t| t.closest("input, textarea, select").ok().flatten())
        .is_some()
}

/// Moves the keys to an open PDF's pages.
fn focus_pages() {
    if let Some(Ok(view)) = document()
        .query_selector(".viewer .v-pdf")
        .ok()
        .flatten()
        .map(|v| v.dyn_into::<web_sys::HtmlElement>())
    {
        let _ = view.focus();
    }
}

/// Find's matches by page: each match's index and boxes.
type HitsByPage = std::collections::BTreeMap<u32, Vec<(usize, Vec<[f32; 4]>)>>;

/// A number with thousands separators ("1,000").
fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Find's highlights on one PDF page: boxes in page points over the page
/// image, drawn as SVG (no inline styles under the CSP; plan 0087).
fn page_hits(
    by_page: Memo<HitsByPage>,
    current: RwSignal<usize>,
    page: usize,
    w: u16,
    h: u16,
) -> Option<impl IntoView> {
    let page = u32::try_from(page).ok()?;
    let hits = by_page.with(|m| m.get(&page).cloned())?;
    let at = current.get();
    Some(view! {
        <svg class="v-hits" viewBox=format!("0 0 {w} {h}") preserveAspectRatio="none" aria-hidden="true">
            {hits.into_iter().flat_map(|(i, rects)| {
                rects.into_iter().enumerate().map(move |(n, [x0, y0, x1, y1])| view! {
                    <rect class=if i == at { "v-hit cur" } else { "v-hit" }
                        data-qv-hit=(n == 0).then(|| i.to_string())
                        x=(x0 - 1.0).to_string() y=(y0 - 1.0).to_string()
                        width=(x1 - x0 + 2.0).to_string() height=(y1 - y0 + 2.0).to_string() rx="1.5"/>
                })
            }).collect_view()}
        </svg>
    })
}
