use std::{path::PathBuf, time::Duration};

use futures_util::{SinkExt as _, StreamExt as _};
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, tungstenite::Message};

fn config_file(key: &str) -> Option<PathBuf> {
  Some(dirs::config_dir()?.join("timekeeper").join(format!("{key}.json")))
}

pub fn load_text(key: &str) -> Option<String> {
  std::fs::read_to_string(config_file(key)?).ok()
}

pub fn save_text(key: &str, value: &str) {
  let Some(path) = config_file(key) else { return };
  if let Some(dir) = path.parent() {
    let _ = std::fs::create_dir_all(dir);
  }
  let _ = std::fs::write(path, value);
}

pub fn origin() -> Option<String> {
  None
}

pub async fn sleep(duration: Duration) {
  tokio::time::sleep(duration).await;
}

pub struct Socket(WebSocketStream<MaybeTlsStream<TcpStream>>);

impl Socket {
  pub async fn connect(url: &str) -> Result<Self, String> {
    let (stream, _) = tokio_tungstenite::connect_async(url)
      .await
      .map_err(|_| "Can't reach the server".to_owned())?;
    Ok(Self(stream))
  }

  pub async fn send(&mut self, text: String) -> Result<(), String> {
    self.0.send(Message::text(text)).await.map_err(|_| "Connection lost".to_owned())
  }

  pub async fn next(&mut self) -> Option<String> {
    loop {
      match self.0.next().await? {
        Ok(Message::Text(text)) => return Some(text.to_string()),
        Ok(Message::Close(_)) | Err(_) => return None,
        Ok(_) => {}
      }
    }
  }
}

pub fn save_file(name: &str, bytes: &[u8], _mime: &str) -> Result<String, String> {
  let dir = dirs::download_dir().or_else(dirs::home_dir).ok_or("No downloads folder")?;
  let path = dir.join(name);
  std::fs::write(&path, bytes).map_err(|_| "The file couldn't be saved".to_owned())?;
  Ok(path.display().to_string())
}
