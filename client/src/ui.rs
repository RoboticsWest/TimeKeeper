use std::{sync::atomic::AtomicU64, time::Duration};

use dioxus::prelude::*;

use crate::{
  icons::{I, Icon},
  platform,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
  Success,
  Info,
  Warning,
  Error,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
  id: u64,
  tone: Tone,
  title: String,
  message: String,
}

pub static TOASTS: GlobalSignal<Vec<Toast>> = Signal::global(Vec::new);

pub fn toast(tone: Tone, title: &str, message: &str) {
  static NEXT: AtomicU64 = AtomicU64::new(0);
  let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
  TOASTS.write().push(Toast { id, tone, title: title.to_owned(), message: message.to_owned() });
  dioxus::core::spawn_forever(async move {
    platform::sleep(Duration::from_secs(if tone == Tone::Error { 8 } else { 4 })).await;
    TOASTS.write().retain(|t| t.id != id);
  });
}

pub fn done<T>(result: Result<T, String>, success: &str) -> Option<T> {
  match result {
    Ok(value) => {
      if !success.is_empty() {
        toast(Tone::Success, success, "");
      }
      Some(value)
    }
    Err(error) => {
      toast(Tone::Error, "That didn't work", &error);
      None
    }
  }
}

#[component]
pub fn Toasts() -> Element {
  rsx! {
    div { class: "fixed bottom-4 right-4 z-[60] flex w-96 max-w-[calc(100vw-2rem)] flex-col gap-2",
      for t in TOASTS.read().iter() {
        div {
          key: "{t.id}",
          class: "panel animate-slide flex items-start gap-3 border-l-4 px-4 py-3",
          border_left_color: tone_color(t.tone),
          span { color: tone_color(t.tone),
            Icon {
              i: match t.tone {
                  Tone::Success => I::Check,
                  Tone::Info => I::Activity,
                  Tone::Warning | Tone::Error => I::Warning,
              },
              class: "size-5 mt-0.5",
            }
          }
          div { class: "flex min-w-0 flex-col",
            span { class: "font-semibold", "{t.title}" }
            for line in t.message.lines() {
              span { class: "text-sm opacity-75", "{line}" }
            }
          }
        }
      }
    }
  }
}

pub const fn tone_color(tone: Tone) -> &'static str {
  match tone {
    Tone::Success => "var(--color-success)",
    Tone::Info => "var(--color-primary)",
    Tone::Warning => "var(--color-warning)",
    Tone::Error => "var(--color-error)",
  }
}

#[component]
pub fn Modal(
  title: String,
  on_close: EventHandler,
  children: Element,
  #[props(default)] wide: bool,
) -> Element {
  rsx! {
    div { class: "modal modal-open",
      div { class: if wide { "modal-box max-w-4xl p-0" } else { "modal-box p-0" },
        div { class: "flex items-center justify-between border-b border-line px-6 py-4",
          h3 { class: "text-base font-bold", "{title}" }
          button {
            class: "btn btn-ghost btn-sm btn-square",
            "aria-label": "Close",
            onclick: move |_| on_close.call(()),
            Icon { i: I::X }
          }
        }
        div { class: "px-6 py-5", {children} }
      }
      div { class: "modal-backdrop", onclick: move |_| on_close.call(()) }
    }
  }
}

#[component]
pub fn Confirm(
  title: String,
  message: String,
  action: String,
  on_confirm: EventHandler,
  on_close: EventHandler,
) -> Element {
  rsx! {
    Modal { title, on_close,
      p { class: "whitespace-pre-line", "{message}" }
      div { class: "modal-action",
        button { class: "btn btn-ghost", onclick: move |_| on_close.call(()), "Cancel" }
        button {
          class: "btn btn-error",
          onclick: move |_| {
              on_confirm.call(());
              on_close.call(());
          },
          "{action}"
        }
      }
    }
  }
}

#[component]
pub fn Page(
  title: String,
  #[props(default)] subtitle: String,
  actions: Option<Element>,
  children: Element,
) -> Element {
  rsx! {
    div { class: "sticky top-0 z-20 border-b border-line bg-app/85 backdrop-blur",
      div { class: "flex flex-wrap items-center justify-between gap-3 px-6 py-4",
        div { class: "min-w-0",
          h1 { class: "text-xl font-bold tracking-tight", "{title}" }
          if !subtitle.is_empty() {
            p { class: "text-xs opacity-60 mt-0.5", "{subtitle}" }
          }
        }
        div { class: "flex flex-wrap items-center gap-2", {actions} }
      }
    }
    div { class: "animate-rise flex flex-col gap-4 p-6", {children} }
  }
}

