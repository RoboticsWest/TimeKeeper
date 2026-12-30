use std::time::Duration;

use dioxus::prelude::*;
use shared::{
  Timestamp,
  api::{Hours, LeaderboardEntry},
  model::MemberType,
};

use crate::{
  fmt,
  icons::{I, Icon},
  live, platform, ui,
};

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

  const fn label(self) -> &'static str {
    match self {
      Self::Session => "This session",
      Self::Week => "This week",
      Self::AllTime => "All time",
    }
  }
}

const PERIODS: [Period; 3] = [Period::Session, Period::Week, Period::AllTime];

#[derive(Clone, PartialEq)]
struct Row {
  entry: LeaderboardEntry,
  hours: Hours,
  score: f64,
}

fn ranked(
  entries: &[LeaderboardEntry],
  kind: MemberType,
  period: Period,
  overtime: bool,
) -> Vec<Row> {
  let mut rows: Vec<Row> = entries
    .iter()
    .filter(|e| e.member_type == kind)
    .map(|e| {
      let hours = period.of(e);
      let score = if overtime { hours.regular_secs } else { hours.total_secs() };
      Row { entry: e.clone(), hours, score }
    })
    .filter(|r| r.hours.total_secs() > 0.0)
    .collect();
  rows.sort_by(|a, b| b.score.total_cmp(&a.score));
  rows
}

fn widest(rows: &[Row], overtime: bool) -> f64 {
  rows.iter().map(|r| if overtime { r.hours.total_secs() } else { r.score }).fold(1.0, f64::max)
}

fn widths(row: &Row, max: f64, overtime: bool) -> (f64, f64) {
  if overtime {
    (row.hours.regular_secs / max * 100.0, row.hours.overtime_secs / max * 100.0)
  } else {
    (row.score / max * 100.0, 0.0)
  }
}

const fn medal(rank: usize) -> &'static str {
  match rank {
    1 => "var(--tk-gold)",
    2 => "var(--tk-silver)",
    _ => "var(--tk-bronze)",
  }
}

const fn title(kind: MemberType) -> &'static str {
  match kind {
    MemberType::Mentor => "Mentors",
    MemberType::Student => "Students",
  }
}

#[component]
pub fn Leaderboard() -> Element {
  let mut period = use_signal(|| Period::Week);
  let mut present = use_signal(|| false);
  let settings = live::SETTINGS.read().clone();
  let overtime = settings.as_ref().is_some_and(|s| s.leaderboard_show_overtime);
  let types =
    settings.map(|s| s.leaderboard_member_types).unwrap_or_else(|| vec![MemberType::Student]);
  let entries = live::LEADERBOARD.read().clone();
  rsx! {
    ui::Page {
      title: "Leaderboard",
      subtitle: if overtime { "Ranked by regular hours, with overtime shown beside them" } else { "Ranked by total hours" },
      actions: rsx! {
        div { role: "tablist", class: "tabs tabs-box",
          for p in PERIODS {
            a {
              role: "tab",
              class: if period() == p { "tab tab-active" } else { "tab" },
              onclick: move |_| period.set(p),
              "{p.label()}"
            }
          }
        }
        button {
          class: "btn btn-neutral gap-2",
          onclick: move |_| present.set(true),
          Icon { i: I::Monitor }
          "Present"
        }
      },
      for kind in types.clone() {
        Board {
          key: "{kind:?}",
          rows: ranked(&entries, kind, period(), overtime),
          kind,
          overtime,
        }
      }
    }
    if present() {
      Presenter {
        types,
        entries,
        period: period(),
        overtime,
        on_close: move |()| present.set(false),
      }
    }
  }
}

