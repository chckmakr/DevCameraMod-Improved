//! The status friends see in Discord. It talks to the Discord app on this PC, on a thread of its own so that
//! waiting for Discord never holds up the game.

use serde_json::{Value, json};
use std::io::{Error, ErrorKind, Read, Result, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The application from discord.com/developers. Its name is what Discord shows as being played.
pub const APP_ID: &str = "1586681924737572969";

pub const TEXT: &str = "Casting with Devs Improved CameraMod";

const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;

/// Discord forgets nothing by itself, so this is only to notice that it was closed or restarted.
const REPEAT: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum State {
    Off,
    Waiting,
    Shown,
    Refused,
}

/// The status is shown for as long as this exists.
pub struct Presence {
    state: Arc<AtomicU8>,
    // Dropping it ends the thread, which closes the connection, which removes the status.
    _alive: Sender<()>,
}

impl Presence {
    pub fn start(since: u64) -> Option<Self> {
        let state = Arc::new(AtomicU8::new(State::Waiting as u8));
        let (alive, stop) = channel();
        let shared = state.clone();
        std::thread::Builder::new().name("DevImproved Discord".into()).spawn(move || run(&shared, &stop, since)).ok()?;
        Some(Self { state, _alive: alive })
    }

    pub fn state(&self) -> State {
        match self.state.load(Ordering::Relaxed) {
            2 => State::Shown,
            3 => State::Refused,
            _ => State::Waiting,
        }
    }
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_secs())
}

fn stopped(stop: &Receiver<()>, wait: Duration) -> bool {
    matches!(stop.recv_timeout(wait), Err(RecvTimeoutError::Disconnected))
}

fn run(state: &AtomicU8, stop: &Receiver<()>, since: u64) {
    loop {
        if let Some(mut pipe) = connect() {
            match talk(&mut pipe, APP_ID, since, || {
                state.store(State::Shown as u8, Ordering::Relaxed);
                stopped(stop, REPEAT)
            }) {
                Ok(()) => return,
                Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                    state.store(State::Refused as u8, Ordering::Relaxed);
                    return;
                }
                Err(_) => state.store(State::Waiting as u8, Ordering::Relaxed),
            }
        }
        if stopped(stop, REPEAT) {
            return;
        }
    }
}

#[cfg(windows)]
fn connect() -> Option<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    // Whoever is at the other end may see who this is, but can't act as them.
    const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;
    (0..10).find_map(|n| std::fs::OpenOptions::new().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION).open(format!(r"\\.\pipe\discord-ipc-{n}")).ok())
}

#[cfg(not(windows))]
fn connect() -> Option<std::fs::File> {
    None
}

/// Shows the status and repeats it until `wait` says to stop. "Permission denied" means that trying again is no use.
fn talk<S: Read + Write>(pipe: &mut S, app: &str, since: u64, mut wait: impl FnMut() -> bool) -> Result<()> {
    send(pipe, HANDSHAKE, &json!({ "v": 1, "client_id": app }))?;
    receive(pipe)?;
    let mut activity = json!({
        "details": TEXT,
        "timestamps": { "start": since },
        // The member list shows this line instead of the application's name.
        "status_display_type": 2,
        "instance": false
    });
    let mut count = 0;
    loop {
        count += 1;
        let request = json!({ "cmd": "SET_ACTIVITY", "nonce": count.to_string(), "args": { "pid": std::process::id(), "activity": activity } });
        send(pipe, FRAME, &request)?;
        if receive(pipe)?["evt"] == "ERROR" {
            // An older Discord may not know the extra field.
            if activity.as_object_mut().and_then(|a| a.remove("status_display_type")).is_some() {
                continue;
            }
            return Err(ErrorKind::PermissionDenied.into());
        }
        if wait() {
            return Ok(());
        }
    }
}

fn send(pipe: &mut impl Write, kind: u32, body: &Value) -> Result<()> {
    let body = body.to_string();
    // In one piece, because Discord reads a message at a time.
    let mut message = Vec::with_capacity(body.len() + 8);
    message.extend(kind.to_le_bytes());
    message.extend((body.len() as u32).to_le_bytes());
    message.extend(body.as_bytes());
    pipe.write_all(&message)
}