#[component]
pub fn Field(label: String, #[props(default)] hint: String, children: Element) -> Element {
  rsx! {
    fieldset { class: "fieldset",
      legend { class: "fieldset-legend", "{label}" }
      {children}
      if !hint.is_empty() {
        p { class: "label whitespace-normal", "{hint}" }
      }
    }
  }
}

#[component]
pub fn Empty(text: String) -> Element {
  rsx! {
    div { class: "flex flex-col items-center gap-2 p-10 text-center text-sm opacity-55",
      Icon { i: I::Activity, class: "size-6" }
      "{text}"
    }
  }
}

#[component]
pub fn Kpi(
  label: String,
  value: String,
  #[props(default)] sub: String,
  #[props(default = "var(--color-primary)".to_owned())] accent: String,
  icon: I,
) -> Element {
  rsx! {
    div { class: "kpi",
      div { class: "absolute inset-x-0 top-0 h-[3px]", background: "{accent}" }
      div { class: "flex items-center justify-between",
        span { class: "eyebrow", "{label}" }
        span { color: "{accent}",
          Icon { i: icon }
        }
      }
      div { class: "mt-2 text-2xl font-bold tabular-nums tracking-tight", "{value}" }
      if !sub.is_empty() {
        div { class: "mt-0.5 text-xs opacity-60", "{sub}" }
      }
    }
  }
}

pub fn initials(name: &str) -> String {
  let words: Vec<&str> = name
    .split(|c: char| c.is_whitespace() || c == '|')
    .filter(|w| w.chars().next().is_some_and(char::is_alphanumeric))
    .collect();
  let pick = |w: &str| w.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
  match words.as_slice() {
    [] => "?".to_owned(),
    [one] => one.chars().take(2).collect::<String>().to_uppercase(),
    [first, second, ..] => pick(first) + &pick(second),
  }
}

#[component]
pub fn Avatar(
  name: String,
  mentor: bool,
  #[props(default = "size-9 text-xs".to_owned())] class: String,
) -> Element {
  rsx! {
    span {
      class: "inline-flex shrink-0 items-center justify-center font-bold {class}",
      class: if mentor { "bg-brand-700 text-white" } else { "bg-primary/12 text-primary" },
      "{initials(&name)}"
    }
  }
}

#[component]
pub fn LiveDot(#[props(default = "var(--color-success)".to_owned())] color: String) -> Element {
  rsx! {
    span {
      class: "inline-block size-2 shrink-0 rounded-full animate-pulse-dot",
      color: "{color}",
      background: "{color}",
    }
  }
}

pub fn matches(search: &str, values: &[&str]) -> bool {
  let search = search.trim().to_lowercase();
  search.is_empty()
    || search.split_whitespace().all(|word| values.iter().any(|v| v.to_lowercase().contains(word)))
}

#[component]
pub fn AutoScroll(
  items: usize,
  render: Callback<(), Element>,
  #[props(default = 2.5)] secs_per_item: f64,
) -> Element {
  let mut outer = use_signal(|| None::<std::rc::Rc<MountedData>>);
  let mut inner = use_signal(|| None::<std::rc::Rc<MountedData>>);
  let mut moving = use_signal(|| false);
  use_future(move || async move {
    loop {
      if let (Some(o), Some(i)) = (outer.peek().clone(), inner.peek().clone())
        && let (Ok(o), Ok(i)) = (o.get_client_rect().await, i.get_client_rect().await)
      {
        let overflow = i.height() > o.height() + 1.0;
        if overflow != *moving.peek() {
          moving.set(overflow);
        }
      }
      platform::sleep(Duration::from_millis(1500)).await;
    }
  });
  #[allow(clippy::cast_precision_loss)]
  let duration = (items.max(1) as f64 * secs_per_item).max(8.0);
  rsx! {
    div {
      class: "relative h-full overflow-hidden",
      class: if moving() { "[mask-image:linear-gradient(transparent,black_1.5rem,black_calc(100%-1.5rem),transparent)]" },
      onmounted: move |e| outer.set(Some(e.data())),
      div {
        class: if moving() { "marquee" },
        animation_duration: "{duration}s",
        div { onmounted: move |e| inner.set(Some(e.data())), {render.call(())} }
        if moving() {
          div { "aria-hidden": "true", {render.call(())} }
        }
      }
    }
  }
}
