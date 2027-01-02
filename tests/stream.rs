//! Sends a short stream to a real receiver. Needs `ffmpeg`, so it only runs when asked for:
//! `cargo test --test stream -- --ignored`

#![allow(clippy::unwrap_used)]

use std::{
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use netlane::stream::{
    publisher::{Packet, Publisher},
    rtmp::{Address, Description},
};

const FPS: u32 = 30;
const RATE: u32 = 48_000;

fn ffmpeg(arguments: &[&str]) -> Child {
    Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(arguments)
        .stdin(Stdio::null())
        .spawn()
        .unwrap()
}

/// Splits at the delimiter that starts every picture.
fn pictures(data: &[u8]) -> Vec<Vec<u8>> {
    let starts: Vec<usize> = (0..data.len().saturating_sub(5))
        .filter(|&at| data[at..at + 5] == [0, 0, 0, 1, 9])
        .chain([data.len()])
        .collect();
    starts
        .windows(2)
        .map(|pair| data[pair[0]..pair[1]].to_vec())
        .collect()
}

/// Splits at the headers of ADTS and leaves them out.
fn sounds(mut data: &[u8]) -> Vec<Vec<u8>> {
    let mut frames = Vec::new();
    while data.len() > 7 {
        let length = (usize::from(data[3] & 3) << 11)
            | (usize::from(data[4]) << 3)
            | (usize::from(data[5]) >> 5);
        frames.push(data[7..length].to_vec());
        data = &data[length..];
    }
    frames
}

fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("netlane-stream-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn count(file: &Path, kind: &str) -> u32 {
    let output = Command::new("ffprobe")
        .args(["-v", "error", "-count_frames", "-select_streams", kind])
        .args(["-show_entries", "stream=nb_read_frames", "-of", "csv=p=0"])
        .arg(file)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.trim().trim_end_matches(',').parse().unwrap()
}

#[test]
#[ignore = "needs ffmpeg"]
fn a_receiver_gets_every_picture_and_sound() {
    let dir = folder();
    let file = |name: &str| dir.join(name).to_string_lossy().into_owned();
    let (video, audio, received) = (file("v.h264"), file("a.aac"), file("out.flv"));
    let size = "testsrc2=size=1280x720:rate=30:duration=4";
    assert!(
        ffmpeg(&[
            "-f",
            "lavfi",
            "-i",
            size,
            "-f",
            "lavfi",
            "-i",
            "sine=duration=4:sample_rate=48000",
            "-map",
            "0:v",
            "-c:v",
            "libx264",
            "-bf",
            "0",
            "-g",
            "60",
            "-b:v",
            "3M",
            "-aud",
            "1",
            "-pix_fmt",
            "yuv420p",
            "-f",
            "h264",
            &video,
            "-map",
            "1:a",
            "-c:a",
            "aac",
            "-ac",
            "2",
            "-b:a",
            "128k",
            "-f",
            "adts",
            &audio,
        ])
        .wait()
        .unwrap()
        .success()
    );
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let server = format!("rtmp://127.0.0.1:{port}/live");
    let from = format!("{server}/key");
    let mut receiver = ffmpeg(&["-listen", "1", "-i", &from, "-c", "copy", &received]);

    let address = Address::parse(&server, "key").unwrap();
    let description = Description {
        width: 1280,
        height: 720,
        fps: FPS,
        video_kbit: 3000,
        audio_kbit: 128,
        audio_rate: RATE,
    };
    let begin = Instant::now();
    let publisher = loop {
        match Publisher::start(address.clone(), &description) {
            Ok(publisher) => break publisher,
            Err(error) => assert!(begin.elapsed() < Duration::from_secs(5), "{error}"),
        }
        thread::sleep(Duration::from_millis(100));
    };
    let pictures = pictures(&std::fs::read(&video).unwrap());
    let sounds = sounds(&std::fs::read(&audio).unwrap());
    assert_eq!(pictures.len(), 120);
    let mut packets: Vec<(u32, Packet)> = Vec::new();
    for (index, data) in (0u32..).zip(pictures) {
        let time = index * 1000 / FPS;
        packets.push((
            time,
            Packet::Picture {
                time,
                shift: 0,
                data,
            },
        ));
    }
    let sound_count = sounds.len() as u32;
    for (index, data) in (0u32..).zip(sounds) {
        let time = index * 1024 * 1000 / RATE;
        packets.push((time, Packet::Sound { time, data }));
    }
    packets.sort_by_key(|(time, _)| *time);
    let begin = Instant::now();
    for (time, packet) in packets {
        let due = begin + Duration::from_millis(u64::from(time));
        thread::sleep(due.saturating_duration_since(Instant::now()));
        publisher.send(packet);
    }
    let health = publisher.health();
    assert_eq!((publisher.problem(), health.dropped), (None, 0));
    assert!(health.mbit > 1.0, "{health:?}");
    drop(publisher);
    receiver.wait().unwrap();
    assert_eq!(count(Path::new(&received), "v"), 120);
    assert_eq!(count(Path::new(&received), "a"), sound_count);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn somebody_who_hangs_up_gives_an_error() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let thread = thread::spawn(move || {
        listener
            .accept()
            .map(|(line, _): (TcpStream, _)| drop(line))
    });
    let address = Address::parse(&format!("rtmp://127.0.0.1:{port}/live"), "secret").unwrap();
    let error = netlane::stream::rtmp::Connection::open(&address)
        .err()
        .unwrap();
    assert!(!error.to_string().contains("secret"));
    thread.join().unwrap().unwrap();
}
