use std::collections::{BTreeMap, HashMap, HashSet};

use dioxus::prelude::*;
use jiff::{ToSpan as _, civil::Date};
use shared::{
  Timestamp, Uuid,
  api::Hours,
  model::{MemberType, TeamMember},
};

use crate::{
  fmt,
  icons::{I, Icon},
  live, platform,
  ui::{self, Tone, toast},
};

#[derive(Clone, Copy, PartialEq)]
enum Range {
  Today,
  Week,
  Month,
  Last7,
  Last30,
  Last90,
  Year,
  All,
  Custom,
}

const RANGES: [(Range, &str); 9] = [
  (Range::Today, "Today"),
  (Range::Week, "This week"),
  (Range::Month, "This month"),
  (Range::Last7, "Last 7 days"),
  (Range::Last30, "Last 30 days"),
  (Range::Last90, "Last 90 days"),
  (Range::Year, "Year to date"),
  (Range::All, "All time"),
  (Range::Custom, "Custom range"),
];

#[derive(Clone, Copy, PartialEq)]
enum Grain {
  Day,
  Week,
  Month,
}

#[derive(Clone, Copy, PartialEq)]
enum Sort {
  Name,
  Sessions,
  Regular,
  Overtime,
  Total,
  Share,
}

#[derive(Clone, PartialEq)]
struct Row {
  member: Uuid,
  session: Uuid,
  location: Uuid,
  day: Date,
  weekday: usize,
  hour: usize,
  check_in: Timestamp,
  check_out: Option<Timestamp>,
  hours: Hours,
}

#[derive(Clone, PartialEq)]
struct Bucket {
  start: Date,
  hours: Hours,
  people: usize,
}

