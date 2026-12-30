use std::fmt;

#[derive(Clone)]
pub struct Secret<T>(T);

impl<T> Secret<T> {
  pub fn expose(&self) -> &T {
    &self.0
  }
}

impl<T> From<T> for Secret<T> {
  fn from(value: T) -> Self {
    Self(value)
  }
}

impl<T> fmt::Debug for Secret<T> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("[redacted]")
  }
}
