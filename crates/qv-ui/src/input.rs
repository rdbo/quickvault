// SPDX-License-Identifier: AGPL-3.0-or-later

//! Bounded inputs. Every keystroke moves the whole value to protected Rust
//! storage. A controlled input shows Rust's value and replaces what is in
//! the control only when that value is not what the user typed, so typing
//! never races. A secret is never part of a frame's controlled values: Rust
//! puts one into an input only as a one-time fill (plan 0078).
use crate::icons::{Icon, Svg};
use crate::ui;
use leptos::html;
use leptos::prelude::*;
use qv_ui_api::{Act, Field, LockedField, StrengthMeter, WsAct, WsField};
use std::cell::RefCell;
use std::rc::Rc;

/// A locked-screen input. `reveal` adds Show/Hide (typed codes only).
#[component]
pub(crate) fn SecretInput(
    field: LockedField,
    label: &'static str,
    id: &'static str,
    secret: bool,
    #[prop(into)] disabled: Signal<bool>,
    #[prop(optional)] autofocus: bool,
    #[prop(optional)] placeholder: &'static str,
    #[prop(optional)] reveal: bool,
    /// A new master password: rated once typing pauses (plan 0072).
    #[prop(optional)]
    rate: bool,
) -> impl IntoView {
    let shown = RwSignal::new(false);
    let pause = paused(Act::RatePassword);
    let input = view! {
        <input id=id type=move || if secret && !shown.get() { "password" } else { "text" }
            maxlength=if field == LockedField::Path { "4096" } else { "1024" }
            disabled=move || disabled.get() autofocus=autofocus placeholder=placeholder
            autocomplete="off" spellcheck="false" autocapitalize="off"
            on:input=move |e| {
                ui().input(Field::Locked(field), &event_target_value(&e));
                if rate {
                    pause();
                }
            }/>
    };
    view! {
        <div class="field">
            <label for=id>{label}</label>
            {if reveal {
                view! { <div class="reveal-wrap">{input}{reveal_toggle(shown, disabled)}</div> }.into_any()
            } else {
                input.into_any()
            }}
        </div>
    }
}

/// Sends `act` once input pauses for 400 ms: the live password rating and
/// the two-factor check ask Rust at most once per pause, never per
/// keystroke (0010 §4.2, plans 0072 and 0073). The page handle is taken
/// here: the timer runs outside any reactive owner, where `ui()` has no
/// context to find.
fn paused(act: Act) -> impl Fn() + Copy {
    let page = ui();
    let turn = StoredValue::new(0u64);
    let act = StoredValue::new(act);
    move || {
        turn.update_value(|t| *t = t.wrapping_add(1));
        let mine = turn.get_value();
        set_timeout(
            move || {
                if turn.try_get_value() == Some(mine)
                    && let Some(act) = act.try_get_value()
                {
                    page.act(act);
                }
            },
            std::time::Duration::from_millis(400),
        );
    }
}

/// The live strength of a new master password (0010 §4.2, plans 0072 and
/// 0075). One element for the whole form: the bar, label, bits and note
/// change in place, so the bar animates and the fields below never move.
/// Before the first rating the bar is empty. The Weak notice and the Fair
/// warning belong to it.
#[component]
pub(crate) fn Meter(#[prop(into)] meter: Signal<Option<StrengthMeter>>) -> impl IntoView {
    let level = move || meter.with(|m| m.as_ref().map(|m| m.level.min(3)));
    let class = move || match level() {
        Some(l) => format!("pwm m{l}"),
        None => "pwm".to_owned(),
    };
    let label = move || {
        meter.with(|m| {
            m.as_ref()
                .map_or_else(|| "Strength".to_owned(), |m| m.label.clone())
        })
    };
    let bits = move || {
        meter.with(|m| {
            m.as_ref()
                // Past zxcvbn's 100 characters the bits are a floor (0010 §4.2).
                .map(|m| {
                    if m.partial {
                        format!("{}+ bits", m.bits)
                    } else {
                        format!("about {} bits", m.bits)
                    }
                })
                .unwrap_or_default()
        })
    };
    let note = move || match level() {
        None => "Shows as you type.",
        Some(0) => "Easy to guess. You'll be asked to confirm it.",
        Some(1) => "Could be guessed. Longer is safer.",
        Some(2) => "Hard to guess.",
        Some(_) => "Very hard to guess.",
    };
    view! {
        <div class=class id="password-meter" role="status" aria-live="polite">
            <div class="pwm-bar" aria-hidden="true"><i></i><i></i><i></i><i></i></div>
            <div class="pwm-l"><b>{label}</b><span class="pwm-bits">{bits}</span></div>
            <div class="pwm-note">{note}</div>
        </div>
    }
}