fn receive<S: Read + Write>(pipe: &mut S) -> Result<Value> {
    loop {
        let mut head = [0; 8];
        pipe.read_exact(&mut head)?;
        let [a, b, c, d, e, f, g, h] = head;
        let (kind, length) = (u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h]));
        if length > 1 << 20 {
            return Err(ErrorKind::InvalidData.into());
        }
        let mut body = vec![0; length as usize];
        pipe.read_exact(&mut body)?;
        let body: Value = serde_json::from_slice(&body).map_err(Error::other)?;
        match kind {
            PING => send(pipe, PONG, &body)?,
            // 4000: Discord doesn't know the application.
            CLOSE if body["code"] == 4000 => return Err(ErrorKind::PermissionDenied.into()),
            CLOSE => return Err(ErrorKind::ConnectionAborted.into()),
            _ => return Ok(body),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};

    /// Runs `talk` against a stand-in for Discord.
    fn with(server: impl FnOnce(TcpStream) + Send + 'static, rounds: usize) -> Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut pipe = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let other = std::thread::spawn(move || server(listener.accept().unwrap().0));
        let mut left = rounds;
        let result = talk(&mut pipe, "123", 1000, || {
            left -= 1;
            left == 0
        });
        drop(pipe);
        other.join().unwrap();
        result
    }

    fn hello(s: &mut TcpStream) {
        assert_eq!(receive(s).unwrap()["client_id"], "123");
        send(s, FRAME, &json!({ "evt": "READY" })).unwrap();
    }

    #[test]
    fn shows_the_text_and_answers_pings() {
        let result = with(
            |mut s| {
                hello(&mut s);
                for _ in 0..2 {
                    let request = receive(&mut s).unwrap();
                    let activity = &request["args"]["activity"];
                    assert_eq!((&request["cmd"], &activity["details"]), (&json!("SET_ACTIVITY"), &json!("Casting with Devs Improved CameraMod")));
                    assert_eq!((&activity["timestamps"]["start"], &request["args"]["pid"]), (&json!(1000), &json!(std::process::id())));
                    send(&mut s, PING, &json!({ "n": 1 })).unwrap();
                    send(&mut s, FRAME, &json!({ "evt": null })).unwrap();
                    let mut head = [0; 8];
                    s.read_exact(&mut head).unwrap();
                    assert_eq!(head[0], PONG as u8);
                    s.read_exact(&mut vec![0; head[4] as usize]).unwrap();
                }
            },
            2,
        );
        assert!(result.is_ok());
    }

    #[test]
    fn drops_the_field_an_older_discord_refuses() {
        let result = with(
            |mut s| {
                hello(&mut s);
                assert_eq!(receive(&mut s).unwrap()["args"]["activity"]["status_display_type"], 2);
                send(&mut s, FRAME, &json!({ "evt": "ERROR" })).unwrap();
                assert!(receive(&mut s).unwrap()["args"]["activity"].get("status_display_type").is_none());
                send(&mut s, FRAME, &json!({ "evt": null })).unwrap();
            },
            1,
        );
        assert!(result.is_ok());
    }

    #[test]
    fn tells_refused_from_closed() {
        let refused = with(
            |mut s| {
                receive(&mut s).unwrap();
                send(&mut s, CLOSE, &json!({ "code": 4000, "message": "Invalid Client ID" })).unwrap();
            },
            1,
        );
        assert_eq!(refused.unwrap_err().kind(), ErrorKind::PermissionDenied);
        let closed = with(|mut s| hello(&mut s), 1);
        assert_ne!(closed.unwrap_err().kind(), ErrorKind::PermissionDenied);
    }

    /// Needs the Discord app. The number belongs to no application, so nothing is shown to anyone.
    #[test]
    #[ignore]
    fn reaches_the_real_discord() {
        let mut pipe = connect().expect("Discord isn't running");
        assert_eq!(talk(&mut pipe, "1", now(), || true).unwrap_err().kind(), ErrorKind::PermissionDenied);
    }

    /// Needs the Discord app, and shows the status on the account that is signed in for a moment.
    #[test]
    #[ignore]
    fn accepts_the_app() {
        let mut pipe = connect().expect("Discord isn't running");
        send(&mut pipe, HANDSHAKE, &json!({ "v": 1, "client_id": APP_ID })).unwrap();
        assert_eq!(receive(&mut pipe).unwrap()["evt"], "READY");
        let activity = json!({ "details": TEXT, "timestamps": { "start": now() }, "status_display_type": 2, "instance": false });
        send(&mut pipe, FRAME, &json!({ "cmd": "SET_ACTIVITY", "nonce": "1", "args": { "pid": std::process::id(), "activity": activity } })).unwrap();
        let answer = receive(&mut pipe).unwrap();
        println!("answer evt {} data {}", answer["evt"], answer["data"]);
        assert_ne!(answer["evt"], "ERROR");
    }
}