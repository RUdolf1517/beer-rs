use std::env;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::time::{Duration, Instant};

use serde_json::Value;
use socket2::{Domain, SockAddr, Socket, Type};

use super::{NativeSample, Point};
use crate::input::InputHandler;

const IPC_TIMEOUT: Duration = Duration::from_millis(40);
const MAX_REPLY: usize = 4 * 1024 * 1024;
const RUN_COMMAND: u32 = 0;
const GET_TREE: u32 = 4;

pub struct Worker {
    requests: SyncSender<Pointer>,
    responses: Receiver<Option<NativeSample>>,
    latest: Option<NativeSample>,
    next_poll: Instant,
}

#[derive(Clone, Copy)]
struct Pointer {
    position: Option<Point>,
    left_down: bool,
    right_down: bool,
    right_press: u32,
}

impl Worker {
    pub fn start() -> Option<Self> {
        let (requests, pending) = mpsc::sync_channel(1);
        let (replies, responses) = mpsc::channel();
        std::thread::Builder::new()
            .name("beer-window".into())
            .spawn(move || {
                let Some(backend) = Backend::detect() else {
                    return;
                };
                let mut drag = None;
                while let Ok(mut pointer) = pending.recv() {
                    while let Ok(latest) = pending.try_recv() {
                        pointer = latest;
                    }
                    if replies.send(backend.sample(pointer, &mut drag)).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            requests,
            responses,
            latest: None,
            next_poll: Instant::now(),
        })
    }

    pub fn sample(&mut self, input: &InputHandler) -> Option<NativeSample> {
        while let Ok(result) = self.responses.try_recv() {
            self.latest = result;
        }
        let now = Instant::now();
        if now >= self.next_poll {
            let _ = self.requests.try_send(Pointer {
                position: input.pointer,
                left_down: input.left_down,
                right_down: input.right_down,
                right_press: input.right_press,
            });
            self.next_poll = now + Duration::from_millis(25);
        }
        self.latest
    }
}

enum Backend {
    Hyprland { socket: PathBuf, address: String },
    SwayI3 { socket: PathBuf, id: u64 },
}

#[derive(Debug, PartialEq, Eq)]
struct Geometry {
    origin: Point,
    size: Point,
    floating: bool,
}

impl Geometry {
    fn center(&self) -> Point {
        (
            self.origin.0.saturating_add(self.size.0 / 2),
            self.origin.1.saturating_add(self.size.1 / 2),
        )
    }
}

struct Drag {
    gesture: (u32, bool),
    cursor: Point,
    window: Point,
    submitted: Point,
}

impl Backend {
    fn detect() -> Option<Self> {
        if let Some(signature) =
            env::var_os("HYPRLAND_INSTANCE_SIGNATURE").filter(|s| !s.is_empty())
        {
            let socket = env::var_os("XDG_RUNTIME_DIR")
                .filter(|s| !s.is_empty())
                .map_or_else(|| PathBuf::from("/tmp"), PathBuf::from)
                .join("hypr")
                .join(signature)
                .join(".socket.sock");
            if let Some(active) = hypr_value(&socket, "j/activewindow") {
                if let Some(address) = hypr_address(&active) {
                    return Some(Self::Hyprland {
                        socket,
                        address: address.to_owned(),
                    });
                }
            }
        }

        for variable in ["SWAYSOCK", "I3SOCK"] {
            if let Some(socket) = env::var_os(variable)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
            {
                if let Some(tree) = tree(&socket) {
                    if let Some((id, _)) = tree_window(&tree, None, false) {
                        return Some(Self::SwayI3 { socket, id });
                    }
                }
            }
        }
        None
    }

