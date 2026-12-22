// SPDX-License-Identifier: AGPL-3.0-or-later

//! The QuickVault page (plan 0071): Leptos, client-side rendering, wasm32.
//! It renders frames built in Rust and sends typed actions back; it holds
//! only what the screen shows. The DOM, classes and ids are the ones
//! `app.css`, `app.js` and `player.js` expect.
mod board;
mod bridge;
mod capture;
mod editor;
mod files;
mod icons;
mod input;
mod items;
mod locked;
mod notes;
mod pages;
mod richtext;
mod shell;
mod tasks;

use icons::{Icon, Logo, Svg};
use leptos::prelude::*;
use qv_ui_api::{Act, Body, Field, Frame, PageNav, Platform, Request, Secret, Space, WindowOp};
use wasm_bindgen::prelude::*;

/// The page's handle on the current frame and the bridge.
#[derive(Clone, Copy)]
pub(crate) struct Ui {
    frame: RwSignal<Option<Frame>>,
    /// The window is hidden (`visibilitychange`, plan 0077).
    hidden: RwSignal<bool>,
}

impl Ui {
    fn epoch(self) -> u64 {
        self.frame
            .with_untracked(|f| f.as_ref().map_or(0, |f| f.epoch))
    }
    /// Sends an action.
    pub(crate) fn act(self, act: Act) {
        bridge::enqueue(self.epoch(), Request::Act { act });
    }
    /// Moves an input's whole value to Rust (it is wiped here after sending).
    pub(crate) fn input(self, field: Field, value: &str) {
        if let Ok(value) = Secret::new(value.as_bytes()) {
            bridge::enqueue(self.epoch(), Request::Input { field, value });
        }
    }
    /// A Files thumbnail made here (0016 §6.4), as the page's base64.
    pub(crate) fn thumbnail(self, file: qv_ui_api::Ref, base64: &str) {
        if let Some(bytes) = Secret::decode(base64) {
            bridge::enqueue(self.epoch(), Request::Thumbnail { file, bytes });
        }
    }
    /// A key the page did not handle.
    pub(crate) fn key(self, key: String, ctrl: bool) {
        bridge::enqueue(self.epoch(), Request::Key { key, ctrl });
    }
    /// User activity.
    pub(crate) fn activity(self) {
        bridge::enqueue(self.epoch(), Request::Activity);
    }
    /// Whether the window is visible (tracked). Secret text (the elements
    /// of class `revealed` or `phrase`) is built inside a closure that reads
    /// this, so it is removed while the window is hidden and built again
    /// from the current frame on return. `app.js` empties those elements on
    /// hide, which removes the text nodes Leptos would refill in place, so
    /// the element itself must be rebuilt (0008 §4.3, plan 0077).
    pub(crate) fn visible(self) -> bool {
        !self.hidden.get()
    }
    /// Turns a paged list.
    pub(crate) fn page_turn(self, nav: &PageNav, forward: bool) {
        bridge::enqueue(
            self.epoch(),
            Request::PageTurn {
                slot: nav.slot.clone(),
                serial: nav.serial,
                forward,
            },
        );
    }
    /// A window operation.
    pub(crate) fn window(self, op: WindowOp) {
        bridge::enqueue(self.epoch(), Request::Window { op });
    }
    /// The platform.
    pub(crate) fn platform(self) -> Platform {
        self.frame
            .with_untracked(|f| f.as_ref().map_or(Platform::Linux, |f| f.platform))
    }
    /// A memoized slice of the frame: it notifies only when it changes.
    pub(crate) fn sel<T: PartialEq + Clone + Send + Sync + 'static>(
        self,
        default: T,
        f: impl Fn(&Frame) -> T + Send + Sync + 'static,
    ) -> Memo<T> {
        let frame = self.frame;
        Memo::new(move |_| frame.with(|fr| fr.as_ref().map_or_else(|| default.clone(), &f)))
    }
}

pub(crate) fn ui() -> Ui {
    expect_context::<Ui>()
}

/// The current space and whether a form holds input (unlocked only).
fn space_memos(u: Ui) -> (Memo<Space>, Memo<bool>) {
    (
        u.sel(Space::Vault, |f| match &f.body {
            Body::Unlocked(s) => s.space,
            _ => Space::Vault,
        }),
        u.sel(false, |f| match &f.body {
            Body::Unlocked(s) => s.editing,
            _ => false,
        }),
    )
}

/// Focuses a control by id once the current render has landed: dialogs
/// mount their fields dynamically, where `autofocus` is not honoured.
pub(crate) fn focus_soon(id: &'static str) {
    request_animation_frame(move || {
        focus(id);
    });
}

