use std::time::Duration;

use dioxus::prelude::*;
use jiff::{ToSpan as _, civil::Date};
use shared::{
  Timestamp, Uuid,
  api::{Count, ReminderPreview, SessionInput},
  model::{Location, PermissionLevel as Level, Resource, RsvpStatus, Session},
};

use crate::{
  api, fmt,
  icons::{I, Icon},
  live::{self, can},
  ui::{self, done},
};

#[derive(Clone, PartialEq)]
enum Dialog {
  Edit(Option<Session>),
  Details(Session),
  Delete(Session),
  Clear,
}

fn day_of(at: Timestamp) -> Date {
  at.in_zone(&fmt::zone()).date()
}

fn location_name(id: Uuid) -> String {
  live::LOCATIONS
    .read()
    .get(&id.to_string())
    .map_or_else(|| "Unknown".to_owned(), |l| l.name.clone())
}

#[component]
pub fn Sessions() -> Element {
  let mut search = use_signal(String::new);
  let mut state = use_signal(String::new);
  let mut day = use_signal(|| None::<Date>);
  let mut calendar = use_signal(|| false);
  let mut dialog = use_signal(|| None::<Dialog>);
  let write = can(Resource::Sessions, Level::Write);
  let delete = can(Resource::Sessions, Level::Delete);
  let now = Timestamp::now();
  let all: Vec<Session> = live::SESSIONS.read().values().cloned().collect();
  let attendance = live::ATTENDANCE.read();
  let rsvps = live::RSVPS.read();
  let mut sessions: Vec<Session> = all
    .iter()
    .filter(|s| ui::matches(&search(), &[&location_name(s.location_id)]))
    .filter(|s| match state().as_str() {
      "scheduled" => !s.finished,
      "finished" => s.finished,
      _ => true,
    })
    .filter(|s| day().is_none_or(|d| day_of(s.start_time) == d))
    .cloned()
    .collect();
  sessions.sort_by_key(|s| std::cmp::Reverse(s.start_time));
  let month = day_of(now);
  let this_month = all.iter().filter(|s| {
    let d = day_of(s.start_time);
    d.year() == month.year() && d.month() == month.month()
  });
  let mut seen: Vec<Uuid> = attendance.values().map(|a| a.team_member_id).collect();
  seen.sort_unstable();
  seen.dedup();
  let stats = [
    ("Total", all.len(), "var(--color-neutral)", I::Calendar),
    (
      "Active",
      all.iter().filter(|s| !s.finished && s.start_time <= now).count(),
      "var(--color-success)",
      I::Activity,
    ),
    ("Upcoming", all.iter().filter(|s| s.start_time > now).count(), "var(--color-info)", I::Clock),
    ("This month", this_month.count(), "var(--color-primary)", I::Calendar),
    ("Members seen", seen.len(), "var(--tk-overtime)", I::Users),
  ];
  rsx! {
    ui::Page {
      title: "Sessions",
      actions: rsx! {
        div { class: "join",
          button {
            class: if calendar() { "btn join-item" } else { "btn join-item btn-active" },
            onclick: move |_| calendar.set(false),
            "Table"
          }
          button {
            class: if calendar() { "btn join-item btn-active" } else { "btn join-item" },
            onclick: move |_| calendar.set(true),
            "Calendar"
          }
        }
        if write {
          button {
            class: "btn btn-primary gap-2",
            onclick: move |_| dialog.set(Some(Dialog::Edit(None))),
            Icon { i: I::Plus }
            "Add session"
          }
        }
        if delete {
          button {
            class: "btn btn-ghost text-error gap-2",
            onclick: move |_| dialog.set(Some(Dialog::Clear)),
            Icon { i: I::Trash }
            "Clear all"
          }
        }
      },
      div { class: "grid grid-cols-2 gap-3 md:grid-cols-5 stagger",
        for (label , value , accent , icon) in stats {
          ui::Kpi {
            label,
            value: value.to_string(),
            accent,
            icon,
          }
        }
      }
      if calendar() {
        Month {
          sessions: all.clone(),
          selected: day(),
          on_pick: move |d| {
              day.set(Some(d));
              calendar.set(false);
          },
        }
      } else {
        div { class: "flex flex-wrap gap-2",
          input {
            class: "input flex-1 min-w-48",
            placeholder: "Search by location\u{2026}",
            value: "{search}",
            oninput: move |e| search.set(e.value()),
          }
          select {
            class: "select w-40",
            onchange: move |e| state.set(e.value()),
            option { value: "", "All" }
            option { value: "scheduled", "Scheduled" }
            option { value: "finished", "Finished" }
          }
          input {
            class: "input w-44",
            r#type: "date",
            value: day().map(|d| d.to_string()).unwrap_or_default(),
            onchange: move |e| day.set(e.value().parse().ok()),
          }
          if day().is_some() {
            button {
              class: "btn btn-ghost",
              onclick: move |_| day.set(None),
              "Any day"
            }
          }
        }
        div { class: "card bg-base-100 overflow-x-auto",
          table { class: "table",
            thead {
              tr {
                th { "Date" }
                th { "Time" }
                th { "Location" }
                th { "Members" }
                th { "RSVPs" }
                th { "Status" }
                th {}
              }
            }
            tbody {
              for session in sessions {
                tr { key: "{session.id}",
                  td { "{fmt::date(session.start_time)}" }
                  td {
                    "{fmt::time(session.start_time)} \u{2013} {fmt::time(session.end_time)}"
                  }
                  td { "{location_name(session.location_id)}" }
                  td {
                    {attendance.values().filter(|a| a.session_id == session.id).count().to_string()}
                  }
                  td {
                    span { class: "text-success",
                      {
                          rsvps
                              .values()
                              .filter(|r| r.session_id == session.id && r.status == RsvpStatus::Going)
                              .count()
                              .to_string()
                      }
                    }
                    " / "
                    span { class: "text-error",
                      {
                          rsvps
                              .values()
                              .filter(|r| r.session_id == session.id && r.status == RsvpStatus::NotGoing)
                              .count()
                              .to_string()
                      }
                    }
                  }
                  td {
                    if session.finished {
                      span { class: "badge badge-ghost", "Finished" }
                    } else if session.start_time <= now {
                      span { class: "inline-flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-success",
                        ui::LiveDot {}
                        "Active"
                      }
                    } else {
                      span { class: "badge badge-info badge-soft",
                        "Scheduled"
                      }
                    }
                  }
                  td { class: "text-right whitespace-nowrap",
                    button {
                      class: "btn btn-sm btn-ghost gap-1",
                      onclick: {
                          let s = session.clone();
                          move |_| dialog.set(Some(Dialog::Details(s.clone())))
                      },
                      "Details"
                      Icon { i: I::ChevronRight, class: "size-3.5" }
                    }
                    if write {
                      button {
                        class: "btn btn-sm btn-ghost btn-square",
                        title: "Edit",
                        onclick: {
                            let s = session.clone();
                            move |_| dialog.set(Some(Dialog::Edit(Some(s.clone()))))
                        },
                        Icon { i: I::Pencil }
                      }
                    }
                    if delete {
                      button {
                        class: "btn btn-sm btn-ghost btn-square text-error",
                        title: "Delete",
                        onclick: {
                            let s = session.clone();
                            move |_| dialog.set(Some(Dialog::Delete(s.clone())))
                        },
                        Icon { i: I::Trash }
                      }
                    }
                  }
                }
              }
            }
          }
          if all.is_empty() {
            ui::Empty { text: "No sessions yet. Add one, or import a schedule in Setup." }
          }
        }
      }
    }
    match dialog() {
        None => rsx! {},
        Some(Dialog::Edit(session)) => rsx! {
          SessionDialog { session, on_close: move |_| dialog.set(None) }
        },
        Some(Dialog::Details(session)) => rsx! {
          Details { session, on_close: move |_| dialog.set(None) }
        },
        Some(Dialog::Delete(session)) => rsx! {
          ui::Confirm {
            title: "Delete session",
            message: format!(
                "Delete the {} session on {}? Its attendance and reminders go with it.",
                location_name(session.location_id),
                fmt::date(session.start_time),
            ),
            action: "Delete",
            on_close: move |_| dialog.set(None),
            on_confirm: move |_| {
                spawn(async move {
                    done(
                        api::delete(&format!("sessions/{}", session.id)).await,
                        "Session deleted",
                    );
                });
            },
          }
        },
        Some(Dialog::Clear) => rsx! {
          ui::Confirm {
            title: "Clear all sessions",
            message: "Delete every session, along with their attendance and reminders? This can't be undone.",
            action: "Delete all",
            on_close: move |_| dialog.set(None),
            on_confirm: move |_| {
                spawn(async move {
                    if let Some(Count { count }) = done(
                        api::post_empty::<Count>("sessions/clear").await,
                        "",
                    ) {
                        ui::toast(
                            ui::Tone::Success,
                            "Deleted",
                            &fmt::plural(
                                usize::try_from(count).unwrap_or(0),
                                "session",
                                "sessions",
                            ),
                        );
                    }
                });
            },
          }
        },
    }
  }
}

