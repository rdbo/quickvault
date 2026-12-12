// SPDX-License-Identifier: AGPL-3.0-or-later

//! The Canvas space (0016 §4): the board list and the whiteboard. The
//! backend holds the board's scene; this page draws it as SVG, keeps only
//! what a gesture needs (the stroke being drawn, the selection, the view's
//! pan and zoom) and sends one operation per change. Until a frame counts an
//! operation (`ops`), the page shows its own result, so nothing flickers.
//! Positions are SVG attributes and classes: the CSP refuses inline styles.
use crate::icons::{Icon, Svg};
use crate::input::{Input, Kind as InputKind};
use crate::ui;
use leptos::prelude::*;
use qv_ui_api::{
    Act, BoardElement, BoardOp, BoardRow, Boards, ElementKind, PageBody, Ref, Screen, WsAct,
    WsField, Z,
};
use std::collections::HashMap;
use wasm_bindgen::JsCast;

fn ws(a: WsAct) {
    ui().act(Act::Ws(a));
}

// ===== The board list =====

/// The board list.
pub(crate) fn boards(body: Memo<Option<PageBody>>, busy: Memo<bool>) -> impl IntoView {
    let b = Memo::new(move |_| {
        body.with(|b| match b {
            Some(PageBody::Boards(b)) => Some(b.clone()),
            _ => None,
        })
    });
    let get = move |f: fn(&Boards) -> String| {
        Signal::derive(move || b.with(|b| b.as_ref().map(f).unwrap_or_default()))
    };
    let query = get(|b| b.query.to_string());
    let name = get(|b| b.name.to_string());
    let rows =
        Memo::new(move |_| b.with(|b| b.as_ref().map(|b| b.rows.clone()).unwrap_or_default()));
    let more = Memo::new(move |_| b.with(|b| b.as_ref().is_some_and(|b| b.more)));
    let loading = Memo::new(move |_| b.with(|b| b.as_ref().is_some_and(|b| b.loading)));
    let error = Memo::new(move |_| b.with(|b| b.as_ref().and_then(|b| b.error.clone())));
    let menu = RwSignal::new(None::<qv_ui_api::Ref>);
    view! {
        <div class="boards">
            <div class="tasks-head">
                <h1><Svg icon=Icon::Canvas/>"Canvas"</h1>
                <div class="sp"></div>
                <label class="filter tasks-search">
                    <Svg icon=Icon::Search/>
                    <Input field=WsField::BoardQuery label="Find a board" kind=InputKind::Line bare=true value=query placeholder="Find a board"/>
                </label>
            </div>
            <form class="task-add" on:submit=move |e: web_sys::SubmitEvent| { e.prevent_default(); ws(WsAct::BoardNew); }>
                <Svg icon=Icon::Plus/>
                <Input field=WsField::BoardName label="New board" kind=InputKind::Line bare=true value=name placeholder="Name a new board, then press Enter"/>
                <button type="submit" class="btn primary" id="board-new" disabled=move || busy.get()>"New board"</button>
            </form>
            {move || error.get().map(|e| view! { <p class="banner warn">{e}</p> })}
            <Show when=move || more.get()>
                <p class="banner warn">"There are more than 1,000 boards. The list shows the first 1,000 by name."</p>
            </Show>
            <div class="board-grid">
                {move || {
                    let rows = rows.get();
                    if rows.is_empty() {
                        return view! {
                            <div class="board-empty">
                                <Svg icon=Icon::Canvas large=true/>
                                <p>{if loading.get() { "Loading…" } else { "No boards yet. Name one above to start drawing." }}</p>
                            </div>
                        }.into_any();
                    }
                    rows.into_iter().map(|r| board_card(r, busy, menu)).collect_view().into_any()
                }}
            </div>
        </div>
    }
}

fn board_card(
    r: BoardRow,
    busy: Memo<bool>,
    menu: RwSignal<Option<qv_ui_api::Ref>>,
) -> impl IntoView {
    let id = r.id;
    view! {
        <div class=format!("board-card {}", r.hue)>
            <button class="board-open" aria-label=format!("Open {}", r.title.as_str()) disabled=move || busy.get()
                on:click=move |_| ui().act(Act::Go(Screen::Board(id)))>
                <span class="board-thumb" aria-hidden="true"><Svg icon=Icon::Canvas/></span>
                <b>{r.title.to_string()}</b>
                <small>{format!("Changed {}", r.modified)}{r.conflict.then_some(" · conflict")}</small>
            </button>
            <div class="pop-anchor">
                <button class="icon-btn task-more" aria-label="Board menu" aria-haspopup="menu" disabled=move || busy.get()
                    on:click=move |_| menu.update(|m| *m = if *m == Some(id) { None } else { Some(id) })>
                    <Svg icon=Icon::More/>
                </button>
                <Show when=move || menu.get() == Some(id)>
                    <button class="pop-scrim" aria-label="Close menu" tabindex="-1" on:click=move |_| menu.set(None)></button>
                    <div class="menu pop task-menu" role="menu">
                        <button class="mi" role="menuitem" on:click=move |_| { menu.set(None); ui().act(Act::Go(Screen::Board(id))); }><Svg icon=Icon::Edit/>"Open"</button>
                        <hr/>
                        <button class="mi danger" role="menuitem" on:click=move |_| { menu.set(None); ws(WsAct::Delete(qv_ui_api::ItemRef::Entry(id))); }><Svg icon=Icon::Trash/>"Move to the trash"</button>
                    </div>
                </Show>
            </div>
        </div>
    }
}

// ===== Geometry =====

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tool {
    Select,
    Hand,
    Pen,
    Rect,
    Ellipse,
    Diamond,
    Line,
    Arrow,
    Text,
    Eraser,
}

impl Tool {
    const ALL: [(Self, Icon, &'static str, &'static str); 10] = [
        (Self::Select, Icon::Cursor, "Select", "V"),
        (Self::Hand, Icon::Hand, "Pan", "H"),
        (Self::Pen, Icon::Pen, "Pen", "P"),
        (Self::Rect, Icon::Square, "Rectangle", "R"),
        (Self::Ellipse, Icon::Circle, "Ellipse", "O"),
        (Self::Diamond, Icon::Diamond, "Diamond", "D"),
        (Self::Line, Icon::Line, "Line", "L"),
        (Self::Arrow, Icon::Arrow, "Arrow", "A"),
        (Self::Text, Icon::Text, "Text", "T"),
        (Self::Eraser, Icon::Eraser, "Eraser", "E"),
    ];
    fn kind(self) -> Option<ElementKind> {
        Some(match self {
            Self::Pen => ElementKind::Pen,
            Self::Rect => ElementKind::Rect,
            Self::Ellipse => ElementKind::Ellipse,
            Self::Diamond => ElementKind::Diamond,
            Self::Line => ElementKind::Line,
            Self::Arrow => ElementKind::Arrow,
            Self::Text => ElementKind::Text,
            _ => return None,
        })
    }
    fn draws(self) -> bool {
        !matches!(self, Self::Select | Self::Hand)
    }
}

const COLOURS: [&str; 8] = [
    "Ink", "Red", "Orange", "Yellow", "Green", "Teal", "Blue", "Violet",
];
const MAX_COORD: f64 = 1_000_000.0;
/// The view a board opens at the first time: 100%, the origin near the corner.
const HOME: (f64, f64, f64) = (40.0, 40.0, 1.0);
/// The page's own stroke limit, below the format's 4,096 points so one
/// operation stays well under the 64 KiB request limit.
const PAGE_POINTS: usize = 1000;

fn clamp(v: f64) -> i32 {
    v.round().clamp(-MAX_COORD, MAX_COORD) as i32
}

/// Points of a stroke as pairs.
fn pairs(points: &[i32]) -> Vec<(f64, f64)> {
    points
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[x, y]| (f64::from(*x), f64::from(*y)))
        .collect()
}