#[component]
fn Board(rows: Vec<Row>, kind: MemberType, overtime: bool) -> Element {
  let max = widest(&rows, overtime);
  let order: Vec<(usize, Row)> =
    [1, 0, 2].into_iter().filter_map(|i| rows.get(i).map(|r| (i + 1, r.clone()))).collect();
  rsx! {
    section { class: "flex flex-col gap-3",
      div { class: "flex items-baseline justify-between",
        h2 { class: "card-title", "{title(kind)}" }
        span { class: "text-xs opacity-55",
          {fmt::plural(rows.len(), "person", "people")}
          " with hours"
        }
      }
      if rows.is_empty() {
        div { class: "card",
          ui::Empty { text: "No hours yet for this period." }
        }
      } else {
        div { class: "grid items-end gap-3 sm:grid-cols-3 stagger",
          for (rank , row) in order {
            Podium { key: "{row.entry.team_member_id}", rank, row, overtime }
          }
        }
        if rows.len() > 3 {
          div { class: "card overflow-hidden",
            ol { class: "stagger",
              for (i , row) in rows.into_iter().enumerate().skip(3) {
                Line {
                  key: "{row.entry.team_member_id}",
                  rank: i + 1,
                  row,
                  max,
                  overtime,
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
fn Podium(rank: usize, row: Row, overtime: bool) -> Element {
  let color = medal(rank);
  let first = rank == 1;
  rsx! {
    div {
      class: "kpi flex flex-col items-center gap-2 text-center",
      class: if first { "py-8" } else { "py-5" },
      div { class: "absolute inset-x-0 top-0 h-[3px]", background: color }
      div {
        class: "flex items-center gap-1.5 text-xs font-bold uppercase tracking-[0.14em]",
        color,
        Icon { i: I::Trophy, class: "size-4" }
        "#{rank}"
      }
      ui::Avatar {
        name: row.entry.name.clone(),
        mentor: row.entry.member_type == MemberType::Mentor,
        class: if first { "size-16 text-xl" } else { "size-12 text-base" },
      }
      div {
        class: "max-w-full truncate font-bold",
        class: if first { "text-lg" },
        "{row.entry.name}"
      }
      div {
        class: "font-bold tabular-nums tracking-tight",
        class: if first { "text-3xl" } else { "text-2xl" },
        "{fmt::hours(row.score)}"
      }
      if overtime && row.hours.overtime_secs > 0.0 {
        span { class: "inline-flex items-center gap-1 text-xs font-semibold text-overtime",
          Icon { i: I::Zap, class: "size-3" }
          "+{fmt::hours(row.hours.overtime_secs)} overtime"
        }
      }
    }
  }
}

#[component]
fn Line(rank: usize, row: Row, max: f64, overtime: bool) -> Element {
  let (regular, extra) = widths(&row, max, overtime);
  rsx! {
    li { class: "grid grid-cols-[2.5rem_minmax(8rem,16rem)_1fr_auto] items-center gap-4 border-b border-line/70 px-4 py-2.5 last:border-0 hover:bg-primary/4",
      span { class: "text-right text-sm font-bold tabular-nums opacity-45", "{rank}" }
      div { class: "flex min-w-0 items-center gap-3",
        ui::Avatar {
          name: row.entry.name.clone(),
          mentor: row.entry.member_type == MemberType::Mentor,
          class: "size-8 text-[0.6875rem]",
        }
        span { class: "truncate text-sm font-semibold", "{row.entry.name}" }
      }
      div { class: "flex h-2.5 gap-px bg-base-200",
        div { class: "grow-bar h-full bg-primary", width: "{regular:.2}%" }
        if extra > 0.0 {
          div { class: "grow-bar h-full bg-overtime", width: "{extra:.2}%" }
        }
      }
      div { class: "flex items-baseline justify-end gap-2 whitespace-nowrap",
        if overtime && row.hours.overtime_secs > 0.0 {
          span { class: "text-xs font-semibold text-overtime tabular-nums",
            "+{fmt::hours(row.hours.overtime_secs)}"
          }
        }
        span { class: "min-w-20 text-right font-bold tabular-nums", "{fmt::hours(row.score)}" }
      }
    }
  }
}

#[component]
fn Presenter(
  types: Vec<MemberType>,
  entries: Vec<LeaderboardEntry>,
  period: Period,
  overtime: bool,
  on_close: EventHandler,
) -> Element {
  let mut now = use_signal(Timestamp::now);
  use_future(move || async move {
    loop {
      platform::sleep(Duration::from_secs(1)).await;
      now.set(Timestamp::now());
    }
  });
  let (clock, meridiem) = fmt::clock(now());
  let columns = types.len().max(1);
  rsx! {
    div { class: "fixed inset-0 z-50 flex flex-col bg-app animate-fade",
      header { class: "flex items-center gap-5 bg-rail px-8 py-5 text-white",
        Icon { i: I::Trophy, class: "size-8 text-gold" }
        div {
          div { class: "eyebrow text-white", "{period.label()}" }
          div { class: "text-3xl font-bold tracking-tight", "Leaderboard" }
        }
        div { class: "ml-auto flex items-baseline gap-1.5",
          span { class: "text-4xl font-bold tabular-nums", "{clock}" }
          span { class: "text-sm text-white/60", "{meridiem}" }
        }
        button {
          class: "btn btn-ghost btn-square border-0 text-white/70 hover:bg-white/10",
          "aria-label": "Close",
          onclick: move |_| on_close.call(()),
          Icon { i: I::X, class: "size-6" }
        }
      }
      div {
        class: "grid min-h-0 flex-1 gap-6 p-6",
        grid_template_columns: "repeat({columns}, minmax(0, 1fr))",
        for kind in types {
          PresentBoard {
            key: "{kind:?}",
            rows: ranked(&entries, kind, period, overtime),
            kind,
            overtime,
          }
        }
      }
    }
  }
}

#[component]
fn PresentBoard(rows: Vec<Row>, kind: MemberType, overtime: bool) -> Element {
  let max = widest(&rows, overtime);
  let count = rows.len();
  rsx! {
    div { class: "card flex min-h-0 flex-col overflow-hidden",
      div { class: "card-title border-b border-line px-5 py-3", "{title(kind)}" }
      div { class: "min-h-0 flex-1",
        if rows.is_empty() {
          ui::Empty { text: "No hours yet." }
        } else {
          ui::AutoScroll {
            items: count,
            secs_per_item: 2.0,
            render: move |()| rsx! {
              ol { class: "pb-6",
                for (i , row) in rows.clone().into_iter().enumerate() {
                  PresentLine {
                    key: "{row.entry.team_member_id}",
                    rank: i + 1,
                    row,
                    max,
                    overtime,
                  }
                }
              }
            },
          }
        }
      }
    }
  }
}

#[component]
fn PresentLine(rank: usize, row: Row, max: f64, overtime: bool) -> Element {
  let (regular, extra) = widths(&row, max, overtime);
  rsx! {
    li { class: "flex items-center gap-4 border-b border-line/70 px-5 py-3",
      span {
        class: "w-10 text-right text-xl font-bold tabular-nums",
        class: if rank > 3 { "opacity-40" },
        color: if rank <= 3 { medal(rank) } else { "inherit" },
        "{rank}"
      }
      ui::Avatar {
        name: row.entry.name.clone(),
        mentor: row.entry.member_type == MemberType::Mentor,
        class: "size-11 text-sm",
      }
      div { class: "min-w-0 flex-1",
        div { class: "flex items-baseline justify-between gap-3",
          span { class: "truncate text-lg font-semibold", "{row.entry.name}" }
          span { class: "text-xl font-bold tabular-nums", "{fmt::hours(row.score)}" }
        }
        div { class: "mt-1.5 flex h-2 gap-px bg-base-200",
          div { class: "h-full bg-primary", width: "{regular:.2}%" }
          if extra > 0.0 {
            div { class: "h-full bg-overtime", width: "{extra:.2}%" }
          }
        }
      }
    }
  }
}