/// A card number grouped as app.js groups it while typing (4-4-4-4, Amex
/// 4-6-5), for a filled card number.
fn group_card(value: &str) -> String {
    let digits: zeroize::Zeroizing<Vec<char>> = zeroize::Zeroizing::new(
        value
            .chars()
            .filter(char::is_ascii_digit)
            .take(19)
            .collect(),
    );
    let amex = matches!(digits.get(..2), Some(['3', '4' | '7']));
    let sizes: &[usize] = if amex { &[4, 6, 5] } else { &[4, 4, 4, 4, 3] };
    let mut out = String::with_capacity(digits.len() + sizes.len());
    let mut at = 0;
    for n in sizes {
        if at >= digits.len() {
            break;
        }
        if at > 0 {
            out.push(' ');
        }
        out.extend(&digits[at..(at + n).min(digits.len())]);
        at += n;
    }
    out
}

/// Show/Hide for a typed code (0014 §6.4, plan 0072). It flips only the
/// input's type; the value stays where the user typed it. The code is
/// masked again when the page is hidden or the form turns busy (submit);
/// leaving the form, a scan or a lock removes the control.
fn reveal_toggle(shown: RwSignal<bool>, disabled: Signal<bool>) -> impl IntoView {
    let hidden = window_event_listener_untyped("visibilitychange", move |_| {
        if document().hidden() {
            shown.set(false);
        }
    });
    on_cleanup(move || hidden.remove());
    Effect::new(move |_| {
        if disabled.get() {
            shown.set(false);
        }
    });
    view! {
        <button type="button" class="icon-btn reveal" data-qv-reveal="true"
            aria-label=move || if shown.get() { "Hide the code" } else { "Show the code" }
            aria-pressed=move || if shown.get() { "true" } else { "false" }
            on:click=move |_| shown.update(|s| *s = !*s)>
            {move || if shown.get() { view! { <Svg icon=Icon::EyeOff/> } } else { view! { <Svg icon=Icon::Eye/> } }}
        </button>
    }
}

/// One requested recovery word.
#[component]
pub(crate) fn WordInput(
    field: LockedField,
    id: &'static str,
    #[prop(into)] n: Signal<usize>,
    #[prop(into)] disabled: Signal<bool>,
) -> impl IntoView {
    view! {
        <div class="field">
            <label for=id>{move || format!("Word {}", n.get())}</label>
            <input id=id type="password" class="mono" maxlength="1024" disabled=move || disabled.get()
                autocomplete="off" spellcheck="false" autocapitalize="off"
                on:input=move |e| ui().input(Field::Locked(field), &event_target_value(&e))/>
        </div>
    }
}

/// Input kinds.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Single-line text.
    Line,
    /// Masked secret; Rust sets it only by a fill.
    Secret,
    /// Multi-line text.
    Multi,
}

/// The echo rule's state: what the user last typed.
#[derive(Clone, Default)]
struct Echo(Rc<RefCell<Option<String>>>);

