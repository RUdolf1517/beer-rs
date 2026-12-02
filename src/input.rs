// input.rs — Cross-platform terminal input handling

#![allow(dead_code)]

use crossterm::event::{self, Event, KeyCode, KeyEventKind, MouseButton, MouseEventKind};
use std::time::Duration;

pub struct InputHandler {
    pub key_ax: f32,
    pub key_ay: f32,
    pub mouse_dx: f32,
    pub mouse_dy: f32,
    pub lmb_down: bool,
    pub rmb_down: bool,
    pub prev_mouse_x: i32,
    pub prev_mouse_y: i32,
    pub mouse_active: bool,
    pub quit: bool,
    pub drink_cmd: Option<u8>,
}

impl InputHandler {
    pub fn new() -> Self {
        Self {
            key_ax: 0.0,
            key_ay: 0.0,
            mouse_dx: 0.0,
            mouse_dy: 0.0,
            lmb_down: false,
            rmb_down: false,
            prev_mouse_x: 0,
            prev_mouse_y: 0,
            mouse_active: false,
            quit: false,
            drink_cmd: None,
        }
    }

    pub fn poll(&mut self, timeout: Duration) {
        if event::poll(timeout).unwrap_or(false) {
            match event::read() {
                Ok(Event::Key(e)) => {
                    if e.kind == KeyEventKind::Press {
                        self.handle_key(e.code);
                    }
                }
                Ok(Event::Mouse(m)) => {
                    let mx = m.column as i32;
                    let my = m.row as i32;
                    match m.kind {
                        MouseEventKind::Moved | MouseEventKind::Drag(_) => {
                            self.mouse_dx = (mx - self.prev_mouse_x) as f32;
                            self.mouse_dy = (my - self.prev_mouse_y) as f32;
                            self.prev_mouse_x = mx;
                            self.prev_mouse_y = my;
                            self.mouse_active = true;
                        }
                        MouseEventKind::Down(MouseButton::Left) => { self.lmb_down = true; }
                        MouseEventKind::Up(MouseButton::Left) => { self.lmb_down = false; }
                        MouseEventKind::Down(MouseButton::Right) => { self.rmb_down = true; }
                        MouseEventKind::Up(MouseButton::Right) => { self.rmb_down = false; }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    fn handle_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('q') | KeyCode::Esc => { self.quit = true; }
            KeyCode::Char('r') | KeyCode::Char('R') => { self.drink_cmd = Some(0); }
            KeyCode::Char('1') => { self.drink_cmd = Some(1); }
            KeyCode::Char('2') => { self.drink_cmd = Some(2); }
            KeyCode::Char('3') => { self.drink_cmd = Some(3); }
            KeyCode::Char('4') => { self.drink_cmd = Some(4); }
            KeyCode::Char('\t') => { self.drink_cmd = Some(5); }
            KeyCode::Char(' ') => { self.drink_cmd = Some(6); }
            KeyCode::Left => { self.key_ax -= 14.0; }
            KeyCode::Right => { self.key_ax += 14.0; }
            KeyCode::Up => { self.key_ay -= 14.0; }
            KeyCode::Down => { self.key_ay += 14.0; }
            _ => {}
        }
    }

    pub fn reset_mouse(&mut self) {
        self.mouse_dx = 0.0;
        self.mouse_dy = 0.0;
        self.mouse_active = false;
    }
}