/// Focuses a page control by id (the other spaces' search and add lines).
fn focus(id: &str) -> bool {
    match document()
        .get_element_by_id(id)
        .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
    {
        Some(el) => el.focus().is_ok(),
        None => false,
    }
}

/// The search box of a space other than the Vault (0016 §1.3).
fn space_search(space: Space) -> Option<&'static str> {
    match space {
        Space::Vault => None,
        Space::Tasks => Some("task-query"),
        Space::Canvas => Some("board-query"),
        Space::Files => Some("file-query"),
        Space::Notes => Some("note-query"),
    }
}

/// The page's focused text, for key handling: a control keeps its keys.
pub(crate) fn android() -> bool {
    ui().platform() == Platform::Android
}

/// Throttled activity reports (the inactivity lock is Rust's).
fn activity_reporter() -> impl Fn() + Clone {
    let last = std::rc::Rc::new(std::cell::Cell::new(0.0));
    move || {
        let now = js_sys::Date::now();
        if now - last.get() >= 500.0 {
            last.set(now);
            ui().activity();
        }
    }
}

#[component]
fn ResizeHandles() -> impl IntoView {
    if android() {
        return ().into_any();
    }
    use qv_ui_api::Edge;
    let edges = [
        ("rz rz-n", Edge::N),
        ("rz rz-s", Edge::S),
        ("rz rz-e", Edge::E),
        ("rz rz-w", Edge::W),
        ("rz rz-ne", Edge::Ne),
        ("rz rz-nw", Edge::Nw),
        ("rz rz-se", Edge::Se),
        ("rz rz-sw", Edge::Sw),
    ];
    edges
        .into_iter()
        .map(|(class, edge)| {
            view! { <div class=class aria-hidden="true" on:mousedown=move |_| ui().window(WindowOp::Resize(edge))></div> }
        })
        .collect_view()
        .into_any()
}

/// The vault switcher under the title bar's vault name (0009 §1.8).
#[component]
fn VaultSwitcher(open: RwSignal<bool>) -> impl IntoView {
    let u = ui();
    let vaults = u.sel(Vec::new(), |f| f.title.vaults.clone());
    let editing = u.sel(false, |f| f.title.editing);
    let switch = move |to: qv_ui_api::SwitchTo| {
        open.set(false);
        u.act(Act::SwitchVault(to));
    };
    view! {
        <button class="pop-scrim" aria-label="Close menu" tabindex="-1" on:click=move |_| open.set(false)></button>
        <div class="menu pop switcher" role="menu" aria-label="Vaults">
            <div class="label">"VAULTS"</div>
            {move || vaults.get().into_iter().map(|v| {
                let id = v.id;
                if v.current {
                    view! {
                        <button class="mi on" role="menuitemradio" aria-checked="true" on:click=move |_| open.set(false)>
                            <Svg icon=Icon::Lock/>
                            <span class="vault-mi"><b>{v.name.to_string()}</b><small>{format!("Open · {}", v.place.as_str())}</small></span>
                            <span class="sub"><Svg icon=Icon::Check/></span>
                        </button>
                    }.into_any()
                } else {
                    let small = if v.exists { v.place.to_string() } else { format!("Not found · {}", v.place.as_str()) };
                    view! {
                        <button class="mi" role="menuitemradio" aria-checked="false" disabled=move || editing.get()
                            on:click=move |_| switch(qv_ui_api::SwitchTo::Vault(id))>
                            <Svg icon=Icon::Lock/>
                            <span class="vault-mi"><b>{v.name.to_string()}</b><small>{small}</small></span>
                        </button>
                    }.into_any()
                }
            }).collect_view()}
            <hr/>
            <button class="mi" id="switch-create" disabled=move || editing.get() on:click=move |_| switch(qv_ui_api::SwitchTo::Mode(qv_ui_api::Mode::Create))><Svg icon=Icon::Plus/>"Create a new vault"</button>
            <button class="mi" id="switch-join" disabled=move || editing.get() on:click=move |_| switch(qv_ui_api::SwitchTo::Mode(qv_ui_api::Mode::Join))><Svg icon=Icon::Qr/>"Join from another device"</button>
            <button class="mi" id="switch-open" disabled=move || editing.get() on:click=move |_| { open.set(false); u.act(Act::SwitchToFile); }><Svg icon=Icon::Folder/>"Open a vault file…"</button>
            <p class="note">{move || if editing.get() { "Save or cancel your changes to switch vaults." } else { "Switching locks this vault." }}</p>
        </div>
    }
}

