// SPDX-License-Identifier: AGPL-3.0-or-later

//! The note's formatted text (0016 §7.3, §7.6): an editable element with one
//! `div` per line, its toolbar and its undo history. The webview inserts
//! typed text inside a line; every other edit goes through
//! [`qv_ui_api::richtext`] and is drawn from there. The view is built from
//! elements and text nodes, never from markup (0008 §4.2).
use crate::icons::{Icon, Svg};
use crate::input::Echo;
use crate::ui;
use leptos::html;
use leptos::prelude::*;
use qv_ui_api::richtext::{Block, Doc, Kind, Mark, Pos, Style};
use qv_ui_api::{Field, WsField};
use wasm_bindgen::prelude::*;
use web_sys::{Element, HtmlElement, Node};

/// Undo steps kept.
const STEPS_MAX: usize = 100;
/// Typing within this many milliseconds of the last is one undo step.
const TYPING_MS: f64 = 1_000.0;
/// The box of a checklist item: this far from its line's start, in pixels.
const BOX_PX: f64 = 28.0;

/// A selection: where it started and where it ends.
type Sel = (Pos, Pos);

/// The text being edited.
#[derive(Default)]
struct State {
    doc: Doc,
    sel: Sel,
    undo: Vec<(Doc, Sel)>,
    redo: Vec<(Doc, Sel)>,
    /// When the last typing was, while it can still join an undo step.
    typing: Option<f64>,
    /// A style chosen with nothing selected: the next typed text takes it.
    pending: Option<(Pos, Style)>,
}

/// What the toolbar shows as on.
#[derive(Clone, Copy, PartialEq, Default)]
struct Now {
    kind: Kind,
    style: Style,
    undo: bool,
    redo: bool,
}

/// Something the editor does.
#[derive(Clone, Copy)]
enum Do {
    Mark(Mark),
    Kind(Kind),
    Check,
    Undo,
    Redo,
}

/// Reads the drawn lines back, finding the selection's ends on the way.
struct Reader {
    blocks: Vec<Block>,
    /// Something the page never draws was found: draw again.
    odd: bool,
    ends: [(Option<Node>, u32, Option<Pos>); 2],
}

impl Reader {
    fn here(&self) -> Pos {
        Pos {
            block: self.blocks.len().saturating_sub(1),
            at: self.blocks.last().map_or(0, Block::len),
        }
    }
    fn mark(&mut self, node: &Node, child: u32) {
        let here = self.here();
        for end in &mut self.ends {
            if end.2.is_none() && end.1 == child && node.is_same_node(end.0.as_ref()) {
                end.2 = Some(here);
            }
        }
    }
    fn line(&mut self, kind: Kind) {
        self.blocks.push(Block {
            kind,
            ..Block::default()
        });
    }
    fn text(&mut self, node: &Node, style: Style) {
        if self.blocks.is_empty() {
            self.odd = true;
            self.line(Kind::Text);
        }
        let start = self.here();
        let text = zeroize::Zeroizing::new(node.node_value().unwrap_or_default());
        for end in &mut self.ends {
            if end.2.is_none() && node.is_same_node(end.0.as_ref()) {
                end.2 = Some(Pos {
                    block: start.block,
                    at: start.at + end.1 as usize,
                });
            }
        }
        for (i, part) in text.split('\n').enumerate() {
            if i > 0 {
                self.odd = true;
                self.line(Kind::Text);
            }
            if let Some(b) = self.blocks.last_mut() {
                b.push(part, style);
            }
        }
    }
    /// The children of a line, or of a styled part of one.
    fn inline(&mut self, parent: &Node, style: Style) {
        let nodes = parent.child_nodes();
        for i in 0..nodes.length() {
            self.mark(parent, i);
            let Some(n) = nodes.item(i) else { continue };
            if n.node_type() == Node::TEXT_NODE {
                self.text(&n, style);
                continue;
            }
            match n.node_name().as_str() {
                "BR" => {
                    self.mark(&n, 0);
                    // The one break of an empty line holds it open.
                    if i + 1 < nodes.length() {
                        self.odd = true;
                        self.line(Kind::Text);
                    } else if self.blocks.last().is_some_and(|b| !b.is_empty()) {
                        self.odd = true;
                    }
                }
                "B" => self.inline(&n, style.with(Mark::Bold, true)),
                "I" => self.inline(&n, style.with(Mark::Italic, true)),
                "S" => self.inline(&n, style.with(Mark::Strike, true)),
                "DIV" | "P" => {
                    self.odd = true;
                    if self.blocks.last().is_some_and(|b| !b.is_empty()) {
                        self.line(Kind::Text);
                    }
                    self.inline(&n, style);
                }
                _ => {
                    self.odd = true;
                    self.inline(&n, style);
                }
            }
        }
        self.mark(parent, nodes.length());
    }
}

