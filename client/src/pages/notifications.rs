use dioxus::prelude::*;
use shared::{
  Uuid,
  api::{Count, NotificationInput, StatusUpdate},
  model::{
    Notification, NotificationKind, NotificationStatus, PermissionLevel as Level, Resource, Session,
  },
};

use crate::{
  api, fmt,
  icons::{I, Icon},
  live::{self, can},
  ui::{self, done},
};

#[derive(Clone, PartialEq)]
enum Dialog {
  Add,
  Delete(Notification),
  Clear,
}

fn session_label(id: Uuid) -> String {
  let sessions = live::SESSIONS.read();
  let Some(s) = sessions.get(&id.to_string()) else { return "Unknown session".into() };
  let location = live::LOCATIONS
    .read()
    .get(&s.location_id.to_string())
    .map(|l| l.name.clone())
    .unwrap_or_default();
  format!("{} @ {location}", fmt::span(s.start_time, s.end_time))
}

fn member_name(id: Option<Uuid>) -> String {
  id.and_then(|id| live::TEAM.read().get(&id.to_string()).map(|m| m.name()))
    .unwrap_or_else(|| "\u{2014}".into())
}

fn status_class(status: NotificationStatus) -> &'static str {
  match status {
    NotificationStatus::Pending => "badge badge-info badge-soft",
    NotificationStatus::Sent => "badge badge-success badge-soft",
    NotificationStatus::Failed => "badge badge-error badge-soft",
    NotificationStatus::Skipped | NotificationStatus::Cancelled => "badge badge-ghost",
  }
}

async fn set_status(id: Uuid, status: NotificationStatus) {
  let message =
    if status == NotificationStatus::Cancelled { "Cancelled" } else { "Will be retried" };
  done(
    api::put::<Notification>(&format!("notifications/{id}/status"), &StatusUpdate { status }).await,
    message,
  );
}