/// One bounded workspace input. `value` makes it
/// controlled.
#[component]
pub(crate) fn Input(
    field: WsField,
    #[prop(into)] label: String,
    kind: Kind,
    #[prop(optional, into)] value: Option<Signal<String>>,
    #[prop(optional, into)] disabled: Signal<bool>,
    #[prop(optional)] autofocus: bool,
    #[prop(optional)] bare: bool,
    #[prop(optional)] class: &'static str,
    #[prop(optional, into)] placeholder: String,
    /// `card`: digits only, grouped as typed (app.js), numeric keyboard.
    #[prop(optional)]
    format: &'static str,
    /// Show/Hide for a secret line (typed codes only, plan 0072).
    #[prop(optional)]
    reveal: bool,
    /// Rust's timed Show of a secret line (the item editor, plan 0077):
    /// while true the input shows as text. Only its type changes, so the
    /// typed value stays.
    #[prop(optional, into)]
    show: Signal<bool>,
    /// Ask Rust once typing pauses: a new master password is rated (plan
    /// 0072), a two-factor setup input checked (plan 0073).
    #[prop(optional)]
    rate: bool,
    /// Rust's fill for a protected editor input: (serial, value), plan 0078.
    #[prop(optional, into)]
    fill: Option<Signal<Option<(u32, String)>>>,
) -> impl IntoView {
    let shown = RwSignal::new(false);
    // What a pause asks Rust: a two-factor setup input is checked, a new
    // master password rated (plans 0072, 0073).
    let pause = paused(Act::Ws(if field == WsField::TotpInput {
        WsAct::TotpCheck
    } else {
        WsAct::RatePassword
    }));
    let id = field.dom_id();
    let limit = field.limit(kind == Kind::Multi).to_string();
    let controlled = value.is_some();
    let echo = Echo::default();
    let initial = value.map(|v| v.get_untracked()).unwrap_or_default();
    let line = NodeRef::<html::Input>::new();
    let area = NodeRef::<html::Textarea>::new();
    // Typed into since the input last gained or lost focus. A fill is
    // drawn only if not: the load runs on focus and every other fill
    // follows a click elsewhere, so a fill older than what is typed is
    // skipped, and Rust drops it when that typing arrives (plan 0078).
    let typed = StoredValue::new(false);
    if let (Some(fill), WsField::Replacement(index)) = (fill, field) {
        let applied = StoredValue::new(None::<u32>);
        Effect::new(move |_| {
            let Some((serial, v)) = fill.get() else {
                return;
            };
            // Tracked, so a fill that comes with the row waits for its input.
            let (input, textarea) = (line.get(), area.get());
            if applied.get_value() == Some(serial) || (input.is_none() && textarea.is_none()) {
                return;
            }
            applied.set_value(Some(serial));
            if typed.get_value() {
                return;
            }
            let v = zeroize::Zeroizing::new(v);
            let v = if format == "card" {
                zeroize::Zeroizing::new(group_card(&v))
            } else {
                v
            };
            if let Some(el) = input
                && el.value() != *v
            {
                el.set_value(&v);
                // The card preview follows the input (app.js).
                if let Ok(e) = web_sys::Event::new("qv-fill") {
                    let _ = el.dispatch_event(&e);
                }
            }
            if let Some(el) = textarea
                && el.value() != *v
            {
                el.set_value(&v);
            }
            ui().act(Act::Ws(WsAct::Filled(index, serial)));
        });
    }
    if let Some(value) = value {
        let echo = echo.clone();
        Effect::new(move |_| {
            let v = value.get();
            let typed = echo.0.borrow().clone();
            if typed.as_deref() == Some(v.as_str()) {
                return;
            }
            *echo.0.borrow_mut() = None;
            if let Some(el) = line.get_untracked()
                && el.value() != v
            {
                el.set_value(&v);
            }
            if let Some(el) = area.get_untracked()
                && el.value() != v
            {
                el.set_value(&v);
            }
        });
    }
    let on_input = {
        let echo = echo.clone();
        move |e: web_sys::Event| {
            typed.set_value(true);
            let v = event_target_value(&e);
            if controlled {
                *echo.0.borrow_mut() = Some(v.clone());
            }
            ui().input(Field::Ws(field), &v);
            if rate {
                pause();
            }
        }
    };
    let aria = if bare { label.clone() } else { String::new() };
    let control = if kind == Kind::Multi {
        view! {
            <textarea node_ref=area id=id.clone() class=class maxlength=limit disabled=move || disabled.get()
                autofocus=autofocus placeholder=placeholder spellcheck="false" autocomplete="off"
                aria-label=aria data-qv-controlled=if controlled { "true" } else { "false" }
                on:focus=move |_| typed.set_value(false) on:blur=move |_| typed.set_value(false)
                prop:value=initial on:input=on_input></textarea>
        }
        .into_any()
    } else {
        view! {
            <input node_ref=line id=id.clone() class=class type=move || if kind == Kind::Secret && !shown.get() && !show.get() { "password" } else { "text" }
                maxlength=limit disabled=move || disabled.get() autofocus=autofocus
                data-qv-format=format inputmode=if format.is_empty() { "text" } else { "numeric" }
                placeholder=placeholder autocomplete="off" spellcheck="false" autocapitalize="off"
                aria-label=aria data-qv-controlled=if controlled { "true" } else { "false" }
                on:focus=move |_| typed.set_value(false) on:blur=move |_| typed.set_value(false)
                prop:value=initial on:input=on_input/>
        }
        .into_any()
    };
    let control = if reveal && kind == Kind::Secret {
        view! { <div class="reveal-wrap">{control}{reveal_toggle(shown, disabled)}</div> }
            .into_any()
    } else {
        control
    };
    if bare {
        return control;
    }
    view! { <div class="field"><label for=id>{label}</label>{control}</div> }.into_any()
}
