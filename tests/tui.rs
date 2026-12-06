#![cfg(unix)]

use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{FromRawFd, RawFd};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

fn open_pty() -> (RawFd, RawFd) {
    let master = unsafe { libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY) };
    assert!(
        master >= 0,
        "posix_openpt failed: {}",
        std::io::Error::last_os_error()
    );
    assert_eq!(unsafe { libc::grantpt(master) }, 0);
    assert_eq!(unsafe { libc::unlockpt(master) }, 0);

    let name = unsafe { libc::ptsname(master) };
    assert!(!name.is_null(), "ptsname failed");
    let slave = unsafe { libc::open(name, libc::O_RDWR | libc::O_NOCTTY) };
    assert!(
        slave >= 0,
        "opening the PTY slave failed: {}",
        std::io::Error::last_os_error()
    );

    let size = libc::winsize {
        ws_row: 24,
        ws_col: 80,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    unsafe {
        libc::ioctl(slave, libc::TIOCSWINSZ, &size);
    }
    (master, slave)
}

fn wait_for(output: &Arc<Mutex<Vec<u8>>>, needle: &[u8], timeout: Duration) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if output
            .lock()
            .unwrap()
            .windows(needle.len())
            .any(|window| window == needle)
        {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!(
        "timed out waiting for {:?}",
        String::from_utf8_lossy(needle)
    );
}

#[test]
fn starts_and_restores_the_alternate_screen() {
    let (master, slave) = open_pty();
    let slave_file = unsafe { File::from_raw_fd(slave) };
    let mut child = Command::new(env!("CARGO_BIN_EXE_beer"))
        .stdin(Stdio::from(slave_file.try_clone().unwrap()))
        .stdout(Stdio::from(slave_file.try_clone().unwrap()))
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    drop(slave_file);

    let master_file = unsafe { File::from_raw_fd(master) };
    let mut writer = master_file.try_clone().unwrap();
    let output = Arc::new(Mutex::new(Vec::new()));
    let reader_output = Arc::clone(&output);
    let reader = thread::spawn(move || {
        let mut reader = master_file;
        let mut buffer = [0u8; 4096];
        loop {
            match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(length) => reader_output
                    .lock()
                    .unwrap()
                    .extend_from_slice(&buffer[..length]),
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
    });

    wait_for(&output, b"\x1b[?1049h", Duration::from_secs(2));
    writer.write_all(b"q").unwrap();
    writer.flush().unwrap();

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success(), "beer exited with {status}");
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            panic!("beer did not quit after q");
        }
        thread::sleep(Duration::from_millis(10));
    }

    drop(writer);
    reader.join().unwrap();
    let output = output.lock().unwrap();
    assert!(
        output.windows(8).any(|window| window == b"\x1b[?1049l"),
        "terminal reset was not written"
    );
}
