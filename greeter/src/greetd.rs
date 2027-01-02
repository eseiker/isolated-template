//! The protocol of greetd: JSON, with the length in front.
use anyhow::{Context, Result};
use serde_json::Value;
use std::env;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

pub fn connect() -> Result<UnixStream> {
    let socket = env::var_os("GREETD_SOCK").context("not started by greetd")?;
    UnixStream::connect(socket).context("greetd")
}

pub fn ask(mut greetd: &UnixStream, message: &Value) -> Result<Value> {
    let message = message.to_string();
    greetd.write_all(&u32::try_from(message.len())?.to_ne_bytes())?;
    greetd.write_all(message.as_bytes())?;
    let mut length = [0; 4];
    greetd.read_exact(&mut length).context("greetd does not answer")?;
    let mut reply = vec![0; u32::from_ne_bytes(length).try_into()?];
    greetd.read_exact(&mut reply)?;
    Ok(serde_json::from_slice(&reply)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn speaks_to_greetd() {
        let (here, mut there) = UnixStream::pair().unwrap();
        there.write_all(&18u32.to_ne_bytes()).unwrap();
        there.write_all(br#"{"type":"success"}"#).unwrap();
        assert_eq!(ask(&here, &json!({ "a": 1 })).unwrap()["type"], "success");
        let mut sent = [0; 11];
        there.read_exact(&mut sent).unwrap();
        assert_eq!(&sent[4..], br#"{"a":1}"#);
    }
}
