use dioxus::prelude::*;
use reqwest::Method;
use shared::{
  api::{DiscordImport, DiscordImportResult, DiscordRole, ImportResult, TokenInput},
  model::{MemberType, PermissionLevel as Level, Resource, Settings},
};

use crate::{
  api, fmt,
  icons::{I, Icon},
  live::{self, can},
  platform,
  ui::{self, Tone, done, toast},
};

#[derive(Clone, Copy, PartialEq)]
enum Tab {
  Sessions,
  Team,
  Integrations,
  Branding,
  Data,
  Database,
  System,
}

const TABS: [(Tab, &str); 7] = [
  (Tab::Sessions, "Sessions"),
  (Tab::Team, "Team"),
  (Tab::Integrations, "Integrations"),
  (Tab::Branding, "Branding"),
  (Tab::Data, "Data"),
  (Tab::Database, "Database"),
  (Tab::System, "System"),
];

async fn save(settings: Settings) {
  done(api::put::<Settings>("settings", &settings).await, "Settings saved");
}

fn import_message(result: &ImportResult, what: &str) {
  let skipped =
    if result.skipped > 0 { format!(", {} skipped", result.skipped) } else { String::new() };
  toast(Tone::Success, &format!("{what} imported"), &format!("{} added{skipped}", result.imported));
}

#[component]
pub fn Setup() -> Element {
  let mut tab = use_signal(|| Tab::Sessions);
  let Some(current) = live::SETTINGS.read().clone() else {
    return rsx! {
      ui::Page { title: "Setup",
        ui::Empty { text: "Loading\u{2026}" }
      }
    };
  };
  rsx! {
    ui::Page { title: "Setup", subtitle: "Settings shared by every device.",
      div { class: "grid items-start gap-6 lg:grid-cols-[13rem_minmax(0,52rem)]",
        nav { class: "card flex flex-row flex-wrap p-1.5 lg:sticky lg:top-0 lg:flex-col",
          for (t , name) in TABS {
            button {
              class: "rail-link !m-0 !h-10 text-left",
              class: if tab() == t { "active" },
              onclick: move |_| tab.set(t),
              "{name}"
            }
          }
        }
        div { class: "flex min-w-0 flex-col gap-5",
      match tab() {
          Tab::Sessions => rsx! {
            SessionsTab { settings: current }
          },
          Tab::Team => rsx! {
            TeamTab { settings: current }
          },
          Tab::Integrations => rsx! {
            DiscordTab { settings: current }
          },
          Tab::Branding => rsx! {
            BrandingTab {}
          },
          Tab::Data => rsx! {
            DataTab {}
          },
          Tab::Database => rsx! {
            DatabaseTab {}
          },
          Tab::System => rsx! {
            SystemTab { settings: current }
          },
      }
        }
      }
    }
  }
}

#[component]
fn Section(title: String, #[props(default)] text: String, children: Element) -> Element {
  rsx! {
    section { class: "card overflow-hidden",
      div { class: "border-b border-line bg-base-200/50 px-6 py-4",
        h2 { class: "text-base font-bold", "{title}" }
        if !text.is_empty() {
          p { class: "mt-1 text-sm text-base-content/70", "{text}" }
        }
      }
      div { class: "flex flex-col divide-y divide-line px-6 py-1 [&>*]:py-3", {children} }
    }
  }
}

#[component]
fn Toggle(
  label: String,
  #[props(default)] hint: String,
  checked: bool,
  on_change: EventHandler<bool>,
) -> Element {
  rsx! {
    label { class: "flex cursor-pointer items-center justify-between gap-6",
      div {
        div { class: "text-sm font-semibold", "{label}" }
        if !hint.is_empty() {
          div { class: "mt-0.5 text-[0.8125rem] leading-snug text-base-content/70", "{hint}" }
        }
      }
      input {
        r#type: "checkbox",
        class: "toggle toggle-primary shrink-0",
        checked,
        onchange: move |e| on_change.call(e.checked()),
      }
    }
  }
}

#[component]
fn Number(
  label: String,
  #[props(default)] hint: String,
  value: i64,
  on_change: EventHandler<i64>,
) -> Element {
  rsx! {
    ui::Field { label, hint,
      input {
        class: "input w-40",
        r#type: "number",
        min: "0",
        value: "{value}",
        onchange: move |e| on_change.call(e.value().trim().parse().unwrap_or(0)),
      }
    }
  }
}