/// A stroke drawn smooth: quadratic curves through the midpoints.
fn stroke_path(points: &[(f64, f64)]) -> String {
    use std::fmt::Write as _;
    let mut d = String::with_capacity(points.len() * 16);
    let Some(&(x0, y0)) = points.first() else {
        return d;
    };
    let _ = write!(d, "M{x0:.1} {y0:.1}");
    if points.len() == 1 {
        let _ = write!(d, "L{:.1} {:.1}", x0 + 0.1, y0);
        return d;
    }
    for i in 1..points.len() - 1 {
        let (b, c) = (points[i], points[i + 1]);
        let _ = write!(
            d,
            "Q{:.1} {:.1} {:.1} {:.1}",
            b.0,
            b.1,
            (b.0 + c.0) / 2.0,
            (b.1 + c.1) / 2.0
        );
    }
    let last = points[points.len() - 1];
    let _ = write!(d, "L{:.1} {:.1}", last.0, last.1);
    d
}

/// Samples along the smooth curve of `stroke_path`, about `step` apart and
/// at most `MAX_SAMPLES` in all.
fn sample_curve(points: &[(f64, f64)]) -> Vec<(f64, f64)> {
    const MAX_SAMPLES: f64 = 1200.0;
    let mid = |a: (f64, f64), b: (f64, f64)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    // The curve's pieces as quadratics (start, control, end); the last one
    // is straight.
    let mut pieces = Vec::with_capacity(points.len());
    let mut from = points[0];
    for i in 1..points.len() - 1 {
        let to = mid(points[i], points[i + 1]);
        pieces.push((from, points[i], to));
        from = to;
    }
    let last = points[points.len() - 1];
    pieces.push((from, mid(from, last), last));
    let length: f64 = points
        .windows(2)
        .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
        .sum();
    let step = (length / MAX_SAMPLES).max(2.0);
    let mut out = vec![points[0]];
    for (a, c, b) in pieces {
        let n = (((a.0 - c.0).hypot(a.1 - c.1) + (c.0 - b.0).hypot(c.1 - b.1)) / step)
            .ceil()
            .max(1.0);
        for k in 1..=n as usize {
            let t = k as f64 / n;
            let u = 1.0 - t;
            out.push((
                u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0,
                u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1,
            ));
        }
    }
    out
}

/// A pen stroke as a filled outline, like ink: round ends, thinner where it
/// starts and ends. `size` is the full width in board units.
fn ink_outline(points: &[(f64, f64)], size: f64) -> String {
    use std::fmt::Write as _;
    let mut d = String::new();
    let r = size / 2.0;
    let Some(&(x0, y0)) = points.first() else {
        return d;
    };
    let pts = if points.len() > 1 {
        sample_curve(points)
    } else {
        Vec::new()
    };
    let length: f64 = pts
        .windows(2)
        .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
        .sum();
    if pts.len() < 2 || length < size * 0.5 {
        // A dot.
        let _ = write!(
            d,
            "M{:.1} {y0:.1}a{r:.2} {r:.2} 0 1 0 {:.2} 0a{r:.2} {r:.2} 0 1 0 {:.2} 0Z",
            x0 - r,
            size,
            -size
        );
        return d;
    }
    // Half-widths along the stroke: eased in over the start, out over the end.
    let ease = |t: f64| {
        let t = t.clamp(0.0, 1.0);
        t * (2.0 - t)
    };
    let (taper_in, taper_out) = (
        (length * 0.2).min(size * 5.0),
        (length * 0.3).min(size * 8.0),
    );
    let mut walked = 0.0;
    let mut left = Vec::with_capacity(pts.len());
    let mut right = Vec::with_capacity(pts.len());
    for i in 0..pts.len() {
        if i > 0 {
            walked += (pts[i].0 - pts[i - 1].0).hypot(pts[i].1 - pts[i - 1].1);
        }
        let (a, b) = (pts[i.saturating_sub(1)], pts[(i + 1).min(pts.len() - 1)]);
        let (tx, ty) = (b.0 - a.0, b.1 - a.1);
        let len = tx.hypot(ty);
        let (nx, ny) = if len > 0.0 {
            (-ty / len, tx / len)
        } else {
            (0.0, 0.0)
        };
        let w = r
            * (0.35 + 0.65 * ease(walked / taper_in))
            * (0.25 + 0.75 * ease((length - walked) / taper_out));
        left.push((pts[i].0 + nx * w, pts[i].1 + ny * w));
        right.push((pts[i].0 - nx * w, pts[i].1 - ny * w));
    }
    // Each side as smooth curves through its points' midpoints.
    let side = |d: &mut String, s: &[(f64, f64)]| {
        for i in 1..s.len() - 1 {
            let (b, c) = (s[i], s[i + 1]);
            let _ = write!(
                d,
                "Q{:.2} {:.2} {:.2} {:.2}",
                b.0,
                b.1,
                (b.0 + c.0) / 2.0,
                (b.1 + c.1) / 2.0
            );
        }
        let e = s[s.len() - 1];
        let _ = write!(d, "L{:.2} {:.2}", e.0, e.1);
    };
    let _ = write!(d, "M{:.2} {:.2}", left[0].0, left[0].1);
    side(&mut d, &left);
    right.reverse();
    // Round caps join the sides.
    let cap = |d: &mut String, a: (f64, f64), b: (f64, f64)| {
        let cr = (b.0 - a.0).hypot(b.1 - a.1) / 2.0;
        let _ = write!(d, "A{cr:.2} {cr:.2} 0 0 0 {:.2} {:.2}", b.0, b.1);
    };
    cap(&mut d, left[left.len() - 1], right[0]);
    side(&mut d, &right);
    cap(&mut d, right[right.len() - 1], left[0]);
    d.push('Z');
    d
}

/// A pen stroke's full width for an element width (1–3).
fn ink_size(width: u8) -> f64 {
    match width.clamp(1, 3) {
        1 => 2.4,
        2 => 4.0,
        _ => 6.4,
    }
}