#[component]
fn Month(sessions: Vec<Session>, selected: Option<Date>, on_pick: EventHandler<Date>) -> Element {
  let today = day_of(Timestamp::now());
  let mut first = use_signal(|| selected.unwrap_or(today).first_of_month());
  let start = first()
    .checked_sub(i64::from(first().weekday().to_monday_zero_offset()).days())
    .unwrap_or(first());
  let days: Vec<Date> =
    (0..42).filter_map(|i| start.checked_add(i64::from(i).days()).ok()).collect();
  let title = first().strftime("%B %Y").to_string();
  rsx! {
    div { class: "card bg-base-100",
      div { class: "card-body",
        div { class: "flex items-center justify-between",
          button {
            class: "btn btn-ghost",
            onclick: move |_| first.set(first().checked_sub(1.month()).unwrap_or(first())),
            "\u{2039}"
          }
          h2 { class: "card-title", "{title}" }
          button {
            class: "btn btn-ghost",
            onclick: move |_| first.set(first().checked_add(1.month()).unwrap_or(first())),
            "\u{203a}"
          }
        }
        div { class: "grid grid-cols-7 gap-1 text-center text-xs opacity-60",
          for name in ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] {
            div { "{name}" }
          }
        }
        div { class: "grid grid-cols-7 gap-1",
          for d in days {
            {
                let count = sessions.iter().filter(|s| day_of(s.start_time) == d).count();
                let faded = if d.month() == first().month() { "" } else { "opacity-40" };
                let ring = if d == today { "ring-2 ring-primary" } else { "" };
                rsx! {
                  button {
                    class: "btn btn-ghost h-16 flex-col items-start justify-start p-1 {faded} {ring}",
                    onclick: move |_| on_pick.call(d),
                    span { "{d.day()}" }
                    if count > 0 {
                      span { class: "badge badge-primary badge-sm", "{count}" }
                    }
                  }
                }
            }
          }
        }
      }
    }
  }
}

