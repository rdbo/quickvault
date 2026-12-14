// SPDX-License-Identifier: AGPL-3.0-or-later

//! The Tasks space (0016 §3): three columns of cards, quick add, colour
//! labels and their filters, drag between columns (pointer events: the engines' HTML drag
//! and drop is uneven), a card menu for the same moves and duplicates, task
//! times (§3.4), and the details sheet. Cards, columns and the form come from the frame; the page keeps
//! only the drag in progress and which menu is open.
use crate::icons::{Icon, Svg};
use crate::input::{Input, Kind};
use crate::ui;
use leptos::prelude::*;
use qv_ui_api::{
    Act, Field, PageBody, Ref, Screen, TaskCard, TaskForm, TaskStatus, Tasks, WsAct, WsField,
};
use wasm_bindgen::JsCast;

/// The colours' names, by index (the app's 12 hues, 30° apart).
const COLOUR_NAMES: [&str; 12] = [
    "Red", "Orange", "Yellow", "Lime", "Green", "Mint", "Teal", "Sky", "Blue", "Violet", "Magenta",
    "Pink",
];
/// The colours offered as labels: well apart, so they read at a glance.
const LABELS: [u8; 8] = [0, 1, 2, 4, 6, 8, 9, 11];

pub(crate) fn colour_name(n: u8) -> &'static str {
    COLOUR_NAMES[usize::from(n) % 12]
}

/// "No color" and the label colours; `pick` gets the choice.
pub(crate) fn swatch_row(
    current: impl Fn() -> Option<u8> + Copy + Send + Sync + 'static,
    busy: Memo<bool>,
    pick: impl Fn(Option<u8>) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let choices = std::iter::once(None).chain(LABELS.into_iter().map(Some));
    view! {
        <div class="task-swatches" role="group" aria-label="Color">
            {choices.map(|c| {
                let class = match c {
                    Some(n) => format!("swatch {}", crate::editor::hue_class(n)),
                    None => "swatch none".to_owned(),
                };
                let label = c.map_or("No color", colour_name);
                view! {
                    <button class=move || if current() == c { format!("{class} on") } else { class.clone() } title=label aria-label=label
                        aria-pressed=move || if current() == c { "true" } else { "false" }
                        disabled=move || busy.get() on:click=move |_| pick(c)>
                        {c.is_none().then(|| view! { <Svg icon=Icon::Close/> })}
                    </button>
                }
            }).collect_view()}
        </div>
    }
}

/// Today's local date, `YYYY-MM-DD` (due dates are calendar dates).
fn today() -> String {
    let d = js_sys::Date::new_0();
    format!(
        "{:04}-{:02}-{:02}",
        d.get_full_year(),
        d.get_month() + 1,
        d.get_date()
    )
}

/// A local date `days` after today.
fn day_after(days: f64) -> String {
    let d = js_sys::Date::new_0();
    d.set_date(d.get_date() + days as u32);
    format!(
        "{:04}-{:02}-{:02}",
        d.get_full_year(),
        d.get_month() + 1,
        d.get_date()
    )
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// "Dec 20" (with the year when it is not this year's).
pub(crate) fn short_date(date: &str) -> String {
    let (y, rest) = date.split_at(4.min(date.len()));
    let mut parts = rest.trim_start_matches('-').split('-');
    let m = parts.next().and_then(|m| m.parse::<usize>().ok());
    let d = parts.next().and_then(|d| d.parse::<u32>().ok());
    match (m, d) {
        (Some(m @ 1..=12), Some(d)) => {
            if today().starts_with(y) {
                format!("{} {d}", MONTHS[m - 1])
            } else {
                format!("{} {d}, {y}", MONTHS[m - 1])
            }
        }
        _ => date.to_owned(),
    }
}

/// A time (ms since 1970 UTC) as the local day, `YYYY-MM-DD`.
fn local_date(ms: i64) -> String {
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms as f64));
    format!(
        "{:04}-{:02}-{:02}",
        d.get_full_year(),
        d.get_month() + 1,
        d.get_date()
    )
}

/// A time as "Dec 12, 14:05" in the local time zone.
fn local_time(ms: i64) -> String {
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms as f64));
    format!(
        "{}, {:02}:{:02}",
        short_date(&local_date(ms)),
        d.get_hours(),
        d.get_minutes()
    )
}

const MINUTE: f64 = 60_000.0;
const HOUR: f64 = 60.0 * MINUTE;
const DAY: f64 = 24.0 * HOUR;