/// Reads the element: its text, whether it must be drawn again, and the
/// selection when it lies inside.
fn read(root: &HtmlElement) -> (Doc, bool, Option<Sel>) {
    let selection = window().get_selection().ok().flatten();
    let end = |node: Option<Node>, at: u32| {
        let node = node.filter(|n| root.contains(Some(n)));
        (node, at, None)
    };
    let mut r = Reader {
        blocks: Vec::new(),
        odd: false,
        ends: match &selection {
            Some(s) => [
                end(s.anchor_node(), s.anchor_offset()),
                end(s.focus_node(), s.focus_offset()),
            ],
            None => [(None, 0, None), (None, 0, None)],
        },
    };
    let nodes = root.child_nodes();
    for i in 0..nodes.length() {
        let Some(n) = nodes.item(i) else { continue };
        // The root's own offsets count lines.
        for end in &mut r.ends {
            if end.2.is_none() && end.1 == i && root.is_same_node(end.0.as_ref()) {
                end.2 = Some(Pos {
                    block: r.blocks.len(),
                    at: 0,
                });
            }
        }
        match n.dyn_ref::<Element>().filter(|e| e.tag_name() == "DIV") {
            Some(e) => {
                let kind = kind_of(e);
                if kind.is_none() {
                    r.odd = true;
                }
                r.line(kind.unwrap_or_default());
                r.inline(&n, Style::default());
            }
            None if n.node_type() == Node::TEXT_NODE => {
                r.odd = true;
                r.line(Kind::Text);
                r.text(&n, Style::default());
            }
            None => {
                r.odd = true;
                r.line(Kind::Text);
                r.inline(&n, Style::default());
            }
        }
    }
    if r.blocks.is_empty() {
        r.odd = true;
        r.line(Kind::Text);
    }
    let last = r.here();
    let place = |e: &(Option<Node>, u32, Option<Pos>)| e.0.as_ref().map(|_| e.2.unwrap_or(last));
    let sel = place(&r.ends[0]).zip(place(&r.ends[1]));
    (Doc { blocks: r.blocks }, r.odd, sel)
}

fn kind_of(line: &Element) -> Option<Kind> {
    Some(match line.get_attribute("data-b")?.as_str() {
        "text" => Kind::Text,
        "heading" => Kind::Heading,
        "subheading" => Kind::Subheading,
        "bullet" => Kind::Bullet,
        "number" => Kind::Number,
        "open" => Kind::Check(false),
        "done" => Kind::Check(true),
        _ => return None,
    })
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Text => "text",
        Kind::Heading => "heading",
        Kind::Subheading => "subheading",
        Kind::Bullet => "bullet",
        Kind::Number => "number",
        Kind::Check(false) => "open",
        Kind::Check(true) => "done",
    }
}

