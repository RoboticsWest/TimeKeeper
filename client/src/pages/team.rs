use std::time::Duration;

use dioxus::prelude::*;
use shared::{
  Timestamp, Uuid,
  api::{CheckMethod, Count, MemberTypes, RfidTagInput},
  model::{
    MemberType, PermissionLevel as Level, Resource, RfidTag, Session, TeamMember, TeamMemberInput,
  },
};

use crate::{
  api, fmt,
  icons::{I, Icon},
  live::{self, can},
  pages::kiosk::check,
  ui::{self, Tone, done, toast},
};

#[derive(Clone, PartialEq)]
enum Dialog {
  Edit(Option<TeamMember>),
  Delete(TeamMember),
  Check(TeamMember),
  Clear(Vec<MemberType>, &'static str),
}

fn open_at(member: Uuid) -> Option<Timestamp> {
  live::OPEN.read().values().find(|a| a.team_member_id == member).map(|a| a.check_in_time)
}

fn tags_of(member: Uuid) -> Vec<RfidTag> {
  live::TAGS.read().values().filter(|t| t.team_member_id == member).cloned().collect()
}

#[component]
pub fn Team() -> Element {
  let mut search = use_signal(String::new);
  let mut kind = use_signal(|| None::<MemberType>);
  let mut linked = use_signal(|| None::<bool>);
  let mut dialog = use_signal(|| None::<Dialog>);
  let write = can(Resource::TeamMembers, Level::Write);
  let delete = can(Resource::TeamMembers, Level::Delete);
  let check_others = can(Resource::Attendance, Level::Write);
  let open: Vec<Uuid> = live::OPEN.read().values().map(|a| a.team_member_id).collect();
  let all = live::TEAM.read().len();
  let mut members: Vec<TeamMember> = live::TEAM
    .read()
    .values()
    .filter(|m| kind().is_none_or(|k| m.member_type == k))
    .filter(|m| {
      linked().is_none_or(|l| m.discord_id.as_deref().is_some_and(|d| !d.is_empty()) == l)
    })
    .filter(|m| {
      let name = m.name();
      ui::matches(
        &search(),
        &[&name, &m.first_name, &m.last_name, m.display_name.as_deref().unwrap_or("")],
      )
    })
    .cloned()
    .collect();
  members.sort_by(|a, b| (&a.last_name, &a.first_name).cmp(&(&b.last_name, &b.first_name)));
  let (students, mentors) = live::TEAM.read().values().fold((0, 0), |(s, m), member| {
    if member.member_type == MemberType::Mentor { (s, m + 1) } else { (s + 1, m) }
  });
  let carded = {
    let mut ids: Vec<Uuid> = live::TAGS.read().values().map(|t| t.team_member_id).collect();
    ids.sort_unstable();
    ids.dedup();
    ids.len()
  };
  rsx! {
    ui::Page {
      title: "Team",
      subtitle: if members.len() == all { fmt::plural(all, "member", "members") } else { format!("{} of {all} members", members.len()) },
      actions: rsx! {
        if delete {
          div { class: "dropdown dropdown-end",
            div {
              tabindex: "0",
              role: "button",
              class: "btn btn-ghost text-error gap-2",
              Icon { i: I::Trash }
              "Clear"
            }
            ul {
              tabindex: "0",
              class: "dropdown-content menu bg-base-100 w-48 z-10",
              li {
                a { onclick: move |_| dialog.set(Some(Dialog::Clear(vec![MemberType::Student], "every student"))),
                  "Students"
                }
              }
              li {
                a { onclick: move |_| dialog.set(Some(Dialog::Clear(vec![MemberType::Mentor], "every mentor"))),
                  "Mentors"
                }
              }
              li {
                a { onclick: move |_| dialog.set(Some(Dialog::Clear(Vec::new(), "every team member"))),
                  "Everyone"
                }
              }
            }
          }
        }
        if write {
          button {
            class: "btn btn-primary gap-2",
            onclick: move |_| dialog.set(Some(Dialog::Edit(None))),
            Icon { i: I::Plus }
            "Add member"
          }
        }
      },
      div { class: "grid grid-cols-2 gap-3 md:grid-cols-4 stagger",
        ui::Kpi {
          label: "Students",
          value: students.to_string(),
          icon: I::Users,
        }
        ui::Kpi {
          label: "Mentors",
          value: mentors.to_string(),
          icon: I::Shield,
          accent: "var(--color-neutral)",
        }
        ui::Kpi {
          label: "Here now",
          value: open.len().to_string(),
          icon: I::UserCheck,
          accent: "var(--color-success)",
        }
        ui::Kpi {
          label: "With a card",
          value: format!("{}%", carded * 100 / all.max(1)),
          sub: format!("{carded} of {all}"),
          icon: I::Card,
          accent: "var(--color-info)",
        }
      }
      div { class: "card overflow-hidden",
        div { class: "flex flex-wrap items-center gap-2 border-b border-line p-3",
          label { class: "input min-w-56 flex-1",
            Icon { i: I::Search, class: "size-4 opacity-50" }
            input {
              r#type: "search",
              placeholder: "Search by first, last or display name\u{2026}",
              value: "{search}",
              oninput: move |e| search.set(e.value()),
            }
          }
          div { class: "join",
            for (k , label) in [
                (None, "All"),
                (Some(MemberType::Student), "Students"),
                (Some(MemberType::Mentor), "Mentors"),
            ]
            {
              button {
                class: "btn join-item btn-sm h-10",
                class: if kind() == k { "btn-primary" } else { "btn-ghost border-line" },
                onclick: move |_| kind.set(k),
                "{label}"
              }
            }
          }
          select {
            class: "select w-44",
            onchange: move |e| {
                linked
                    .set(
                        match e.value().as_str() {
                            "yes" => Some(true),
                            "no" => Some(false),
                            _ => None,
                        },
                    )
            },
            option { value: "", "Any Discord link" }
            option { value: "yes", "Linked" }
            option { value: "no", "Not linked" }
          }
        }
        div { class: "overflow-x-auto",
          table { class: "table",
            thead {
              tr {
                th { "Name" }
                th { "Type" }
                th { "Cards" }
                th { "Discord" }
                if write {
                  th { "PIN" }
                }
                th { "Status" }
                th {}
              }
            }
            tbody {
              for member in members {
                tr { key: "{member.id}",
                  td {
                    div { class: "flex items-center gap-3",
                      ui::Avatar {
                        name: member.name(),
                        mentor: member.member_type == MemberType::Mentor,
                        class: "size-8 text-[0.6875rem]",
                      }
                      div {
                        div { class: "font-semibold", "{member.name()}" }
                        if member.display_name.as_deref().is_some_and(|d| !d.trim().is_empty()) {
                          div { class: "text-xs opacity-55",
                            "{member.first_name} {member.last_name}"
                          }
                        }
                      }
                    }
                  }
                  td {
                    span {
                      class: "badge",
                      class: if member.member_type == MemberType::Mentor { "bg-brand-700 text-white border-0" } else { "bg-primary/12 text-primary border-0" },
                      "{fmt::member_type(member.member_type)}"
                    }
                  }
                  td {
                    {
                        let tags = tags_of(member.id);
                        let list = tags.iter().map(|t| t.tag.clone()).collect::<Vec<_>>().join(", ");
                        rsx! {
                          if tags.is_empty() {
                            span { class: "opacity-30", "\u{2014}" }
                          } else {
                            span { class: "inline-flex items-center gap-1.5 text-xs", title: "{list}",
                              Icon { i: I::Card, class: "size-3.5 text-info" }
                              span { class: "tabular-nums", "{tags.len()}" }
                            }
                          }
                        }
                    }
                  }
                  td {
                    if member.discord_id.as_deref().is_some_and(|d| !d.is_empty()) {
                      span { class: "inline-flex items-center gap-1.5 text-xs",
                        span { class: "size-1.5 bg-[#5865f2]" }
                        "Linked"
                      }
                    } else {
                      span { class: "text-xs opacity-40", "Not linked" }
                    }
                  }
                  if write {
                    td { class: "font-mono text-xs tracking-widest",
                      {member.quick_pin.clone().unwrap_or_default()}
                    }
                  }
                  td {
                    if let Some(at) = open_at(member.id) {
                      span { class: "inline-flex items-center gap-1.5 text-xs font-semibold text-success",
                        ui::LiveDot {}
                        "Here since {fmt::time(at)}"
                      }
                    }
                  }
                  td { class: "text-right whitespace-nowrap",
                    if check_others {
                      button {
                        class: "btn btn-sm btn-ghost btn-square",
                        title: if open.contains(&member.id) { "Check out" } else { "Check in" },
                        onclick: {
                            let m = member.clone();
                            move |_| dialog.set(Some(Dialog::Check(m.clone())))
                        },
                        Icon { i: if open.contains(&member.id) { I::LogOut } else { I::LogIn } }
                      }
                    }
                    if write {
                      button {
                        class: "btn btn-sm btn-ghost btn-square",
                        title: "Edit",
                        onclick: {
                            let m = member.clone();
                            move |_| dialog.set(Some(Dialog::Edit(Some(m.clone()))))
                        },
                        Icon { i: I::Pencil }
                      }
                    }
                    if delete {
                      button {
                        class: "btn btn-sm btn-ghost btn-square text-error",
                        title: "Delete",
                        onclick: {
                            let m = member.clone();
                            move |_| dialog.set(Some(Dialog::Delete(m.clone())))
                        },
                        Icon { i: I::Trash }
                      }
                    }
                  }
                }
              }
            }
          }
        }
        if live::TEAM.read().is_empty() {
          ui::Empty { text: "No team members yet." }
        }
      }
    }
    match dialog() {
        None => rsx! {},
        Some(Dialog::Edit(member)) => rsx! {
          MemberDialog { member, on_close: move |_| dialog.set(None) }
        },
        Some(Dialog::Check(member)) => rsx! {
          CheckDialog { member, on_close: move |_| dialog.set(None) }
        },
        Some(Dialog::Delete(member)) => rsx! {
          ui::Confirm {
            title: "Delete team member",
            message: format!("Delete {}? Their attendance, cards and RSVPs go with them.", member.name()),
            action: "Delete",
            on_close: move |_| dialog.set(None),
            on_confirm: move |_| {
                let name = member.name();
                spawn(async move {
                    done(
                        api::delete(&format!("team-members/{}", member.id)).await,
                        &format!("{name} deleted"),
                    );
                });
            },
          }
        },
        Some(Dialog::Clear(member_types, who)) => rsx! {
          ui::Confirm {
            title: "Clear team members",
            message: format!(
                "Delete {who}? Their attendance, cards and RSVPs go with them. This can't be undone.",
            ),
            action: "Delete",
            on_close: move |_| dialog.set(None),
            on_confirm: move |_| {
                let body = MemberTypes {
                    member_types: member_types.clone(),
                };
                spawn(async move {
                    if let Some(Count { count }) = done(
                        api::post::<Count>("team-members/clear", &body).await,
                        "",
                    ) {
                        toast(
                            Tone::Success,
                            "Deleted",
                            &fmt::plural(
                                usize::try_from(count).unwrap_or(0),
                                "member",
                                "members",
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

fn blank(value: &str) -> Option<String> {
  let value = value.trim();
  (!value.is_empty()).then(|| value.to_owned())
}

#[component]
fn MemberDialog(member: Option<TeamMember>, on_close: EventHandler) -> Element {
  let existing = member.clone();
  let m = member.unwrap_or(TeamMember {
    id: Uuid::nil(),
    first_name: String::new(),
    last_name: String::new(),
    member_type: MemberType::Student,
    display_name: None,
    mobile_number: None,
    discord_id: None,
    quick_pin: None,
    joined_at: None,
    overtime_warnings: 0,
  });
  let mut first = use_signal(|| m.first_name.clone());
  let mut last = use_signal(|| m.last_name.clone());
  let mut kind = use_signal(|| m.member_type);
  let mut display = use_signal(|| m.display_name.clone().unwrap_or_default());
  let mut discord = use_signal(|| m.discord_id.clone().unwrap_or_default());
  let mut pin = use_signal(|| m.quick_pin.clone().unwrap_or_default());
  let mut new_tags = use_signal(Vec::<String>::new);
  let mut tag = use_signal(String::new);
  let mut busy = use_signal(|| false);
  let id = existing.as_ref().map(|m| m.id);
  let tags = id.map(tags_of).unwrap_or_default();
  let pin_on = live::SETTINGS.read().as_ref().is_some_and(|s| s.quick_pin_enabled);
  let save = move |event: FormEvent| async move {
    event.prevent_default();
    busy.set(true);
    let input = TeamMemberInput {
      first_name: first().trim().to_owned(),
      last_name: last().trim().to_owned(),
      member_type: Some(kind()),
      display_name: blank(&display()),
      mobile_number: None,
      discord_id: blank(&discord()),
      quick_pin: blank(&pin()),
    };
    let label =
      blank(&display()).unwrap_or_else(|| format!("{} {}", input.first_name, input.last_name));
    let saved = match id {
      Some(id) => api::put::<TeamMember>(&format!("team-members/{id}"), &input).await,
      None => api::post::<TeamMember>("team-members", &input).await,
    };
    if let Some(saved) = done(saved, &format!("{label} saved")) {
      for tag in new_tags() {
        let input = RfidTagInput { team_member_id: saved.id, tag };
        done(api::post::<RfidTag>("rfid-tags", &input).await, "");
      }
      on_close.call(());
    }
    busy.set(false);
  };
  let add_tag = move |_| {
    let value = tag().trim().to_owned();
    if value.is_empty() {
      return;
    }
    tag.set(String::new());
    match id {
      Some(member) => {
        spawn(async move {
          done(
            api::post::<RfidTag>("rfid-tags", &RfidTagInput { team_member_id: member, tag: value })
              .await,
            "Card added",
          );
        });
      }
      None => new_tags.write().push(value),
    }
  };
  rsx! {
    ui::Modal {
      title: if existing.is_some() { "Edit team member" } else { "Add team member" },
      on_close,
      form { onsubmit: save,
        div { class: "grid gap-x-4 sm:grid-cols-2",
          ui::Field { label: "First name",
            input {
              class: "input w-full",
              required: true,
              value: "{first}",
              oninput: move |e| first.set(e.value()),
            }
          }
          ui::Field { label: "Last name",
            input {
              class: "input w-full",
              required: true,
              value: "{last}",
              oninput: move |e| last.set(e.value()),
            }
          }
          ui::Field { label: "Type",
            select {
              class: "select w-full",
              onchange: move |e| {
                  kind
                      .set(
                          if e.value() == "mentor" {
                              MemberType::Mentor
                          } else {
                              MemberType::Student
                          },
                      )
              },
              option {
                value: "student",
                selected: kind() == MemberType::Student,
                "Student"
              }
              option {
                value: "mentor",
                selected: kind() == MemberType::Mentor,
                "Mentor"
              }
            }
          }
          ui::Field { label: "Display name (optional)",
            input {
              class: "input w-full",
              value: "{display}",
              oninput: move |e| display.set(e.value()),
            }
          }
          ui::Field {
            label: "Discord ID (optional)",
            hint: "The numeric user ID: turn on Developer Mode in Discord, right-click the user and Copy User ID.",
            input {
              class: "input w-full",
              inputmode: "numeric",
              value: "{discord}",
              oninput: move |e| discord.set(e.value()),
            }
          }
          ui::Field {
            label: "Quick PIN (optional)",
            hint: if pin_on { "Typed at the kiosk to check in without a card. Must be unique." } else { "PIN sign-in is off in Setup." },
            input {
              class: "input w-full",
              inputmode: "numeric",
              maxlength: "8",
              value: "{pin}",
              oninput: move |e| pin.set(e.value()),
            }
          }
        }
        if can(Resource::RfidTags, Level::Write) {
          ui::Field { label: "Cards",
            div { class: "flex flex-wrap gap-2",
              for t in tags {
                span {
                  key: "{t.id}",
                  class: "badge badge-lg gap-1",
                  "{t.tag}"
                  button {
                    r#type: "button",
                    class: "btn btn-xs btn-ghost",
                    onclick: move |_| async move {
                        done(api::delete(&format!("rfid-tags/{}", t.id)).await, "Card removed");
                    },
                    "\u{2715}"
                  }
                }
              }
              for t in new_tags() {
                span { class: "badge badge-lg badge-outline", "{t}" }
              }
            }
            div { class: "join mt-2",
              input {
                class: "input join-item",
                placeholder: "Card ID",
                value: "{tag}",
                oninput: move |e| tag.set(e.value()),
              }
              button {
                r#type: "button",
                class: "btn join-item",
                onclick: add_tag,
                "Add card"
              }
            }
          }
        }
        div { class: "modal-action",
          button {
            class: "btn btn-ghost",
            r#type: "button",
            onclick: move |_| on_close.call(()),
            "Cancel"
          }
          button {
            class: "btn btn-primary",
            r#type: "submit",
            disabled: busy(),
            "Save"
          }
        }
      }
    }
  }
}

pub fn running_sessions() -> Vec<Session> {
  let window = live::SETTINGS.read().as_ref().map_or(0, |s| s.check_in_window_secs);
  let window = Duration::from_secs(u64::try_from(window).unwrap_or(0));
  let now = Timestamp::now();
  let mut sessions: Vec<Session> = live::SESSIONS
    .read()
    .values()
    .filter(|s| !s.finished && s.start_time - window <= now && now <= s.end_time + window)
    .cloned()
    .collect();
  sessions.sort_by_key(|s| s.start_time);
  sessions
}

#[component]
fn CheckDialog(member: TeamMember, on_close: EventHandler) -> Element {
  let open = live::OPEN.read().values().find(|a| a.team_member_id == member.id).cloned();
  let locations = live::LOCATIONS.read().clone();
  let name = member.name();
  if let Some(open) = open {
    let session = live::SESSIONS.read().get(&open.session_id.to_string()).cloned();
    let location = session
      .as_ref()
      .and_then(|s| locations.get(&s.location_id.to_string()))
      .map(|l| l.name.clone());
    let place = location.map_or_else(|| "their session".to_owned(), |l| format!("the {l} session"));
    let location_id = session.map(|s| s.location_id);
    return rsx! {
      ui::Modal { title: "Check out {name}", on_close,
        p { "Check {name} out of {place}?" }
        div { class: "modal-action",
          button { class: "btn btn-ghost", onclick: move |_| on_close.call(()), "Cancel" }
          button {
            class: "btn btn-primary",
            onclick: move |_| async move {
                check(CheckMethod::Admin(member.id), location_id, false).await;
                on_close.call(());
            },
            "Check out"
          }
        }
      }
    };
  }
  let sessions = running_sessions();
  rsx! {
    ui::Modal { title: "Check in {name}", on_close,
      if sessions.is_empty() {
        p { "No session is running right now, so there's nothing to check into." }
      } else {
        p { class: "mb-3", "Where is {name} checking in?" }
        div { class: "flex flex-col gap-2",
          for session in sessions {
            button {
              key: "{session.id}",
              class: "btn justify-between",
              onclick: move |_| async move {
                  check(CheckMethod::Admin(member.id), Some(session.location_id), false).await;
                  on_close.call(());
              },
              span {
                {
                    locations
                        .get(&session.location_id.to_string())
                        .map(|l| l.name.clone())
                        .unwrap_or_default()
                }
              }
              span { class: "opacity-70",
                "{fmt::relative_day(session.start_time)}, {fmt::time(session.start_time)} \u{2013} {fmt::time(session.end_time)}"
              }
            }
          }
        }
      }
      div { class: "modal-action",
        button { class: "btn btn-ghost", onclick: move |_| on_close.call(()), "Cancel" }
      }
    }
  }
}
