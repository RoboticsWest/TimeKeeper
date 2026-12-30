#![allow(
  unreachable_code,
  reason = "the catch-all route's parse can't fail, but the derive still emits an error branch"
)]

use dioxus::prelude::*;

use crate::{Missing, Shell, pages::*};

#[derive(Debug, Clone, PartialEq, Routable)]
#[rustfmt::skip]
pub enum Route {
  #[layout(Shell)]
    #[route("/")]
    Kiosk {},
    #[route("/leaderboard")]
    Leaderboard {},
    #[route("/achievements")]
    Achievements {},
    #[route("/statistics")]
    Statistics {},
    #[route("/team")]
    Team {},
    #[route("/sessions")]
    Sessions {},
    #[route("/locations")]
    Locations {},
    #[route("/attendance")]
    AttendancePage {},
    #[route("/notifications")]
    Notifications {},
    #[route("/users")]
    Users {},
    #[route("/setup")]
    Setup {},
    #[route("/device")]
    DevicePage {},
  #[end_layout]
  #[route("/:..rest")]
  Missing { rest: Vec<String> },
}