#[component]
pub fn Notifications() -> Element {
  let mut search = use_signal(String::new);
  let mut dialog = use_signal(|| None::<Dialog>);
  let write = can(Resource::Notifications, Level::Write);
  let delete = can(Resource::Notifications, Level::Delete);
  let mut rows: Vec<Notification> = live::NOTIFICATIONS
    .read()
    .values()
    .filter(|n| {
      ui::matches(
        &search(),
        &[
          fmt::notification_kind(n.kind),
          fmt::notification_status(n.status),
          &session_label(n.session_id),
          &member_name(n.team_member_id),
        ],
      )
    })
    .cloned()
    .collect();
  rows.sort_by_key(|n| std::cmp::Reverse(n.sent_at.or(n.scheduled_for)));
  rsx! {
    ui::Page {
      title: "Notifications",
      subtitle: "Discord reminders and messages",
      actions: rsx! {
        if write {
          button {
            class: "btn btn-primary gap-2",
            onclick: move |_| dialog.set(Some(Dialog::Add)),
            Icon { i: I::Plus }
            "Add notification"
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
      input {
        class: "input w-full",
        placeholder: "Search by type, status, session or member\u{2026}",
        value: "{search}",
        oninput: move |e| search.set(e.value()),
      }
      div { class: "card bg-base-100 overflow-x-auto",
        table { class: "table",
          thead {
            tr {
              th { "Type" }
              th { "Session" }
              th { "Member" }
              th { "When" }
              th { "Status" }
              th {}
            }
          }
          tbody {
            for n in rows {
              tr { key: "{n.id}",
                td { "{fmt::notification_kind(n.kind)}" }
                td { "{session_label(n.session_id)}" }
                td { "{member_name(n.team_member_id)}" }
                td {
                  {
                      n.sent_at
                          .or(n.scheduled_for)
                          .map(fmt::date_time)
                          .unwrap_or_else(|| "As soon as possible".into())
                  }
                }
                td {
                  span { class: status_class(n.status),
                    "{fmt::notification_status(n.status)}"
                  }
                }
                td { class: "text-right whitespace-nowrap",
                  if write && n.status == NotificationStatus::Pending {
                    button {
                      class: "btn btn-sm btn-ghost btn-square",
                      title: "Cancel",
                      onclick: move |_| set_status(n.id, NotificationStatus::Cancelled),
                      Icon { i: I::X }
                    }
                  }
                  if write
                      && matches!(
                          n.status,
                          NotificationStatus::Failed
                          | NotificationStatus::Cancelled
                          | NotificationStatus::Skipped
                      )
                  {
                    button {
                      class: "btn btn-sm btn-ghost btn-square",
                      title: "Retry",
                      onclick: move |_| set_status(n.id, NotificationStatus::Pending),
                      Icon { i: I::Refresh }
                    }
                  }
                  if delete {
                    button {
                      class: "btn btn-sm btn-ghost btn-square text-error",
                      title: "Delete",
                      onclick: {
                          let n = n.clone();
                          move |_| dialog.set(Some(Dialog::Delete(n.clone())))
                      },
                      Icon { i: I::Trash }
                    }
                  }
                }
              }
            }
          }
        }
        if live::NOTIFICATIONS.read().is_empty() {
          ui::Empty { text: "No notifications yet." }
        }
      }
    }
    match dialog() {
        None => rsx! {},
        Some(Dialog::Add) => rsx! {
          AddDialog { on_close: move |_| dialog.set(None) }
        },
        Some(Dialog::Delete(n)) => rsx! {
          ui::Confirm {
            title: "Delete notification",
            message: "Delete this notification?",
            action: "Delete",
            on_close: move |_| dialog.set(None),
            on_confirm: move |_| {
                spawn(async move {
                    done(
                        api::delete(&format!("notifications/{}", n.id)).await,
                        "Notification deleted",
                    );
                });
            },
          }
        },
        Some(Dialog::Clear) => rsx! {
          ui::Confirm {
            title: "Clear all notifications",
            message: "Delete every notification? Pending reminders are scheduled again for upcoming sessions.",
            action: "Delete all",
            on_close: move |_| dialog.set(None),
            on_confirm: move |_| {
                spawn(async move {
                    if let Some(Count { count }) = done(
                        api::post_empty::<Count>("notifications/clear").await,
                        "",
                    ) {
                        ui::toast(
                            ui::Tone::Success,
                            "Deleted",
                            &fmt::plural(
                                usize::try_from(count).unwrap_or(0),
                                "notification",
                                "notifications",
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
fn AddDialog(on_close: EventHandler) -> Element {
  let mut kind = use_signal(|| NotificationKind::SessionStartReminder);
  let mut session = use_signal(String::new);
  let mut member = use_signal(String::new);
  let mut when = use_signal(String::new);
  let mut sessions: Vec<Session> = live::SESSIONS.read().values().cloned().collect();
  sessions.sort_by_key(|s| std::cmp::Reverse(s.start_time));
  let mut members: Vec<_> = live::TEAM.read().values().cloned().collect();
  members.sort_by_key(shared::model::TeamMember::name);
  let direct = matches!(kind(), NotificationKind::Overtime | NotificationKind::AutoCheckout);
  let save = move |event: FormEvent| async move {
    event.prevent_default();
    let Ok(session_id) = session().parse() else {
      ui::toast(ui::Tone::Error, "Pick a session", "");
      return;
    };
    let input = NotificationInput {
      kind: kind(),
      session_id,
      team_member_id: member().parse().ok(),
      scheduled_for: fmt::from_input(&when()),
    };
    if done(api::post::<Notification>("notifications", &input).await, "Notification scheduled")
      .is_some()
    {
      on_close.call(());
    }
  };
  rsx! {
    ui::Modal { title: "Add notification", on_close,
      form { onsubmit: save,
        ui::Field { label: "Type",
          select {
            class: "select w-full",
            onchange: move |e| {
                if let Some(k) = NotificationKind::ALL
                    .iter()
                    .copied()
                    .find(|k| k.as_str() == e.value())
                {
                    kind.set(k);
                }
            },
            for k in NotificationKind::ALL.iter().copied() {
              option { value: "{k.as_str()}", selected: k == kind(),
                "{fmt::notification_kind(k)}"
              }
            }
          }
        }
        ui::Field { label: "Session",
          select {
            class: "select w-full",
            onchange: move |e| session.set(e.value()),
            option { value: "", "Pick one" }
            for s in sessions {
              option { value: "{s.id}", "{session_label(s.id)}" }
            }
          }
        }
        if direct {
          ui::Field { label: "Team member",
            select {
              class: "select w-full",
              onchange: move |e| member.set(e.value()),
              option { value: "", "Pick one" }
              for m in members {
                option { value: "{m.id}", "{m.name()}" }
              }
            }
          }
        }
        ui::Field {
          label: "Send at",
          hint: "Leave empty to send at the next check, within a minute.",
          input {
            class: "input w-full",
            r#type: "datetime-local",
            value: "{when}",
            onchange: move |e| when.set(e.value()),
          }
        }
        div { class: "modal-action",
          button {
            class: "btn btn-ghost",
            r#type: "button",
            onclick: move |_| on_close.call(()),
            "Cancel"
          }
          button { class: "btn btn-primary", r#type: "submit", "Schedule" }
        }
      }
    }
  }
}