#[component]
fn SaveBar(draft: Signal<Settings>) -> Element {
  let writable = can(Resource::Settings, Level::Write);
  rsx! {
    if writable {
      div { class: "flex justify-end",
        button { class: "btn btn-primary min-w-28", onclick: move |_| save(draft()), "Save changes" }
      }
    }
  }
}

#[component]
fn Upload(
  label: String,
  accept: String,
  on_file: EventHandler<(String, Vec<u8>, String)>,
) -> Element {
  rsx! {
    ui::Field { label,
      input {
        class: "file-input w-full max-w-md",
        r#type: "file",
        accept,
        onchange: move |e: FormEvent| async move {
            let Some(file) = e.files().into_iter().next() else { return };
            match file.read_bytes().await {
                Ok(bytes) => {
                    on_file
                        .call((
                            file.name(),
                            bytes.to_vec(),
                            file.content_type().unwrap_or_default(),
                        ))
                }
                Err(_) => toast(Tone::Error, "Couldn't read the file", ""),
            }
        },
      }
    }
  }
}

#[component]
fn SessionsTab(settings: Settings) -> Element {
  let mut draft = use_signal(|| settings);
  let hours = |secs: i64| secs / 3600;
  let import = move |(name, bytes, _): (String, Vec<u8>, String)| async move {
    let format = if name.to_lowercase().ends_with(".ics") { "ics" } else { "csv" };
    if let Some(result) = done(
      api::upload::<ImportResult>(
        Method::POST,
        &format!("sessions/import/{format}"),
        bytes,
        "text/plain",
      )
      .await,
      "",
    ) {
      import_message(&result, "Schedule");
    }
  };
  rsx! {
    Section {
      title: "Time",
      text: "How TimeKeeper reads and shows times. Times are always stored in UTC.",
      ui::Field {
        label: "Timezone",
        hint: "A name such as Australia/Perth, or an offset such as +8. Empty means UTC. Used for display, Discord messages and imported times without an offset.",
        input {
          class: "input w-72",
          placeholder: "UTC",
          value: "{draft().timezone}",
          oninput: move |e| draft.write().timezone = e.value(),
        }
      }
      Number {
        label: "Check-in window (hours)",
        hint: "How early before a session starts, and how late after it ends, a kiosk scan still counts for it.",
        value: hours(draft().check_in_window_secs),
        on_change: move |v: i64| draft.write().check_in_window_secs = v * 3600,
      }
      Number {
        label: "Auto check-out after (hours)",
        hint: "How long after a session was scheduled to end before anyone still checked in is checked out automatically.",
        value: hours(draft().auto_checkout_after_secs),
        on_change: move |v: i64| draft.write().auto_checkout_after_secs = v * 3600,
      }
      SaveBar { draft }
    }
    if can(Resource::Sessions, Level::Write) {
      Section {
        title: "Import a schedule",
        text: "A CSV with LOCATION, START_DATE_TIME, END_DATE_TIME, or an iCalendar (.ics) file. Sessions that already exist are skipped.",
        Upload {
          label: "Schedule file",
          accept: ".csv,.ics,text/csv,text/calendar",
          on_file: import,
        }
      }
    }
  }
}