/// Draws the text in place of what the element holds.
fn draw(root: &HtmlElement, doc: &Doc) -> Result<(), JsValue> {
    let page = document();
    let top = root.scroll_top();
    let lines = page.create_document_fragment();
    for b in &doc.blocks {
        let line = page.create_element("div")?;
        line.set_attribute("data-b", kind_name(b.kind))?;
        for r in &b.runs {
            let mut node: Node = page.create_text_node(&r.text).into();
            for (mark, tag) in [(Mark::Strike, "s"), (Mark::Italic, "i"), (Mark::Bold, "b")] {
                if r.style.has(mark) {
                    let outer = page.create_element(tag)?;
                    outer.append_child(&node)?;
                    node = outer.into();
                }
            }
            line.append_child(&node)?;
        }
        if b.is_empty() {
            line.append_child(&*page.create_element("br")?)?;
        }
        lines.append_child(&line)?;
    }
    root.set_text_content(None);
    root.append_child(&lines)?;
    root.set_scroll_top(top);
    show_blank(root, doc);
    Ok(())
}

/// The placeholder shows while there is nothing at all.
fn show_blank(root: &HtmlElement, doc: &Doc) {
    let _ = root.toggle_attribute_with_force("data-blank", doc.is_blank());
}

/// The text node and offset `at` units into `parent`, the earlier one at a
/// boundary; `at` is what is left when it lies further on.
fn find(parent: &Node, at: &mut u32) -> Option<(Node, u32)> {
    let nodes = parent.child_nodes();
    for i in 0..nodes.length() {
        let n = nodes.item(i)?;
        if n.node_type() == Node::TEXT_NODE {
            let len = n.unchecked_ref::<web_sys::CharacterData>().length();
            if *at <= len {
                return Some((n, *at));
            }
            *at -= len;
        } else if let Some(found) = find(&n, at) {
            return Some(found);
        }
    }
    None
}

/// Selects `sel`, scrolled into view.
fn select(root: &HtmlElement, sel: Sel) {
    let place = |p: Pos| {
        let line = root.child_nodes().item(u32::try_from(p.block).ok()?)?;
        let mut at = u32::try_from(p.at).ok()?;
        Some(find(&line, &mut at).unwrap_or((line, 0)))
    };
    let (Some((a, i)), Some((b, j))) = (place(sel.0), place(sel.1)) else {
        return;
    };
    if let Ok(Some(s)) = window().get_selection() {
        let _ = s.set_base_and_extent(&a, i, &b, j);
    }
    let line = u32::try_from(sel.1.block)
        .ok()
        .and_then(|i| root.children().item(i));
    if let Some(line) = line {
        let (r, view) = (
            line.get_bounding_client_rect(),
            root.get_bounding_client_rect(),
        );
        if r.top() < view.top() || r.bottom() > view.bottom() {
            // `false`: the line's end at the view's end.
            line.scroll_into_view_with_bool(r.top() < view.top());
        }
    }
}

/// One open editor; everything it keeps goes with the page.
#[derive(Clone, Copy)]
struct Editor {
    root: NodeRef<html::Div>,
    state: StoredValue<State, LocalStorage>,
    echo: StoredValue<Echo, LocalStorage>,
    /// What was last copied here, as the clipboard has it and formatted.
    copied: StoredValue<Option<(zeroize::Zeroizing<String>, Doc)>, LocalStorage>,
    now: RwSignal<Now>,
    bytes: RwSignal<usize>,
    max: usize,
    page: crate::Ui,
}

impl Editor {
    fn root(self) -> Option<HtmlElement> {
        self.root.get_untracked().map(|r| (*r).clone())
    }
    fn composing(self) -> bool {
        self.echo.with_value(|e| e.composing.get())
    }
    fn focused(self) -> bool {
        self.root()
            .is_some_and(|r| r.is_same_node(document().active_element().as_deref()))
    }