/// A span in ms as a card shows it: "<1m", "5m", "3h", "2d" (0016 §3.4).
fn short_span(ms: f64) -> String {
    if ms < MINUTE {
        "<1m".to_owned()
    } else if ms < HOUR {
        format!("{}m", (ms / MINUTE) as u64)
    } else if ms < DAY {
        format!("{}h", (ms / HOUR) as u64)
    } else {
        format!("{}d", (ms / DAY) as u64)
    }
}

/// A span in ms in words: "less than a minute", "5 minutes", "2 days".
fn long_span(ms: f64) -> String {
    let (n, unit) = if ms < MINUTE {
        return "less than a minute".to_owned();
    } else if ms < HOUR {
        ((ms / MINUTE) as u64, "minute")
    } else if ms < DAY {
        ((ms / HOUR) as u64, "hour")
    } else {
        ((ms / DAY) as u64, "day")
    };
    if n == 1 {
        format!("1 {unit}")
    } else {
        format!("{n} {unit}s")
    }
}

/// From `from` to `to` in ms; a time after `to` (another device's clock)
/// counts as no time.
fn span(from: i64, to: f64) -> f64 {
    (to - from as f64).max(0.0)
}

/// The page's clock in ms, ticking once a minute while the board is shown:
/// card ages and the sheet's times change their text only.
fn minute_clock() -> RwSignal<f64> {
    let now = RwSignal::new(js_sys::Date::now());
    if let Ok(tick) = set_interval_with_handle(
        move || {
            let _ = now.try_set(js_sys::Date::now());
        },
        std::time::Duration::from_secs(60),
    ) {
        on_cleanup(move || tick.clear());
    }
    now
}

/// The due chip's class and text.
fn due_label(due: &str, done: bool) -> (&'static str, String) {
    let now = today();
    // "Due" in words: a card's other chips are times too.
    if done {
        ("due", format!("Due {}", short_date(due)))
    } else if due < now.as_str() {
        ("due over", format!("Overdue · {}", short_date(due)))
    } else if due == now {
        ("due today", "Due today".to_owned())
    } else if due == day_after(1.0) {
        ("due", "Due tomorrow".to_owned())
    } else {
        ("due", format!("Due {}", short_date(due)))
    }
}

fn status_class(s: TaskStatus) -> &'static str {
    match s {
        TaskStatus::Todo => "todo",
        TaskStatus::Doing => "doing",
        TaskStatus::Done => "done",
    }
}

fn status_label(s: TaskStatus) -> &'static str {
    match s {
        TaskStatus::Todo => "To do",
        TaskStatus::Doing => "Doing",
        TaskStatus::Done => "Done",
    }
}

fn status_from(name: &str) -> Option<TaskStatus> {
    match name {
        "todo" => Some(TaskStatus::Todo),
        "doing" => Some(TaskStatus::Doing),
        "done" => Some(TaskStatus::Done),
        _ => None,
    }
}

fn ws(a: WsAct) {
    ui().act(Act::Ws(a));
}

/// Moves the page shows at once, until the frame has them (no card jumps
/// back while Rust saves; dropped after 4 s should a save fail).
#[derive(Clone, Copy)]
struct Pending(RwSignal<Vec<(Ref, TaskStatus, u64)>>);

impl Pending {
    fn add(self, id: Ref, to: TaskStatus) {
        let turn = js_sys::Date::now() as u64;
        self.0.update(|p| {
            p.retain(|(r, _, _)| *r != id);
            p.push((id, to, turn));
        });
        let list = self.0;
        set_timeout(
            move || {
                let _ = list.try_update(|p| p.retain(|(r, _, t)| !(*r == id && *t == turn)));
            },
            std::time::Duration::from_secs(4),
        );
    }
    fn moved(self, id: Ref, to: TaskStatus) {
        self.add(id, to);
        ws(WsAct::TaskMove(id, to));
    }
    fn toggled(self, id: Ref, done: bool) {
        self.add(
            id,
            if done {
                TaskStatus::Todo
            } else {
                TaskStatus::Done
            },
        );
        ws(WsAct::TaskToggle(id));
    }
}

/// The frame's columns with the pending moves applied, in column order.
fn with_pending(
    columns: &[qv_ui_api::TaskColumn],
    pending: &[(Ref, TaskStatus, u64)],
) -> Vec<qv_ui_api::TaskColumn> {
    let mut out: Vec<qv_ui_api::TaskColumn> = columns
        .iter()
        .map(|c| qv_ui_api::TaskColumn {
            status: c.status,
            label: c.label.clone(),
            cards: Vec::new(),
        })
        .collect();
    for col in columns {
        for card in &col.cards {
            let to = pending
                .iter()
                .find(|(r, _, _)| *r == card.id)
                .map_or(col.status, |(_, s, _)| *s);
            if let Some(target) = out.iter_mut().find(|c| c.status == to) {
                target.cards.push(card.clone());
            }
        }
    }
    for col in &mut out {
        // The frame's order (due date, then title) for moved cards too.
        col.cards.sort_by(|a, b| {
            (a.due.is_none(), a.due.clone(), a.title.to_lowercase()).cmp(&(
                b.due.is_none(),
                b.due.clone(),
                b.title.to_lowercase(),
            ))
        });
    }
    out
}

