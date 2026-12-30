use dioxus::prelude::*;
use shared::api::{Achievement, MemberStats};

use crate::{fmt, live, ui};

fn clock(minutes: Option<i64>) -> String {
  minutes.map_or_else(
    || "\u{2014}".into(),
    |m| format!("{:02}:{:02}", m.div_euclid(60) % 24, m.rem_euclid(60)),
  )
}

fn rank(rank: Option<(u32, u32)>) -> String {
  rank.map_or_else(|| "\u{2014}".into(), |(r, of)| format!("#{r} of {of}"))
}

#[component]
pub fn Achievements() -> Element {
  let mut search = use_signal(String::new);
  let mut picked = use_signal(|| None::<MemberStats>);
  let Some(accolades) = live::ACCOLADES.read().clone() else {
    return rsx! {
      ui::Page { title: "Achievements",
        ui::Empty { text: "Loading\u{2026}" }
      }
    };
  };
  let mut members: Vec<MemberStats> = accolades
    .members
    .iter()
    .filter(|m| ui::matches(&search(), &[&m.name, &m.title]))
    .cloned()
    .collect();
  members.sort_by(|a, b| b.earned.len().cmp(&a.earned.len()).then_with(|| a.name.cmp(&b.name)));
  let mut achievements = accolades.achievements.clone();
  achievements.sort_by(|a, b| b.holders.cmp(&a.holders).then_with(|| a.name.cmp(&b.name)));
  rsx! {
    ui::Page {
      title: "Achievements",
      subtitle: "Earned from attendance. Hidden ones show once someone has them.",
      div { class: "grid gap-3 sm:grid-cols-2 xl:grid-cols-3",
        for a in achievements.iter().filter(|a| !a.hidden || a.holders > 0) {
          Badge { key: "{a.key}", achievement: a.clone() }
        }
      }
      h2 { class: "text-xl font-bold mt-4", "Members" }
      input {
        class: "input w-full",
        placeholder: "Search by name or title\u{2026}",
        value: "{search}",
        oninput: move |e| search.set(e.value()),
      }
      div { class: "grid gap-3 sm:grid-cols-2 xl:grid-cols-3",
        for m in members {
          button {
            key: "{m.team_member_id}",
            class: "card bg-base-100 text-left hover:bg-base-200",
            onclick: {
                let m = m.clone();
                move |_| picked.set(Some(m.clone()))
            },
            div { class: "card-body p-4",
              div { class: "font-semibold", "{m.name}" }
              div { class: "text-sm text-primary", "{m.title}" }
              div { class: "text-lg",
                {
                    m.earned
                        .iter()
                        .filter_map(|k| achievements.iter().find(|a| &a.key == k))
                        .map(|a| a.emoji.as_str())
                        .collect::<String>()
                }
              }
            }
          }
        }
      }
    }
    if let Some(m) = picked() {
      Profile {
        member: m,
        achievements,
        on_close: move |_| picked.set(None),
      }
    }
  }
}

#[component]
fn Badge(achievement: Achievement) -> Element {
  let a = achievement;
  let pct = format!("{:.0}", a.rarity_pct());
  rsx! {
    div { class: "card bg-base-100",
      div { class: "card-body p-4 flex-row items-center gap-4",
        span { class: "text-4xl", "{a.emoji}" }
        div { class: "flex-1",
          div { class: "font-semibold", "{a.name}" }
          div { class: "text-sm opacity-70", "{a.how}" }
          div { class: "text-xs mt-1",
            span { class: "badge badge-sm badge-soft badge-primary", "{a.rarity()}" }
            " {a.holders} of {a.total_members} ({pct}%)"
          }
        }
      }
    }
  }
}

#[component]
fn Profile(member: MemberStats, achievements: Vec<Achievement>, on_close: EventHandler) -> Element {
  let m = member;
  let attended = if m.sessions_possible == 0 {
    "\u{2014}".to_owned()
  } else {
    format!(
      "{} of {} ({:.0}%)",
      m.sessions_attended,
      m.sessions_possible,
      f64::from(m.sessions_attended) * 100.0 / f64::from(m.sessions_possible)
    )
  };
  let facts = [
    ("Total", fmt::hours(m.total_secs)),
    ("This week", fmt::hours(m.this_week_secs)),
    ("Overtime", fmt::hours(m.overtime_secs)),
    ("Sessions", attended),
    ("Rank", rank(m.rank)),
    (fmt::member_type(m.member_type), rank(m.group_rank)),
    (
      "Longest stint",
      m.longest_stint_secs.map_or_else(|| "\u{2014}".into(), |s| fmt::hours(s as f64)),
    ),
    ("Usual arrival", clock(m.avg_check_in_minutes)),
    ("Usual departure", clock(m.avg_check_out_minutes)),
    ("Latest departure", clock(m.latest_check_out_minutes)),
    ("Forgot to check out", m.forgot_checkout.to_string()),
    ("Member since", m.member_since.map_or_else(|| "\u{2014}".into(), fmt::date)),
  ];
  rsx! {
    ui::Modal { title: "{m.name}", on_close, wide: true,
      p { class: "text-primary font-semibold", "{m.title}" }
      p { class: "text-sm opacity-70 mb-4", "{m.title_reason}" }
      div { class: "grid grid-cols-2 sm:grid-cols-3 gap-2 mb-4",
        for (label, value) in facts {
          div { class: "rounded-box bg-base-200 p-3",
            div { class: "text-xs opacity-60", "{label}" }
            div { class: "font-semibold", "{value}" }
          }
        }
      }
      h4 { class: "font-semibold mb-2",
        "Achievements ({m.earned.len()} of {achievements.len()})"
      }
      div { class: "grid gap-2 sm:grid-cols-2",
        for a in achievements.iter().filter(|a| m.earned.contains(&a.key)) {
          div { key: "{a.key}", class: "flex gap-2 items-center",
            span { class: "text-2xl", "{a.emoji}" }
            div {
              div { class: "font-semibold", "{a.name}" }
              div { class: "text-xs opacity-70", "{a.how}" }
            }
          }
        }
      }
      div { class: "modal-action",
        button { class: "btn", onclick: move |_| on_close.call(()), "Close" }
      }
    }
  }
}