/// The app's own title bar on desktop (windows have no OS decorations,
/// 0009 §1.8); none on Android.
#[component]
fn TitleBar(palette: RwSignal<bool>) -> impl IntoView {
    let u = ui();
    if android() {
        return ().into_any();
    }
    let switcher = RwSignal::new(false);
    let spaces = RwSignal::new(false);
    let (space, editing) = space_memos(u);
    // A vault-wide page (Trash, Settings…) open over the space.
    let away = u.sel(None, |f| match &f.body {
        Body::Unlocked(s) => s.away.clone(),
        _ => None,
    });
    let unlocked = u.sel(false, |f| f.title.unlocked);
    let busy = u.sel(false, |f| f.title.busy);
    let ready = u.sel(false, |f| f.title.ready);
    let light = u.sel(false, |f| f.title.light);
    let idle_only = u.sel(false, |f| f.title.idle_only);
    let idle_left = u.sel(0, |f| f.title.idle_left);
    let vault = u.sel(String::new(), |f| {
        f.title
            .vault
            .as_ref()
            .map(|v| v.to_string())
            .unwrap_or_default()
    });
    let stop = |e: web_sys::MouseEvent| e.stop_propagation();
    view! {
        <div class="titlebar"
            on:mousedown=move |e: web_sys::MouseEvent| { if e.button() == 0 { u.window(WindowOp::Drag); } }
            on:dblclick=move |_| u.window(WindowOp::ToggleMaximize)>
            {move || if unlocked.get() {
                view! {
                    <div class="pop-anchor" on:mousedown=stop on:dblclick=stop
                        on:keydown=move |e: web_sys::KeyboardEvent| { if e.key() == "Escape" && switcher.get() { e.stop_propagation(); switcher.set(false); } }>
                        <button class="brand" id="vault-switch" title="Switch vault" disabled=move || busy.get() aria-haspopup="menu"
                            aria-expanded=move || if switcher.get() { "true" } else { "false" }
                            on:click=move |_| switcher.update(|s| *s = !*s)>
                            <Logo class="logo-bar" small=true/>
                            <b>{move || vault.get()}</b>
                            <Svg icon=Icon::ChevronDown/>
                        </button>
                        <Show when=move || switcher.get() && !busy.get()>
                            <VaultSwitcher open=switcher/>
                        </Show>
                    </div>
                    // The space button (0016 §2.1). Over a vault-wide page the
                    // bar is one breadcrumb, "Tasks › Trash", whose space leads
                    // back (§2.4); its icon turns into a back arrow on hover.
                    <div class=move || if away.with(Option::is_some) { "pop-anchor space-bar away" } else { "pop-anchor space-bar" } on:mousedown=stop on:dblclick=stop>
                        <button class=move || if away.with(Option::is_some) { "space-btn away" } else { "space-btn" } id="space-switch" disabled=move || busy.get()
                            title=move || if away.with(Option::is_some) { format!("Back to {}", space.get().label()) } else { "Change space (Ctrl 1–5)".to_owned() }
                            aria-haspopup=move || if away.with(Option::is_some) { "false" } else { "menu" }
                            aria-expanded=move || if spaces.get() { "true" } else { "false" }
                            on:click=move |_| {
                                if away.with_untracked(Option::is_some) {
                                    spaces.set(false);
                                    ui().act(Act::Space(space.get_untracked()));
                                } else {
                                    spaces.update(|s| *s = !*s);
                                }
                            }>
                            <Show when=move || away.with(Option::is_some)><Svg icon=Icon::Back/></Show>
                            {move || view! { <Svg icon=shell::space_icon(space.get())/> }}
                            <b>{move || space.get().label()}</b>
                            <Show when=move || away.with(Option::is_none)><Svg icon=Icon::ChevronDown/></Show>
                        </button>
                        {move || away.get().map(|(label, icon)| view! {
                            <span class="space-crumb" aria-current="page"><Svg icon=Icon::Right/><Svg icon/><span>{label}</span></span>
                        })}
                        <Show when=move || spaces.get() && !busy.get()>
                            <shell::SpaceMenu open=spaces current=space editing tools=true class="below"/>
                        </Show>
                    </div>
                }.into_any()
            } else {
                view! { <div class="brand"><Logo class="logo-bar" small=true/><b>"QuickVault"</b></div> }.into_any()
            }}
            <div class="drag"></div>
            // The command bar searches the Vault; Tasks and Canvas have their
            // own search on the page (0016 §1.3), which Ctrl K focuses.
            <Show when=move || unlocked.get() && space.get() == Space::Vault>
                <button class="cmd" id="command-bar" disabled=move || busy.get() on:mousedown=stop
                    on:click=move |_| { palette.set(true); ui().act(Act::Ui(qv_ui_api::UiOp::Palette(true))); }>
                    <Svg icon=Icon::Search/><span>"Search or run a command"</span><kbd>"Ctrl K"</kbd>
                </button>
            </Show>
            <div class="drag"></div>
            <Show when=move || ready.get()>
                <button class="tb-btn" id="theme-toggle"
                    title=move || if light.get() { "Switch to dark theme" } else { "Switch to light theme" }
                    aria-label="Switch theme" on:mousedown=stop
                    on:click=move |_| ui().act(Act::Theme(if light.get_untracked() { "dark" } else { "light" }.to_owned()))>
                    {move || if light.get() { icons::svg(Icon::Moon).into_any() } else { icons::svg(Icon::Sun).into_any() }}
                </button>
            </Show>
            <Show when=move || unlocked.get()>
                <button class=move || if idle_only.get() { "tb-btn lock-button idle-only" } else { "tb-btn lock-button" } id="lock"
                    title=move || if idle_only.get() { "Lock now (Ctrl L). Locks after 5 minutes without activity. This system does not report screen lock or sleep, so they do not lock QuickVault." } else { "Lock now (Ctrl L). Locks after 5 minutes without activity, and when the screen locks or the device sleeps." }
                    aria-label=move || if idle_only.get() { "Lock. Screen lock and sleep do not lock QuickVault on this system." } else { "Lock" }
                    data-qv-clear="true" on:mousedown=stop on:click=move |_| ui().act(Act::Lock)>
                    <Svg icon=Icon::Lock/>
                    <Show when=move || idle_only.get()><span class="lock-mark" aria-hidden="true"></span></Show>
                    <svg class="ring" viewBox="0 0 26 24" aria-hidden="true">
                        <circle class="track" cx="13" cy="12" r="10.5"></circle>
                        // The ring drains over the last minute before the lock.
                        <circle class="left" cx="13" cy="12" r="10.5" stroke-dasharray="66"
                            stroke-dashoffset=move || format!("{:.1}", 66.0 - 66.0 * (idle_left.get().min(60) as f64) / 60.0)></circle>
                    </svg>
                </button>
            </Show>
            <div class="winctl" on:mousedown=stop>
                <button aria-label="Minimize" title="Minimize" on:click=move |_| ui().window(WindowOp::Minimize)><Svg icon=Icon::Minimize/></button>
                <button aria-label="Maximize" title="Maximize" on:click=move |_| ui().window(WindowOp::ToggleMaximize)><Svg icon=Icon::Maximize/></button>
                <button class="close" aria-label="Close" title="Close" on:click=move |_| ui().window(WindowOp::Close)><Svg icon=Icon::Close/></button>
            </div>
        </div>
    }
    .into_any()
}