#[component]
fn TeamTab(settings: Settings) -> Element {
  let mut draft = use_signal(|| settings);
  let shows = move |kind: MemberType| draft().leaderboard_member_types.contains(&kind);
  let mut set_shows = move |kind: MemberType, on: bool| {
    let types = &mut draft.write().leaderboard_member_types;
    types.retain(|k| *k != kind);
    if on {
      types.push(kind);
    }
  };
  let members = move |kind: MemberType| {
    move |(_, bytes, _): (String, Vec<u8>, String)| async move {
      let path = format!(
        "team-members/import/{}",
        if kind == MemberType::Mentor { "mentor" } else { "student" }
      );
      if let Some(result) =
        done(api::upload::<ImportResult>(Method::POST, &path, bytes, "text/csv").await, "")
      {
        import_message(&result, if kind == MemberType::Mentor { "Mentors" } else { "Students" });
      }
    }
  };
  let attendance = move |(_, bytes, _): (String, Vec<u8>, String)| async move {
    if let Some(result) = done(
      api::upload::<ImportResult>(Method::POST, "attendance/import", bytes, "text/csv").await,
      "",
    ) {
      import_message(&result, "Attendance");
    }
  };
  rsx! {
    Section {
      title: "Leaderboard",
      text: "Which groups appear on the leaderboard, and how overtime counts.",
      Toggle {
        label: "Students",
        checked: shows(MemberType::Student),
        on_change: move |on| set_shows(MemberType::Student, on),
      }
      Toggle {
        label: "Mentors",
        checked: shows(MemberType::Mentor),
        on_change: move |on| set_shows(MemberType::Mentor, on),
      }
      Toggle {
        label: "Show overtime separately",
        hint: "When on, overtime is shown beside regular hours. When off, it is counted in the total.",
        checked: draft().leaderboard_show_overtime,
        on_change: move |on| draft.write().leaderboard_show_overtime = on,
      }
      Toggle {
        label: "Quick PIN sign-in",
        hint: "Show a PIN keypad on the kiosk so members without a card can check in. Set PINs on the Team page.",
        checked: draft().quick_pin_enabled,
        on_change: move |on| draft.write().quick_pin_enabled = on,
      }
      SaveBar { draft }
    }
    if can(Resource::TeamMembers, Level::Write) {
      Section {
        title: "Import team members",
        text: "A CSV with FIRST_NAME, LAST_NAME, DISPLAY_NAME, RFID_TAG, DISCORD_ID. Only the first name is required; people already on the team are skipped.",
        Upload {
          label: "Students",
          accept: ".csv,text/csv",
          on_file: members(MemberType::Student),
        }
        Upload {
          label: "Mentors",
          accept: ".csv,text/csv",
          on_file: members(MemberType::Mentor),
        }
      }
    }
    if can(Resource::Attendance, Level::Write) {
      Section {
        title: "Import attendance",
        text: "A CSV with FIRST_NAME, LAST_NAME, LOCATION, CHECK_IN_TIME, CHECK_OUT_TIME. Rows are matched to existing members and sessions; duplicates are skipped.",
        Upload {
          label: "Attendance",
          accept: ".csv,text/csv",
          on_file: attendance,
        }
      }
    }
  }
}

