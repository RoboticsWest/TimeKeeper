use std::path::PathBuf;

#[cfg(debug_assertions)]
pub async fn web_client() -> anyhow::Result<Option<PathBuf>> {
  let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
  let target =
    std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
  tracing::info!("building the web client with dx");
  let status = tokio::process::Command::new("dx")
    .args(["build", "--platform", "web", "-p", "client"])
    .current_dir(&root)
    .status()
    .await;
  match status {
    Ok(status) if status.success() => Ok(Some(target.join("dx/client/debug/web/public"))),
    Ok(status) => anyhow::bail!("dx build failed ({status})"),
    Err(error) => {
      tracing::warn!(error = %error, "dx not found: serving the API only");
      Ok(None)
    }
  }
}

#[cfg(not(debug_assertions))]
pub async fn web_client() -> anyhow::Result<Option<PathBuf>> {
  Ok(None)
}