/// The column under a point, by its `data-col`.
fn column_at(x: f64, y: f64) -> Option<TaskStatus> {
    let doc = document();
    let el = doc.element_from_point(x as f32, y as f32)?;
    let col = match el.closest("[data-col]").ok()? {
        Some(col) => col,
        // In the board's margin (where a drag at a screen edge often is):
        // the nearest visible column.
        None => {
            el.closest(".task-cols").ok()??;
            let cols = doc.query_selector_all("[data-col]").ok()?;
            let mut best: Option<(f64, web_sys::Element)> = None;
            for i in 0..cols.length() {
                let Some(c) = cols
                    .item(i)
                    .and_then(|n| n.dyn_into::<web_sys::Element>().ok())
                else {
                    continue;
                };
                let r = c.get_bounding_client_rect();
                let far = (r.left() - x).max(x - r.right()).max(0.0);
                if r.width() > 0.0 && best.as_ref().is_none_or(|(d, _)| far < *d) {
                    best = Some((far, c));
                }
            }
            best?.1
        }
    };
    status_from(&col.get_attribute("data-col")?)
}

/// Px from a scroll area's edge where a drag starts scrolling it.
const EDGE: f64 = 56.0;
/// Px per frame at the very edge.
const EDGE_SPEED: f64 = 16.0;

/// The scroll step for a pointer at `at` in `[lo, hi]`: faster nearer the edge.
fn edge_step(at: f64, lo: f64, hi: f64) -> f64 {
    let edge = EDGE.min((hi - lo) / 3.0);
    if edge <= 0.0 {
        0.0
    } else if at < lo + edge {
        -EDGE_SPEED * ((lo + edge - at) / edge).min(1.0)
    } else if at > hi - edge {
        EDGE_SPEED * ((at - (hi - edge)) / edge).min(1.0)
    } else {
        0.0
    }
}

/// While a drag lasts, scrolls the columns (phone) sideways and the column
/// under the pointer up or down when the pointer is near their edges, once
/// per frame: a still finger at the edge keeps scrolling.
fn edge_scroll(drag: RwSignal<Option<Drag>>, over: RwSignal<Option<TaskStatus>>) {
    request_animation_frame(move || {
        let Some(Some(d)) = drag.try_get_untracked() else {
            return;
        };
        if !d.live {
            return;
        }
        let doc = document();
        let mut moved = false;
        if let Ok(Some(cols)) = doc.query_selector(".task-cols")
            && cols.scroll_width() > cols.client_width()
        {
            let r = cols.get_bounding_client_rect();
            let step = edge_step(d.x, r.left(), r.right());
            if step != 0.0 {
                let before = cols.scroll_left();
                cols.set_scroll_left(before + step.round() as i32);
                moved |= cols.scroll_left() != before;
            }
        }
        if let Some(list) = doc
            .element_from_point(d.x as f32, d.y as f32)
            .and_then(|e| e.closest("[data-col]").ok().flatten())
            .and_then(|c| c.query_selector(".task-cards").ok().flatten())
            && list.scroll_height() > list.client_height()
        {
            let r = list.get_bounding_client_rect();
            let step = edge_step(d.y, r.top(), r.bottom());
            if step != 0.0 {
                let before = list.scroll_top();
                list.set_scroll_top(before + step.round() as i32);
                moved |= list.scroll_top() != before;
            }
        }
        if moved {
            let _ = over.try_set(column_at(d.x, d.y));
        }
        edge_scroll(drag, over);
    });
}

/// A drag in progress.
#[derive(Clone)]
struct Drag {
    card: Ref,
    from: TaskStatus,
    x: f64,
    y: f64,
    /// Moving (past the threshold, or after a touch hold).
    live: bool,
    touch: bool,
    /// Pointer offset inside the card, for the ghost.
    dx: f64,
    dy: f64,
    width: f64,
    title: String,
}