    /// The toolbar follows the text and the selection.
    fn refresh(self) {
        let now = self.state.with_value(|s| {
            let (a, b) = s.sel;
            let (from, to) = (a.min(b), a.max(b));
            let style = match s.pending {
                Some((_, style)) => style,
                None if from == to => s.doc.style_at(from),
                None => [Mark::Bold, Mark::Italic, Mark::Strike]
                    .into_iter()
                    .fold(Style::default(), |st, m| {
                        st.with(m, s.doc.all_have(from, to, m))
                    }),
            };
            Now {
                kind: s.doc.blocks[s.doc.clamp(from).block].kind,
                style,
                undo: !s.undo.is_empty(),
                redo: !s.redo.is_empty(),
            }
        });
        if self.now.get_untracked() != now {
            self.now.set(now);
        }
    }

    /// Rust's own text: a note opened, or changed elsewhere.
    fn load(self, text: &str) {
        let doc = Doc::parse(text);
        if let Some(root) = self.root() {
            let _ = draw(&root, &doc);
        }
        self.state.update_value(|s| {
            let sel = (doc.clamp(s.sel.0), doc.clamp(s.sel.1));
            *s = State {
                doc,
                sel,
                ..State::default()
            };
        });
        if self.focused()
            && let Some(root) = self.root()
        {
            select(&root, self.state.with_value(|s| s.sel));
        }
        self.refresh();
    }

    /// Takes an edited text: into the undo history and to Rust. One over the
    /// bound is refused, and the text stays as it was.
    fn take(self, doc: Doc, sel: Sel, typing: bool, drawn: bool) {
        let changed = self.state.with_value(|s| s.doc != doc);
        let mut redraw = !drawn;
        if changed {
            let source = doc.source();
            self.bytes.set(source.len());
            if source.len() > self.max {
                redraw = true;
            } else {
                let at = js_sys::Date::now();
                self.state.update_value(|s| {
                    let joins = typing && s.typing.is_some_and(|t| at - t < TYPING_MS);
                    let before = std::mem::replace(&mut s.doc, doc);
                    if !joins {
                        if s.undo.len() == STEPS_MAX {
                            s.undo.remove(0);
                        }
                        s.undo.push((before, s.sel));
                    }
                    s.redo.clear();
                    s.typing = typing.then_some(at);
                    s.sel = sel;
                });
                self.send(&source);
            }
        } else {
            self.state.update_value(|s| s.sel = sel);
        }
        if redraw {
            self.redraw();
        } else if let Some(root) = self.root() {
            self.state.with_value(|s| show_blank(&root, &s.doc));
        }
        self.refresh();
    }

    fn send(self, source: &str) {
        self.echo.with_value(|e| e.typed(source));
        self.page.input(Field::Ws(WsField::NoteText), source);
    }

    fn redraw(self) {
        if let Some(root) = self.root() {
            self.state.with_value(|s| {
                let _ = draw(&root, &s.doc);
                if self.focused() {
                    select(&root, s.sel);
                }
            });
        }
    }

    /// An edit of the text at the selection (first end, last end).
    fn edit(self, f: impl FnOnce(&mut Doc, Pos, Pos) -> Sel) {
        let (mut doc, (a, b)) = self.state.with_value(|s| (s.doc.clone(), s.sel));
        let (a, b) = (doc.clamp(a.min(b)), doc.clamp(a.max(b)));
        let sel = f(&mut doc, a, b);
        self.state.update_value(|s| s.pending = None);
        self.take(doc, sel, false, false);
    }

    fn step(self, back: bool) {
        let moved = self
            .state
            .try_update_value(|s| {
                let (from, to) = if back {
                    (&mut s.undo, &mut s.redo)
                } else {
                    (&mut s.redo, &mut s.undo)
                };
                let (doc, sel) = from.pop()?;
                to.push((std::mem::replace(&mut s.doc, doc), s.sel));
                s.sel = sel;
                s.typing = None;
                s.pending = None;
                Some(s.doc.source())
            })
            .flatten();
        if let Some(source) = moved {
            self.bytes.set(source.len());
            self.send(&source);
            self.redraw();
        }
        self.refresh();
    }