#[component]
fn SessionDialog(session: Option<Session>, on_close: EventHandler) -> Element {
  let id = session.as_ref().map(|s| s.id);
  let default_start = Timestamp::now() + Duration::from_secs(86_400);
  let mut start =
    use_signal(|| fmt::input_value(session.as_ref().map_or(default_start, |s| s.start_time)));
  let mut end = use_signal(|| {
    fmt::input_value(
      session.as_ref().map_or(default_start + Duration::from_secs(3 * 3600), |s| s.end_time),
    )
  });
  let mut location =
    use_signal(|| session.as_ref().map(|s| s.location_id.to_string()).unwrap_or_default());
  let mut finished = use_signal(|| session.as_ref().is_some_and(|s| s.finished));
  let mut late = use_signal(|| None::<(SessionInput, ReminderPreview)>);
  let mut error = use_signal(|| None::<String>);
  let mut locations: Vec<Location> = live::LOCATIONS.read().values().cloned().collect();
  locations.sort_by(|a, b| a.name.cmp(&b.name));
  let save = move |input: SessionInput| async move {
    let saved = match id {
      Some(id) => api::put::<Session>(&format!("sessions/{id}"), &input).await,
      None => api::post::<Session>("sessions", &input).await,
    };
    if done(saved, "Session saved").is_some() {
      on_close.call(());
    }
  };
  let submit = move |event: FormEvent| async move {
    event.prevent_default();
    error.set(None);
    let (Some(start_time), Some(end_time)) = (fmt::from_input(&start()), fmt::from_input(&end()))
    else {
      error.set(Some("Pick a start and an end".into()));
      return;
    };
    if end_time <= start_time {
      error.set(Some("The end must be after the start".into()));
      return;
    }
    let Ok(location_id) = location().parse() else {
      error.set(Some("Pick a location".into()));
      return;
    };
    let input = SessionInput {
      start_time,
      end_time,
      location_id,
      finished: finished(),
      send_late_reminders: false,
    };
    if id.is_none()
      && let Some(preview) =
        done(api::post::<ReminderPreview>("sessions/preview", &input).await, "")
      && !preview.late_reminders.is_empty()
    {
      late.set(Some((input, preview)));
      return;
    }
    save(input).await;
  };
  rsx! {
    ui::Modal {
      title: if id.is_some() { "Edit session" } else { "Add session" },
      on_close,
      if let Some((input, preview)) = late() {
        {
            let which = preview
                .late_reminders
                .iter()
                .map(|k| fmt::notification_kind(*k).to_lowercase())
                .collect::<Vec<_>>()
                .join(" and ");
            let with = SessionInput {
                send_late_reminders: true,
                ..input.clone()
            };
            rsx! {
              p {
                "This session starts {preview.relative_day}, already inside the reminder window. Send the {which} now?"
              }
              p { class: "text-sm opacity-70 mt-2", "The session is created either way." }
              div { class: "modal-action",
                button { class: "btn", onclick: move |_| save(input.clone()), "Create without" }
                button { class: "btn btn-primary", onclick: move |_| save(with.clone()), "Create and send" }
              }
            }
        }
      } else {
        form { onsubmit: submit,
          ui::Field { label: "Location",
            select {
              class: "select w-full",
              onchange: move |e| location.set(e.value()),
              option { value: "", "Pick one" }
              for l in locations {
                option {
                  value: "{l.id}",
                  selected: l.id.to_string() == location(),
                  "{l.name}"
                }
              }
            }
          }
          div { class: "grid gap-x-4 sm:grid-cols-2",
            ui::Field { label: "Start",
              input {
                class: "input w-full",
                r#type: "datetime-local",
                value: "{start}",
                onchange: move |e| start.set(e.value()),
              }
            }
            ui::Field { label: "End",
              input {
                class: "input w-full",
                r#type: "datetime-local",
                value: "{end}",
                onchange: move |e| end.set(e.value()),
              }
            }
          }
          if id.is_some() {
            label { class: "label gap-2 mt-2",
              input {
                r#type: "checkbox",
                class: "checkbox",
                checked: finished(),
                onchange: move |e| finished.set(e.checked()),
              }
              "Finished"
            }
          }
          if let Some(message) = error() {
            div { role: "alert", class: "alert alert-error mt-3", "{message}" }
          }
          div { class: "modal-action",
            button {
              class: "btn btn-ghost",
              r#type: "button",
              onclick: move |_| on_close.call(()),
              "Cancel"
            }
            button { class: "btn btn-primary", r#type: "submit", "Save" }
          }
        }
      }
    }
  }
}

#[component]
fn Details(session: Session, on_close: EventHandler) -> Element {
  let team = live::TEAM.read();
  let name =
    |id: Uuid| team.get(&id.to_string()).map_or_else(|| "Unknown".to_owned(), |m| m.name());
  let mut rows: Vec<_> =
    live::ATTENDANCE.read().values().filter(|a| a.session_id == session.id).cloned().collect();
  rows.sort_by_key(|a| a.check_in_time);
  let done_count = rows.iter().filter(|a| !a.is_open()).count();
  let rsvps: Vec<_> =
    live::RSVPS.read().values().filter(|r| r.session_id == session.id).cloned().collect();
  let going = rsvps.iter().filter(|r| r.status == RsvpStatus::Going).count();
  rsx! {
    ui::Modal { title: "Session details", on_close, wide: true,
      div { class: "grid gap-2 sm:grid-cols-2 mb-4",
        div {
          span { class: "opacity-70", "Location: " }
          "{location_name(session.location_id)}"
        }
        div {
          span { class: "opacity-70", "When: " }
          "{fmt::span(session.start_time, session.end_time)}"
        }
        if let (Some(a), Some(b)) = (session.actual_start_time, session.actual_end_time) {
          div {
            span { class: "opacity-70", "Actual: " }
            "{fmt::time(a)} \u{2013} {fmt::time(b)}"
          }
        }
        if can(Resource::SessionRsvps, Level::Read) {
          div {
            span { class: "opacity-70", "RSVPs: " }
            "{going} going, {rsvps.len() - going} not going"
          }
        }
      }
      h4 { class: "font-semibold mb-2", "Members ({rows.len()}, {done_count} checked out)" }
      if rows.is_empty() {
        ui::Empty { text: "Nobody checked in." }
      }
      div { class: "max-h-[50vh] overflow-y-auto",
        table { class: "table table-sm",
          tbody {
            for a in rows {
              tr { key: "{a.id}",
                td { "{name(a.team_member_id)}" }
                td {
                  "{fmt::time(a.check_in_time)} \u{2013} "
                  {a.check_out_time.map(fmt::time).unwrap_or_else(|| "still in".into())}
                }
                td { class: "text-xs opacity-70",
                  {a.checkout_source.map(fmt::source).unwrap_or_default()}
                }
              }
            }
          }
        }
      }
    }
  }
}
