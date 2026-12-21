use crate::{nightlight_command, send_hyprsunset_command_at};
use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::thread;

#[test]
fn nightlight_maps_state_to_hyprsunset_ipc_and_validates_kelvin() {
    assert_eq!(nightlight_command(true, 2_700).unwrap(), "temperature 2700");
    assert_eq!(nightlight_command(false, 4_500).unwrap(), "identity");
    assert!(nightlight_command(true, 999).is_err());
    assert!(nightlight_command(false, 20_001).is_err());
}

#[test]
fn hyprsunset_socket_roundtrip_writes_request_and_reads_acknowledgement() {
    let path = PathBuf::from(format!(
        "/tmp/wiredos-hyprsunset-{}-{}.sock",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let listener = UnixListener::bind(&path).unwrap();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut command = String::new();
        stream.read_to_string(&mut command).unwrap();
        assert_eq!(command, "temperature 3100");
        stream.write_all(b"ok").unwrap();
    });
    send_hyprsunset_command_at(&path, "temperature 3100").unwrap();
    server.join().unwrap();
    let _ = std::fs::remove_file(path);
}
