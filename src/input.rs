// input.rs — Direct stdin input via libc::read

#![allow(dead_code)]

use std::time::Duration;

pub struct InputHandler {
    pub key_ax: f32,
    pub key_ay: f32,
    pub mouse_dx: f32,
    pub mouse_dy: f32,
    pub prev_mouse_x: i32,
    pub prev_mouse_y: i32,
    pub mouse_active: bool,
    pub quit: bool,
    pub drink_cmd: Option<u8>,
    stdin_fd: i32,
    buf: [u8; 64],
    buf_pos: usize,
    buf_len: usize,
}

impl InputHandler {
    pub fn new() -> Self {
        Self {
            key_ax: 0.0,
            key_ay: 0.0,
            mouse_dx: 0.0,
            mouse_dy: 0.0,
            prev_mouse_x: 0,
            prev_mouse_y: 0,
            mouse_active: false,
            quit: false,
            drink_cmd: None,
            stdin_fd: libc::STDIN_FILENO,
            buf: [0u8; 64],
            buf_pos: 0,
            buf_len: 0,
        }
    }

    pub fn poll(&mut self, _timeout: Duration) {
        // Read available stdin bytes
        let n = unsafe {
            libc::read(self.stdin_fd, self.buf.as_mut_ptr() as *mut libc::c_void, self.buf.len())
        };
        if n <= 0 { return; }

        // Copy to local stack array to avoid borrow conflicts with self
        let mut local_buf = [0u8; 64];
        let len = n as usize;
        local_buf[..len].copy_from_slice(&self.buf[..len]);

        let mut i = 0;
        while i < len {
            let b = local_buf[i];
            i += 1;

            // Handle mouse sequences (SGR: \x1b[<btn;col;rowM)
            if b == 0x1b && i + 4 < len && local_buf[i] == b'[' && local_buf[i + 1] == b'<' {
                // Find 'M' or 'm'
                let start = i;
                i += 2;
                while i < len && local_buf[i] != b'M' && local_buf[i] != b'm' {
                    i += 1;
                }
                if i < len {
                    let seq_start = start;
                    let seq_end = i;
                    let rest_start = start + 3;
                    let rest_end = i;
                    if seq_end - seq_start >= 6 {
                        let rest = &local_buf[rest_start..rest_end];
                        let parts: Vec<&[u8]> = rest.split(|&c| c == b';').collect();
                        if parts.len() >= 3 {
                            if let (Ok(btn), Ok(col), Ok(row)) = (
                                parse_u32(parts[0]),
                                parse_u32(parts[1]),
                                parse_u32(parts[2]),
                            ) {
                                let mx = col as i32;
                                let my = row as i32;
                                self.mouse_dx = (mx - self.prev_mouse_x) as f32;
                                self.mouse_dy = (my - self.prev_mouse_y) as f32;
                                self.prev_mouse_x = mx;
                                self.prev_mouse_y = my;
                                self.mouse_active = true;
                            }
                        }
                    }
                    continue;
                }
            }

            // Handle ESC
            if b == 0x1b {
                // Peek ahead for arrow keys
                if i + 2 < len {
                    if local_buf[i] == b'[' && i + 3 < len {
                        match local_buf[i + 2] {
                            b'A' => { self.key_ax -= 14.0; i += 3; continue; }
                            b'B' => { self.key_ax += 14.0; i += 3; continue; }
                            b'C' => { self.key_ax += 14.0; i += 3; continue; }
                            b'D' => { self.key_ax -= 14.0; i += 3; continue; }
                            _ => {}
                        }
                    }
                }
                // Standalone ESC = quit
                self.quit = true;
                continue;
            }

            // Regular key
            self.handle_key(b);
        }
    }

    fn handle_key(&mut self, b: u8) {
        match b {
            b'q' | b'Q' => { self.quit = true; }
            b'r' | b'R' => { self.drink_cmd = Some(0); }
            b'1' => { self.drink_cmd = Some(1); }
            b'2' => { self.drink_cmd = Some(2); }
            b'3' => { self.drink_cmd = Some(3); }
            b'4' => { self.drink_cmd = Some(4); }
            b'\t' => { self.drink_cmd = Some(5); }
            b' ' => { self.drink_cmd = Some(6); }
            _ => {}
        }
    }

    pub fn reset_mouse(&mut self) {
        self.mouse_dx = 0.0;
        self.mouse_dy = 0.0;
        self.mouse_active = false;
    }
}

fn parse_u32(s: &[u8]) -> Result<u32, ()> {
    if s.is_empty() { return Err(()); }
    let mut v = 0u32;
    for &b in s {
        if b >= b'0' && b <= b'9' {
            v = v * 10 + (b - b'0') as u32;
        } else {
            return Err(());
        }
    }
    Ok(v)
}