#[component]
fn DiscordTab(settings: Settings) -> Element {
  let mut draft = use_signal(|| settings);
  let mut token = use_signal(String::new);
  let mut roles = use_signal(Vec::<DiscordRole>::new);
  let mut role = use_signal(String::new);
  let placeholders = "Placeholders: {location}, {date}, {weekday}, {relative_day}, {start_time}, {end_time}, {mins}.";
  let set_token = move |_| async move {
    let value = token().trim().to_owned();
    if done(
      api::put::<()>("settings/discord-token", &TokenInput { token: value }).await,
      "Bot token saved",
    )
    .is_some()
    {
      token.set(String::new());
    }
  };
  let fetch_roles = move |_| async move {
    if let Some(list) = done(api::get::<Vec<DiscordRole>>("discord/roles").await, "") {
      roles.set(list);
    }
  };
  let import = move |kind: MemberType| async move {
    if role().is_empty() {
      toast(Tone::Error, "Pick a role first", "");
      return;
    }
    let body = DiscordImport { role_id: role(), member_type: kind };
    if let Some(r) = done(api::post::<DiscordImportResult>("discord/import", &body).await, "") {
      toast(
        Tone::Success,
        "Discord members imported",
        &format!("{} added, {} linked, {} already linked", r.imported, r.linked, r.already_linked),
      );
    }
  };
  let d = draft();
  rsx! {
    Section {
      title: "Discord bot",
      text: "Connect a Discord bot for reminders, RSVPs and chat commands. Fill in the settings first, then turn the bot on.",
      Toggle {
        label: "Enable Discord",
        hint: "Master switch for the bot and every Discord feature.",
        checked: d.discord_enabled,
        on_change: move |on| draft.write().discord_enabled = on,
      }
      ui::Field {
        label: "Bot token",
        hint: if d.discord_bot_token_set { "A token is set. Enter a new one to replace it, or save an empty one to remove it." } else { "No token set yet." },
        div { class: "join",
          input {
            class: "input join-item w-80",
            r#type: "password",
            autocomplete: "off",
            value: "{token}",
            oninput: move |e| token.set(e.value()),
          }
          button { class: "btn join-item", onclick: set_token, "Save token" }
        }
      }
      ui::Field { label: "Server ID",
        input {
          class: "input w-72",
          inputmode: "numeric",
          value: "{d.discord_guild_id}",
          oninput: move |e| draft.write().discord_guild_id = e.value(),
        }
      }
      ui::Field {
        label: "Announcement channel ID",
        hint: "Where session reminders are posted.",
        input {
          class: "input w-72",
          inputmode: "numeric",
          value: "{d.discord_announcement_channel_id}",
          oninput: move |e| draft.write().discord_announcement_channel_id = e.value(),
        }
      }
      ui::Field {
        label: "Notification channel ID",
        hint: "Where overtime and auto check-out warnings go for members without DMs.",
        input {
          class: "input w-72",
          inputmode: "numeric",
          value: "{d.discord_notification_channel_id}",
          oninput: move |e| draft.write().discord_notification_channel_id = e.value(),
        }
      }
      Toggle {
        label: "Self-linking",
        hint: "Members link their Discord account with !link.",
        checked: d.discord_self_link_enabled,
        on_change: move |on| draft.write().discord_self_link_enabled = on,
      }
      Toggle {
        label: "Name syncing",
        hint: "Keep display names in step with Discord server nicknames.",
        checked: d.discord_name_sync_enabled,
        on_change: move |on| draft.write().discord_name_sync_enabled = on,
      }
      Toggle {
        label: "Discord check-out",
        hint: "Members check out with !checkout. After a session ends, the check-out time is the session's end.",
        checked: d.discord_checkout_enabled,
        on_change: move |on| draft.write().discord_checkout_enabled = on,
      }
      SaveBar { draft }
    }
    Section {
      title: "Reminders",
      text: "What the bot posts before sessions start and end. Set minutes to 0 to turn one off. {placeholders}",
      Number {
        label: "Start reminder (minutes before)",
        value: d.discord_start_reminder_mins,
        on_change: move |v| draft.write().discord_start_reminder_mins = v,
      }
      ui::Field { label: "Start reminder message",
        textarea {
          class: "textarea w-full",
          rows: "3",
          value: "{d.discord_start_reminder_message}",
          oninput: move |e| draft.write().discord_start_reminder_message = e.value(),
        }
      }
      Toggle {
        label: "RSVP reactions",
        hint: "Add 👍 and 👎 to start reminders so members can RSVP. RSVPs show on the kiosk and in Sessions.",
        checked: d.discord_rsvp_reactions_enabled,
        on_change: move |on| draft.write().discord_rsvp_reactions_enabled = on,
      }
      Toggle {
        label: "Delete start reminders afterwards",
        checked: d.discord_auto_delete_start_reminder,
        on_change: move |on| draft.write().discord_auto_delete_start_reminder = on,
      }
      Number {
        label: "End reminder (minutes before)",
        value: d.discord_end_reminder_mins,
        on_change: move |v| draft.write().discord_end_reminder_mins = v,
      }
      ui::Field { label: "End reminder message",
        textarea {
          class: "textarea w-full",
          rows: "3",
          value: "{d.discord_end_reminder_message}",
          oninput: move |e| draft.write().discord_end_reminder_message = e.value(),
        }
      }
      Toggle {
        label: "Delete end reminders afterwards",
        checked: d.discord_auto_delete_end_reminder,
        on_change: move |on| draft.write().discord_auto_delete_end_reminder = on,
      }
      SaveBar { draft }
    }
    Section {
      title: "Direct messages",
      text: "Sent to members with a linked Discord account. {placeholders} Also {{username}} (a mention) and {{name}}.",
      Toggle {
        label: "Overtime message",
        hint: "Message members still checked in after a session ends.",
        checked: d.discord_overtime_dm_enabled,
        on_change: move |on| draft.write().discord_overtime_dm_enabled = on,
      }
      Number {
        label: "Overtime message (minutes after the end)",
        value: d.discord_overtime_dm_mins,
        on_change: move |v| draft.write().discord_overtime_dm_mins = v,
      }
      ui::Field { label: "Overtime message text",
        textarea {
          class: "textarea w-full",
          rows: "3",
          value: "{d.discord_overtime_dm_message}",
          oninput: move |e| draft.write().discord_overtime_dm_message = e.value(),
        }
      }
      Toggle {
        label: "Auto check-out message",
        hint: "Tell members when they were checked out automatically.",
        checked: d.discord_auto_checkout_dm_enabled,
        on_change: move |on| draft.write().discord_auto_checkout_dm_enabled = on,
      }
      ui::Field { label: "Auto check-out message text",
        textarea {
          class: "textarea w-full",
          rows: "3",
          value: "{d.discord_auto_checkout_dm_message}",
          oninput: move |e| draft.write().discord_auto_checkout_dm_message = e.value(),
        }
      }
      SaveBar { draft }
    }
    if can(Resource::TeamMembers, Level::Write) && can(Resource::Settings, Level::Write) {
      Section {
        title: "Import members from Discord",
        text: "Add everyone with a Discord role. Members are matched by display name and linked to their Discord account.",
        div { class: "flex flex-wrap gap-2 items-center",
          button { class: "btn", onclick: fetch_roles, "Fetch roles" }
          select {
            class: "select w-64",
            onchange: move |e| role.set(e.value()),
            option { value: "", "Select a role" }
            for r in roles() {
              option { value: "{r.id}", "{r.name}" }
            }
          }
          button {
            class: "btn btn-ghost",
            onclick: move |_| import(MemberType::Student),
            "Import as students"
          }
          button {
            class: "btn btn-ghost",
            onclick: move |_| import(MemberType::Mentor),
            "Import as mentors"
          }
        }
      }
    }
  }
}

