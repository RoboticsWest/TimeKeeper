use std::time::Duration;

use dioxus::prelude::*;
use shared::{
  Timestamp, Uuid,
  api::{AttendanceInput, Count},
  model::{Attendance, MemberType, PermissionLevel as Level, Resource},
};

use crate::{
  api, fmt,
  icons::{I, Icon},
  live::{self, can},
  ui::{self, done},
};

#[derive(Clone, PartialEq)]
enum Dialog {
  Edit(Attendance),
  Delete(Attendance),
  Clear,
}

fn member_name(id: Uuid) -> String {
  live::TEAM.read().get(&id.to_string()).map_or_else(|| "Unknown".to_owned(), |m| m.name())
}

fn session_label(id: Uuid) -> String {
  let sessions = live::SESSIONS.read();
  let Some(session) = sessions.get(&id.to_string()) else { return "Unknown session".into() };
  let location = live::LOCATIONS
    .read()
    .get(&session.location_id.to_string())
    .map(|l| l.name.clone())
    .unwrap_or_default();
  format!("{} @ {location}", fmt::date(session.start_time))
}

#[component]
pub fn AttendancePage() -> Element {
  let mut search = use_signal(String::new);
  let mut state = use_signal(String::new);
  let mut kind = use_signal(|| None::<MemberType>);
  let mut days = use_signal(|| 0_u64);
  let mut dialog = use_signal(|| None::<Dialog>);
  let write = can(Resource::Attendance, Level::Write);
  let delete = can(Resource::Attendance, Level::Delete);
  let since = (days() > 0).then(|| Timestamp::now() - Duration::from_secs(days() * 86_400));
  let team = live::TEAM.read().clone();
  let mut rows: Vec<Attendance> = live::ATTENDANCE
    .read()
    .values()
    .filter(|a| match state().as_str() {
      "open" => a.is_open(),
      "done" => !a.is_open(),
      _ => true,
    })
    .filter(|a| since.is_none_or(|s| a.check_in_time >= s))
    .filter(|a| {
      let member = team.get(&a.team_member_id.to_string());
      kind().is_none_or(|k| member.is_some_and(|m| m.member_type == k))
        && ui::matches(&search(), &[&member.map(|m| m.name()).unwrap_or_default()])
    })
    .cloned()
    .collect();
  rows.sort_by_key(|a| std::cmp::Reverse(a.check_in_time));
  let total = rows.len();
  rows.truncate(500);
  rsx! {
    ui::Page {
      title: "Attendance",
      subtitle: if total > 500 { format!("Newest 500 of {total} records") } else { fmt::plural(total, "record", "records") },
      actions: rsx! {
        if delete {
          button {
            class: "btn btn-ghost text-error gap-2",
            onclick: move |_| dialog.set(Some(Dialog::Clear)),
            Icon { i: I::Trash }
            "Clear all"
          }
        }
      },
      div { class: "flex flex-wrap gap-2",
        input {
          class: "input flex-1 min-w-48",
          placeholder: "Search members\u{2026}",
          value: "{search}",
          oninput: move |e| search.set(e.value()),
        }
        select {
          class: "select w-40",
          onchange: move |e| state.set(e.value()),
          option { value: "", "All states" }
          option { value: "open", "Checked in" }
          option { value: "done", "Completed" }
        }
        select {
          class: "select w-36",
          onchange: move |e| {
              kind
                  .set(
                      match e.value().as_str() {
                          "student" => Some(MemberType::Student),
                          "mentor" => Some(MemberType::Mentor),
                          _ => None,
                      },
                  )
          },
          option { value: "", "Everyone" }
          option { value: "student", "Students" }
          option { value: "mentor", "Mentors" }
        }
        select {
          class: "select w-40",
          onchange: move |e| days.set(e.value().parse().unwrap_or(0)),
          option { value: "0", "Any time" }
          option { value: "1", "Today" }
          option { value: "7", "Last 7 days" }
          option { value: "30", "Last 30 days" }
        }
      }
      div { class: "card bg-base-100 overflow-x-auto",
        table { class: "table",
          thead {
            tr {
              th { "Member" }
              th { "Session" }
              th { "In" }
              th { "Out" }
              th { "How" }
              th {}
            }
          }
          tbody {
            for a in rows {
              tr { key: "{a.id}",
                td { class: "font-semibold", "{member_name(a.team_member_id)}" }
                td { "{session_label(a.session_id)}" }
                td { "{fmt::date(a.check_in_time)} {fmt::time(a.check_in_time)}" }
                td {
                  match a.check_out_time {
                      Some(out) => rsx! { "{fmt::date(out)} {fmt::time(out)}" },
                      None => rsx! {
                        span { class: "inline-flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-success",
                          ui::LiveDot {}
                          "Checked in"
                        }
                      },
                  }
                }
                td { class: "text-xs",
                  {a.checkout_source.map(fmt::source).unwrap_or_default()}
                  if a.checked_out_late {
                    span { class: "badge badge-warning badge-xs ml-1",
                      "late"
                    }
                  }
                }
                td { class: "text-right whitespace-nowrap",
                  if write {
                    button {
                      class: "btn btn-sm btn-ghost btn-square",
                      title: "Edit",
                      onclick: {
                          let a = a.clone();
                          move |_| dialog.set(Some(Dialog::Edit(a.clone())))
                      },
                      Icon { i: I::Pencil }
                    }
                  }
                  if delete {
                    button {
                      class: "btn btn-sm btn-ghost btn-square text-error",
                      title: "Delete",
                      onclick: {
                          let a = a.clone();
                          move |_| dialog.set(Some(Dialog::Delete(a.clone())))
                      },
                      Icon { i: I::Trash }
                    }
                  }
                }
              }
            }
          }
        }
        if total == 0 {
          ui::Empty { text: "No attendance records match." }
        }
      }
    }
    match dialog() {
        None => rsx! {},
        Some(Dialog::Edit(row)) => rsx! {
          EditDialog { row, on_close: move |_| dialog.set(None) }
        },
        Some(Dialog::Delete(row)) => rsx! {
          ui::Confirm {
            title: "Delete check-in",
            message: format!(
                "Delete {}'s check-in for {}?",
                member_name(row.team_member_id),
                session_label(row.session_id),
            ),
            action: "Delete",
            on_close: move |_| dialog.set(None),
            on_confirm: move |_| {
                spawn(async move {
                    done(
                        api::delete(&format!("attendance/{}", row.id)).await,
                        "Check-in deleted",
                    );
                });
            },
          }
        },
        Some(Dialog::Clear) => rsx! {
          ui::Confirm {
            title: "Clear all attendance",
            message: "Delete every attendance record? This can't be undone.",
            action: "Delete all",
            on_close: move |_| dialog.set(None),
            on_confirm: move |_| {
                spawn(async move {
                    if let Some(Count { count }) = done(
                        api::post_empty::<Count>("attendance/clear").await,
                        "",
                    ) {
                        ui::toast(
                            ui::Tone::Success,
                            "Deleted",
                            &fmt::plural(
                                usize::try_from(count).unwrap_or(0),
                                "record",
                                "records",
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
fn EditDialog(row: Attendance, on_close: EventHandler) -> Element {
  let mut check_in = use_signal(|| fmt::input_value(row.check_in_time));
  let mut check_out = use_signal(|| row.check_out_time.map(fmt::input_value).unwrap_or_default());
  let mut error = use_signal(|| None::<String>);
  let save = move |event: FormEvent| async move {
    event.prevent_default();
    let Some(check_in_time) = fmt::from_input(&check_in()) else {
      error.set(Some("Pick the check-in time".into()));
      return;
    };
    let check_out_time = fmt::from_input(&check_out());
    if check_out_time.is_some_and(|out| out < check_in_time) {
      error.set(Some("Check-out must be after check-in".into()));
      return;
    }
    let input = AttendanceInput { session_id: row.session_id, check_in_time, check_out_time };
    if done(
      api::put::<Attendance>(&format!("attendance/{}", row.id), &input).await,
      "Check-in updated",
    )
    .is_some()
    {
      on_close.call(());
    }
  };
  rsx! {
    ui::Modal { title: "Edit check-in", on_close,
      p { "{member_name(row.team_member_id)}, {session_label(row.session_id)}" }
      form { onsubmit: save,
        ui::Field { label: "Checked in",
          input {
            class: "input w-full",
            r#type: "datetime-local",
            value: "{check_in}",
            onchange: move |e| check_in.set(e.value()),
          }
        }
        ui::Field {
          label: "Checked out",
          hint: "Leave empty while they're still checked in.",
          div { class: "join w-full",
            input {
              class: "input join-item flex-1",
              r#type: "datetime-local",
              value: "{check_out}",
              onchange: move |e| check_out.set(e.value()),
            }
            button {
              class: "btn join-item",
              r#type: "button",
              onclick: move |_| check_out.set(String::new()),
              "Clear"
            }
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
