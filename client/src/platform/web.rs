use std::time::Duration;

use futures_channel::mpsc;
use futures_util::StreamExt as _;
use wasm_bindgen::{JsCast as _, closure::Closure};
use web_sys::{MessageEvent, WebSocket};

const UNREACHABLE: &str = "Can't reach the server";

fn storage() -> Option<web_sys::Storage> {
  web_sys::window()?.local_storage().ok()?
}

pub fn load_text(key: &str) -> Option<String> {
  storage()?.get_item(&format!("timekeeper.{key}")).ok()?
}

pub fn save_text(key: &str, value: &str) {
  if let Some(storage) = storage() {
    let _ = storage.set_item(&format!("timekeeper.{key}"), value);
  }
}

pub fn origin() -> Option<String> {
  web_sys::window()?.location().origin().ok()
}

pub async fn sleep(duration: Duration) {
  gloo_timers::future::sleep(duration).await;
}

type Handler<T> = Closure<dyn FnMut(T)>;

pub struct Socket {
  ws: WebSocket,
  rx: mpsc::UnboundedReceiver<Option<String>>,
  _handlers: (Handler<MessageEvent>, Handler<web_sys::Event>, Handler<web_sys::Event>),
}

impl Socket {
  pub async fn connect(url: &str) -> Result<Self, String> {
    let ws = WebSocket::new(url).map_err(|_| UNREACHABLE.to_owned())?;
    let (tx, mut rx) = mpsc::unbounded();
    let sender = tx.clone();
    let on_message = Handler::<MessageEvent>::new(move |event: MessageEvent| {
      if let Some(text) = event.data().as_string() {
        let _ = sender.unbounded_send(Some(text));
      }
    });
    let sender = tx.clone();
    let on_open = Handler::<web_sys::Event>::new(move |_| {
      let _ = sender.unbounded_send(Some(String::new()));
    });
    let on_close = Handler::<web_sys::Event>::new(move |_| {
      let _ = tx.unbounded_send(None);
    });
    ws.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    ws.set_onopen(Some(on_open.as_ref().unchecked_ref()));
    ws.set_onclose(Some(on_close.as_ref().unchecked_ref()));
    let opened = matches!(rx.next().await, Some(Some(_)));
    let socket = Self { ws, rx, _handlers: (on_message, on_open, on_close) };
    if opened { Ok(socket) } else { Err(UNREACHABLE.to_owned()) }
  }

  pub async fn send(&mut self, text: String) -> Result<(), String> {
    self.ws.send_with_str(&text).map_err(|_| "Connection lost".to_owned())
  }

  pub async fn next(&mut self) -> Option<String> {
    self.rx.next().await.flatten()
  }
}

impl Drop for Socket {
  fn drop(&mut self) {
    self.ws.set_onmessage(None);
    self.ws.set_onopen(None);
    self.ws.set_onclose(None);
    let _ = self.ws.close();
  }
}

pub fn save_file(name: &str, bytes: &[u8], mime: &str) -> Result<String, String> {
  let failed = |_| "The file couldn't be saved".to_owned();
  let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
  let options = web_sys::BlobPropertyBag::new();
  options.set_type(mime);
  let blob =
    web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options).map_err(failed)?;
  let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(failed)?;
  let document = web_sys::window().and_then(|w| w.document()).ok_or("No page to save from")?;
  let link: web_sys::HtmlAnchorElement = document
    .create_element("a")
    .map_err(failed)?
    .dyn_into()
    .map_err(|_| "No link element".to_owned())?;
  link.set_href(&url);
  link.set_download(name);
  link.click();
  let _ = web_sys::Url::revoke_object_url(&url);
  Ok(name.to_owned())
}