/// Ramer–Douglas–Peucker: fewer points, same shape (within `eps`).
fn simplify(points: &[(f64, f64)], eps: f64) -> Vec<(f64, f64)> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut stack = vec![(0, points.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let (p, q) = (points[a], points[b]);
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let len = dx.hypot(dy);
        let mut far = (0.0, 0);
        for (i, r) in points.iter().enumerate().take(b).skip(a + 1) {
            let d = if len == 0.0 {
                (r.0 - p.0).hypot(r.1 - p.1)
            } else {
                ((r.0 - p.0) * dy - (r.1 - p.1) * dx).abs() / len
            };
            if d > far.0 {
                far = (d, i);
            }
        }
        if far.0 > eps {
            keep[far.1] = true;
            stack.push((a, far.1));
            stack.push((far.1, b));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter_map(|(p, k)| k.then_some(*p))
        .collect()
}

/// An element's bounds `(x0, y0, x1, y1)` in board units.
fn bounds(e: &BoardElement) -> (f64, f64, f64, f64) {
    let g = e.geom.map(f64::from);
    match e.kind {
        ElementKind::Pen => {
            let pts = pairs(&e.points);
            let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
            for (x, y) in pts {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
            if x0 > x1 {
                (0.0, 0.0, 0.0, 0.0)
            } else {
                (x0, y0, x1, y1)
            }
        }
        ElementKind::Rect | ElementKind::Ellipse | ElementKind::Diamond => {
            (g[0], g[1], g[0] + g[2], g[1] + g[3])
        }
        ElementKind::Line | ElementKind::Arrow => (
            g[0].min(g[2]),
            g[1].min(g[3]),
            g[0].max(g[2]),
            g[1].max(g[3]),
        ),
        ElementKind::Text => {
            let size = text_size(e.size);
            let lines = e.text.split('\n').count().max(1) as f64;
            let longest = e
                .text
                .split('\n')
                .map(|l| l.chars().count())
                .max()
                .unwrap_or(1) as f64;
            (
                g[0],
                g[1],
                g[0] + longest * size * 0.58,
                g[1] + lines * size * 1.25,
            )
        }
        ElementKind::Item => (g[0], g[1], g[0] + CHIP_W, g[1] + CHIP_H),
    }
}

const CHIP_W: f64 = 200.0;
const CHIP_H: f64 = 44.0;

fn text_size(size: u8) -> f64 {
    match size {
        1 => 16.0,
        3 => 36.0,
        _ => 24.0,
    }
}

/// An element moved by an offset, as the backend moves it.
fn moved(e: &BoardElement, dx: i32, dy: i32) -> BoardElement {
    let mut m = e.clone();
    let add = |v: i32, d: i32| clamp(f64::from(v) + f64::from(d));
    match e.kind {
        ElementKind::Pen => {
            for (i, v) in m.points.iter_mut().enumerate() {
                *v = add(*v, if i % 2 == 0 { dx } else { dy });
            }
        }
        ElementKind::Line | ElementKind::Arrow => {
            m.geom = [
                add(e.geom[0], dx),
                add(e.geom[1], dy),
                add(e.geom[2], dx),
                add(e.geom[3], dy),
            ];
        }
        _ => {
            m.geom[0] = add(e.geom[0], dx);
            m.geom[1] = add(e.geom[1], dy);
        }
    }
    m
}

/// The frame's elements with the page's pending operations applied.
fn with_pending(elements: &[BoardElement], pending: &[(u64, BoardOp)]) -> Vec<BoardElement> {
    let mut out = elements.to_vec();
    for (_, op) in pending {
        match op {
            BoardOp::Add(e) => {
                if !out.iter().any(|x| x.id == e.id) {
                    out.push(e.clone());
                }
            }
            BoardOp::Replace(e) => {
                if let Some(x) = out.iter_mut().find(|x| x.id == e.id) {
                    *x = e.clone();
                }
            }
            BoardOp::Move(ids, dx, dy) => {
                for x in out.iter_mut().filter(|x| ids.contains(&x.id)) {
                    *x = moved(x, *dx, *dy);
                }
            }
            BoardOp::Style(ids, s, f, w) => {
                for x in out.iter_mut().filter(|x| ids.contains(&x.id)) {
                    x.stroke = s.unwrap_or(x.stroke);
                    x.fill = f.unwrap_or(x.fill);
                    x.width = w.unwrap_or(x.width);
                }
            }
            BoardOp::Remove(ids) => out.retain(|x| !ids.contains(&x.id)),
            BoardOp::Clear => out.clear(),
            BoardOp::Undo | BoardOp::Redo => {}
        }
    }
    out
}

fn style_class(e: &BoardElement) -> String {
    format!(
        "bs s{} f{} w{}",
        e.stroke.min(7),
        e.fill.min(8),
        e.width.clamp(1, 3)
    )
}

/// One element's SVG. `data-el` carries its id for hit tests.
fn shape(e: &BoardElement) -> AnyView {
    let id = e.id.to_string();
    let g = e.geom;
    let class = style_class(e);
    match e.kind {
        ElementKind::Pen => {
            let pts = pairs(&e.points);
            view! {
                <g data-el=id class=class>
                    <path class="hit" d=stroke_path(&pts)></path>
                    <path class="pen-ink" d=ink_outline(&pts, ink_size(e.width))></path>
                </g>
            }
            .into_any()
        }
        ElementKind::Rect => view! {
            <g data-el=id class=class>
                <rect class="body" x=g[0] y=g[1] width=g[2] height=g[3] rx="6"></rect>
            </g>
        }
        .into_any(),
        ElementKind::Ellipse => view! {
            <g data-el=id class=class>
                <ellipse class="body" cx=f64::from(g[0]) + f64::from(g[2]) / 2.0 cy=f64::from(g[1]) + f64::from(g[3]) / 2.0
                    rx=f64::from(g[2]) / 2.0 ry=f64::from(g[3]) / 2.0></ellipse>
            </g>
        }
        .into_any(),
        ElementKind::Diamond => {
            let (x, y, w, h) = (
                f64::from(g[0]),
                f64::from(g[1]),
                f64::from(g[2]),
                f64::from(g[3]),
            );
            let points = format!(
                "{} {} {} {} {} {} {} {}",
                x + w / 2.0,
                y,
                x + w,
                y + h / 2.0,
                x + w / 2.0,
                y + h,
                x,
                y + h / 2.0
            );
            view! {
                <g data-el=id class=class>
                    <polygon class="body" points=points stroke-linejoin="round"></polygon>
                </g>
            }
            .into_any()
        }
        ElementKind::Line | ElementKind::Arrow => {
            let (x1, y1, x2, y2) = (
                f64::from(g[0]),
                f64::from(g[1]),
                f64::from(g[2]),
                f64::from(g[3]),
            );
            let mut d = format!("M{x1} {y1}L{x2} {y2}");
            if e.kind == ElementKind::Arrow && (x2 - x1).hypot(y2 - y1) > 0.5 {
                let angle = (y2 - y1).atan2(x2 - x1);
                let len = 12.0 + 4.0 * f64::from(e.width);
                for side in [-0.45f64, 0.45] {
                    let a = angle + std::f64::consts::PI + side;
                    d.push_str(&format!(
                        "M{x2} {y2}L{:.1} {:.1}",
                        x2 + len * a.cos(),
                        y2 + len * a.sin()
                    ));
                }
            }
            view! {
                <g data-el=id class=class>
                    <path class="hit" d=d.clone()></path>
                    <path class="ink" d=d></path>
                </g>
            }
            .into_any()
        }
        ElementKind::Text => {
            let size = text_size(e.size);
            let x = g[0];
            let lines: Vec<String> = e.text.split('\n').map(str::to_owned).collect();
            view! {
                <g data-el=id class=format!("{class} text z{}", e.size.clamp(1, 3))>
                    <text x=x y=f64::from(g[1]) + size>
                        {lines.into_iter().enumerate().map(|(i, l)| view! {
                            <tspan x=x dy=if i == 0 { "0".to_owned() } else { format!("{:.1}", size * 1.25) }>{if l.is_empty() { " ".to_owned() } else { l }}</tspan>
                        }).collect_view()}
                    </text>
                </g>
            }
            .into_any()
        }
        ElementKind::Item => {
            let chip = e.chip.clone();
            let title = chip
                .as_ref()
                .filter(|c| c.entry.is_some())
                .map_or_else(|| "Missing item".to_owned(), |c| c.title.to_string());
            let hue = chip.as_ref().map(|c| c.hue.clone()).unwrap_or_default();
            let missing = chip.as_ref().is_none_or(|c| c.entry.is_none());
            view! {
                <g data-el=id class=format!("chip-el {hue}{}", if missing { " missing" } else { "" })>
                    <rect class="chip-bg" x=g[0] y=g[1] width=CHIP_W height=CHIP_H rx="12"></rect>
                    <rect class="chip-tile" x=g[0] + 8 y=g[1] + 8 width="28" height="28" rx="8"></rect>
                    <text class="chip-title" x=g[0] + 46 y=g[1] + 27>{title}</text>
                </g>
            }
            .into_any()
        }
    }
}

// ===== The whiteboard =====

/// What a pointer gesture is doing.
#[derive(Clone, Debug)]
enum Gesture {
    None,
    /// Drawing a stroke (screen-space points kept in board units).
    Pen(Vec<(f64, f64)>),
    /// Dragging out a shape from an anchor.
    Shape(ElementKind, (f64, f64), (f64, f64)),
    /// Moving the selection.
    Move((f64, f64), (f64, f64)),
    /// Selecting with a box.
    Marquee((f64, f64), (f64, f64)),
    /// Panning (screen pixels).
    Pan((f64, f64), (f64, f64)),
    /// Erasing what the pointer touches.
    Erase(Vec<u32>),
}

/// The whiteboard.
pub(crate) fn board(body: Memo<Option<PageBody>>) -> impl IntoView {
    let b = Memo::new(move |_| {
        body.with(|b| match b {
            Some(PageBody::Board(b)) => Some((**b).clone()),
            _ => None,
        })
    });
    let frame_els =
        Memo::new(move |_| b.with(|b| b.as_ref().map(|b| b.elements.clone()).unwrap_or_default()));
    let frame_ops = Memo::new(move |_| b.with(|b| b.as_ref().map_or(0, |b| b.ops)));
    let read_only = Memo::new(move |_| b.with(|b| b.as_ref().and_then(|b| b.read_only.clone())));
    let title =
        Memo::new(move |_| b.with(|b| b.as_ref().map(|b| b.title.to_string()).unwrap_or_default()));
    let name = Signal::derive(move || {
        b.with(|b| b.as_ref().map(|b| b.name.to_string()).unwrap_or_default())
    });
    let picker = Memo::new(move |_| b.with(|b| b.as_ref().and_then(|b| b.picker.clone())));
    let picker_open = Memo::new(move |_| picker.with(Option::is_some));
    let query = Signal::derive(move || {
        b.with(|b| b.as_ref().map(|b| b.query.to_string()).unwrap_or_default())
    });
    let undo = Memo::new(move |_| b.with(|b| b.as_ref().is_some_and(|b| b.undo)));
    let redo = Memo::new(move |_| b.with(|b| b.as_ref().is_some_and(|b| b.redo)));
    let dirty = Memo::new(move |_| b.with(|b| b.as_ref().is_some_and(|b| b.dirty)));

    // Operations sent and not yet counted by a frame.
    let pending = RwSignal::new(Vec::<(u64, BoardOp)>::new());
    let sent = StoredValue::new(frame_ops.get_untracked());
    Effect::new(move |_| {
        let n = frame_ops.get();
        if sent.get_value() < n {
            sent.set_value(n);
        }
        pending.update(|p| p.retain(|(seq, _)| *seq > n));
    });
    let elements = Memo::new(move |_| frame_els.with(|e| pending.with(|p| with_pending(e, p))));
    let send = move |op: BoardOp| {
        sent.update_value(|s| *s += 1);
        let seq = sent.get_value();
        pending.update(|p| p.push((seq, op.clone())));
        ws(WsAct::Board(op));
    };

    let tool = RwSignal::new(Tool::Pen);
    let stroke = RwSignal::new(0u8);
    let fill = RwSignal::new(0u8);
    let width = RwSignal::new(2u8);
    let style_open = RwSignal::new(false);
    let selection = RwSignal::new(Vec::<u32>::new());
    let gesture = RwSignal::new(Gesture::None);
    // The view: board point (x, y) shows at (x * zoom + tx, y * zoom + ty).
    // A board opens where it was left on this device (0016 §4.8).
    let left_at = move || {
        b.with_untracked(|b| b.as_ref().and_then(|b| b.view))
            .map_or(HOME, |[x, y, z]| {
                (f64::from(x), f64::from(y), f64::from(z) / 1000.0)
            })
    };
    let view_t = RwSignal::new(left_at());
    let reported = StoredValue::new(view_t.get_untracked());
    let board_id = Memo::new(move |_| b.with(|b| b.as_ref().map(|b| b.id)));
    Effect::new(move |was: Option<Option<Ref>>| {
        let now = board_id.get();
        if was.is_some_and(|w| w != now) {
            let v = left_at();
            reported.set_value(v);
            view_t.set(v);
        }
        now
    });
    // The view is reported once it stays still for a moment (the timer
    // runs outside the component, so the bridge handle is taken here).
    let u = ui();
    let still = StoredValue::new(0u64);
    Effect::new(move |_| {
        let v = view_t.get();
        still.update_value(|n| *n = n.wrapping_add(1));
        let mine = still.get_value();
        set_timeout(
            move || {
                if still.try_get_value() == Some(mine)
                    && reported.try_get_value().is_some_and(|r| r != v)
                {
                    reported.set_value(v);
                    u.act(Act::Ws(WsAct::BoardView([
                        v.0.round() as i32,
                        v.1.round() as i32,
                        (v.2 * 1000.0).round() as i32,
                    ])));
                }
            },
            std::time::Duration::from_millis(500),
        );
    });
    let space_down = RwSignal::new(false);
    let touches = StoredValue::new(HashMap::<i32, (f64, f64)>::new());
    let pinch = StoredValue::new(None::<(f64, (f64, f64), (f64, f64, f64))>);
    let text_at = RwSignal::new(None::<(f64, f64, Option<BoardElement>)>);
    let rename = RwSignal::new(false);
    let locked = move || read_only.with(Option::is_some);

    let new_id = move || -> u32 {
        loop {
            let id = (js_sys::Math::random() * 4_294_967_294.0) as u32 + 1;
            if !elements.with(|e| e.iter().any(|x| x.id == id)) {
                return id;
            }
        }
    };
    let base = move |kind: ElementKind| BoardElement {
        id: new_id(),
        kind,
        stroke: stroke.get_untracked(),
        fill: if matches!(
            kind,
            ElementKind::Rect | ElementKind::Ellipse | ElementKind::Diamond
        ) {
            fill.get_untracked()
        } else {
            0
        },
        width: width.get_untracked(),
        geom: [0; 4],
        points: Vec::new(),
        size: 0,
        text: Z::default(),
        chip: None,
    };

    // Screen → board coordinates, against the SVG's box.
    let origin = |e: &web_sys::MouseEvent| -> (f64, f64) {
        e.current_target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .map(|el| el.get_bounding_client_rect())
            .map_or((0.0, 0.0), |r| (r.left(), r.top()))
    };
    let board_at = move |x: i32, y: i32, (left, top): (f64, f64)| -> (f64, f64) {
        let (tx, ty, z) = view_t.get_untracked();
        (
            (f64::from(x) - left - tx) / z,
            (f64::from(y) - top - ty) / z,
        )
    };
    let to_board = move |e: &web_sys::MouseEvent| -> (f64, f64) {
        board_at(e.client_x(), e.client_y(), origin(e))
    };
    // The element under the pointer. Not `e.target()`: while the SVG holds
    // the pointer capture, every event is retargeted to it.
    let hit = move |e: &web_sys::MouseEvent| -> Option<u32> {
        document()
            .element_from_point(e.client_x() as f32, e.client_y() as f32)?
            .closest("[data-el]")
            .ok()??
            .get_attribute("data-el")?
            .parse()
            .ok()
    };

    let down = move |e: web_sys::PointerEvent| {
        let me: &web_sys::MouseEvent = &e;
        if let Some(el) = e
            .current_target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        {
            let _ = el.set_pointer_capture(e.pointer_id());
            if let Some(h) = el
                .closest(".wb")
                .ok()
                .flatten()
                .and_then(|w| w.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let _ = h.focus();
            }
        }
        style_open.set(false);
        let screen = (f64::from(e.client_x()), f64::from(e.client_y()));
        if e.pointer_type() == "touch" {
            touches.update_value(|t| {
                t.insert(e.pointer_id(), screen);
            });
            if touches.with_value(HashMap::len) >= 2 {
                // Two fingers: pan and pinch; the gesture in progress ends.
                gesture.set(Gesture::None);
                let pts: Vec<(f64, f64)> = touches.with_value(|t| t.values().copied().collect());
                let (a, b) = (pts[0], pts[1]);
                pinch.set_value(Some((
                    (a.0 - b.0).hypot(a.1 - b.1).max(1.0),
                    ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0),
                    view_t.get_untracked(),
                )));
                return;
            }
        }
        let p = to_board(me);
        let t = tool.get_untracked();
        if e.button() == 1 || t == Tool::Hand || space_down.get_untracked() {
            gesture.set(Gesture::Pan(
                screen,
                (view_t.get_untracked().0, view_t.get_untracked().1),
            ));
            return;
        }
        if e.button() != 0 {
            return;
        }
        if locked() && t.draws() {
            return;
        }
        match t {
            Tool::Select => match hit(me) {
                Some(id) => {
                    if !selection.with_untracked(|s| s.contains(&id)) {
                        if e.shift_key() {
                            selection.update(|s| s.push(id));
                        } else {
                            selection.set(vec![id]);
                        }
                    }
                    if !locked() {
                        gesture.set(Gesture::Move(p, p));
                    }
                }
                None => {
                    if !e.shift_key() {
                        selection.set(Vec::new());
                    }
                    gesture.set(Gesture::Marquee(p, p));
                }
            },
            Tool::Pen => gesture.set(Gesture::Pen(vec![p])),
            Tool::Text => {
                let edit = hit(me).and_then(|id| {
                    elements.with_untracked(|els| {
                        els.iter()
                            .find(|x| x.id == id && x.kind == ElementKind::Text)
                            .cloned()
                    })
                });
                text_at.set(Some((p.0, p.1, edit)));
            }
            Tool::Eraser => {
                let first = hit(me).into_iter().collect();
                gesture.set(Gesture::Erase(first));
            }
            other => {
                if let Some(kind) = other.kind() {
                    gesture.set(Gesture::Shape(kind, p, p));
                }
            }
        }
    };

    let moving = move |e: web_sys::PointerEvent| {
        let me: &web_sys::MouseEvent = &e;
        let screen = (f64::from(e.client_x()), f64::from(e.client_y()));
        if e.pointer_type() == "touch" && touches.with_value(|t| t.contains_key(&e.pointer_id())) {
            touches.update_value(|t| {
                t.insert(e.pointer_id(), screen);
            });
            if let Some((d0, c0, (tx, ty, z))) = pinch.get_value()
                && touches.with_value(HashMap::len) >= 2
            {
                let pts: Vec<(f64, f64)> = touches.with_value(|t| t.values().copied().collect());
                let (a, b) = (pts[0], pts[1]);
                let d = (a.0 - b.0).hypot(a.1 - b.1).max(1.0);
                let c = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
                let nz = (z * d / d0).clamp(0.1, 8.0);
                // Keep the board point under the first centre under the new one.
                let rect = e
                    .current_target()
                    .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                    .map(|el| el.get_bounding_client_rect());
                let (left, top) = rect.map_or((0.0, 0.0), |r| (r.left(), r.top()));
                let bx = (c0.0 - left - tx) / z;
                let by = (c0.1 - top - ty) / z;
                view_t.set((c.0 - left - bx * nz, c.1 - top - by * nz, nz));
                return;
            }
        }
        let p = to_board(me);
        // A stroke takes every pointer position since the last event, where
        // the engine reports them.
        let drawn: Vec<(f64, f64)> = if gesture.with_untracked(|g| matches!(g, Gesture::Pen(_))) {
            let o = origin(me);
            let coalesced = js_sys::Reflect::has(&e, &"getCoalescedEvents".into()).unwrap_or(false);
            let mut v: Vec<(f64, f64)> = if coalesced {
                e.get_coalesced_events()
                    .iter()
                    .filter_map(|c| c.dyn_into::<web_sys::PointerEvent>().ok())
                    .map(|c| board_at(c.client_x(), c.client_y(), o))
                    .collect()
            } else {
                Vec::new()
            };
            if v.is_empty() {
                v.push(p);
            }
            v
        } else {
            Vec::new()
        };
        gesture.update(|g| match g {
            Gesture::Pen(pts) => {
                let z = view_t.get_untracked().2;
                // Each point eases toward the pointer, which smooths a hand's
                // jitter (a mouse jitters more than a pen or a finger).
                let ease = if e.pointer_type() == "mouse" {
                    0.5
                } else {
                    0.3
                };
                for q in drawn {
                    let last = pts.last().copied().unwrap_or(q);
                    let s = (
                        last.0 + (q.0 - last.0) * (1.0 - ease),
                        last.1 + (q.1 - last.1) * (1.0 - ease),
                    );
                    if (s.0 - last.0).hypot(s.1 - last.1) * z >= 1.0 && pts.len() < 20_000 {
                        pts.push(s);
                    }
                }
            }
            Gesture::Shape(_, _, end) | Gesture::Move(_, end) | Gesture::Marquee(_, end) => {
                *end = p;
            }
            Gesture::Pan(start, (ox, oy)) => {
                let (_, _, z) = view_t.get_untracked();
                view_t.set((*ox + screen.0 - start.0, *oy + screen.1 - start.1, z));
            }
            Gesture::Erase(ids) => {
                if let Some(id) = hit(me)
                    && !ids.contains(&id)
                {
                    ids.push(id);
                }
            }
            Gesture::None => {}
        });
    };

    let up = move |e: web_sys::PointerEvent| {
        if e.pointer_type() == "touch" {
            touches.update_value(|t| {
                t.remove(&e.pointer_id());
            });
            if pinch.get_value().is_some() {
                if touches.with_value(HashMap::len) < 2 {
                    pinch.set_value(None);
                }
                return;
            }
        }
        let g = gesture.get_untracked();
        gesture.set(Gesture::None);
        match g {
            Gesture::Pen(mut pts) => {
                let z = view_t.get_untracked().2;
                // The eased points lag the pointer: the stroke ends where it did.
                let end = to_board(&e);
                if e.type_() == "pointerup"
                    && let Some(last) = pts.last()
                    && (end.0 - last.0).hypot(end.1 - last.1) * z >= 1.0
                    && pts.len() < 20_000
                {
                    pts.push(end);
                }
                let mut pts = simplify(&pts, 0.5 / z);
                if pts.len() == 1 {
                    let (x, y) = pts[0];
                    pts.push((x + 0.5, y));
                }
                if pts.len() > PAGE_POINTS {
                    let step = pts.len().div_ceil(PAGE_POINTS);
                    pts = pts.into_iter().step_by(step).collect();
                }
                let mut el = base(ElementKind::Pen);
                el.points = pts
                    .iter()
                    .flat_map(|(x, y)| [clamp(*x), clamp(*y)])
                    .collect();
                // Two equal points are still a dot.
                if el.points.len() >= 4 {
                    send(BoardOp::Add(el));
                }
            }
            Gesture::Shape(kind, a, mut b) => {
                if e.shift_key() && kind != ElementKind::Line && kind != ElementKind::Arrow {
                    let side = (b.0 - a.0).abs().max((b.1 - a.1).abs());
                    b = (
                        a.0 + side * (b.0 - a.0).signum(),
                        a.1 + side * (b.1 - a.1).signum(),
                    );
                }
                if (b.0 - a.0).hypot(b.1 - a.1) < 3.0 {
                    return;
                }
                let mut el = base(kind);
                el.geom = if matches!(kind, ElementKind::Line | ElementKind::Arrow) {
                    [clamp(a.0), clamp(a.1), clamp(b.0), clamp(b.1)]
                } else {
                    [
                        clamp(a.0.min(b.0)),
                        clamp(a.1.min(b.1)),
                        clamp((b.0 - a.0).abs()),
                        clamp((b.1 - a.1).abs()),
                    ]
                };
                send(BoardOp::Add(el));
                // Like Excalidraw: after a shape, back to selecting it.
                selection.set(vec![]);
            }
            Gesture::Move(a, b) => {
                let (dx, dy) = (clamp(b.0 - a.0), clamp(b.1 - a.1));
                let ids = selection.get_untracked();
                if (dx != 0 || dy != 0) && !ids.is_empty() {
                    send(BoardOp::Move(ids, dx, dy));
                }
            }
            Gesture::Marquee(a, b) => {
                let (x0, y0, x1, y1) = (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1));
                if x1 - x0 < 2.0 && y1 - y0 < 2.0 {
                    return;
                }
                let picked: Vec<u32> = elements.with_untracked(|els| {
                    els.iter()
                        .filter(|el| {
                            let (ex0, ey0, ex1, ey1) = bounds(el);
                            ex0 <= x1 && ex1 >= x0 && ey0 <= y1 && ey1 >= y0
                        })
                        .map(|el| el.id)
                        .collect()
                });
                selection.update(|s| {
                    for id in picked {
                        if !s.contains(&id) {
                            s.push(id);
                        }
                    }
                });
            }
            Gesture::Erase(ids) => {
                if !ids.is_empty() {
                    send(BoardOp::Remove(ids));
                }
            }
            Gesture::Pan(..) | Gesture::None => {}
        }
    };

    let wheel = move |e: web_sys::WheelEvent| {
        e.prevent_default();
        let (tx, ty, z) = view_t.get_untracked();
        if e.ctrl_key() || e.meta_key() {
            let rect = e
                .current_target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                .map(|el| el.get_bounding_client_rect());
            let (left, top) = rect.map_or((0.0, 0.0), |r| (r.left(), r.top()));
            let (mx, my) = (
                f64::from(e.client_x()) - left,
                f64::from(e.client_y()) - top,
            );
            let nz = (z * (-e.delta_y() * 0.002).exp()).clamp(0.1, 8.0);
            view_t.set((mx - (mx - tx) / z * nz, my - (my - ty) / z * nz, nz));
        } else {
            view_t.set((tx - e.delta_x(), ty - e.delta_y(), z));
        }
    };

    let zoom_by = move |f: f64| {
        let (tx, ty, z) = view_t.get_untracked();
        let nz = (z * f).clamp(0.1, 8.0);
        // Around the window's centre.
        let (cx, cy) = (
            window()
                .inner_width()
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(800.0)
                / 2.0,
            window()
                .inner_height()
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(600.0)
                / 2.0,
        );
        view_t.set((cx - (cx - tx) / z * nz, cy - (cy - ty) / z * nz, nz));
    };

    let remove_selected = move || {
        let ids = selection.get_untracked();
        if !ids.is_empty() && !locked() {
            send(BoardOp::Remove(ids));
            selection.set(Vec::new());
        }
    };
    let restyle = move |s: Option<u8>, f: Option<u8>, w: Option<u8>| {
        if let Some(v) = s {
            stroke.set(v);
        }
        if let Some(v) = f {
            fill.set(v);
        }
        if let Some(v) = w {
            width.set(v);
        }
        let ids = selection.get_untracked();
        if !ids.is_empty() && !locked() {
            send(BoardOp::Style(ids, s, f, w));
        }
    };

    let keys = move |e: web_sys::KeyboardEvent| {
        let target = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok());
        // Typing in a field or a dialog is not a board shortcut.
        if target.as_ref().is_some_and(|t| {
            matches!(t.tag_name().as_str(), "INPUT" | "TEXTAREA")
                || t.closest(".layer").ok().flatten().is_some()
        }) {
            return;
        }
        let key = e.key();
        let ctrl = e.ctrl_key() || e.meta_key();
        let mut used = true;
        match key.as_str() {
            "z" | "Z" if ctrl && e.shift_key() => send(BoardOp::Redo),
            "z" | "Z" if ctrl => send(BoardOp::Undo),
            "y" | "Y" if ctrl => send(BoardOp::Redo),
            "a" | "A" if ctrl => {
                selection.set(elements.with_untracked(|els| els.iter().map(|x| x.id).collect()))
            }
            "Delete" | "Backspace" => remove_selected(),
            "Escape"
                if !selection.with_untracked(Vec::is_empty)
                    || tool.get_untracked() != Tool::Select =>
            {
                selection.set(Vec::new());
                tool.set(Tool::Select);
            }
            " " => {
                if !space_down.get_untracked() {
                    space_down.set(true);
                }
            }
            k if !ctrl && k.len() == 1 => {
                let upper = k.to_ascii_uppercase();
                match Tool::ALL.iter().find(|(_, _, _, s)| *s == upper) {
                    Some((t, ..)) => {
                        tool.set(*t);
                        selection.set(Vec::new());
                    }
                    None => used = false,
                }
            }
            _ => used = false,
        }
        if used {
            e.prevent_default();
            e.stop_propagation();
        }
    };
    let keys_up = move |e: web_sys::KeyboardEvent| {
        if e.key() == " " {
            space_down.set(false);
        }
    };

    // The cursor shows a pan in progress (only a change re-renders).
    let panning = Memo::new(move |_| gesture.with(|g| matches!(g, Gesture::Pan(..))));
    let shifting = Memo::new(move |_| gesture.with(|g| matches!(g, Gesture::Move(..))));
    // Shortcuts work from the start: the board takes focus when it opens.
    crate::focus_soon("wb");
    let transform = move || {
        let (tx, ty, z) = view_t.get();
        format!("translate({tx:.2} {ty:.2}) scale({z:.4})")
    };
    let offset = move || match gesture.get() {
        Gesture::Move(a, b) => Some((b.0 - a.0, b.1 - a.1)),
        _ => None,
    };
    view! {
        <div class=move || format!(
                "wb tool-{}{}",
                format!("{:?}", tool.get()).to_lowercase(),
                if panning.get() {
                    " panning"
                } else if space_down.get() {
                    " pan-ready"
                } else if shifting.get() {
                    " moving"
                } else {
                    ""
                }
            ) id="wb" tabindex="0" on:keydown=keys on:keyup=keys_up
            on:focusout=move |_| if space_down.get_untracked() { space_down.set(false) }>
            <div class="wb-top">
                <button class="icon-btn" aria-label="All boards" title="All boards" on:click=move |_| ui().act(Act::Go(Screen::Boards))><Svg icon=Icon::Back/></button>
                <button class="wb-title" title="Rename" on:click=move |_| rename.set(true)>{move || title.get()}</button>
                <span class="wb-state">{move || if pending.with(Vec::is_empty) && !dirty.get() { "Saved" } else { "Saving…" }}</span>
                <div class="sp"></div>
                <button class="icon-btn" aria-label="Undo" title="Undo (Ctrl Z)" disabled=move || !undo.get() || locked() on:click=move |_| send(BoardOp::Undo)><Svg icon=Icon::Undo/></button>
                <button class="icon-btn" aria-label="Redo" title="Redo (Ctrl Y)" disabled=move || !redo.get() || locked() on:click=move |_| send(BoardOp::Redo)><Svg icon=Icon::Redo/></button>
                <div class="wb-zoom">
                    <button aria-label="Zoom out" on:click=move |_| zoom_by(1.0 / 1.25)>"−"</button>
                    <button aria-label="Reset zoom" on:click=move |_| view_t.set(HOME)>{move || format!("{:.0}%", view_t.get().2 * 100.0)}</button>
                    <button aria-label="Zoom in" on:click=move |_| zoom_by(1.25)>"+"</button>
                </div>
            </div>
            {move || read_only.get().map(|m| view! { <p class="banner warn wb-banner">{m}</p> })}
            <svg class="wb-svg" on:pointerdown=down on:pointermove=moving on:pointerup=up on:pointercancel=up on:wheel=wheel
                on:dblclick=move |e: web_sys::MouseEvent| {
                    // A chip opens its item in the Vault (0016 §4.7).
                    let to = hit(&e).and_then(|id| elements.with_untracked(|els| {
                        els.iter().find(|x| x.id == id).and_then(|x| x.chip.as_ref()).and_then(|c| c.entry)
                    }));
                    if let Some(to) = to {
                        ui().act(Act::Go(Screen::Entry(to)));
                    }
                }
                on:contextmenu=move |e: web_sys::MouseEvent| e.prevent_default()>
                <g transform=transform>
                    {move || elements.get().into_iter().map(|el| {
                        let id = el.id;
                        view! {
                            <g transform=move || {
                                if selection.with(|s| s.contains(&id)) && let Some((dx, dy)) = offset() {
                                    format!("translate({dx:.1} {dy:.1})")
                                } else {
                                    String::new()
                                }
                            }>{shape(&el)}</g>
                        }
                    }).collect_view()}
                    // The selection's boxes.
                    {move || {
                        let sel = selection.get();
                        let off = offset().unwrap_or((0.0, 0.0));
                        let z = view_t.get().2;
                        elements.with(|els| els.iter().filter(|e| sel.contains(&e.id)).map(|e| {
                            let (x0, y0, x1, y1) = bounds(e);
                            let pad = 6.0 / z;
                            view! {
                                <rect class="wb-sel" x=x0 - pad + off.0 y=y0 - pad + off.1 width=x1 - x0 + 2.0 * pad height=y1 - y0 + 2.0 * pad
                                    stroke-width=format!("{:.2}", 1.5 / z) rx=format!("{:.2}", 4.0 / z)></rect>
                            }
                        }).collect_view())
                    }}
                    // The gesture in progress.
                    {move || match gesture.get() {
                        Gesture::Pen(pts) => {
                            let el = BoardElement { stroke: stroke.get(), width: width.get(), ..base_view(ElementKind::Pen) };
                            view! { <g class=style_class(&el)><path class="pen-ink" d=ink_outline(&pts, ink_size(el.width))></path></g> }.into_any()
                        }
                        Gesture::Shape(kind, a, b) => {
                            let mut el = BoardElement { stroke: stroke.get(), width: width.get(), fill: fill.get(), ..base_view(kind) };
                            if !matches!(kind, ElementKind::Rect | ElementKind::Ellipse | ElementKind::Diamond) { el.fill = 0; }
                            el.geom = if matches!(kind, ElementKind::Line | ElementKind::Arrow) {
                                [clamp(a.0), clamp(a.1), clamp(b.0), clamp(b.1)]
                            } else {
                                [clamp(a.0.min(b.0)), clamp(a.1.min(b.1)), clamp((b.0 - a.0).abs()), clamp((b.1 - a.1).abs())]
                            };
                            shape(&el)
                        }
                        Gesture::Marquee(a, b) => {
                            let z = view_t.get().2;
                            view! {
                                <rect class="wb-marquee" x=a.0.min(b.0) y=a.1.min(b.1) width=(b.0 - a.0).abs() height=(b.1 - a.1).abs()
                                    stroke-width=format!("{:.2}", 1.0 / z)></rect>
                            }.into_any()
                        }
                        _ => ().into_any(),
                    }}
                </g>
            </svg>
            <div class="wb-tools" role="toolbar" aria-label="Tools">
                {Tool::ALL.into_iter().map(|(t, icon, label, key)| view! {
                    <button class=move || if tool.get() == t { "on" } else { "" } aria-label=label title=format!("{label} ({key})")
                        aria-pressed=move || if tool.get() == t { "true" } else { "false" }
                        disabled=move || locked() && t.draws()
                        on:click=move |_| { tool.set(t); if t.draws() { selection.set(Vec::new()); } }>
                        <Svg icon/>
                    </button>
                }).collect_view()}
                <button aria-label="Vault item" title="Vault item (shows its title only)" disabled=locked
                    on:click=move |_| ui().act(Act::Ui(qv_ui_api::UiOp::ItemPicker(true)))>
                    <Svg icon=Icon::Key/>
                </button>
                <span class="wb-sep"></span>
                <div class="pop-anchor wb-style-anchor">
                    <button class="wb-style" aria-label="Color and line" title="Color and line" aria-haspopup="true"
                        aria-expanded=move || if style_open.get() { "true" } else { "false" }
                        on:click=move |_| style_open.update(|o| *o = !*o)>
                        <span class=move || format!("wb-swatch s{}", stroke.get())></span>
                    </button>
                </div>
                // Always there, so the toolbar never shifts as the selection changes.
                <button class="danger" aria-label="Delete selected" title="Delete (Del)"
                    disabled=move || selection.with(Vec::is_empty) || locked() on:click=move |_| remove_selected()><Svg icon=Icon::Trash/></button>
            </div>
            // Outside the toolbar, which scrolls on narrow screens: a panel
            // inside it is clipped there (WEBKIT.md W19).
            <Show when=move || style_open.get()>
                // Tapping outside closes the panel without drawing;
                // so does its × (phones have no other way out).
                <button class="pop-scrim" aria-label="Close" tabindex="-1" on:click=move |_| style_open.set(false)></button>
                <div class="menu wb-style-pop" role="dialog" aria-label="Color and line"
                    on:keydown=move |e: web_sys::KeyboardEvent| { if e.key() == "Escape" { e.stop_propagation(); style_open.set(false); } }>
                    <div class="wb-style-head">
                        <div class="label">"COLOR"</div>
                        <button class="icon-btn wb-style-close" aria-label="Close" title="Close" on:click=move |_| style_open.set(false)>
                            <Svg icon=Icon::Close/>
                        </button>
                    </div>
                    <div class="wb-colours">
                        {(0u8..8).map(|i| view! {
                            <button class=move || format!("wb-swatch s{i}{}", if stroke.get() == i { " on" } else { "" })
                                aria-label=COLOURS[usize::from(i)] title=COLOURS[usize::from(i)]
                                on:click=move |_| restyle(Some(i), None, None)></button>
                        }).collect_view()}
                    </div>
                    <div class="label">"FILL"</div>
                    <div class="seg">
                        <button class=move || if fill.get() == 0 { "on" } else { "" } on:click=move |_| restyle(None, Some(0), None)>"None"</button>
                        <button class=move || if fill.get() != 0 { "on" } else { "" } on:click=move |_| restyle(None, Some(stroke.get_untracked() + 1), None)>"Tint"</button>
                    </div>
                    <div class="label">"LINE"</div>
                    <div class="seg">
                        {[(1u8, "Thin"), (2, "Medium"), (3, "Bold")].into_iter().map(|(w, l)| view! {
                            <button class=move || if width.get() == w { "on" } else { "" } on:click=move |_| restyle(None, None, Some(w))>{l}</button>
                        }).collect_view()}
                    </div>
                </div>
            </Show>
            {move || text_at.get().map(|(x, y, edit)| text_sheet(x, y, edit, text_at, base, send))}
            {move || picker_open.get().then(|| {
                crate::focus_soon("palette-input");
                let close = move || ui().act(Act::Ui(qv_ui_api::UiOp::ItemPicker(false)));
                view! {
                    <div class="layer">
                        <button class="scrim" aria-label="Cancel" on:click=move |_| close()></button>
                        <div class="palette wb-picker" role="dialog" aria-modal="true" aria-label="Put a Vault item on the board"
                            on:keydown=move |e: web_sys::KeyboardEvent| { if e.key() == "Escape" { e.stop_propagation(); close(); } }>
                            <div class="q"><Svg icon=Icon::Search/>
                                <Input field=WsField::Command label="Find an item" kind=InputKind::Line bare=true value=query placeholder="Find an item to put on the board"/>
                            </div>
                            <div class="res">
                                {move || {
                                    let hits = picker.get().unwrap_or_default();
                                    if hits.is_empty() {
                                        return view! { <p class="muted wb-picker-empty">"No matching items."</p> }.into_any();
                                    }
                                    hits.into_iter().map(|h| {
                                        let entry = h.id;
                                        let (chip_title, chip_hue) = (h.title.clone(), h.hue.clone());
                                        let pick = move |_| {
                                            // On the board, at the middle of the view.
                                            let (tx, ty, z) = view_t.get_untracked();
                                            let (w, hgt) = document()
                                                .get_element_by_id("wb")
                                                .map(|el| {
                                                    let r = el.get_bounding_client_rect();
                                                    (r.width(), r.height())
                                                })
                                                .unwrap_or((800.0, 600.0));
                                            let mut el = base(ElementKind::Item);
                                            el.fill = 0;
                                            el.geom = [
                                                clamp((w / 2.0 - tx) / z - CHIP_W / 2.0),
                                                clamp((hgt / 2.0 - ty) / z - CHIP_H / 2.0),
                                                0,
                                                0,
                                            ];
                                            el.chip = Some(qv_ui_api::BoardChip { entry: Some(entry), title: chip_title.clone(), hue: chip_hue.clone() });
                                            send(BoardOp::Add(el));
                                            close();
                                        };
                                        view! {
                                            <button class="it" on:click=pick>
                                                <span class=format!("tile {}", h.hue)>{crate::icons::glyph(&h.glyph)}</span>
                                                <span>{h.title.to_string()}</span>
                                                <small>{h.sub.to_string()}</small>
                                            </button>
                                        }
                                    }).collect_view().into_any()
                                }}
                            </div>
                            <div class="foot2"><span>"Only the item's title and color show on the board."</span><span>"Esc to close"</span></div>
                        </div>
                    </div>
                }
            })}
            <Show when=move || rename.get()>
                {crate::focus_soon("board-name");}
                <div class="layer">
                    <button class="scrim" aria-label="Cancel" on:click=move |_| rename.set(false)></button>
                    <div class="dialog" role="dialog" aria-modal="true" aria-label="Rename board"
                        on:keydown=move |e: web_sys::KeyboardEvent| { if e.key() == "Escape" { e.stop_propagation(); rename.set(false); } }>
                        <h3>"Rename board"</h3>
                        <Input field=WsField::BoardName label="Name" kind=InputKind::Line value=name autofocus=true placeholder=title.get_untracked()/>
                        <div class="actions">
                            <button class="btn subtle" on:click=move |_| rename.set(false)>"Cancel"</button>
                            <button class="btn primary" on:click=move |_| { rename.set(false); ws(WsAct::BoardRename); }>"Rename"</button>
                        </div>
                    </div>
                </div>
            </Show>
        </div>
    }
}

