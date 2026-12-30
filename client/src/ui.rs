use std::{sync::atomic::AtomicU64, time::Duration};

use dioxus::prelude::*;

use crate::platform;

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
    div { class: "toast toast-end toast-bottom z-50",
      for t in TOASTS.read().iter() {
        div {
          key: "{t.id}",
          class: match t.tone {
              Tone::Success => "alert alert-success",
              Tone::Info => "alert alert-info",
              Tone::Warning => "alert alert-warning",
              Tone::Error => "alert alert-error",
          },
          div { class: "flex flex-col",
            span { class: "font-semibold", "{t.title}" }
            for line in t.message.lines() {
              span { class: "text-sm", "{line}" }
            }
          }
        }
      }
    }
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
      div { class: if wide { "modal-box max-w-4xl" } else { "modal-box" },
        h3 { class: "text-lg font-bold mb-4", "{title}" }
        {children}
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
        button { class: "btn", onclick: move |_| on_close.call(()), "Cancel" }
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
    div { class: "flex flex-col gap-4 p-6",
      div { class: "flex flex-wrap items-center justify-between gap-3",
        div {
          h1 { class: "text-2xl font-bold", "{title}" }
          if !subtitle.is_empty() {
            p { class: "text-sm opacity-70", "{subtitle}" }
          }
        }
        div { class: "flex flex-wrap gap-2", {actions} }
      }
      {children}
    }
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
    div { class: "p-8 text-center opacity-60", "{text}" }
  }
}

pub fn matches(search: &str, values: &[&str]) -> bool {
  let search = search.trim().to_lowercase();
  search.is_empty()
    || search.split_whitespace().all(|word| values.iter().any(|v| v.to_lowercase().contains(word)))
}
