use std::io;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Quit,
    Drink,
    Refill,
    Select(usize),
    Next,
    Push(i32, i32),
}

fn key(character: char) -> Option<Command> {
    Some(match character {
        'q' | 'Q' | '\x03' | '\x1b' => Command::Quit,
        ' ' => Command::Drink,
        'r' | 'R' => Command::Refill,
        '1'..='4' => Command::Select(character as usize - '1' as usize),
        '\t' => Command::Next,
        _ => return None,
    })
}

#[derive(Default)]
pub struct InputHandler {
    pub focus: Option<bool>,
    pub commands: Vec<Command>,
    pub pointer_delta: (f32, f32),
    pub pointer: Option<(i32, i32)>,
    pub left_down: bool,
    pub right_down: bool,
    #[cfg(unix)]
    pub right_press: u32,
    #[cfg(unix)]
    pub window_position: Option<(i32, i32)>,
    #[cfg(unix)]
    sequence: Vec<u8>,
    #[cfg(unix)]
    sequence_at: Option<std::time::Instant>,
}

impl InputHandler {
    fn set_focus(&mut self, focused: bool) {
        self.focus = Some(focused);
        self.left_down = false;
        self.right_down = false;
        self.pointer = None;
        self.pointer_delta = (0.0, 0.0);
        #[cfg(unix)]
        {
            self.window_position = None;
        }
    }

    fn update_pointer(&mut self, position: (i32, i32)) {
        if self.left_down || self.right_down {
            if let Some((x, y)) = self.pointer {
                self.pointer_delta.0 += position.0.saturating_sub(x) as f32;
                self.pointer_delta.1 += position.1.saturating_sub(y) as f32;
            }
        }
        self.pointer = Some(position);
    }
}

#[cfg(unix)]
impl InputHandler {
    const ESCAPE_WAIT: Duration = Duration::from_millis(40);