    fn sample(&self, pointer: Pointer, drag: &mut Option<Drag>) -> Option<NativeSample> {
        let Some(window) = self.geometry() else {
            *drag = None;
            return None;
        };

        let cursor = match self {
            Self::Hyprland { socket, .. } if pointer.left_down || pointer.right_down => {
                hypr_value(socket, "j/cursorpos")
                    .and_then(|value| Some((coordinate(&value["x"])?, coordinate(&value["y"])?)))
            }
            _ => None,
        };

        if pointer.right_down && window.floating {
            if let Some(position) = cursor.or(pointer.position) {
                let gesture = (pointer.right_press, cursor.is_some());
                if drag.as_ref().is_some_and(|held| held.gesture != gesture) {
                    *drag = None;
                }
                let held = drag.get_or_insert(Drag {
                    gesture,
                    cursor: position,
                    window: window.origin,
                    submitted: window.origin,
                });
                let destination = (
                    held.window
                        .0
                        .saturating_add(position.0.saturating_sub(held.cursor.0)),
                    held.window
                        .1
                        .saturating_add(position.1.saturating_sub(held.cursor.1)),
                );
                if held.submitted != destination && self.move_window(destination) {
                    held.submitted = destination;
                }
            }
        } else {
            *drag = None;
        }

        Some(NativeSample {
            position: window.center(),
            cursor,
        })
    }

    fn geometry(&self) -> Option<Geometry> {
        match self {
            Self::Hyprland { socket, address } => {
                if let Some(active) = hypr_value(socket, "j/activewindow") {
                    if hypr_address(&active) == Some(address) {
                        return hypr_geometry(&active);
                    }
                }
                let clients = hypr_value(socket, "j/clients")?;
                let window = clients
                    .as_array()?
                    .iter()
                    .find(|value| hypr_address(value) == Some(address))?;
                hypr_geometry(window)
            }
            Self::SwayI3 { socket, id } => {
                let tree = tree(socket)?;
                tree_window(&tree, Some(*id), false).map(|(_, geometry)| geometry)
            }
        }
    }

    fn move_window(&self, (x, y): Point) -> bool {
        match self {
            Self::Hyprland { socket, address } => {
                let command = format!("/dispatch movewindowpixel exact {x} {y},address:{address}");
                if hypr_success(socket, &command) {
                    return true;
                }
                let command = format!(
                    "/dispatch hl.dsp.window.move({{ window = 'address:{address}', x = {x}, y = {y}, relative = false }})"
                );
                hypr_success(socket, &command)
            }
            Self::SwayI3 { socket, id } => {
                let command = format!("[con_id={id}] move absolute position {x} px {y} px");
                ipc_request(socket, RUN_COMMAND, command.as_bytes())
                    .ok()
                    .and_then(|reply| serde_json::from_slice::<Value>(&reply).ok())
                    .is_some_and(|reply| reply[0]["success"].as_bool() == Some(true))
            }
        }
    }
}

fn coordinate(value: &Value) -> Option<i32> {
    let coordinate = value.as_f64()?.round();
    (f64::from(i32::MIN)..=f64::from(i32::MAX))
        .contains(&coordinate)
        .then_some(coordinate as i32)
}

fn hypr_address(window: &Value) -> Option<&str> {
    let address = window["address"].as_str()?;
    let hex = address.strip_prefix("0x")?;
    (u64::from_str_radix(hex, 16).ok()? != 0 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then_some(address)
}

fn hypr_geometry(window: &Value) -> Option<Geometry> {
    Some(Geometry {
        origin: (coordinate(&window["at"][0])?, coordinate(&window["at"][1])?),
        size: (
            coordinate(&window["size"][0])?,
            coordinate(&window["size"][1])?,
        ),
        floating: window["floating"].as_bool()?,
    })
}

fn tree(socket: &Path) -> Option<Value> {
    let reply = ipc_request(socket, GET_TREE, b"").ok()?;
    serde_json::from_slice(&reply).ok()
}

fn tree_window(node: &Value, id: Option<u64>, in_floating: bool) -> Option<(u64, Geometry)> {
    let floating = in_floating
        || node["type"] == "floating_con"
        || matches!(node["floating"].as_str(), Some("user_on" | "auto_on"))
        || node["floating"].as_bool() == Some(true);
    let matches = match id {
        Some(id) => node["id"].as_u64() == Some(id),
        None => {
            node["focused"].as_bool() == Some(true)
                && matches!(node["type"].as_str(), Some("con" | "floating_con"))
        }
    };
    if matches {
        let rect = &node["rect"];
        return Some((
            node["id"].as_u64()?,
            Geometry {
                origin: (coordinate(&rect["x"])?, coordinate(&rect["y"])?),
                size: (coordinate(&rect["width"])?, coordinate(&rect["height"])?),
                floating,
            },
        ));
    }

    for (children, children_floating) in [("nodes", floating), ("floating_nodes", true)] {
        if let Some(children) = node[children].as_array() {
            if let Some(found) = children
                .iter()
                .find_map(|child| tree_window(child, id, children_floating))
            {
                return Some(found);
            }
        }
    }
    None
}

fn hypr_value(socket: &Path, command: &str) -> Option<Value> {
    serde_json::from_slice(&hypr_request(socket, command).ok()?).ok()
}

fn hypr_success(socket: &Path, command: &str) -> bool {
    hypr_request(socket, command).is_ok_and(|reply| reply.trim_ascii() == b"ok")
}

fn hypr_request(socket: &Path, command: &str) -> io::Result<Vec<u8>> {
    let mut stream = DeadlineStream::connect(socket)?;
    stream.write_all(command.as_bytes())?;
    let mut reply = Vec::new();
    stream.take(MAX_REPLY as u64 + 1).read_to_end(&mut reply)?;
    if reply.len() > MAX_REPLY {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "oversized Hyprland IPC reply",
        ));
    }
    Ok(reply)
}

