# TimeKeeper

Check-ins and attendance for Robotics West, at [timekeeper.roboticswest.org](https://timekeeper.roboticswest.org).

- **Kiosk**: check in and out by name, PIN or RFID card (keyboard-wedge readers, or PC/SC on desktop;
  `pscs_bootstrap` sets up an ACR122U).
- **Sessions** at locations, imported from CSV or ICS, with RSVPs.
- **Team, attendance, statistics, leaderboard and achievements**, updated live on every screen.
- **Discord bot**: reminders, check-out, leaderboards, name sync and account linking.
- Logins with roles and per-page permissions, separate from team members.

Rust: an axum server with Postgres, and a Dioxus client for web and desktop. The server also
serves the web client. See [CONTRIBUTING.md](CONTRIBUTING.md) to run it.