    pub fn poll(&mut self, timeout: Duration) -> io::Result<()> {
        let mut fd = libc::pollfd {
            fd: libc::STDIN_FILENO,
            events: libc::POLLIN,
            revents: 0,
        };
        let ready = unsafe { libc::poll(&mut fd, 1, timeout.as_millis() as libc::c_int) };
        if ready < 0 {
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
        let now = std::time::Instant::now();
        self.expire_sequence(now);

        if fd.revents & libc::POLLIN != 0 {
            let mut buffer = [0u8; 1024];
            let length = unsafe { libc::read(fd.fd, buffer.as_mut_ptr().cast(), buffer.len()) };
            match length {
                1.. => self.feed(&buffer[..length as usize], now),
                0 => self.commands.push(Command::Quit),
                _ => {
                    let error = io::Error::last_os_error();
                    if !matches!(
                        error.kind(),
                        io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
                    ) {
                        return Err(error);
                    }
                }
            }
        } else if fd.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0 {
            self.commands.push(Command::Quit);
        }
        Ok(())
    }

    fn expire_sequence(&mut self, now: std::time::Instant) {
        if self
            .sequence_at
            .is_some_and(|at| now.duration_since(at) >= Self::ESCAPE_WAIT)
        {
            if self.sequence == [0x1b] {
                self.commands.push(Command::Quit);
            }
            self.sequence.clear();
            self.sequence_at = None;
        }
    }

    fn feed(&mut self, bytes: &[u8], now: std::time::Instant) {
        for &byte in bytes {
            if byte == 0x1b {
                if self.sequence == [0x1b] {
                    self.commands.push(Command::Quit);
                }
                self.sequence.clear();
                self.sequence.push(byte);
                self.sequence_at = Some(now);
                continue;
            }

            match self.sequence.len() {
                0 => self.commands.extend(key(char::from(byte))),
                1 if !matches!(byte, b'[' | b'O') => self.sequence.clear(),
                _ => {
                    self.sequence.push(byte);
                    if self.sequence.len() > 2 && (0x40..=0x7e).contains(&byte) {
                        self.handle_sequence();
                        self.sequence.clear();
                    } else if self.sequence.len() > 64 {
                        self.sequence.clear();
                    }
                }
            }
            self.sequence_at = (!self.sequence.is_empty()).then_some(now);
        }
    }

    fn handle_sequence(&mut self) {
        let Some((&end, parameters)) = self.sequence[2..].split_last() else {
            return;
        };
        let arrow_parameters = parameters
            .iter()
            .all(|byte| byte.is_ascii_digit() || *byte == b';');
        let arrow = match end {
            b'A' => Some(Command::Push(0, -14)),
            b'B' => Some(Command::Push(0, 14)),
            b'C' => Some(Command::Push(14, 0)),
            b'D' => Some(Command::Push(-14, 0)),
            _ => None,
        };
        if arrow_parameters && arrow.is_some() {
            self.commands.extend(arrow);
        } else if self.sequence[1] == b'[' {
            if let Some(fields) = parameters.strip_prefix(b"<") {
                if matches!(end, b'M' | b'm') {
                    if let Some((button, x, y)) = numbers(fields) {
                        if (0..=255).contains(&button)
                            && x > 0
                            && y > 0
                            && button & 0b1100_0000 == 0
                        {
                            self.update_pointer((x, y));
                            let pressed = end == b'M';
                            match button & 3 {
                                0 => self.left_down = pressed,
                                2 => {
                                    if pressed && !self.right_down {
                                        self.right_press = self.right_press.wrapping_add(1);
                                    }
                                    self.right_down = pressed;
                                }
                                3 => {
                                    self.left_down = false;
                                    self.right_down = false;
                                }
                                _ => {}
                            }
                        }
                    }
                }
            } else if matches!(end, b'I' | b'O') && parameters.is_empty() {
                self.set_focus(end == b'I');
            } else if end == b't' {
                if let Some((3, x, y)) = numbers(parameters) {
                    self.window_position = Some((x, y));
                }
            }
        }
    }
}

#[cfg(unix)]
fn numbers(fields: &[u8]) -> Option<(i32, i32, i32)> {
    let mut fields = std::str::from_utf8(fields).ok()?.split(';');
    let values = (
        fields.next()?.parse().ok()?,
        fields.next()?.parse().ok()?,
        fields.next()?.parse().ok()?,
    );
    fields.next().is_none().then_some(values)
}

#[cfg(windows)]
impl InputHandler {
    pub fn poll(&mut self, timeout: Duration) -> io::Result<()> {
        use crossterm::event::{
            self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
        };

        let mut wait = timeout;
        for _ in 0..128 {
            if !event::poll(wait)? {
                break;
            }
            wait = Duration::ZERO;
            match event::read()? {
                Event::Key(event) if event.kind != KeyEventKind::Release => {
                    let command = match event.code {
                        KeyCode::Char('c' | 'C')
                            if event.modifiers.contains(KeyModifiers::CONTROL) =>
                        {
                            Some(Command::Quit)
                        }
                        KeyCode::Char(c) => key(c),
                        KeyCode::Esc => Some(Command::Quit),
                        KeyCode::Tab => Some(Command::Next),
                        KeyCode::Left => Some(Command::Push(-14, 0)),
                        KeyCode::Right => Some(Command::Push(14, 0)),
                        KeyCode::Up => Some(Command::Push(0, -14)),
                        KeyCode::Down => Some(Command::Push(0, 14)),
                        _ => None,
                    };
                    self.commands.extend(command);
                }
                Event::FocusGained => self.set_focus(true),
                Event::FocusLost => self.set_focus(false),
                Event::Mouse(event) => {
                    self.update_pointer((event.column.into(), event.row.into()));
                    match event.kind {
                        MouseEventKind::Down(MouseButton::Left) => self.left_down = true,
                        MouseEventKind::Up(MouseButton::Left) => self.left_down = false,
                        MouseEventKind::Down(MouseButton::Right) => self.right_down = true,
                        MouseEventKind::Up(MouseButton::Right) => self.right_down = false,
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn focus_changes_clear_an_incomplete_mouse_gesture() {
        let mut input = InputHandler::default();
        let now = Instant::now();
        input.feed(b"\x1b[<0;4;5M\x1b[<32;9;6M\x1b[O", now);
        assert_eq!(input.focus.take(), Some(false));
        assert_eq!(input.pointer_delta, (0.0, 0.0));
        assert!(!input.left_down);
        input.feed(b"\x1b[I\x1b[<0;55;40M", now);
        assert_eq!(input.focus.take(), Some(true));
        assert!(input.left_down);
        assert_eq!(input.pointer_delta, (0.0, 0.0));
    }

    #[test]
    fn split_sequences_preserve_commands_and_mouse_state() {
        let mut input = InputHandler::default();
        let now = Instant::now();
        input.feed(b"12\x1b", now);
        input.feed(b"[D\x1b[<0;10", now + Duration::from_millis(12));
        input.feed(
            b";4M\x1b[<32;12;4M\x1b[3;-14;20t\t ",
            now + Duration::from_millis(24),
        );
        assert_eq!(
            input.commands,
            [
                Command::Select(0),
                Command::Select(1),
                Command::Push(-14, 0),
                Command::Next,
                Command::Drink,
            ]
        );
        assert_eq!(input.pointer, Some((12, 4)));
        assert!(input.left_down);
        assert_eq!(input.window_position, Some((-14, 20)));
        input.feed(
            b"\x1b[<0;12;4m\x1b[<0;99999999999;4M",
            now + Duration::from_millis(30),
        );
        assert!(!input.left_down);
        assert_eq!(input.pointer, Some((12, 4)));
    }

    #[test]
    fn only_a_bare_escape_expires_as_quit() {
        let mut input = InputHandler::default();
        let now = Instant::now();
        input.feed(b"\x1b[", now);
        input.expire_sequence(now + InputHandler::ESCAPE_WAIT);
        assert!(input.commands.is_empty());
        input.feed(b"\x1b", now);
        input.expire_sequence(now + InputHandler::ESCAPE_WAIT);
        assert_eq!(input.commands, [Command::Quit]);
    }

    #[test]
    fn arbitrary_terminal_bytes_stay_bounded() {
        let mut input = InputHandler::default();
        let now = Instant::now();
        let mut state = 0x1234_5678_u32;
        for step in 0..10_000 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            input.feed(&[(state >> 24) as u8], now + Duration::from_micros(step));
            assert!(input.sequence.len() <= 64);
            input.commands.clear();
        }
    }

    #[test]
    fn coordinate_fields_must_be_complete() {
        assert_eq!(numbers(b"1;2;3"), Some((1, 2, 3)));
        assert_eq!(numbers(b"1;2;3;4"), None);
        assert_eq!(numbers(b"1;2"), None);
        assert_eq!(numbers(b""), None);
    }
}