fn ipc_request(socket: &Path, request: u32, payload: &[u8]) -> io::Result<Vec<u8>> {
    let mut stream = DeadlineStream::connect(socket)?;
    let mut header = [0; 14];
    header[..6].copy_from_slice(b"i3-ipc");
    header[6..10].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    header[10..].copy_from_slice(&request.to_le_bytes());
    stream.write_all(&header)?;
    stream.write_all(payload)?;

    stream.read_exact(&mut header)?;
    let size = u32::from_le_bytes(header[6..10].try_into().unwrap()) as usize;
    if &header[..6] != b"i3-ipc" || header[10..] != request.to_le_bytes() || size > MAX_REPLY {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid i3 IPC reply header",
        ));
    }
    let mut reply = vec![0; size];
    stream.read_exact(&mut reply)?;
    Ok(reply)
}

struct DeadlineStream {
    socket: Socket,
    deadline: Instant,
}

impl DeadlineStream {
    fn connect(path: &Path) -> io::Result<Self> {
        let deadline = Instant::now() + IPC_TIMEOUT;
        let socket = Socket::new(Domain::UNIX, Type::STREAM, None)?;
        socket.connect_timeout(&SockAddr::unix(path)?, IPC_TIMEOUT)?;
        socket.set_nonblocking(true)?;
        Ok(Self { socket, deadline })
    }

    fn perform(
        &mut self,
        events: libc::c_short,
        mut operation: impl FnMut(&mut Socket) -> io::Result<usize>,
    ) -> io::Result<usize> {
        loop {
            let remaining = self.deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "window IPC deadline reached",
                ));
            }
            match operation(&mut self.socket) {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                result => return result,
            }
            let mut fd = libc::pollfd {
                fd: self.socket.as_raw_fd(),
                events,
                revents: 0,
            };
            if unsafe { libc::poll(&mut fd, 1, remaining.as_millis().max(1) as libc::c_int) } < 0 {
                let error = io::Error::last_os_error();
                if error.kind() != io::ErrorKind::Interrupted {
                    return Err(error);
                }
            }
        }
    }
}

impl Read for DeadlineStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.perform(libc::POLLIN, |socket| socket.read(buffer))
    }
}