    fn run(self, what: Do) {
        if self.composing() {
            return;
        }
        match what {
            Do::Undo => self.step(true),
            Do::Redo => self.step(false),
            Do::Kind(kind) => self.edit(|d, a, b| {
                d.toggle_kind(a, b, kind);
                (a, b)
            }),
            Do::Check => self.edit(|d, a, b| {
                for i in a.block..=b.block {
                    d.toggle_check(i);
                }
                (a, b)
            }),
            Do::Mark(mark) => {
                let on = !self.now.get_untracked().style.has(mark);
                let (from, to) = self.state.with_value(|s| s.sel);
                if from == to {
                    self.state.update_value(|s| {
                        let heading = matches!(
                            s.doc.blocks[s.doc.clamp(from).block].kind,
                            Kind::Heading | Kind::Subheading
                        );
                        if !(heading && mark == Mark::Bold) {
                            let style = s.pending.map_or_else(|| s.doc.style_at(from), |p| p.1);
                            s.pending = Some((from, style.with(mark, on)));
                        }
                    });
                    self.refresh();
                } else {
                    self.edit(|d, a, b| {
                        d.restyle(a, b, |s| s.with(mark, on));
                        (a, b)
                    });
                }
            }
        }
    }

    /// A toolbar button: the text keeps, or takes, the focus.
    fn press(self, what: Do) {
        if !self.focused()
            && let Some(root) = self.root()
        {
            let _ = root.focus();
            select(&root, self.state.with_value(|s| s.sel));
        }
        self.run(what);
    }

    /// Text in place of the selection.
    fn put(self, text: &str) {
        let pending = self.state.with_value(|s| s.pending);
        self.edit(|d, a, b| {
            let style = pending.map_or_else(|| d.style_at(b), |p| p.1);
            d.delete(a, b);
            let p = d.insert(a, text, style);
            let p = d.typed_mark(p).filter(|_| text == " ").unwrap_or(p);
            (p, p)
        });
    }

    /// Before the webview edits: what is not typing inside one line is done
    /// here instead.
    fn before(self, e: &web_sys::InputEvent) {
        let kind = e.input_type();
        if self.composing() || !e.cancelable() {
            return;
        }
        // The selection may have moved since its last event.
        if let Some(root) = self.root()
            && let (_, _, Some(sel)) = read(&root)
        {
            self.state.update_value(|s| s.sel = sel);
        }
        let (a, b, len, pending) = self.state.with_value(|s| {
            let (a, b) = (s.sel.0.min(s.sel.1), s.sel.0.max(s.sel.1));
            let len = s.doc.blocks[s.doc.clamp(b).block].len();
            (a, b, len, s.pending.is_some())
        });
        let own = match kind.as_str() {
            "insertParagraph" | "insertLineBreak" => {
                self.edit(|d, a, b| {
                    d.delete(a, b);
                    let p = d.enter(a);
                    (p, p)
                });
                true
            }
            "insertText" | "insertReplacementText" => match e.data() {
                Some(text) if a != b || pending => {
                    self.put(&text);
                    true
                }
                _ => false,
            },
            "historyUndo" => {
                self.step(true);
                true
            }
            "historyRedo" => {
                self.step(false);
                true
            }
            // Cut, paste and formatting have their own handlers.
            "deleteByCut" | "deleteByDrag" | "insertFromDrop" | "insertFromPaste" => true,
            k if k.starts_with("format") => true,
            k if k.starts_with("delete") && a != b => {
                self.edit(|d, a, b| {
                    let p = d.delete(a, b);
                    (p, p)
                });
                true
            }
            k if k.starts_with("delete") && k.ends_with("Backward") && a.at == 0 => {
                self.edit(|d, a, _| {
                    let p = d.join_back(a.block);
                    (p, p)
                });
                true
            }
            k if k.starts_with("delete") && k.ends_with("Forward") && b.at >= len => {
                self.edit(|d, a, _| {
                    let p = d.join_next(a.block);
                    (p, p)
                });
                true
            }
            _ => false,
        };
        if own {
            e.prevent_default();
        }
    }

