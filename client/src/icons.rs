use dioxus::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum I {
  Clock,
  Sun,
  Moon,
  Contrast,
  Users,
  Calendar,
  Pin,
  Attendance,
  Bell,
  Trophy,
  Award,
  Chart,
  Shield,
  Sliders,
  Monitor,
  Tablet,
  LogIn,
  LogOut,
  Plus,
  Pencil,
  Trash,
  Search,
  X,
  Check,
  Warning,
  Card,
  Nfc,
  Hash,
  Backspace,
  Download,
  Menu,
  ChevronRight,
  Zap,
  Refresh,
  Activity,
  Timer,
  UserCheck,
}

impl I {
  const fn paths(self) -> &'static [&'static str] {
    match self {
      Self::Sun => &[
        "M8 12a4 4 0 1 0 8 0a4 4 0 1 0-8 0",
        "M12 2v2",
        "M12 20v2",
        "m4.93 4.93 1.41 1.41",
        "m17.66 17.66 1.41 1.41",
        "M2 12h2",
        "M20 12h2",
        "m6.34 17.66-1.41 1.41",
        "m19.07 4.93-1.41 1.41",
      ],
      Self::Moon => &["M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"],
      Self::Contrast => &["M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0", "M12 18a6 6 0 0 0 0-12v12Z"],
      Self::Clock => &["M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0", "M12 6v6l4 2"],
      Self::Users => &[
        "M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2",
        "M5 7a4 4 0 1 0 8 0a4 4 0 1 0-8 0",
        "M22 21v-2a4 4 0 0 0-3-3.87",
        "M16 3.13a4 4 0 0 1 0 7.75",
      ],
      Self::Calendar => &[
        "M5 4h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2Z",
        "M8 2v4",
        "M16 2v4",
        "M3 10h18",
      ],
      Self::Pin => {
        &["M20 10c0 6-8 12-8 12s-8-6-8-12a8 8 0 0 1 16 0Z", "M9 10a3 3 0 1 0 6 0a3 3 0 1 0-6 0"]
      }
      Self::Attendance => {
        &["m9 11 3 3L22 4", "M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11"]
      }
      Self::Bell => {
        &["M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9", "M10.3 21a1.94 1.94 0 0 0 3.4 0"]
      }
      Self::Trophy => &[
        "M6 9H4.5a2.5 2.5 0 0 1 0-5H6",
        "M18 9h1.5a2.5 2.5 0 0 0 0-5H18",
        "M4 22h16",
        "M10 14.66V17c0 .55-.47.98-.97 1.21C7.85 18.75 7 20.24 7 22",
        "M14 14.66V17c0 .55.47.98.97 1.21C16.15 18.75 17 20.24 17 22",
        "M18 2H6v7a6 6 0 0 0 12 0V2Z",
      ],
      Self::Award => {
        &["M6 8a6 6 0 1 0 12 0a6 6 0 1 0-12 0", "M15.48 12.89 17 22l-5-3-5 3 1.52-9.11"]
      }
      Self::Chart => &["M3 3v18h18", "M18 17V9", "M13 17V5", "M8 17v-3"],
      Self::Shield => &["M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10Z"],
      Self::Sliders => &[
        "M21 4h-7",
        "M10 4H3",
        "M21 12h-9",
        "M8 12H3",
        "M21 20h-5",
        "M12 20H3",
        "M14 2v4",
        "M8 10v4",
        "M16 18v4",
      ],
      Self::Monitor => &[
        "M4 3h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Z",
        "M8 21h8",
        "M12 17v4",
      ],
      Self::Tablet => {
        &["M6 2h12a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2Z", "M12 18h.01"]
      }
      Self::LogIn => &["M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4", "m10 17 5-5-5-5", "M15 12H3"],
      Self::LogOut => &["M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4", "m16 17 5-5-5-5", "M21 12H9"],
      Self::Plus => &["M12 5v14", "M5 12h14"],
      Self::Pencil => &["M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z"],
      Self::Trash => {
        &["M3 6h18", "M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6", "M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"]
      }
      Self::Search => &["M3 11a8 8 0 1 0 16 0a8 8 0 1 0-16 0", "m21 21-4.3-4.3"],
      Self::X => &["M18 6 6 18", "m6 6 12 12"],
      Self::Check => &["M20 6 9 17l-5-5"],
      Self::Warning => &[
        "m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3Z",
        "M12 9v4",
        "M12 17h.01",
      ],
      Self::Card => {
        &["M4 5h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2Z", "M2 10h20"]
      }
      Self::Nfc => &[
        "M6 8.32a7.43 7.43 0 0 1 0 7.36",
        "M9.46 6.21a11.76 11.76 0 0 1 0 11.58",
        "M12.91 4.1a15.91 15.91 0 0 1 .01 15.8",
        "M16.37 2a20.16 20.16 0 0 1 0 20",
      ],
      Self::Hash => &["M4 9h16", "M4 15h16", "M10 3 8 21", "M16 3l-2 18"],
      Self::Backspace => {
        &["M20 5H9l-7 7 7 7h11a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2Z", "m18 9-6 6", "m12 9 6 6"]
      }
      Self::Download => &["M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4", "m7 10 5 5 5-5", "M12 15V3"],
      Self::Menu => &["M4 6h16", "M4 12h16", "M4 18h16"],
      Self::ChevronRight => &["m9 18 6-6-6-6"],
      Self::Zap => &["M13 2 3 14h9l-1 8 10-12h-9l1-8Z"],
      Self::Refresh => &[
        "M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8",
        "M21 3v5h-5",
        "M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16",
        "M8 16H3v5",
      ],
      Self::Activity => &["M22 12h-4l-3 9L9 3l-3 9H2"],
      Self::Timer => &["M10 2h4", "m12 14 3-3", "M4 14a8 8 0 1 0 16 0a8 8 0 1 0-16 0"],
      Self::UserCheck => &[
        "M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2",
        "M5 7a4 4 0 1 0 8 0a4 4 0 1 0-8 0",
        "m16 11 2 2 4-4",
      ],
    }
  }
}

#[component]
pub fn Icon(i: I, #[props(default = "size-4".to_owned())] class: String) -> Element {
  rsx! {
    svg {
      class: "shrink-0 {class}",
      view_box: "0 0 24 24",
      fill: "none",
      stroke: "currentColor",
      stroke_width: "2",
      stroke_linecap: "round",
      stroke_linejoin: "round",
      "aria-hidden": "true",
      for d in i.paths() {
        path { d: *d }
      }
    }
  }
}