/// The Tasks page.
pub(crate) fn tasks(body: Memo<Option<PageBody>>, busy: Memo<bool>) -> impl IntoView {
    let t = Memo::new(move |_| {
        body.with(|b| match b {
            Some(PageBody::Tasks(t)) => Some((**t).clone()),
            _ => None,
        })
    });
    let get = move |f: fn(&Tasks) -> String| {
        Signal::derive(move || t.with(|t| t.as_ref().map(f).unwrap_or_default()))
    };
    let draft = get(|t| t.draft.to_string());
    let query = get(|t| t.query.to_string());
    let chips =
        Memo::new(move |_| t.with(|t| t.as_ref().map(|t| t.chips.clone()).unwrap_or_default()));
    let framed =
        Memo::new(move |_| t.with(|t| t.as_ref().map(|t| t.columns.clone()).unwrap_or_default()));
    let pending = Pending(RwSignal::new(Vec::new()));
    // A pending move ends once the frame shows the card where it went.
    Effect::new(move |_| {
        framed.with(|cols| {
            pending.0.update(|p| {
                p.retain(|(r, to, _)| {
                    !cols
                        .iter()
                        .any(|c| c.status == *to && c.cards.iter().any(|card| card.id == *r))
                })
            });
        });
    });
    let columns = Memo::new(move |_| framed.with(|c| pending.0.with(|p| with_pending(c, p))));
    let more = Memo::new(move |_| t.with(|t| t.as_ref().is_some_and(|t| t.more)));
    let loading = Memo::new(move |_| t.with(|t| t.as_ref().is_some_and(|t| t.loading)));
    let error = Memo::new(move |_| t.with(|t| t.as_ref().and_then(|t| t.error.clone())));
    let form = Memo::new(move |_| t.with(|t| t.as_ref().and_then(|t| t.form.clone())));
    // Only opening and closing remount the sheet.
    let form_open = Memo::new(move |_| form.with(Option::is_some));
    let total =
        Memo::new(move |_| columns.with(|c| c.iter().map(|c| c.cards.len()).sum::<usize>()));
    let menu = RwSignal::new(None::<Ref>);
    let drag = RwSignal::new(None::<Drag>);
    let over = RwSignal::new(None::<TaskStatus>);
    let hold = StoredValue::new(0u64);
    // A drag near an edge scrolls the board (one loop per drag).
    let live = Memo::new(move |_| drag.with(|d| d.as_ref().is_some_and(|d| d.live)));
    Effect::new(move |_| {
        if live.get() {
            edge_scroll(drag, over);
        }
    });
    let add = move || ws(WsAct::TaskAdd);
    let now = minute_clock();
    view! {
        <div class="tasks">
            <div class="tasks-head">
                <h1><Svg icon=Icon::Tasks/>"Tasks"</h1>
                <span class="count">{move || match total.get() { 0 => String::new(), 1 => "1 task".to_owned(), n => format!("{n} tasks") }}</span>
                <div class="sp"></div>
                <label class="filter tasks-search">
                    <Svg icon=Icon::Search/>
                    <Input field=WsField::TaskQuery label="Find a task" kind=Kind::Line bare=true value=query placeholder="Find a task"/>
                </label>
            </div>
            // Colour filters, once a task has a colour.
            <Show when=move || chips.with(|c| c.len() > 1)>
                <div class="subgroups task-chips" role="group" aria-label="Colors">
                    {move || chips.get().into_iter().map(|c| {
                        let colour = c.colour;
                        let class = match (colour, c.on) {
                            (Some(n), true) => format!("chip on {}", crate::editor::hue_class(n)),
                            (Some(n), false) => format!("chip {}", crate::editor::hue_class(n)),
                            (None, true) => "chip on".to_owned(),
                            (None, false) => "chip".to_owned(),
                        };
                        view! {
                            <button class=class aria-pressed=if c.on { "true" } else { "false" }
                                disabled=move || busy.get() on:click=move |_| ws(WsAct::TaskFilter(if c.on { None } else { colour }))>
                                {colour.is_some().then(|| view! { <span class="dot"></span> })}
                                {colour.map_or("All", colour_name)}
                                <span class="n">{c.count.to_string()}</span>
                            </button>
                        }
                    }).collect_view()}
                </div>
            </Show>
            <form class="task-add" on:submit=move |e: web_sys::SubmitEvent| { e.prevent_default(); add(); }>
                <Svg icon=Icon::Plus/>
                <Input field=WsField::TaskNew label="Add a task" kind=Kind::Line bare=true value=draft placeholder="Add a task, then press Enter"/>
                <button type="submit" class="btn primary" id="task-add" disabled=move || busy.get() || draft.get().trim().is_empty()>"Add"</button>
            </form>
            {move || error.get().map(|e| view! { <p class="banner warn">{e}</p> })}
            <Show when=move || more.get()>
                <p class="banner warn">"There are more than 2,000 tasks. The board shows the first 2,000 by title."</p>
            </Show>
            <div class=move || if drag.with(|d| d.as_ref().is_some_and(|d| d.live)) { "task-cols dragging" } else { "task-cols" }>
                {move || columns.get().into_iter().map(|col| {
                    let status = col.status;
                    let cls = status_class(status);
                    let count = col.cards.len();
                    view! {
                        <section class=move || if over.get() == Some(status) && drag.with(|d| d.as_ref().is_some_and(|d| d.live && d.from != status)) { format!("task-col {cls} over") } else { format!("task-col {cls}") }
                            data-col=cls aria-label=status_label(status)>
                            <header>
                                <span class="cdot"></span><b>{col.label.clone()}</b><span class="count">{count.to_string()}</span>
                                // Done tasks go to the trash together, with one Undo (0016 §3.3).
                                {(status == TaskStatus::Done && count > 0).then(|| view! {
                                    <button class="btn subtle task-clear" id="task-clear-done" title="Move the done tasks shown to the trash"
                                        disabled=move || busy.get() on:click=move |_| ws(WsAct::TaskClearDone)>
                                        <Svg icon=Icon::Trash/>"Clear"
                                    </button>
                                })}
                            </header>
                            <div class="task-cards">
                                {col.cards.into_iter().map(|card| card_view(card, status, Ctl { busy, menu, drag, over, hold, pending, now })).collect_view()}
                                {(count == 0).then(|| view! {
                                    <p class="task-empty">{move || if loading.get() { "Loading…" } else { match status {
                                        TaskStatus::Todo => "Nothing to do. Add a task above.",
                                        TaskStatus::Doing => "Drag a task here when you start it.",
                                        TaskStatus::Done => "Finished tasks land here.",
                                    } }}</p>
                                })}
                            </div>
                        </section>
                    }
                }).collect_view()}
            </div>
            {move || drag.get().filter(|d| d.live).map(ghost)}
            {move || form_open.get().then(|| form_view(form, busy, now))}
        </div>
    }
}

