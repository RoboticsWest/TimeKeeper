use dioxus::prelude::*;
use shared::{
  api::{NewUser, RESERVED_ADMIN, RoleView, UserUpdate},
  model::{PermissionLevel as Level, Resource, User},
};

use crate::{
  api,
  icons::{I, Icon},
  live::{self, can},
  ui::{self, done},
};

#[derive(Clone, PartialEq)]
enum Dialog {
  Edit(Option<User>),
  Delete(User),
}

fn role_names(user: &User, roles: &[RoleView]) -> Vec<String> {
  roles.iter().filter(|r| user.role_ids.contains(&r.id)).map(|r| r.name.clone()).collect()
}

#[component]
pub fn Users() -> Element {
  let mut search = use_signal(String::new);
  let mut dialog = use_signal(|| None::<Dialog>);
  let write = can(Resource::Users, Level::Write);
  let delete = can(Resource::Users, Level::Delete);
  let roles: Vec<RoleView> = live::ROLES.read().values().cloned().collect();
  let mut users: Vec<User> = live::USERS
    .read()
    .values()
    .filter(|u| {
      let names = role_names(u, &roles).join(" ");
      ui::matches(&search(), &[&u.username, &names])
    })
    .cloned()
    .collect();
  users.sort_by(|a, b| a.username.cmp(&b.username));
  rsx! {
    ui::Page {
      title: "Users",
      subtitle: "Logins for TimeKeeper. Students and mentors are under Team and don't sign in.",
      actions: rsx! {
        if write {
          button {
            class: "btn btn-primary gap-2",
            onclick: move |_| dialog.set(Some(Dialog::Edit(None))),
            Icon { i: I::Plus }
            "Add user"
          }
        }
      },
      input {
        class: "input w-full",
        placeholder: "Search by username or role\u{2026}",
        value: "{search}",
        oninput: move |e| search.set(e.value()),
      }
      div { class: "card bg-base-100 overflow-x-auto",
        table { class: "table",
          thead {
            tr {
              th { "Username" }
              th { "Roles" }
              th {}
            }
          }
          tbody {
            for user in users {
              tr { key: "{user.id}",
                td { class: "font-semibold", "{user.username}" }
                td {
                  div { class: "flex flex-wrap gap-1",
                    for name in role_names(&user, &roles) {
                      span { class: "badge badge-soft badge-primary",
                        "{name}"
                      }
                    }
                    if user.role_ids.is_empty() {
                      span { class: "badge badge-ghost", "No access" }
                    }
                  }
                }
                td { class: "text-right whitespace-nowrap",
                  if user.username == RESERVED_ADMIN {
                    span { class: "text-xs opacity-60", "Password set on the server" }
                  } else {
                    if write {
                      button {
                        class: "btn btn-sm btn-ghost btn-square",
                        title: "Edit",
                        onclick: {
                            let u = user.clone();
                            move |_| dialog.set(Some(Dialog::Edit(Some(u.clone()))))
                        },
                        Icon { i: I::Pencil }
                      }
                    }
                    if delete {
                      button {
                        class: "btn btn-sm btn-ghost btn-square text-error",
                        title: "Delete",
                        onclick: {
                            let u = user.clone();
                            move |_| dialog.set(Some(Dialog::Delete(u.clone())))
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
      }
    }
    match dialog() {
        None => rsx! {},
        Some(Dialog::Edit(user)) => rsx! {
          UserDialog { user, roles: roles.clone(), on_close: move |_| dialog.set(None) }
        },
        Some(Dialog::Delete(user)) => rsx! {
          ui::Confirm {
            title: "Delete user",
            message: format!("Delete the login {}?", user.username),
            action: "Delete",
            on_close: move |_| dialog.set(None),
            on_confirm: move |_| {
                let name = user.username.clone();
                spawn(async move {
                    done(
                        api::delete(&format!("users/{}", user.id)).await,
                        &format!("{name} deleted"),
                    );
                });
            },
          }
        },
    }
  }
}

#[component]
fn UserDialog(user: Option<User>, roles: Vec<RoleView>, on_close: EventHandler) -> Element {
  let id = user.as_ref().map(|u| u.id);
  let mut username = use_signal(|| user.as_ref().map(|u| u.username.clone()).unwrap_or_default());
  let mut password = use_signal(String::new);
  let mut chosen = use_signal(|| user.as_ref().map(|u| u.role_ids.clone()).unwrap_or_default());
  let save = move |event: FormEvent| async move {
    event.prevent_default();
    let name = username().trim().to_owned();
    let saved = match id {
      Some(id) => {
        let update = UserUpdate {
          username: Some(name.clone()),
          password: Some(password()).filter(|p| !p.is_empty()),
          role_ids: Some(chosen()),
        };
        api::put::<User>(&format!("users/{id}"), &update).await
      }
      None => {
        api::post::<User>(
          "users",
          &NewUser { username: name.clone(), password: password(), role_ids: chosen() },
        )
        .await
      }
    };
    if done(saved, &format!("{name} saved")).is_some() {
      on_close.call(());
    }
  };
  rsx! {
    ui::Modal { title: if id.is_some() { "Edit user" } else { "Add user" }, on_close,
      form { onsubmit: save,
        ui::Field { label: "Username",
          input {
            class: "input w-full",
            required: true,
            autocomplete: "off",
            value: "{username}",
            oninput: move |e| username.set(e.value()),
          }
        }
        ui::Field { label: if id.is_some() { "Password (leave empty to keep)" } else { "Password" },
          input {
            class: "input w-full",
            r#type: "password",
            autocomplete: "new-password",
            required: id.is_none(),
            value: "{password}",
            oninput: move |e| password.set(e.value()),
          }
        }
        ui::Field {
          label: "Roles",
          hint: "What this login can do. Without a role it can sign in but do nothing.",
          div { class: "flex flex-col gap-2",
            for role in roles {
              label { class: "label gap-2",
                input {
                  r#type: "checkbox",
                  class: "checkbox",
                  checked: chosen().contains(&role.id),
                  onchange: move |e| {
                      if e.checked() {
                          chosen.write().push(role.id)
                      } else {
                          chosen.write().retain(|r| *r != role.id)
                      }
                  },
                }
                span { class: "font-semibold", "{role.name}" }
                span { class: "opacity-70",
                  {role.description.clone().unwrap_or_default()}
                }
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
          button { class: "btn btn-primary", r#type: "submit", "Save" }
        }
      }
    }
  }
}