    /// After the webview edited: the text as it now stands. While a keyboard
    /// composes a word nothing is drawn, so its word stays its own.
    fn after(self) {
        let Some(root) = self.root() else { return };
        let (mut doc, mut odd, sel) = read(&root);
        let mut sel = sel.unwrap_or_else(|| self.state.with_value(|s| s.sel));
        if !self.composing() {
            // Text a keyboard composed after a style was chosen takes it.
            let pending = self.state.try_update_value(|s| s.pending.take()).flatten();
            if let Some((from, style)) = pending
                && from.block == sel.1.block
                && from < sel.1
            {
                doc.restyle(from, sel.1, |_| style);
                odd = true;
            }
            let grew = self.state.with_value(|s| {
                s.doc.blocks.len() == doc.blocks.len()
                    && s.doc
                        .blocks
                        .get(sel.1.block)
                        .is_some_and(|b| b.len() < doc.blocks[doc.clamp(sel.1).block].len())
            });
            if grew && sel.0 == sel.1 {
                let mut marked = doc.clone();
                if let Some(p) = marked.typed_mark(sel.1) {
                    // Two steps, so Undo gives the typed mark back.
                    self.take(doc, sel, true, true);
                    self.state.update_value(|s| s.typing = None);
                    self.take(marked, (p, p), false, false);
                    return;
                }
            }
        }
        sel = (doc.clamp(sel.0), doc.clamp(sel.1));
        self.take(doc, sel, true, !odd || self.composing());
    }

    /// The selection moved.
    fn moved(self) {
        if self.composing() {
            return;
        }
        let Some(root) = self.root() else { return };
        if !self.focused() {
            return;
        }
        if let (_, _, Some(sel)) = read(&root) {
            self.state.update_value(|s| {
                if s.sel != sel {
                    s.sel = sel;
                    s.typing = None;
                }
                s.pending = s.pending.filter(|p| sel == (p.0, p.0));
            });
            self.refresh();
        }
    }

    fn copy(self, e: &web_sys::ClipboardEvent, cut: bool) {
        e.prevent_default();
        let (text, part) = self.state.with_value(|s| {
            let (a, b) = s.sel;
            let part = s.doc.part(a, b);
            // Within one line, its text alone.
            let text = if part.blocks.len() == 1 {
                let mut line = part.blocks[0].clone();
                line.kind = Kind::Text;
                Doc { blocks: vec![line] }.plain()
            } else {
                part.plain()
            };
            (text, part)
        });
        if text.is_empty() {
            return;
        }
        let set = e
            .clipboard_data()
            .is_some_and(|d| d.set_data("text/plain", &text).is_ok());
        if set {
            self.copied.set_value(Some((text, part)));
        }
        if cut && set {
            self.edit(|d, a, b| {
                let p = d.delete(a, b);
                (p, p)
            });
        }
    }

    fn paste(self, e: &web_sys::ClipboardEvent) {
        e.prevent_default();
        let text = zeroize::Zeroizing::new(
            e.clipboard_data()
                .and_then(|d| d.get_data("text/plain").ok())
                .unwrap_or_default(),
        );
        // Text copied here comes back with its formatting.
        let part = self.copied.with_value(|c| {
            c.as_ref()
                .filter(|(copied, _)| !text.is_empty() && *copied == text)
                .map(|(_, part)| part.clone())
        });
        if let Some(part) = part {
            self.edit(|d, a, b| {
                d.delete(a, b);
                let p = d.insert_part(a, &part);
                (p, p)
            });
        } else if !text.is_empty() {
            let text = zeroize::Zeroizing::new(text.replace("\r\n", "\n").replace('\0', ""));
            self.put(&text);
        }
    }