/// A blank element for drawing previews.
fn base_view(kind: ElementKind) -> BoardElement {
    BoardElement {
        id: 0,
        kind,
        stroke: 0,
        fill: 0,
        width: 2,
        geom: [0; 4],
        points: Vec::new(),
        size: 0,
        text: Z::default(),
        chip: None,
    }
}

/// Adds or edits a text element.
fn text_sheet(
    x: f64,
    y: f64,
    edit: Option<BoardElement>,
    open: RwSignal<Option<(f64, f64, Option<BoardElement>)>>,
    base: impl Fn(ElementKind) -> BoardElement + Copy + 'static,
    send: impl Fn(BoardOp) + Copy + 'static,
) -> impl IntoView {
    let value = RwSignal::new(
        edit.as_ref()
            .map(|e| e.text.to_string())
            .unwrap_or_default(),
    );
    let size = RwSignal::new(edit.as_ref().map_or(2, |e| e.size.clamp(1, 3)));
    let editing = edit.is_some();
    // Focus once mounted: `autofocus` is not honoured for inserted nodes.
    let area = NodeRef::<leptos::html::Textarea>::new();
    Effect::new(move |_| {
        if let Some(el) = area.get() {
            let el: web_sys::HtmlElement = el.into();
            request_animation_frame(move || {
                let _ = el.focus();
            });
        }
    });
    let commit = move || {
        let text = value.get_untracked();
        let text = text.trim_end();
        open.set(None);
        match (&edit, text.is_empty()) {
            (Some(e), true) => send(BoardOp::Remove(vec![e.id])),
            (Some(e), false) => send(BoardOp::Replace(BoardElement {
                text: Z::new(text),
                size: size.get_untracked(),
                ..e.clone()
            })),
            (None, false) => {
                let mut el = base(ElementKind::Text);
                el.geom = [clamp(x), clamp(y), 0, 0];
                el.size = size.get_untracked();
                el.text = Z::new(text);
                send(BoardOp::Add(el));
            }
            (None, true) => {}
        }
    };
    let commit2 = commit.clone();
    view! {
        <div class="layer">
            <button class="scrim" aria-label="Cancel" on:click=move |_| open.set(None)></button>
            <div class="dialog" role="dialog" aria-modal="true" aria-label=if editing { "Edit text" } else { "Add text" }
                on:keydown=move |e: web_sys::KeyboardEvent| {
                    if e.key() == "Escape" { e.stop_propagation(); open.set(None); }
                    if e.key() == "Enter" && (e.ctrl_key() || e.meta_key()) { e.prevent_default(); commit2(); }
                }>
                <h3>{if editing { "Edit text" } else { "Add text" }}</h3>
                <div class="field">
                    <label for="wb-text">"Text"</label>
                    <textarea id="wb-text" node_ref=area maxlength="2000" spellcheck="false" prop:value=value.get_untracked()
                        on:input=move |e| value.set(event_target_value(&e))></textarea>
                </div>
                <div class="seg">
                    {[(1u8, "Small"), (2, "Medium"), (3, "Large")].into_iter().map(|(s, l)| view! {
                        <button class=move || if size.get() == s { "on" } else { "" } on:click=move |_| size.set(s)>{l}</button>
                    }).collect_view()}
                </div>
                <p class="muted">{if editing { "Empty it to remove the text. Ctrl Enter saves." } else { "Ctrl Enter adds it." }}</p>
                <div class="actions">
                    <button class="btn subtle" on:click=move |_| open.set(None)>"Cancel"</button>
                    <button class="btn primary" on:click=move |_| commit()>{if editing { "Save" } else { "Add" }}</button>
                </div>
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simplify_keeps_ends_and_corners() {
        let line: Vec<(f64, f64)> = (0..50).map(|i| (f64::from(i), 0.0)).collect();
        assert_eq!(simplify(&line, 0.5), vec![(0.0, 0.0), (49.0, 0.0)]);
        let corner = vec![
            (0.0, 0.0),
            (5.0, 0.0),
            (10.0, 0.0),
            (10.0, 5.0),
            (10.0, 10.0),
        ];
        assert_eq!(
            simplify(&corner, 0.5),
            vec![(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]
        );
    }

    #[test]
    fn ink_outline_is_one_closed_shape() {
        assert_eq!(ink_outline(&[], 4.0), "");
        // A dot: two arcs.
        let dot = ink_outline(&[(10.0, 10.0)], 4.0);
        assert!(dot.starts_with("M8.0 10.0a") && dot.ends_with('Z'), "{dot}");
        assert_eq!(ink_outline(&[(10.0, 10.0), (10.5, 10.0)], 4.0), dot);
        // A stroke: one side, a cap, the other side back, a cap.
        let line = ink_outline(&[(0.0, 0.0), (50.0, 0.0), (100.0, 20.0)], 4.0);
        assert!(line.starts_with('M') && line.ends_with('Z'));
        assert_eq!(line.matches('M').count(), 1);
        assert_eq!(line.matches('A').count(), 2);
        // A long stroke stays bounded.
        let long: Vec<(f64, f64)> = (0..1000)
            .map(|i| (f64::from(i) * 50.0, f64::from(i % 2) * 40.0))
            .collect();
        assert!(sample_curve(&long).len() < 2500);
    }

    #[test]
    fn ink_tapers_at_both_ends() {
        let pts: Vec<(f64, f64)> = (0..=10).map(|i| (f64::from(i) * 20.0, 0.0)).collect();
        let d = ink_outline(&pts, 6.0);
        // The first point is on the side near the start: thinner than the
        // middle's half width (3).
        let y: f64 = d[1..]
            .split(['Q', 'L'])
            .next()
            .and_then(|m| m.split(' ').nth(1))
            .and_then(|v| v.parse().ok())
            .unwrap_or(f64::MAX);
        assert!(y.abs() < 1.5, "{d}");
        assert!(d.contains("100.00 3.00"), "{d}");
    }
}