#[component]
fn BrandingTab() -> Element {
  let mut version = use_signal(|| 0_u32);
  let upload = move |(_, bytes, mime): (String, Vec<u8>, String)| async move {
    if done(api::upload::<()>(Method::PUT, "logo", bytes, &mime).await, "Logo updated").is_some() {
      version += 1;
    }
  };
  let remove = move |_| async move {
    if done(api::delete("logo").await, "Logo removed").is_some() {
      version += 1;
    }
  };
  let src = format!("{}/api/logo?v={}", crate::device::base_url(), version());
  rsx! {
    Section {
      title: "Logo",
      text: "Shown on the sign-in screen instead of the Robotics West logo. PNG, JPG, SVG or WebP.",
      img {
        class: "max-h-32 w-fit rounded-box bg-base-200 p-2",
        src,
        alt: "No custom logo",
      }
      Upload { label: "Upload a logo", accept: "image/*", on_file: upload }
      div {
        button { class: "btn btn-outline btn-error", onclick: remove, "Remove logo" }
      }
    }
  }
}

fn export(name: &str, table: &[Vec<String>]) {
  if table.len() <= 1 {
    toast(Tone::Info, "Nothing to export", "");
    return;
  }
  match platform::save_file(name, fmt::csv(table).as_bytes(), "text/csv") {
    Ok(saved) => toast(Tone::Success, "Exported", &saved),
    Err(error) => toast(Tone::Error, "Export failed", &error),
  }
}

fn header(names: &[&str]) -> Vec<String> {
  names.iter().map(|n| (*n).to_owned()).collect()
}

fn export_members(kind: MemberType) {
  let tags = live::TAGS.read();
  let mut table =
    vec![header(&["FIRST_NAME", "LAST_NAME", "DISPLAY_NAME", "RFID_TAG", "DISCORD_ID"])];
  for m in live::TEAM.read().values().filter(|m| m.member_type == kind) {
    let tag = tags.values().find(|t| t.team_member_id == m.id).map(|t| t.tag.clone());
    table.push(vec![
      m.first_name.clone(),
      m.last_name.clone(),
      m.display_name.clone().unwrap_or_default(),
      tag.unwrap_or_default(),
      m.discord_id.clone().unwrap_or_default(),
    ]);
  }
  export(if kind == MemberType::Mentor { "mentors.csv" } else { "students.csv" }, &table);
}

fn location(id: shared::Uuid) -> String {
  live::LOCATIONS.read().get(&id.to_string()).map(|l| l.name.clone()).unwrap_or_default()
}

