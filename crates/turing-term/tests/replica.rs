use std::{process::Command, time::Duration};
use turing_term::{proto, vt};

#[test]
fn daemon_snapshot_input_resize_and_reattach() {
    let dir = std::env::temp_dir().join(format!("turing-pty-test-{}", std::process::id()));
    let mut child = Command::new(env!("CARGO_BIN_EXE_turing-ptyd"))
        .arg("--state-dir")
        .arg(&dir)
        .args(["--cmd", "/bin/cat"])
        .spawn()
        .unwrap();
    let result = std::panic::catch_unwind(|| {
        let mut socket = (0..100)
            .find_map(|_| {
                std::thread::sleep(Duration::from_millis(30));
                proto::connect(&dir, 60, 12, None).ok()
            })
            .expect("daemon did not start");
        socket
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut screen = vt::Replica::default();
        let (kind, payload) = proto::read_frame(&mut socket).unwrap();
        assert_eq!(kind, proto::SNAPSHOT);
        screen.receive(kind, &payload);
        assert!(screen.ready());
        let mut size = 48u16.to_le_bytes().to_vec();
        size.extend(10u16.to_le_bytes());
        size.extend(8u32.to_le_bytes());
        size.extend(18u32.to_le_bytes());
        proto::write_frame(&mut socket, proto::RESIZE, &size).unwrap();
        let mut input = 1u64.to_le_bytes().to_vec();
        input.extend(b"TURING_REPLICA_OK\r");
        proto::write_frame(&mut socket, proto::INPUT, &input).unwrap();
        for _ in 0..20 {
            let (kind, payload) = proto::read_frame(&mut socket).unwrap();
            screen.receive(kind, &payload);
            screen.refresh();
            if vt::dump(&screen.grid).contains("TURING_REPLICA_OK") {
                break;
            }
        }
        assert_eq!((screen.grid.cols, screen.grid.rows), (48, 10));
        assert!(vt::dump(&screen.grid).contains("TURING_REPLICA_OK"));
        drop(socket);
        let mut again = proto::connect(&dir, 48, 10, None).unwrap();
        again
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let (k, p) = proto::read_frame(&mut again).unwrap();
        let mut restored = vt::Replica::default();
        restored.receive(k, &p);
        restored.refresh();
        assert!(vt::dump(&restored.grid).contains("TURING_REPLICA_OK"));
        proto::write_frame(&mut again, proto::SHUTDOWN, &[]).unwrap();
    });
    if result.is_err() {
        let _ = child.kill();
    }
    child.wait().unwrap();
    result.unwrap();
}