/// The card that follows the pointer while dragging. Positioned through
/// the CSSOM (the CSP refuses inline style attributes).
fn ghost(d: Drag) -> impl IntoView {
    let node = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| {
        if let Some(el) = node.get() {
            let el: &web_sys::HtmlElement = &el;
            let style = web_sys::HtmlElement::style(el);
            let _ = style.set_property("width", &format!("{}px", d.width));
            let _ = style.set_property(
                "transform",
                &format!("translate({}px,{}px) rotate(2deg)", d.x - d.dx, d.y - d.dy),
            );
        }
    });
    view! { <div class="task-ghost" node_ref=node aria-hidden="true"><b>{d.title.clone()}</b></div> }
}

/// The board's shared page state, for the cards.
#[derive(Clone, Copy)]
struct Ctl {
    busy: Memo<bool>,
    menu: RwSignal<Option<Ref>>,
    drag: RwSignal<Option<Drag>>,
    over: RwSignal<Option<TaskStatus>>,
    hold: StoredValue<u64>,
    pending: Pending,
    now: RwSignal<f64>,
}

fn card_view(card: TaskCard, status: TaskStatus, ctl: Ctl) -> impl IntoView {
    let Ctl {
        busy,
        menu,
        drag,
        over,
        hold,
        pending,
        now,
    } = ctl;
    let id = card.id;
    let done = status == TaskStatus::Done;
    let title = card.title.to_string();
    let due = card.due.clone().map(|d| due_label(&d, done));
    let link = card.link.clone();
    // How long in this column, or when it was done (0016 §3.4).
    let since = card.since.map(|at| {
        let hint = if done {
            format!("Completed {}", local_time(at))
        } else {
            format!("In {} since {}", status_label(status), local_time(at))
        };
        // The tooltip has the full sentence.
        let text = move || {
            if done {
                let day = local_date(at);
                if day == today() {
                    "Done today".to_owned()
                } else {
                    format!("Done {}", short_date(&day))
                }
            } else {
                // The clock and the time, as other boards show it: "3h".
                short_span(span(at, now.get()))
            }
        };
        let icon = if done { Icon::Check } else { Icon::Clock };
        view! { <span class="task-time" title=hint.clone() aria-label=hint><Svg icon=icon/>{text}</span> }
    });
    let start = {
        let title = title.clone();
        move |e: web_sys::PointerEvent| {
            if busy.get_untracked() || e.button() != 0 {
                return;
            }
            // Controls inside the card keep their own clicks, the menu's
            // backdrop too: a tap that closes the menu never opens the task.
            let target = e
                .target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok());
            if target
                .as_ref()
                .and_then(|t| {
                    t.closest("button.check, .task-link, .pop-anchor")
                        .ok()
                        .flatten()
                })
                .is_some()
            {
                return;
            }
            let Some(el) = e
                .current_target()
                .and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok())
            else {
                return;
            };
            let r = el.get_bounding_client_rect();
            let touch = e.pointer_type() == "touch";
            drag.set(Some(Drag {
                card: id,
                from: status,
                x: f64::from(e.client_x()),
                y: f64::from(e.client_y()),
                live: false,
                touch,
                dx: f64::from(e.client_x()) - r.left(),
                dy: f64::from(e.client_y()) - r.top(),
                width: r.width(),
                title: title.clone(),
            }));
            if touch {
                // A touch drag starts after a still hold, so scrolling works.
                hold.update_value(|h| *h = h.wrapping_add(1));
                let mine = hold.get_value();
                set_timeout(
                    move || {
                        if hold.try_get_value() == Some(mine) {
                            let _ = drag.try_update(|d| {
                                if let Some(d) = d.as_mut().filter(|d| d.card == id) {
                                    d.live = true;
                                }
                            });
                        }
                    },
                    std::time::Duration::from_millis(400),
                );
            } else {
                let _ = el.set_pointer_capture(e.pointer_id());
            }
        }
    };
    let moved = move |e: web_sys::PointerEvent| {
        let Some(mut d) = drag.get_untracked().filter(|d| d.card == id) else {
            return;
        };
        let (x, y) = (f64::from(e.client_x()), f64::from(e.client_y()));
        if !d.live {
            let far = (x - d.x).hypot(y - d.y) > if d.touch { 8.0 } else { 6.0 };
            if !far {
                return;
            }
            if d.touch {
                // Moved before the hold: a scroll, not a drag.
                hold.update_value(|h| *h = h.wrapping_add(1));
                drag.set(None);
                return;
            }
            d.live = true;
        }
        e.prevent_default();
        d.x = x;
        d.y = y;
        over.set(column_at(x, y));
        drag.set(Some(d));
    };
    let ended = move |e: web_sys::PointerEvent| {
        hold.update_value(|h| *h = h.wrapping_add(1));
        let Some(d) = drag.get_untracked().filter(|d| d.card == id) else {
            return;
        };
        drag.set(None);
        over.set(None);
        if d.live {
            if let Some(to) = column_at(f64::from(e.client_x()), f64::from(e.client_y()))
                && to != d.from
            {
                pending.moved(id, to);
            }
        } else if e.pointer_type() != "touch"
            || (f64::from(e.client_x()) - d.x).hypot(f64::from(e.client_y()) - d.y) < 8.0
        {
            ws(WsAct::TaskOpen(id));
        }
    };
    let cancel = move |_: web_sys::PointerEvent| {
        hold.update_value(|h| *h = h.wrapping_add(1));
        if drag.get_untracked().is_some_and(|d| d.card == id) {
            drag.set(None);
            over.set(None);
        }
    };
    let key = move |e: web_sys::KeyboardEvent| {
        if matches!(e.key().as_str(), "Enter" | " ") && !busy.get_untracked() {
            e.prevent_default();
            ws(WsAct::TaskOpen(id));
        }
    };
    let dragging = move || drag.with(|d| d.as_ref().is_some_and(|d| d.card == id && d.live));
    let colour = card.colour;
    let class = format!(
        "task-card{}{}",
        colour.map_or(String::new(), |n| format!(
            " labelled {}",
            crate::editor::hue_class(n)
        )),
        if card.conflict { " conflict" } else { "" }
    );
    view! {
        <div class=move || if dragging() { format!("{class} lifted") } else { class.clone() }
            role="button" tabindex="0" aria-label=format!("{title}, {}", status_label(status))
            on:pointerdown=start on:pointermove=moved on:pointerup=ended on:pointercancel=cancel
            on:touchmove=move |e: web_sys::TouchEvent| { if dragging() { e.prevent_default(); } }
            on:contextmenu=move |e: web_sys::MouseEvent| {
                e.prevent_default();
                // A touch hold drags (the card's ⋯ keeps the menu); a
                // right-click opens the menu.
                let touch = drag.with_untracked(|d| d.as_ref().is_some_and(|d| d.touch))
                    || e.dyn_ref::<web_sys::PointerEvent>().is_some_and(|p| p.pointer_type() == "touch");
                if !touch {
                    menu.set(Some(id));
                }
            }
            on:keydown=key>
            <button class=if done { "check on" } else { "check" } aria-label=if done { "Mark as not done" } else { "Mark as done" }
                disabled=move || busy.get() on:click=move |_| pending.toggled(id, done)>
                <Svg icon=Icon::Check/>
            </button>
            <div class="task-body">
                <b class="task-title">{title.clone()}</b>
                {(due.is_some() || link.is_some() || card.conflict || since.is_some()).then(|| view! {
                    <span class="task-meta">
                        {due.clone().map(|(c, t)| view! { <span class=c><Svg icon=Icon::Calendar/>{t}</span> })}
                        {since}
                        {link.clone().map(|l| {
                            let to = l.id;
                            view! {
                                <button class=format!("task-link {}", l.hue) title="Open in Vault" disabled=move || busy.get()
                                    on:click=move |_| ui().act(Act::Go(Screen::Entry(to)))>
                                    <span class="dot"></span>{l.title.to_string()}
                                </button>
                            }
                        })}
                        {card.conflict.then(|| view! { <span class="badge">"Conflict"</span> })}
                    </span>
                })}
            </div>
            <div class="pop-anchor" on:keydown=|e: web_sys::KeyboardEvent| {
                // Enter or Space on a menu item is the item's, not the card's.
                if matches!(e.key().as_str(), "Enter" | " ") { e.stop_propagation(); }
            }>
                <button class="task-more icon-btn" aria-label="Task menu" aria-haspopup="menu" disabled=move || busy.get()
                    on:click=move |_| menu.update(|m| *m = if *m == Some(id) { None } else { Some(id) })>
                    <Svg icon=Icon::More/>
                </button>
                <Show when=move || menu.get() == Some(id)>
                    <button class="pop-scrim" aria-label="Close menu" tabindex="-1" on:click=move |_| menu.set(None)></button>
                    <div class="menu pop task-menu" role="menu">
                        <div class="label">"COLOR"</div>
                        {swatch_row(move || colour, busy, move |c| { menu.set(None); ws(WsAct::TaskColour(id, c)); })}
                        <hr/>
                        {[TaskStatus::Todo, TaskStatus::Doing, TaskStatus::Done].into_iter().filter(|s| *s != status).map(|to| view! {
                            <button class="mi" role="menuitem" on:click=move |_| { menu.set(None); pending.moved(id, to); }>
                                <Svg icon=Icon::Right/>{format!("Move to {}", status_label(to))}
                            </button>
                        }).collect_view()}
                        <button class="mi" role="menuitem" on:click=move |_| { menu.set(None); ws(WsAct::TaskOpen(id)); }><Svg icon=Icon::Edit/>"Details"</button>
                        <hr/>
                        // A copy in any column, this one too (0016 §3.3).
                        <div class="label">"DUPLICATE TO"</div>
                        <div class="task-dup" role="group" aria-label="Duplicate to">
                            {[TaskStatus::Todo, TaskStatus::Doing, TaskStatus::Done].into_iter().map(|to| view! {
                                <button class="btn subtle" role="menuitem" aria-label=format!("Duplicate to {}", status_label(to))
                                    on:click=move |_| { menu.set(None); ws(WsAct::TaskDuplicate(id, to)); }>
                                    <Svg icon=Icon::Copy/>{status_label(to)}
                                </button>
                            }).collect_view()}
                        </div>
                        <hr/>
                        <button class="mi danger" role="menuitem" on:click=move |_| { menu.set(None); ws(WsAct::Delete(qv_ui_api::ItemRef::Entry(id))); }><Svg icon=Icon::Trash/>"Move to the trash"</button>
                    </div>
                </Show>
            </div>
        </div>
    }
}