fn export_schedule() {
  let mut table = vec![header(&["LOCATION", "START_DATE_TIME", "END_DATE_TIME"])];
  let mut sessions: Vec<_> = live::SESSIONS.read().values().cloned().collect();
  sessions.sort_by_key(|s| s.start_time);
  for s in sessions {
    table.push(vec![location(s.location_id), s.start_time.to_string(), s.end_time.to_string()]);
  }
  export("schedule.csv", &table);
}

fn export_attendance() {
  let team = live::TEAM.read();
  let sessions = live::SESSIONS.read();
  let mut table =
    vec![header(&["FIRST_NAME", "LAST_NAME", "LOCATION", "CHECK_IN_TIME", "CHECK_OUT_TIME"])];
  let mut rows: Vec<_> = live::ATTENDANCE.read().values().cloned().collect();
  rows.sort_by_key(|a| a.check_in_time);
  for a in rows {
    let (Some(m), Some(s)) =
      (team.get(&a.team_member_id.to_string()), sessions.get(&a.session_id.to_string()))
    else {
      continue;
    };
    table.push(vec![
      m.first_name.clone(),
      m.last_name.clone(),
      location(s.location_id),
      a.check_in_time.to_string(),
      a.check_out_time.map(|t| t.to_string()).unwrap_or_default(),
    ]);
  }
  export("attendance.csv", &table);
}

#[component]
fn DataTab() -> Element {
  rsx! {
    Section {
      title: "Export",
      text: "CSV files in the same format the imports read, for backups and moving data.",
      div { class: "flex flex-wrap gap-2",
        button {
          class: "btn btn-ghost",
          onclick: move |_| export_members(MemberType::Student),
          "Export students"
        }
        button {
          class: "btn btn-ghost",
          onclick: move |_| export_members(MemberType::Mentor),
          "Export mentors"
        }
        button { class: "btn gap-2", onclick: move |_| export_schedule(), Icon { i: I::Download } "Export schedule" }
        if can(Resource::Attendance, Level::Read) {
          button { class: "btn gap-2", onclick: move |_| export_attendance(), Icon { i: I::Download } "Export attendance" }
        }
      }
    }
  }
}

#[component]
fn DatabaseTab() -> Element {
  let mut unlocked = use_signal(|| false);
  let mut confirm = use_signal(|| false);
  if !can(Resource::Settings, Level::Delete) {
    return rsx! {
      ui::Empty { text: "Only administrators can manage the database." }
    };
  }
  rsx! {
    Section {
      title: "Purge database",
      text: "Permanently delete every team member, session, location, check-in, card and notification, the logo, and reset every setting. Logins stay. This can't be undone.",
      div { class: "flex flex-wrap gap-2 items-center",
        Toggle {
          label: "Unlock",
          checked: unlocked(),
          on_change: move |on| unlocked.set(on),
        }
        button {
          class: "btn btn-error",
          disabled: !unlocked(),
          onclick: move |_| confirm.set(true),
          "Purge"
        }
      }
    }
    if confirm() {
      ui::Confirm {
        title: "Purge the database?",
        message: "Everything except logins is deleted, for good.",
        action: "Purge",
        on_close: move |_| {
            confirm.set(false);
            unlocked.set(false);
        },
        on_confirm: move |_| {
            spawn(async move {
                done(api::post_empty::<()>("purge").await, "Database purged");
            });
        },
      }
    }
  }
}

#[component]
fn SystemTab(settings: Settings) -> Element {
  let mut draft = use_signal(|| settings);
  rsx! {
    Section {
      title: "Maintenance",
      text: "Shows a notice to everyone using the app, and makes the Discord bot answer with it instead of running commands.",
      Toggle {
        label: "Maintenance mode",
        checked: draft().maintenance_mode,
        on_change: move |on| draft.write().maintenance_mode = on,
      }
      ui::Field {
        label: "Maintenance message",
        hint: "Shown in the banner and in the bot's replies.",
        textarea {
          class: "textarea w-full",
          rows: "3",
          value: "{draft().maintenance_message}",
          oninput: move |e| draft.write().maintenance_message = e.value(),
        }
      }
      SaveBar { draft }
    }
  }
}