impl Write for DeadlineStream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.perform(libc::POLLOUT, |socket| socket.write(buffer))
    }

    fn flush(&mut self) -> io::Result<()> {
        self.socket.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const WINDOW: &[u8] = br#"{
        "address":"0xc0ffee","at":[40,-10],"size":[600,400],"floating":true
    }"#;
    const TREE: &[u8] = br#"{
        "id":1,"type":"root","nodes":[{
            "id":2,"type":"workspace","floating_nodes":[{
                "id":3,"type":"floating_con","nodes":[{
                    "id":91,"type":"con","focused":true,
                    "rect":{"x":-110,"y":50,"width":640,"height":480}
                }]
            }]
        }]
    }"#;

    struct TestSocket(PathBuf);

    impl TestSocket {
        fn bind() -> (Self, UnixListener) {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let name = format!(
                "beer-{}-{}.sock",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let socket = Self(env::temp_dir().join(name));
            let listener = UnixListener::bind(&socket.0).unwrap();
            (socket, listener)
        }
    }

    impl Drop for TestSocket {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn hyprland_tracks_the_original_window_and_drags_from_its_origin() {
        let (socket, listener) = TestSocket::bind();
        let server = std::thread::spawn(move || {
            let reply = [b"[".as_slice(), WINDOW, b"]"].concat();
            let exchanges: &[(&str, &[u8])] = &[
                ("j/activewindow", b"{}"),
                ("j/clients", &reply),
                ("j/cursorpos", br#"{"x":64,"y":12}"#),
                ("j/activewindow", WINDOW),
                ("j/cursorpos", br#"{"x":86,"y":16}"#),
                (
                    "/dispatch movewindowpixel exact 62 -6,address:0xc0ffee",
                    b"ok\n",
                ),
            ];
            for (request, response) in exchanges {
                let (mut client, _) = listener.accept().unwrap();
                let mut actual = vec![0; request.len()];
                client.read_exact(&mut actual).unwrap();
                assert_eq!(actual, request.as_bytes());
                client.write_all(response).unwrap();
            }
        });

        let backend = Backend::Hyprland {
            socket: socket.0.clone(),
            address: "0xc0ffee".into(),
        };
        let mut drag = None;
        let pointer = Pointer {
            position: None,
            left_down: false,
            right_down: true,
            right_press: 1,
        };
        assert_eq!(
            backend.sample(pointer, &mut drag),
            Some(NativeSample {
                position: (340, 190),
                cursor: Some((64, 12))
            }),
        );
        assert_eq!(
            backend.sample(pointer, &mut drag),
            Some(NativeSample {
                position: (340, 190),
                cursor: Some((86, 16))
            }),
        );
        assert_eq!(drag.unwrap().submitted, (62, -6));
        server.join().unwrap();
    }

    #[test]
    fn sway_i3_ipc_uses_focused_container_id_and_inherited_floating_state() {
        let (socket, listener) = TestSocket::bind();
        let server = std::thread::spawn(move || {
            let exchanges: &[(u32, &[u8], &[u8])] = &[
                (GET_TREE, b"", TREE),
                (
                    RUN_COMMAND,
                    b"[con_id=91] move absolute position -98 px 55 px",
                    br#"[{"success":true}]"#,
                ),
            ];
            for &(kind, request, response) in exchanges {
                let (mut client, _) = listener.accept().unwrap();
                let mut header = [0; 14];
                client.read_exact(&mut header).unwrap();
                assert_eq!(&header[..6], b"i3-ipc");
                assert_eq!(header[10..], kind.to_le_bytes());
                assert_eq!(header[6..10], (request.len() as u32).to_le_bytes());
                let mut actual = vec![0; request.len()];
                client.read_exact(&mut actual).unwrap();
                assert_eq!(actual, request);
                header[6..10].copy_from_slice(&(response.len() as u32).to_le_bytes());
                client.write_all(&header).unwrap();
                client.write_all(response).unwrap();
            }
        });

        let reply = ipc_request(&socket.0, GET_TREE, b"").unwrap();
        let reply = serde_json::from_slice(&reply).unwrap();
        let (id, geometry) = tree_window(&reply, None, false).unwrap();
        assert_eq!(id, 91);
        assert!(geometry.floating);
        assert_eq!(geometry.center(), (210, 290));
        let backend = Backend::SwayI3 {
            socket: socket.0.clone(),
            id,
        };
        assert!(backend.move_window((-98, 55)));
        server.join().unwrap();
    }

    #[test]
    fn ipc_times_out_when_the_peer_accepts_without_replying() {
        let (socket, listener) = TestSocket::bind();
        let server = std::thread::spawn(move || {
            let (_client, _) = listener.accept().unwrap();
            std::thread::sleep(IPC_TIMEOUT * 3);
        });
        let error = ipc_request(&socket.0, GET_TREE, b"").unwrap_err();
        assert!(matches!(
            error.kind(),
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
        ));
        server.join().unwrap();
    }
}