/// The details sheet, mounted once while the form is open: its fields
/// follow the frame without remounting, so typing keeps focus. Typing goes
/// to Rust as it happens; Save writes it.
fn form_view(form: Memo<Option<TaskForm>>, busy: Memo<bool>, now: RwSignal<f64>) -> impl IntoView {
    let title = Signal::derive(move || {
        form.with(|f| f.as_ref().map(|f| f.title.to_string()).unwrap_or_default())
    });
    let notes = Signal::derive(move || {
        form.with(|f| f.as_ref().map(|f| f.notes.to_string()).unwrap_or_default())
    });
    let status =
        Memo::new(move |_| form.with(|f| f.as_ref().map_or(TaskStatus::Todo, |f| f.status)));
    let due =
        Memo::new(move |_| form.with(|f| f.as_ref().map(|f| f.due.clone()).unwrap_or_default()));
    let link = Memo::new(move |_| form.with(|f| f.as_ref().and_then(|f| f.link.clone())));
    let colour = Memo::new(move |_| form.with(|f| f.as_ref().and_then(|f| f.colour)));
    let times = Memo::new(move |_| {
        form.with(|f| {
            f.as_ref()
                .and_then(|f| Some((f.created?, f.started, f.since, f.saved?)))
        })
    });
    let new = form.with_untracked(|f| f.as_ref().is_some_and(|f| f.new));
    if new {
        crate::focus_soon("task-title");
    }
    // The date input follows Rust unless it is what was just picked.
    let date = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        let v = due.get();
        if let Some(el) = date.get()
            && el.value() != v
        {
            el.set_value(&v);
        }
    });
    view! {
        <div class="layer">
            <button class="scrim" aria-label="Cancel" on:click=move |_| ui().act(Act::Back)></button>
            <div class="dialog task-sheet" role="dialog" aria-modal="true" aria-label=if new { "New task" } else { "Task details" }
                on:keydown=move |e: web_sys::KeyboardEvent| { if e.key() == "Escape" { e.stop_propagation(); ui().act(Act::Back); } }>
                <h3>{if new { "New task" } else { "Task" }}</h3>
                <Input field=WsField::TaskTitle label="Title" kind=Kind::Line value=title placeholder="What needs doing?"/>
                <div class="field">
                    <label>"Status"</label>
                    <div class="seg" role="group" aria-label="Status">
                        {[TaskStatus::Todo, TaskStatus::Doing, TaskStatus::Done].into_iter().map(|s| view! {
                            <button class=move || if status.get() == s { "on" } else { "" } aria-pressed=move || if status.get() == s { "true" } else { "false" }
                                disabled=move || busy.get() on:click=move |_| ws(WsAct::TaskSetStatus(s))>{status_label(s)}</button>
                        }).collect_view()}
                    </div>
                </div>
                <div class="field">
                    <label for="task-due">"Due date"</label>
                    <div class="due-row">
                        <input id="task-due" node_ref=date type="date" prop:value=due.get_untracked() disabled=move || busy.get()
                            on:change=move |e| ui().input(Field::Ws(WsField::TaskDue), &event_target_value(&e))/>
                        <Show when=move || !due.get().is_empty()>
                            <button class="btn subtle" on:click=move |_| {
                                if let Some(el) = date.get_untracked() {
                                    el.set_value("");
                                }
                                ui().input(Field::Ws(WsField::TaskDue), "");
                            }>"No date"</button>
                        </Show>
                    </div>
                </div>
                <div class="field">
                    <label>"Color"</label>
                    {swatch_row(move || colour.get(), busy, |c| ws(WsAct::TaskSetColour(c)))}
                </div>
                <Input field=WsField::TaskNotes label="Details" kind=Kind::Multi value=notes placeholder="Optional"/>
                // The saved task's times (0016 §3.4).
                {move || times.get().map(|(created, started, since, saved)| view! {
                    <div class="field">
                        <label>"Time"</label>
                        <dl class="task-times">
                            <dt>"Created"</dt><dd>{local_time(created)}</dd>
                            {started.map(|t| view! { <dt>"Started"</dt><dd>{local_time(t)}</dd> })}
                            {match (saved, since) {
                                (TaskStatus::Done, Some(done)) => {
                                    let took = long_span(span(started.unwrap_or(created), done as f64));
                                    view! { <dt>"Completed"</dt><dd>{format!("{} · took {took}", local_time(done))}</dd> }.into_any()
                                }
                                (_, Some(at)) => view! {
                                    <dt>{format!("In {}", status_label(saved))}</dt>
                                    <dd>{move || format!("for {} · since {}", long_span(span(at, now.get())), local_time(at))}</dd>
                                }.into_any(),
                                (_, None) => ().into_any(),
                            }}
                        </dl>
                    </div>
                })}
                {move || link.get().map(|l| {
                    let to = l.id;
                    view! {
                        <div class="field">
                            <label>"Linked item"</label>
                            <div class="link-row">
                                <button class=format!("chip {}", l.hue) title="Open in Vault" on:click=move |_| ui().act(Act::Go(Screen::Entry(to)))>
                                    <span class="dot"></span>{l.title.to_string()}
                                </button>
                                <button class="link" disabled=move || busy.get() on:click=move |_| ws(WsAct::TaskUnlink)>"Unlink"</button>
                            </div>
                        </div>
                    }
                })}
                <div class="actions">
                    {(!new).then(|| view! {
                        <button class="btn danger subtle left" disabled=move || busy.get() on:click=move |_| ws(WsAct::TaskDelete)><Svg icon=Icon::Trash/>"Delete"</button>
                    })}
                    <button class="btn subtle" on:click=move |_| ui().act(Act::Back)>"Cancel"</button>
                    <button class="btn primary" id="task-save" disabled=move || busy.get() on:click=move |_| ws(WsAct::TaskSave)>"Save"</button>
                </div>
            </div>
        </div>
    }
}