/// Which body shows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    None,
    Failed,
    Locked,
    Unlocked,
}

/// The app root: theme, title bar, keyboard shortcuts and the phase's screen.
#[component]
fn Root() -> impl IntoView {
    let u = ui();
    let kind = u.sel(Kind::None, |f| match f.body {
        Body::Failed { .. } => Kind::Failed,
        Body::Locked(_) => Kind::Locked,
        Body::Unlocked(_) => Kind::Unlocked,
    });
    let mode = u.sel("dark".to_owned(), |f| f.mode.clone());
    let epoch = u.sel(0, |f| f.epoch);
    // The command bar is the backend's popover (it owns its search page);
    // this mirrors it for the keys.
    let palette = RwSignal::new(false);
    let shell_palette = u.sel(false, |f| match &f.body {
        Body::Unlocked(s) => s.palette.is_some(),
        _ => false,
    });
    Effect::new(move |_| palette.set(shell_palette.get()));
    let seen = activity_reporter();
    let (space, _) = space_memos(u);
    let keys = {
        let seen = seen.clone();
        move |e: web_sys::KeyboardEvent| {
            seen();
            let key = e.key();
            let ctrl = e.ctrl_key() || e.meta_key();
            let unlocked = kind.get_untracked() == Kind::Unlocked;
            // Ctrl+1 to Ctrl+5: the spaces (0016 §2.1).
            if unlocked
                && ctrl
                && let Some(i) = ["1", "2", "3", "4", "5"].iter().position(|k| *k == key)
            {
                e.prevent_default();
                ui().act(Act::Space(Space::ALL[i]));
                return;
            }
            // In Tasks and Canvas, search and "new" are the page's own boxes.
            if unlocked
                && ctrl
                && let Some(id) = space_search(space.get_untracked())
            {
                let target = match key.as_str() {
                    "k" | "K" | "f" | "F" => Some(id),
                    "n" | "N" if space.get_untracked() == Space::Tasks => Some("task-new"),
                    _ => None,
                };
                // Ctrl+N in Notes starts a new note (0016 §7.3).
                if matches!(key.as_str(), "n" | "N") && space.get_untracked() == Space::Notes {
                    e.prevent_default();
                    ui().act(Act::Ws(qv_ui_api::WsAct::NoteNew));
                    return;
                }
                if let Some(target) = target {
                    e.prevent_default();
                    focus(target);
                    return;
                }
            }
            if unlocked && ctrl && matches!(key.as_str(), "k" | "K" | "f" | "F") {
                palette.set(true);
                ui().act(Act::Ui(qv_ui_api::UiOp::Palette(true)));
                e.prevent_default();
                return;
            }
            // Browser shortcuts (reload, print, find, history, source,
            // devtools, caret browsing) are not the app's; WebView2 would
            // act on them, as its accelerator keys stay on (plan 0071).
            let lower = key.to_ascii_lowercase();
            if matches!(key.as_str(), "F3" | "F5" | "F7" | "F12")
                || (ctrl
                    && matches!(
                        lower.as_str(),
                        "r" | "p" | "g" | "u" | "j" | "h" | "f" | "o"
                    ))
                || (ctrl && e.shift_key() && matches!(lower.as_str(), "i" | "c"))
            {
                e.prevent_default();
                return;
            }
            if key == "Escape" && palette.get_untracked() {
                palette.set(false);
                ui().act(Act::Ui(qv_ui_api::UiOp::Palette(false)));
                e.prevent_default();
                return;
            }
            if key == "Escape"
                || (ctrl && matches!(key.as_str(), "n" | "N" | "l" | "L" | "s" | "S"))
            {
                e.prevent_default();
                ui().key(key, ctrl);
            }
        }
    };
    let failed = u.sel((String::new(), String::new()), |f| match &f.body {
        Body::Failed { title, message } => (title.clone(), message.clone()),
        _ => Default::default(),
    });
    let fixture = u.sel(None, |f| f.fixture.clone());
    // The window's visibility: hidden, secret text is not drawn and Rust
    // drops a timed reveal, so a field comes back masked, not blank (plan
    // 0077). The handle is taken here: the listener runs outside any
    // reactive owner.
    let visibility = window_event_listener_untyped("visibilitychange", move |_| {
        let hidden = document().hidden();
        u.hidden.set(hidden);
        if hidden {
            bridge::enqueue(u.epoch(), Request::Hidden);
        }
    });
    on_cleanup(move || visibility.remove());
    view! {
        <div class="qv" data-mode=move || mode.get() data-qv-epoch=move || epoch.get().to_string() tabindex="-1"
            on:keydown=keys on:click={ let seen = seen.clone(); move |_| seen() }>
            <TitleBar palette/>
            {move || match kind.get() {
                Kind::None => ().into_any(),
                Kind::Failed => view! {
                    <div class="locked"><div class="locked-body">
                        <div class="wizard">
                            <h2>{move || failed.get().0}</h2>
                            <p>{move || failed.get().1}</p>
                            <p class="muted">"No vault has been opened by this window."</p>
                        </div>
                    </div></div>
                }.into_any(),
                Kind::Locked => view! { <locked::Locked/> }.into_any(),
                Kind::Unlocked => view! { <shell::Shell/> }.into_any(),
            }}
            <ResizeHandles/>
            <input id="qv-activity" class="qv-activity" type="text" tabindex="-1" aria-hidden="true" maxlength="0"
                on:input=move |e| { e.stop_propagation(); ui().activity(); }/>
            <input id="qv-preview-stop" class="qv-activity" type="text" tabindex="-1" aria-hidden="true" maxlength="0"
                on:input=move |e| { e.stop_propagation(); ui().act(Act::Ws(qv_ui_api::WsAct::ClosePreview)); }/>
            {move || fixture.get().map(|fx| view! {
                <input id="validation-result" data-fixture-root=fx.root data-peer-opened=fx.peer_opened.to_string()
                    on:input=move |e| ui().act(Act::Fixture(event_target_value(&e)))/>
            })}
        </div>
    }
}

/// Mounts the page and starts the frame stream.
#[wasm_bindgen(start)]
pub fn start() {
    let frame = RwSignal::new(None::<Frame>);
    let hidden = RwSignal::new(document().hidden());
    let u = Ui { frame, hidden };
    bridge::poll(move |f| frame.set(Some(f)));
    leptos::mount::mount_to_body(move || {
        provide_context(u);
        view! { <Root/> }
    });
}
