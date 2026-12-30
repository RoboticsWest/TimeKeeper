use dioxus::prelude::*;

const KEYBOARD: &str = r#"
let buffer = "";
let last = 0;
if (window.__timekeeperScan) document.removeEventListener("keydown", window.__timekeeperScan, true);
window.__timekeeperScan = (event) => {
  const target = event.target;
  if (target && (["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName) || target.isContentEditable)) return;
  if (document.querySelector("[data-no-scan]")) return;
  const now = Date.now();
  if (now - last > 500) buffer = "";
  last = now;
  if (event.key === "Enter") {
    if (buffer.trim().length >= 4) dioxus.send(buffer.trim());
    buffer = "";
  } else if (event.key.length === 1) {
    buffer += event.key;
  }
};
document.addEventListener("keydown", window.__timekeeperScan, true);
await new Promise(() => {});
"#;

#[component]
pub fn Scanner(on_scan: EventHandler<String>) -> Element {
  use_future(move || async move {
    let mut keyboard = document::eval(KEYBOARD);
    while let Ok(uid) = keyboard.recv::<String>().await {
      on_scan.call(uid);
    }
  });
  #[cfg(feature = "desktop")]
  use_future(move || async move {
    let mut cards = reader::start();
    while let Some(uid) = futures_util::StreamExt::next(&mut cards).await {
      on_scan.call(uid);
    }
  });
  rsx! {}
}

#[cfg(feature = "desktop")]
mod reader {
  use std::{
    ffi::CString,
    time::{Duration, Instant},
  };

  use futures_channel::mpsc;
  use pcsc::{Context, Protocols, ReaderState, Scope, ShareMode, State};

  const GET_UID: [u8; 5] = [0xFF, 0xCA, 0x00, 0x00, 0x00];
  const REPEAT_AFTER: Duration = Duration::from_secs(3);

  pub fn start() -> mpsc::UnboundedReceiver<String> {
    let (tx, rx) = mpsc::unbounded();
    std::thread::spawn(move || {
      let mut last: Option<(String, Instant)> = None;
      while !tx.is_closed() {
        if watch(&tx, &mut last).is_err() {
          std::thread::sleep(Duration::from_secs(3));
        }
      }
    });
    rx
  }

  fn watch(
    tx: &mpsc::UnboundedSender<String>,
    last: &mut Option<(String, Instant)>,
  ) -> Result<(), pcsc::Error> {
    let context = Context::establish(Scope::User)?;
    let reader: CString =
      context.list_readers_owned()?.into_iter().next().ok_or(pcsc::Error::NoReadersAvailable)?;
    let mut states = [ReaderState::new(reader.clone(), State::UNAWARE)];
    while !tx.is_closed() {
      context.get_status_change(Duration::from_secs(1), &mut states).or_else(
        |error| match error {
          pcsc::Error::Timeout => Ok(()),
          other => Err(other),
        },
      )?;
      let present = states[0].event_state().contains(State::PRESENT);
      let changed = states[0].event_state().contains(State::CHANGED);
      states[0].sync_current_state();
      if !(present && changed) {
        continue;
      }
      if let Some(uid) = read_uid(&context, &reader) {
        let repeat =
          last.as_ref().is_some_and(|(seen, at)| *seen == uid && at.elapsed() < REPEAT_AFTER);
        if !repeat {
          *last = Some((uid.clone(), Instant::now()));
          let _ = tx.unbounded_send(uid);
        }
      }
    }
    Ok(())
  }

  fn read_uid(context: &Context, reader: &CString) -> Option<String> {
    for _ in 0..2 {
      let card = context.connect(reader, ShareMode::Shared, Protocols::ANY).ok()?;
      let mut buffer = [0; 64];
      if let Ok(response) = card.transmit(&GET_UID, &mut buffer)
        && let [uid @ .., 0x90, 0x00] = response
        && !uid.is_empty()
      {
        return Some(uid.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":"));
      }
      std::thread::sleep(Duration::from_millis(200));
    }
    None
  }
}