fn count(n: usize) -> f64 {
  f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

fn bounds(range: Range, today: Date, earliest: Date, from: &str, to: &str) -> (Date, Date) {
  let back = |n: i64| today.checked_sub(n.days()).unwrap_or(today);
  let (start, end) = match range {
    Range::Today => (today, today),
    Range::Week => (back(i64::from(today.weekday().to_monday_zero_offset())), today),
    Range::Month => (today.first_of_month(), today),
    Range::Last7 => (back(6), today),
    Range::Last30 => (back(29), today),
    Range::Last90 => (back(89), today),
    Range::Year => (today.first_of_year(), today),
    Range::All => (earliest.min(today), today),
    Range::Custom => (from.parse().unwrap_or(earliest), to.parse().unwrap_or(today)),
  };
  if start <= end { (start, end) } else { (end, start) }
}

fn bucket_of(day: Date, grain: Grain) -> Date {
  match grain {
    Grain::Day => day,
    Grain::Week => {
      day.checked_sub(i64::from(day.weekday().to_monday_zero_offset()).days()).unwrap_or(day)
    }
    Grain::Month => day.first_of_month(),
  }
}

fn after(day: Date, grain: Grain) -> Option<Date> {
  match grain {
    Grain::Day => day.checked_add(1.day()),
    Grain::Week => day.checked_add(7.days()),
    Grain::Month => day.checked_add(1.month()),
  }
  .ok()
}

fn label(day: Date, grain: Grain) -> String {
  match grain {
    Grain::Day => day.strftime("%a %-d %b").to_string(),
    Grain::Week => format!("Week of {}", day.strftime("%-d %b")),
    Grain::Month => day.strftime("%B %Y").to_string(),
  }
}

fn short(day: Date, grain: Grain) -> String {
  match grain {
    Grain::Month => day.strftime("%b %y").to_string(),
    _ => day.strftime("%-d %b").to_string(),
  }
}

fn share(hours: Hours) -> String {
  let total = hours.total_secs();
  if total > 0.0 {
    format!("{:.0}%", hours.overtime_secs * 100.0 / total)
  } else {
    "\u{2014}".into()
  }
}

fn decimal(secs: f64) -> String {
  format!("{:.2}", secs / 3600.0)
}

#[component]
pub fn Statistics() -> Element {
  let mut range = use_signal(|| Range::Last30);
  let mut from = use_signal(String::new);
  let mut to = use_signal(String::new);
  let mut kind = use_signal(|| None::<MemberType>);
  let mut picked = use_signal(|| None::<Date>);
  let tz = fmt::zone();
  let now = Timestamp::now();
  let today = now.in_zone(&tz).date();
  let team = live::TEAM.read().clone();
  let sessions = live::SESSIONS.read();
  let all: Vec<Row> = live::ATTENDANCE
    .read()
    .values()
    .filter_map(|a| {
      let session = sessions.get(&a.session_id.to_string())?;
      let member = team.get(&a.team_member_id.to_string())?;
      if kind().is_some_and(|k| member.member_type != k) {
        return None;
      }
      let at = a.check_in_time.in_zone(&tz);
      Some(Row {
        member: a.team_member_id,
        session: session.id,
        location: session.location_id,
        day: at.date(),
        weekday: usize::try_from(at.weekday().to_monday_zero_offset()).unwrap_or(0),
        hour: usize::try_from(at.hour()).unwrap_or(0),
        check_in: a.check_in_time,
        check_out: a.check_out_time,
        hours: Hours::of(a, session, now),
      })
    })
    .collect();
  drop(sessions);
  let earliest = all.iter().map(|r| r.day).min().unwrap_or(today);
  let (start, end) = bounds(range(), today, earliest, &from(), &to());
  let rows: Vec<Row> = all.into_iter().filter(|r| r.day >= start && r.day <= end).collect();
  let days = start.until(end).map_or(0, |s| s.get_days());
  let grain = match days {
    ..=31 => Grain::Day,
    32..=190 => Grain::Week,
    _ => Grain::Month,
  };
  let mut buckets: BTreeMap<Date, (Hours, HashSet<Uuid>)> = BTreeMap::new();
  let mut day = Some(bucket_of(start, grain));
  while let Some(d) = day.filter(|d| *d <= end) {
    buckets.insert(d, Default::default());
    day = after(d, grain);
  }
  for r in &rows {
    let entry = buckets.entry(bucket_of(r.day, grain)).or_default();
    entry.0.add(r.hours);
    entry.1.insert(r.member);
  }
  let buckets: Vec<Bucket> = buckets
    .into_iter()
    .map(|(start, (hours, people))| Bucket { start, hours, people: people.len() })
    .collect();
  let mut total = Hours::default();
  rows.iter().for_each(|r| total.add(r.hours));
  let session_count = rows.iter().map(|r| r.session).collect::<HashSet<_>>().len();
  let people = rows.iter().map(|r| r.member).collect::<HashSet<_>>().len();
  let visits = rows.iter().map(|r| (r.session, r.member)).collect::<HashSet<_>>().len();
  let avg_people = if session_count == 0 {
    "\u{2014}".to_owned()
  } else {
    format!("{:.1} people on average", count(visits) / count(session_count))
  };
  let avg_visit = if rows.is_empty() {
    "\u{2014}".to_owned()
  } else {
    fmt::hours(total.total_secs() / count(rows.len()))
  };
  let kpis = [
    (
      "Total hours",
      fmt::hours(total.total_secs()),
      format!("{} regular", fmt::hours(total.regular_secs)),
      "var(--color-primary)",
      I::Clock,
    ),
    (
      "Overtime",
      fmt::hours(total.overtime_secs),
      format!("{} of all hours", share(total)),
      "var(--tk-overtime)",
      I::Zap,
    ),
    (
      "People",
      people.to_string(),
      fmt::plural(rows.len(), "check-in", "check-ins"),
      "var(--color-success)",
      I::Users,
    ),
    ("Sessions", session_count.to_string(), avg_people, "var(--color-info)", I::Calendar),
    ("Avg visit", avg_visit, "per check-in".to_owned(), "var(--color-neutral)", I::Timer),
  ];
  let picked_rows: Vec<Row> = picked()
    .map(|d| rows.iter().filter(|r| bucket_of(r.day, grain) == d).cloned().collect())
    .unwrap_or_default();
  rsx! {
    ui::Page {
      title: "Statistics",
      subtitle: "{start.strftime(\"%-d %b %Y\")} \u{2013} {end.strftime(\"%-d %b %Y\")}",
      actions: rsx! {
        select {
          class: "select w-44",
          onchange: move |e| {
              if let Some((r, _)) = RANGES.iter().find(|(_, l)| *l == e.value()) {
                  range.set(*r);
              }
          },
          for (r, l) in RANGES {
            option { value: "{l}", selected: r == range(), "{l}" }
          }
        }
        if range() == Range::Custom {
          input {
            class: "input w-44",
            r#type: "date",
            value: "{from}",
            onchange: move |e| from.set(e.value()),
          }
          input {
            class: "input w-44",
            r#type: "date",
            value: "{to}",
            onchange: move |e| to.set(e.value()),
          }
        }
        select {
          class: "select w-40",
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
      },
      div { class: "grid grid-cols-2 gap-3 md:grid-cols-3 xl:grid-cols-5 stagger",
        for (label , value , sub , accent , icon) in kpis {
          ui::Kpi {
            label,
            value,
            sub,
            accent,
            icon,
          }
        }
      }
      Activity {
        buckets,
        grain,
        on_pick: move |d| picked.set(Some(d)),
      }
      div { class: "grid gap-4 lg:grid-cols-2 items-start",
        Heatmap { rows: rows.clone() }
        Locations { rows: rows.clone() }
      }
      Members {
        rows,
        team: team.clone(),
        start,
        end,
      }
    }
    if let Some(d) = picked() {
      DayInspector {
        title: label(d, grain),
        rows: picked_rows,
        team,
        on_close: move |_| picked.set(None),
      }
    }
  }
}

fn top_bar(x: f64, y: f64, w: f64, h: f64) -> String {
  let r = 4_f64.min(w / 2.0).min(h);
  let b = y + h;
  format!(
    "M{x},{b} V{} Q{x},{y} {},{y} H{} Q{},{y} {},{} V{b} Z",
    y + r,
    x + r,
    x + w - r,
    x + w,
    x + w,
    y + r
  )
}

fn nice_step(max_hours: f64) -> f64 {
  [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0]
    .into_iter()
    .find(|s| max_hours / s <= 4.0)
    .unwrap_or(10_000.0)
}

#[component]
fn Activity(buckets: Vec<Bucket>, grain: Grain, on_pick: EventHandler<Date>) -> Element {
  let mut hovered = use_signal(|| None::<usize>);
  let (width, height, left, bottom, top) = (800.0, 220.0, 44.0, 24.0, 8.0);
  let plot_w = width - left - 8.0;
  let plot_h = height - bottom - top;
  let max = buckets.iter().map(|b| b.hours.total_secs() / 3600.0).fold(0.0, f64::max);
  let step = nice_step(max);
  let ticks = if max > 0.0 { (max / step).ceil().max(1.0) } else { 1.0 };
  let y_max = ticks * step;
  let slot = plot_w / count(buckets.len().max(1));
  let bar_w = (slot - 2.0).clamp(1.0, 28.0);
  let every = buckets.len().div_ceil(8).max(1);
  let y = move |hours: f64| top + plot_h - hours / y_max * plot_h;
  let readout = hovered().and_then(|i| buckets.get(i)).map(|b| {
    format!(
      "{}: {} regular, {} overtime, {}",
      label(b.start, grain),
      fmt::hours(b.hours.regular_secs),
      fmt::hours(b.hours.overtime_secs),
      fmt::plural(b.people, "person", "people")
    )
  });
  rsx! {
    div { class: "card bg-base-100",
      div { class: "card-body",
        div { class: "flex flex-wrap items-center justify-between gap-2",
          h2 { class: "card-title", "Activity over time" }
          div { class: "flex gap-4 text-sm",
            span { class: "flex items-center gap-1",
              span { class: "inline-block size-3 rounded-sm bg-primary" }
              "Regular"
            }
            span { class: "flex items-center gap-1",
              span {
                class: "inline-block size-3 rounded-sm",
                style: "background: var(--tk-overtime)",
              }
              "Overtime"
            }
          }
        }
        p { class: "text-sm min-h-5 opacity-80",
          {
              readout
                  .unwrap_or_else(|| {
                      "Hover a bar for details, click it to see who came.".into()
                  })
          }
        }
        svg {
          class: "w-full h-auto",
          view_box: "0 0 {width} {height}",
          onmouseleave: move |_| hovered.set(None),
          for i in 0..=(ticks as usize) {
            {
                let hours = step * count(i);
                let ty = y(hours);
                rsx! {
                  line {
                    x1: "{left}",
                    x2: "{width - 8.0}",
                    y1: "{ty}",
                    y2: "{ty}",
                    class: "stroke-base-content/10",
                    stroke_width: "1",
                  }
                  text {
                    x: "{left - 6.0}",
                    y: "{ty + 4.0}",
                    text_anchor: "end",
                    font_size: "11",
                    class: "fill-base-content/60",
                    "{hours}h"
                  }
                }
            }
          }
          for (i, b) in buckets.iter().enumerate() {
            {
                let x = left + slot * count(i) + (slot - bar_w) / 2.0;
                let regular = b.hours.regular_secs / 3600.0;
                let overtime = b.hours.overtime_secs / 3600.0;
                let base = y(0.0);
                let reg_top = y(regular);
                let ot_top = y(regular + overtime);
                let has_ot = base - ot_top - (base - reg_top) >= 1.0;
                let start = b.start;
                let faded = hovered().is_some_and(|h| h != i);
                rsx! {
                  g { opacity: if faded { "0.5" } else { "1" },
                    if regular > 0.0 {
                      if has_ot {
                        rect {
                          x: "{x}",
                          y: "{reg_top}",
                          width: "{bar_w}",
                          height: "{base - reg_top}",
                          class: "fill-primary",
                        }
                      } else {
                        path {
                          d: top_bar(x, reg_top, bar_w, base - reg_top),
                          class: "fill-primary",
                        }
                      }
                    }
                    if has_ot {
                      path {
                        d: top_bar(x, ot_top, bar_w, (reg_top - 2.0 - ot_top).max(1.0)),
                        style: "fill: var(--tk-overtime)",
                      }
                    }
                  }
                  if i % every == 0 {
                    text {
                      x: "{x + bar_w / 2.0}",
                      y: "{height - 6.0}",
                      text_anchor: "middle",
                      font_size: "11",
                      class: "fill-base-content/60",
                      {short(b.start, grain)}
                    }
                  }
                  rect {
                    x: "{left + slot * count(i)}",
                    y: "{top}",
                    width: "{slot}",
                    height: "{plot_h}",
                    fill: "transparent",
                    class: "cursor-pointer",
                    onmouseenter: move |_| hovered.set(Some(i)),
                    onclick: move |_| on_pick.call(start),
                  }
                }
            }
          }
          line {
            x1: "{left}",
            x2: "{width - 8.0}",
            y1: "{y(0.0)}",
            y2: "{y(0.0)}",
            class: "stroke-base-content/30",
            stroke_width: "1",
          }
        }
        details { class: "collapse collapse-arrow bg-base-200",
          summary { class: "collapse-title text-sm", "Show as table" }
          div { class: "collapse-content overflow-x-auto",
            table { class: "table table-sm",
              thead {
                tr {
                  th { "Period" }
                  th { "Regular" }
                  th { "Overtime" }
                  th { "Total" }
                  th { "People" }
                }
              }
              tbody {
                for b in buckets.iter().filter(|b| b.people > 0) {
                  tr {
                    td { {label(b.start, grain)} }
                    td { {fmt::hours(b.hours.regular_secs)} }
                    td { {fmt::hours(b.hours.overtime_secs)} }
                    td { {fmt::hours(b.hours.total_secs())} }
                    td { "{b.people}" }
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
fn Heatmap(rows: Vec<Row>) -> Element {
  let mut counts = [[0_usize; 24]; 7];
  for r in &rows {
    counts[r.weekday.min(6)][r.hour.min(23)] += 1;
  }
  let max = counts.iter().flatten().copied().max().unwrap_or(0);
  let used: Vec<usize> = (0..24).filter(|h| counts.iter().any(|d| d[*h] > 0)).collect();
  let first = used.first().copied().unwrap_or(8).min(8);
  let last = used.last().copied().unwrap_or(20).max(20);
  let hours: Vec<usize> = (first..=last).collect();
  let columns = hours.len();
  rsx! {
    div { class: "card bg-base-100",
      div { class: "card-body",
        h2 { class: "card-title", "Check-in rhythm" }
        p { class: "text-sm opacity-70", "Check-ins by weekday and hour. Darker is busier." }
        div {
          class: "grid gap-[2px] text-xs",
          grid_template_columns: "2.5rem repeat({columns}, minmax(0, 1fr))",
          div {}
          for h in hours.iter().copied() {
            div { class: "text-center opacity-60",
              if h % 2 == 0 {
                "{h}"
              }
            }
          }
          for (d, name) in ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].into_iter().enumerate() {
            div { class: "opacity-60 self-center", "{name}" }
            for h in hours.iter().copied() {
              {
                  let n = counts[d][h];
                  let pct = if max == 0 { 0.0 } else { 15.0 + 85.0 * count(n) / count(max) };
                  let fill = if n == 0 {
                      "var(--color-base-200)".to_owned()
                  } else {
                      format!("color-mix(in oklab, var(--color-primary) {pct:.0}%, var(--color-base-200))")
                  };
                  rsx! {
                    div {
                      class: "h-6 rounded-sm",
                      background: fill,
                      title: "{name} {h}:00 \u{2013} {fmt::plural(n, \"check-in\", \"check-ins\")}",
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

#[derive(Default)]
struct Place {
  secs: f64,
  sessions: HashSet<Uuid>,
  visits: HashSet<(Uuid, Uuid)>,
}

#[component]
fn Locations(rows: Vec<Row>) -> Element {
  let mut by: HashMap<Uuid, Place> = HashMap::new();
  for r in &rows {
    let place = by.entry(r.location).or_default();
    place.secs += r.hours.total_secs();
    place.sessions.insert(r.session);
    place.visits.insert((r.session, r.member));
  }
  let locations = live::LOCATIONS.read();
  let mut ranked: Vec<(String, f64, usize, f64)> = by
    .into_iter()
    .map(|(id, p)| {
      let name =
        locations.get(&id.to_string()).map_or_else(|| "Unknown".to_owned(), |l| l.name.clone());
      (name, p.secs, p.sessions.len(), count(p.visits.len()) / count(p.sessions.len().max(1)))
    })
    .collect();
  ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
  let max = ranked.first().map_or(0.0, |r| r.1);
  rsx! {
    div { class: "card bg-base-100",
      div { class: "card-body",
        h2 { class: "card-title", "Location ranking" }
        p { class: "text-sm opacity-70", "By total time logged." }
        if ranked.is_empty() {
          ui::Empty { text: "No check-ins in this range." }
        }
        div { class: "flex flex-col gap-3",
          for (name, secs, sessions, avg) in ranked {
            div {
              div { class: "flex justify-between text-sm",
                span { class: "font-semibold", "{name}" }
                span { "{fmt::hours(secs)}" }
              }
              div { class: "h-2 rounded-full bg-base-200",
                div {
                  class: "h-2 rounded-full bg-primary",
                  width: "{secs / max * 100.0:.1}%",
                }
              }
              div { class: "text-xs opacity-60",
                "{fmt::plural(sessions, \"session\", \"sessions\")}, {avg:.1} people on average"
              }
            }
          }
        }
      }
    }
  }
}

#[component]
fn Members(rows: Vec<Row>, team: BTreeMap<String, TeamMember>, start: Date, end: Date) -> Element {
  let mut search = use_signal(String::new);
  let mut overtime_only = use_signal(|| false);
  let mut sort = use_signal(|| Sort::Total);
  let mut by: HashMap<Uuid, (Hours, HashSet<Uuid>)> = HashMap::new();
  for r in &rows {
    let entry = by.entry(r.member).or_default();
    entry.0.add(r.hours);
    entry.1.insert(r.session);
  }
  let mut members: Vec<(TeamMember, Hours, usize)> = by
    .into_iter()
    .filter_map(|(id, (hours, sessions))| {
      Some((team.get(&id.to_string())?.clone(), hours, sessions.len()))
    })
    .filter(|(m, h, _)| {
      (!overtime_only() || h.overtime_secs > 0.0) && ui::matches(&search(), &[&m.name()])
    })
    .collect();
  let ratio = |h: &Hours| if h.total_secs() > 0.0 { h.overtime_secs / h.total_secs() } else { 0.0 };
  members.sort_by(|a, b| match sort() {
    Sort::Name => a.0.name().cmp(&b.0.name()),
    Sort::Sessions => b.2.cmp(&a.2),
    Sort::Regular => b.1.regular_secs.total_cmp(&a.1.regular_secs),
    Sort::Overtime => b.1.overtime_secs.total_cmp(&a.1.overtime_secs),
    Sort::Total => b.1.total_secs().total_cmp(&a.1.total_secs()),
    Sort::Share => ratio(&b.1).total_cmp(&ratio(&a.1)),
  });
  let export = {
    let members = members.clone();
    move |_| {
      let mut table = vec![
        [
          "Member",
          "Type",
          "Sessions",
          "Regular hours",
          "Overtime hours",
          "Total hours",
          "Overtime %",
        ]
        .map(str::to_owned)
        .to_vec(),
      ];
      for (m, h, s) in &members {
        table.push(vec![
          m.name(),
          fmt::member_type(m.member_type).to_owned(),
          s.to_string(),
          decimal(h.regular_secs),
          decimal(h.overtime_secs),
          decimal(h.total_secs()),
          format!("{:.0}", ratio(h) * 100.0),
        ]);
      }
      let name = format!("timekeeper-statistics-{start}-{end}.csv");
      match platform::save_file(&name, fmt::csv(&table).as_bytes(), "text/csv") {
        Ok(saved) => toast(Tone::Success, "Statistics exported", &saved),
        Err(error) => toast(Tone::Error, "Export failed", &error),
      }
    }
  };
  let header = move |label: &'static str, by: Sort| {
    rsx! {
      th {
        button {
          class: if sort() == by { "font-bold underline" } else { "" },
          onclick: move |_| sort.set(by),
          "{label}"
        }
      }
    }
  };
  rsx! {
    div { class: "card bg-base-100",
      div { class: "card-body",
        div { class: "flex flex-wrap items-center gap-2",
          h2 { class: "card-title flex-1", "Members" }
          input {
            class: "input w-56",
            placeholder: "Find a member\u{2026}",
            value: "{search}",
            oninput: move |e| search.set(e.value()),
          }
          label { class: "label gap-2",
            input {
              r#type: "checkbox",
              class: "toggle toggle-sm",
              checked: overtime_only(),
              onchange: move |e| overtime_only.set(e.checked()),
            }
            "Overtime only"
          }
          button { class: "btn btn-sm gap-2", onclick: export, Icon { i: I::Download } "Export CSV" }
        }
        div { class: "overflow-x-auto",
          table { class: "table table-sm",
            thead {
              tr {
                {header("Member", Sort::Name)}
                th { "Type" }
                {header("Sessions", Sort::Sessions)}
                {header("Regular", Sort::Regular)}
                {header("Overtime", Sort::Overtime)}
                {header("Total", Sort::Total)}
                {header("OT %", Sort::Share)}
              }
            }
            tbody {
              for (m, h, s) in members.iter() {
                tr { key: "{m.id}",
                  td { class: "font-semibold", {m.name()} }
                  td { {fmt::member_type(m.member_type)} }
                  td { "{s}" }
                  td { {fmt::hours(h.regular_secs)} }
                  td { {fmt::hours(h.overtime_secs)} }
                  td { class: "font-semibold", {fmt::hours(h.total_secs())} }
                  td { {share(*h)} }
                }
              }
            }
          }
          if members.is_empty() {
            ui::Empty { text: "No members in this range." }
          }
        }
      }
    }
  }
}

#[component]
fn DayInspector(
  title: String,
  rows: Vec<Row>,
  team: BTreeMap<String, TeamMember>,
  on_close: EventHandler,
) -> Element {
  let mut by: HashMap<Uuid, (Hours, Timestamp, Option<Timestamp>, bool)> = HashMap::new();
  for r in &rows {
    let entry = by.entry(r.member).or_insert((Hours::default(), r.check_in, r.check_out, false));
    entry.0.add(r.hours);
    entry.1 = entry.1.min(r.check_in);
    entry.3 |= r.check_out.is_none();
    entry.2 = entry.2.max(r.check_out);
  }
  let mut list: Vec<(String, MemberType, Hours, Timestamp, Option<Timestamp>)> = by
    .into_iter()
    .filter_map(|(id, (h, first, last, open))| {
      let m = team.get(&id.to_string())?;
      Some((m.name(), m.member_type, h, first, if open { None } else { last }))
    })
    .collect();
  list.sort_by(|a, b| b.2.total_secs().total_cmp(&a.2.total_secs()));
  rsx! {
    ui::Modal { title, on_close, wide: true,
      if list.is_empty() {
        ui::Empty { text: "Nobody checked in." }
      } else {
        div { class: "overflow-x-auto max-h-[60vh]",
          table { class: "table table-sm",
            thead {
              tr {
                th { "Member" }
                th { "Type" }
                th { "In" }
                th { "Out" }
                th { "Total" }
                th { "Overtime" }
              }
            }
            tbody {
              for (name, kind, h, first, last) in list {
                tr {
                  td { "{name}" }
                  td { {fmt::member_type(kind)} }
                  td { {fmt::time(first)} }
                  td { {last.map_or_else(|| "\u{2014}".into(), fmt::time)} }
                  td { class: "font-semibold", {fmt::hours(h.total_secs())} }
                  td {
                    if h.overtime_secs > 0.0 {
                      {fmt::hours(h.overtime_secs)}
                    } else {
                      "\u{2014}"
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
}
