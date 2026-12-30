use dioxus::prelude::*;
use shared::{
  api::{Hours, LeaderboardEntry},
  model::MemberType,
};

use crate::{fmt, live, ui};

#[derive(Clone, Copy, PartialEq)]
enum Period {
  Session,
  Week,
  AllTime,
}

impl Period {
  fn of(self, entry: &LeaderboardEntry) -> Hours {
    match self {
      Self::Session => entry.active_session,
      Self::Week => entry.this_week,
      Self::AllTime => entry.all_time,
    }
  }
}

#[component]
pub fn Leaderboard() -> Element {
  let mut period = use_signal(|| Period::Week);
  let settings = live::SETTINGS.read().clone();
  let overtime = settings.as_ref().is_some_and(|s| s.leaderboard_show_overtime);
  let types =
    settings.map(|s| s.leaderboard_member_types).unwrap_or_else(|| vec![MemberType::Student]);
  let entries = live::LEADERBOARD.read().clone();
  rsx! {
    ui::Page {
      title: "Leaderboard",
      actions: rsx! {
        div { role: "tablist", class: "tabs tabs-box",
          for (p, label) in [
              (Period::Session, "This session"),
              (Period::Week, "This week"),
              (Period::AllTime, "All time"),
          ]
          {
            a {
              role: "tab",
              class: if period() == p { "tab tab-active" } else { "tab" },
              onclick: move |_| period.set(p),
              "{label}"
            }
          }
        }
      },
      div { class: "grid gap-4 lg:grid-cols-2",
        for kind in types {
          Board {
            key: "{kind:?}",
            kind,
            entries: entries.clone(),
            period: period(),
            overtime,
          }
        }
      }
    }
  }
}

#[component]
fn Board(
  kind: MemberType,
  entries: Vec<LeaderboardEntry>,
  period: Period,
  overtime: bool,
) -> Element {
  let mut rows: Vec<(LeaderboardEntry, Hours)> = entries
    .into_iter()
    .filter(|e| e.member_type == kind)
    .map(|e| {
      let hours = period.of(&e);
      (e, hours)
    })
    .filter(|(_, h)| h.total_secs() > 0.0)
    .collect();
  let total = |h: &Hours| if overtime { h.regular_secs } else { h.total_secs() };
  rows.sort_by(|a, b| total(&b.1).total_cmp(&total(&a.1)));
  let title = if kind == MemberType::Mentor { "Mentors" } else { "Students" };
  rsx! {
    div { class: "card bg-base-100",
      div { class: "card-body",
        h2 { class: "card-title", "{title}" }
        if rows.is_empty() {
          ui::Empty { text: "No hours yet." }
        }
        ol { class: "flex flex-col gap-1",
          for (i, (entry, hours)) in rows.into_iter().enumerate() {
            li {
              key: "{entry.team_member_id}",
              class: "flex items-center gap-3 rounded-box p-2 odd:bg-base-200",
              span { class: if i < 3 { "badge badge-primary w-8" } else { "badge badge-ghost w-8" },
                "{i + 1}"
              }
              span { class: "flex-1 font-semibold", "{entry.name}" }
              if overtime && hours.overtime_secs > 0.0 {
                span { class: "text-xs opacity-60",
                  "+{fmt::hours(hours.overtime_secs)} overtime"
                }
              }
              span { class: "font-mono", "{fmt::hours(total(&hours))}" }
            }
          }
        }
      }
    }
  }
}