    fn key(self, e: &web_sys::KeyboardEvent) {
        if !(e.ctrl_key() || e.meta_key()) || e.alt_key() || e.is_composing() {
            return;
        }
        let what = match (e.key().to_ascii_lowercase().as_str(), e.shift_key()) {
            ("b", false) => Do::Mark(Mark::Bold),
            ("i", false) => Do::Mark(Mark::Italic),
            ("x", true) => Do::Mark(Mark::Strike),
            ("enter", _) => Do::Check,
            ("z", false) => Do::Undo,
            ("z", true) | ("y", false) => Do::Redo,
            _ => return,
        };
        e.prevent_default();
        self.run(what);
    }
}

/// The checklist line whose box was pressed.
fn pressed_box(e: &web_sys::MouseEvent) -> Option<usize> {
    let line = e
        .target()?
        .dyn_into::<Element>()
        .ok()?
        .closest("[data-b=open],[data-b=done]")
        .ok()??;
    let r = line.get_bounding_client_rect();
    let (x, y) = (
        f64::from(e.client_x()) - r.left(),
        f64::from(e.client_y()) - r.top(),
    );
    if x >= BOX_PX || y >= BOX_PX {
        return None;
    }
    let mut i = 0;
    let mut before = line.previous_element_sibling();
    while let Some(b) = before {
        i += 1;
        before = b.previous_element_sibling();
    }
    Some(i)
}

/// A read-only note's text, formatted.
#[component]
pub(crate) fn RichView(#[prop(into)] value: Signal<String>) -> impl IntoView {
    let root = NodeRef::<html::Div>::new();
    Effect::new(move |_| {
        if let Some(root) = root.get() {
            let _ = draw(&root, &Doc::parse(&value.get()));
        }
    });
    view! { <div node_ref=root class="rich note-ro"></div> }
}

/// The note's text with its toolbar. `opening` changes with every note
/// opened; `bytes` follows the size as typed.
#[component]
pub(crate) fn RichText(
    #[prop(into)] value: Signal<String>,
    #[prop(into)] opening: Signal<Option<u64>>,
    bytes: RwSignal<usize>,
    max: usize,
) -> impl IntoView {
    let ed = Editor {
        root: NodeRef::new(),
        state: StoredValue::new_local(State::default()),
        echo: StoredValue::new_local(Echo::default()),
        copied: StoredValue::new_local(None),
        now: RwSignal::new(Now::default()),
        bytes,
        max,
        page: ui(),
    };
    // A memo: only another note or another text is news. Anything else would
    // draw the note again and drop its undo history.
    let opening = Memo::new(move |_| opening.get());
    Effect::new(move |last: Option<Option<u64>>| {
        let (v, id) = (value.get(), opening.get());
        // Tracked: the first drawing waits for the element.
        ed.root.get()?;
        // As for the other inputs: a frame that echoes typing, or comes while
        // a keyboard composes, leaves the text alone.
        let echoes = ed.echo.with_value(|e| e.echoes(&v));
        if last != Some(id) || !(echoes || ed.composing()) {
            ed.load(&v);
        }
        id
    });
    let moved = Closure::<dyn FnMut()>::new(move || ed.moved());
    let page = document();
    let _ =
        page.add_event_listener_with_callback("selectionchange", moved.as_ref().unchecked_ref());
    let moved = StoredValue::new_local(moved);
    on_cleanup(move || {
        moved.with_value(|m| {
            let _ = document()
                .remove_event_listener_with_callback("selectionchange", m.as_ref().unchecked_ref());
        });
    });
    let composing = move |on: bool| ed.echo.with_value(|e| e.composing.set(on));
    let mark = move |m: Mark, label: &'static str, glyph: AnyView| {
        tool(ed, Do::Mark(m), label, glyph, move |n| n.style.has(m))
    };
    let kind = move |k: Kind, label: &'static str, glyph: AnyView| {
        tool(ed, Do::Kind(k), label, glyph, move |n| n.kind.same(k))
    };
    let icon = |icon: Icon| view! { <Svg icon=icon/> }.into_any();
    let step = move |what: Do, label: &'static str, i: Icon, can: fn(Now) -> bool| {
        view! {
            <button type="button" class="icon-btn" title=label aria-label=label
                disabled=move || !can(ed.now.get())
                on:mousedown=|e: web_sys::MouseEvent| e.prevent_default()
                on:click=move |_| ed.press(what)><Svg icon=i/></button>
        }
    };
    view! {
        <div class="rich-bar" role="toolbar" aria-label="Formatting">
            {kind(Kind::Heading, "Large text", view! { <span class="g-big">"Aa"</span> }.into_any())}
            {kind(Kind::Subheading, "Medium text", view! { <span class="g-mid">"Aa"</span> }.into_any())}
            <i class="sep"></i>
            {mark(Mark::Bold, "Bold (Ctrl+B)", view! { <b>"B"</b> }.into_any())}
            {mark(Mark::Italic, "Italic (Ctrl+I)", view! { <i class="g-it">"I"</i> }.into_any())}
            {mark(Mark::Strike, "Strikethrough (Ctrl+Shift+X)", view! { <s>"S"</s> }.into_any())}
            <i class="sep"></i>
            {kind(Kind::Check(false), "Checklist", icon(Icon::Tasks))}
            {kind(Kind::Bullet, "Bulleted list", icon(Icon::Bullets))}
            {kind(Kind::Number, "Numbered list", icon(Icon::Numbers))}
            <i class="sep"></i>
            {step(Do::Undo, "Undo (Ctrl+Z)", Icon::Undo, |n| n.undo)}
            {step(Do::Redo, "Redo (Ctrl+Shift+Z)", Icon::Redo, |n| n.redo)}
        </div>
        <div node_ref=ed.root id=WsField::NoteText.dom_id() class="rich note-text-in" contenteditable="true"
            role="textbox" aria-multiline="true" aria-label="Note" data-placeholder="Note"
            spellcheck="false" autocapitalize="sentences"
            on:beforeinput=move |e| ed.before(e.unchecked_ref())
            on:input=move |_| ed.after()
            on:compositionstart=move |_| composing(true)
            on:compositionend=move |_| { composing(false); ed.after(); }
            on:keydown=move |e| ed.key(&e)
            on:copy=move |e| ed.copy(e.unchecked_ref(), false)
            on:cut=move |e| ed.copy(e.unchecked_ref(), true)
            on:paste=move |e| ed.paste(e.unchecked_ref())
            on:dragstart=|e| e.prevent_default()
            // A press on a box checks it and leaves the caret (and a phone's
            // keyboard) alone.
            on:mousedown=|e: web_sys::MouseEvent| if pressed_box(&e).is_some() { e.prevent_default(); }
            on:click=move |e: web_sys::MouseEvent| if let Some(i) = pressed_box(&e) {
                let sel = ed.state.with_value(|s| s.sel);
                ed.edit(|d, _, _| { d.toggle_check(i); sel });
            }></div>
    }
}

/// A toolbar toggle. It never takes the focus from the text.
fn tool(
    ed: Editor,
    what: Do,
    label: &'static str,
    glyph: AnyView,
    on: impl Fn(Now) -> bool + Copy + Send + Sync + 'static,
) -> impl IntoView {
    view! {
        <button type="button" title=label aria-label=label
            class=move || if on(ed.now.get()) { "icon-btn on" } else { "icon-btn" }
            aria-pressed=move || if on(ed.now.get()) { "true" } else { "false" }
            on:mousedown=|e: web_sys::MouseEvent| e.prevent_default()
            on:click=move |_| ed.press(what)>{glyph}</button>
    }
}
