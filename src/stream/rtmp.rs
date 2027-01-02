//! The part of RTMP that is needed to send a stream, in the clear or through TLS.

use std::{
    collections::HashMap,
    fmt,
    io::{self, Read, Write},
    net::{TcpStream, ToSocketAddrs},
    sync::Arc,
    time::Duration,
};

use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned, pki_types::ServerName};

use crate::error::{Error, Result};

const OUR_CHUNK: usize = 4096;
const PATIENCE: Duration = Duration::from_secs(10);

const SET_CHUNK_SIZE: u8 = 1;
const ACKNOWLEDGE: u8 = 3;
const CONTROL: u8 = 4;
const WINDOW_SIZE: u8 = 5;
const AUDIO: u8 = 8;
const VIDEO: u8 = 9;
const DATA: u8 = 18;
const COMMAND: u8 = 20;

/// Where a stream goes. The key is like a password, so it never shows up in messages.
#[derive(Clone, PartialEq, Eq)]
pub struct Address {
    secure: bool,
    host: String,
    port: u16,
    app: String,
    key: String,
}

impl fmt::Debug for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}/{}/(key)", self.host, self.port, self.app)
    }
}

impl Address {
    /// `server` is like "rtmps://example.com/live".
    pub fn parse(server: &str, key: &str) -> Result<Self> {
        let wrong = || Error::StreamAddress;
        let (scheme, rest) = server.trim().split_once("://").ok_or_else(wrong)?;
        let secure = match scheme.to_ascii_lowercase().as_str() {
            "rtmps" => true,
            "rtmp" => false,
            _ => return Err(wrong()),
        };
        let (place, app) = rest.split_once('/').ok_or_else(wrong)?;
        let (host, port) = match place.rsplit_once(':') {
            Some((host, port)) => (host, port.parse().map_err(|_| wrong())?),
            None => (place, if secure { 443 } else { 1935 }),
        };
        let (app, key) = (app.trim_end_matches('/'), key.trim());
        let is_plain = |text: &str| !text.is_empty() && !text.contains(char::is_whitespace);
        if !is_plain(host) || !is_plain(app) || !is_plain(key) {
            return Err(wrong());
        }
        Ok(Self {
            secure,
            host: host.into(),
            port,
            app: app.into(),
            key: key.into(),
        })
    }
}

enum Line {
    Open(TcpStream),
    Secure(Box<StreamOwned<ClientConnection, TcpStream>>),
}

impl Line {
    fn socket(&self) -> &TcpStream {
        match self {
            Self::Open(socket) => socket,
            Self::Secure(stream) => &stream.sock,
        }
    }
}

impl Read for Line {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Open(socket) => socket.read(buffer),
            Self::Secure(stream) => stream.read(buffer),
        }
    }
}

impl Write for Line {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        match self {
            Self::Open(socket) => socket.write(data),
            Self::Secure(stream) => stream.write(data),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Open(socket) => socket.flush(),
            Self::Secure(stream) => stream.flush(),
        }
    }
}

struct Message {
    kind: u8,
    body: Vec<u8>,
}

/// A message that is still arriving, by the number of its channel.
#[derive(Default, Clone)]
struct Arriving {
    length: usize,
    kind: u8,
    extended: bool,
    body: Vec<u8>,
}

pub struct Connection {
    line: Line,
    /// Bytes that came and are not a whole chunk yet.
    inbox: Vec<u8>,
    their_chunk: usize,
    arriving: HashMap<u32, Arriving>,
    received: u64,
    acknowledged: u64,
    window: u64,
    stream: u32,
}

impl Connection {
    /// Connects and says that a stream begins.
    pub fn open(address: &Address) -> Result<Self> {
        let failed = |error: io::Error| Error::StreamConnection(error.to_string());
        let mut line = connect(address).map_err(failed)?;
        shake_hands(&mut line).map_err(failed)?;
        let mut this = Self {
            line,
            inbox: Vec::new(),
            their_chunk: 128,
            arriving: HashMap::new(),
            received: 0,
            acknowledged: 0,
            window: u64::MAX,
            stream: 0,
        };
        this.begin(address)?;
        // From here on, the line is only asked whether something has come.
        this.line
            .socket()
            .set_write_timeout(Some(PATIENCE))
            .map_err(failed)?;
        Ok(this)
    }

    fn begin(&mut self, address: &Address) -> Result<()> {
        self.send(2, SET_CHUNK_SIZE, 0, 0, &(OUR_CHUNK as u32).to_be_bytes())?;
        let scheme = if address.secure { "rtmps" } else { "rtmp" };
        let place = format!(
            "{scheme}://{}:{}/{}",
            address.host, address.port, address.app
        );
        let connect = Amf::default().text("connect").number(1.0).object(&[
            ("app", Value::Text(&address.app)),
            ("type", Value::Text("nonprivate")),
            ("flashVer", Value::Text("FMLE/3.0 (compatible; Netlane)")),
            ("tcUrl", Value::Text(&place)),
        ]);
        self.send(3, COMMAND, 0, 0, &connect.0)?;
        self.wait_for(1.0)?;
        for (number, name) in [(2.0, "releaseStream"), (3.0, "FCPublish")] {
            let command = Amf::default()
                .text(name)
                .number(number)
                .null()
                .text(&address.key);
            self.send(3, COMMAND, 0, 0, &command.0)?;
        }
        let create = Amf::default().text("createStream").number(4.0).null();
        self.send(3, COMMAND, 0, 0, &create.0)?;
        let answer = self.wait_for(4.0)?;
        self.stream = answer.iter().rev().find_map(Answer::number).unwrap_or(1.0) as u32;
        let publish = Amf::default()
            .text("publish")
            .number(5.0)
            .null()
            .text(&address.key)
            .text("live");
        self.send(4, COMMAND, self.stream, 0, &publish.0)?;
        self.wait_for_start()
    }

    /// The values after the number of an answer.
    fn wait_for(&mut self, number: f64) -> Result<Vec<Answer>> {
        loop {
            let message = self.wait()?;
            if message.kind != COMMAND {
                continue;
            }
            let values = read_amf(&message.body);
            match (
                values.first().and_then(Answer::text),
                values.get(1).and_then(Answer::number),
            ) {
                (Some("_result"), Some(n)) if n == number => return Ok(values),
                (Some("_error"), Some(n)) if n == number => return Err(refused(&values)),
                _ => {}
            }
        }
    }

    fn wait_for_start(&mut self) -> Result<()> {
        loop {
            let message = self.wait()?;
            if message.kind != COMMAND {
                continue;
            }
            let values = read_amf(&message.body);
            if values.first().and_then(Answer::text) != Some("onStatus") {
                continue;
            }
            let code = values
                .iter()
                .find_map(|value| value.field("code"))
                .unwrap_or_default();
            if code == "NetStream.Publish.Start" {
                return Ok(());
            }
            return Err(refused(&values));
        }
    }

    /// The next message, which has to come soon.
    fn wait(&mut self) -> Result<Message> {
        let failed = |error: io::Error| Error::StreamConnection(error.to_string());
        loop {
            if let Some(message) = self.next_message()? {
                return Ok(message);
            }
            let mut part = [0; 4096];
            match self.line.read(&mut part).map_err(failed)? {
                0 => return Err(Error::StreamRefused(String::new())),
                count => self.take_in(&part[..count]),
            }
        }
    }

    fn take_in(&mut self, data: &[u8]) {
        self.received += data.len() as u64;
        self.inbox.extend(data);
    }

    /// Answers what the service wants to know, without waiting. Call it between pictures.
    pub fn look_after(&mut self) -> Result<()> {
        let failed = |error: io::Error| Error::StreamConnection(error.to_string());
        self.line.socket().set_nonblocking(true).map_err(failed)?;
        let mut part = [0; 4096];
        let result = loop {
            match self.line.read(&mut part) {
                Ok(0) => {
                    break Err(Error::StreamConnection(
                        "the service ended the stream".into(),
                    ));
                }
                Ok(count) => self.take_in(&part[..count]),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break Ok(()),
                Err(error) => break Err(failed(error)),
            }
        };
        self.line.socket().set_nonblocking(false).map_err(failed)?;
        result?;
        while self.next_message()?.is_some() {}
        Ok(())
    }

    /// Takes one message out of the inbox. Those about the line itself are answered here.
    fn next_message(&mut self) -> Result<Option<Message>> {
        while let Some((channel, used)) = self.next_chunk() {
            self.inbox.drain(..used);
            let Some(entry) = self.arriving.get_mut(&channel) else {
                continue;
            };
            if entry.body.len() < entry.length {
                continue;
            }
            let message = Message {
                kind: entry.kind,
                body: std::mem::take(&mut entry.body),
            };
            let number = message
                .body
                .get(..4)
                .and_then(|bytes| bytes.try_into().ok())
                .map(u32::from_be_bytes);
            match (message.kind, number) {
                (SET_CHUNK_SIZE, Some(size)) => {
                    self.their_chunk = (size as usize).clamp(1, 1 << 24)
                }
                (WINDOW_SIZE, Some(size)) => self.window = u64::from(size.max(1)),
                // "Are you there?" has the number 6, and the answer 7.
                (CONTROL, Some(_)) if message.body[..2] == [0, 6] => {
                    let mut answer = vec![0, 7];
                    answer.extend(&message.body[2..]);
                    self.send(2, CONTROL, 0, 0, &answer)?;
                }
                _ => return Ok(Some(message)),
            }
        }
        if self.received - self.acknowledged >= self.window {
            self.acknowledged = self.received;
            let count = (self.received as u32).to_be_bytes();
            self.send(2, ACKNOWLEDGE, 0, 0, &count)?;
        }
        Ok(None)
    }

    /// Reads one chunk if it is there in full, and returns its channel and how long it was.
    fn next_chunk(&mut self) -> Option<(u32, usize)> {
        let data = &self.inbox;
        let first = *data.first()?;
        let (channel, mut at) = match first & 0x3f {
            0 => (u32::from(*data.get(1)?) + 64, 2),
            1 => (
                u32::from(*data.get(1)?) + u32::from(*data.get(2)?) * 256 + 64,
                3,
            ),
            channel => (u32::from(channel), 1),
        };
        let mut entry = self.arriving.get(&channel).cloned().unwrap_or_default();
        let header = match first >> 6 {
            0 => 11,
            1 => 7,
            2 => 3,
            _ => 0,
        };
        let fields = data.get(at..at + header)?;
        at += header;
        if header >= 3 {
            entry.extended = fields[..3] == [0xff; 3];
        }
        if header >= 7 {
            entry.length = u32::from_be_bytes([0, fields[3], fields[4], fields[5]]) as usize;
            entry.kind = fields[6];
        }
        if entry.extended {
            at += 4;
        }
        let part = (entry.length - entry.body.len().min(entry.length)).min(self.their_chunk);
        entry.body.extend(data.get(at..at + part)?);
        self.arriving.insert(channel, entry);
        Some((channel, at + part))
    }

    fn send(&mut self, channel: u8, kind: u8, stream: u32, time: u32, body: &[u8]) -> Result<()> {
        const LATE: u32 = 0x00ff_ffff;
        let mut out = Vec::with_capacity(body.len() + body.len() / OUR_CHUNK * 5 + 16);
        out.push(channel);
        out.extend(&time.min(LATE).to_be_bytes()[1..]);
        out.extend(&(body.len() as u32).to_be_bytes()[1..]);
        out.push(kind);
        out.extend(stream.to_le_bytes());
        for (index, part) in body.chunks(OUR_CHUNK).enumerate() {
            if index > 0 {
                out.push(0xc0 | channel);
            }
            if time >= LATE {
                out.extend(time.to_be_bytes());
            }
            out.extend(part);
        }
        self.line
            .write_all(&out)
            .and_then(|()| self.line.flush())
            .map_err(|error| Error::StreamConnection(error.to_string()))
    }

    /// Tells players about the size before the first picture.
    pub fn describe(&mut self, description: &Description) -> Result<()> {
        let number = |value: u32| Value::Number(f64::from(value));
        let data = Amf::default()
            .text("@setDataFrame")
            .text("onMetaData")
            .object(&[
                ("width", number(description.width)),
                ("height", number(description.height)),
                ("framerate", number(description.fps)),
                ("videodatarate", number(description.video_kbit)),
                ("videocodecid", Value::Number(7.0)),
                ("audiodatarate", number(description.audio_kbit)),
                ("audiosamplerate", number(description.audio_rate)),
                ("audiocodecid", Value::Number(10.0)),
                ("encoder", Value::Text("Netlane")),
            ]);
        self.send(4, DATA, self.stream, 0, &data.0)
    }

    pub fn video(&mut self, time: u32, body: &[u8]) -> Result<()> {
        self.send(6, VIDEO, self.stream, time, body)
    }

    pub fn audio(&mut self, time: u32, body: &[u8]) -> Result<()> {
        self.send(5, AUDIO, self.stream, time, body)
    }

    /// Says that the stream is over. The service also notices it when the line closes.
    pub fn close(mut self, address: &Address) {
        let leave = Amf::default()
            .text("FCUnpublish")
            .number(6.0)
            .null()
            .text(&address.key);
        let _ = self.send(3, COMMAND, 0, 0, &leave.0);
        let delete = Amf::default()
            .text("deleteStream")
            .number(7.0)
            .null()
            .number(f64::from(self.stream));
        let _ = self.send(3, COMMAND, 0, 0, &delete.0);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Description {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub video_kbit: u32,
    pub audio_kbit: u32,
    pub audio_rate: u32,
}

fn connect(address: &Address) -> io::Result<Line> {
    let mut last = io::Error::from(io::ErrorKind::NotFound);
    for place in (address.host.as_str(), address.port).to_socket_addrs()? {
        match TcpStream::connect_timeout(&place, PATIENCE) {
            Ok(socket) => {
                socket.set_read_timeout(Some(PATIENCE))?;
                socket.set_write_timeout(Some(PATIENCE))?;
                socket.set_nodelay(true)?;
                return if address.secure {
                    secure(&address.host, socket)
                } else {
                    Ok(Line::Open(socket))
                };
            }
            Err(error) => last = error,
        }
    }
    Err(last)
}

fn secure(host: &str, socket: TcpStream) -> io::Result<Line> {
    let roots = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(io::Error::other)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let name = ServerName::try_from(host.to_owned()).map_err(io::Error::other)?;
    let session = ClientConnection::new(Arc::new(config), name).map_err(io::Error::other)?;
    Ok(Line::Secure(Box::new(StreamOwned::new(session, socket))))
}

/// Both sides send a block and get it back.
fn shake_hands(line: &mut Line) -> io::Result<()> {
    const BLOCK: usize = 1536;
    const VERSION: u8 = 3;
    let mut hello = vec![0; 1 + BLOCK];
    hello[0] = VERSION;
    // After the time and four zeros, any bytes will do.
    for (index, byte) in hello.iter_mut().enumerate().skip(9) {
        *byte = (index * 31 % 251) as u8;
    }
    line.write_all(&hello)?;
    line.flush()?;
    let mut theirs = vec![0; 1 + BLOCK];
    line.read_exact(&mut theirs)?;
    if theirs[0] != VERSION {
        return Err(io::Error::other("this is no streaming service"));
    }
    line.write_all(&theirs[1..])?;
    line.flush()?;
    let mut echo = vec![0; BLOCK];
    line.read_exact(&mut echo)
}

fn refused(values: &[Answer]) -> Error {
    let reason = values
        .iter()
        .find_map(|value| value.field("description").or_else(|| value.field("code")));
    Error::StreamRefused(reason.unwrap_or_default())
}

enum Value<'a> {
    Text(&'a str),
    Number(f64),
}

/// Values the way Flash wrote them, which RTMP still uses.
#[derive(Default)]
struct Amf(Vec<u8>);

impl Amf {
    fn raw_text(&mut self, text: &str) {
        let text = &text.as_bytes()[..text.len().min(usize::from(u16::MAX))];
        self.0.extend((text.len() as u16).to_be_bytes());
        self.0.extend(text);
    }

    fn text(mut self, text: &str) -> Self {
        self.0.push(2);
        self.raw_text(text);
        self
    }

    fn number(mut self, number: f64) -> Self {
        self.0.push(0);
        self.0.extend(number.to_be_bytes());
        self
    }

    fn null(mut self) -> Self {
        self.0.push(5);
        self
    }

    fn object(mut self, fields: &[(&str, Value<'_>)]) -> Self {
        self.0.push(3);
        for (name, value) in fields {
            self.raw_text(name);
            self = match value {
                Value::Text(text) => self.text(text),
                Value::Number(number) => self.number(*number),
            };
        }
        self.0.extend([0, 0, 9]);
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Answer {
    Number(f64),
    Text(String),
    Object(Vec<(String, Answer)>),
    Other,
}

impl Answer {
    fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    fn number(&self) -> Option<f64> {
        match self {
            Self::Number(number) => Some(*number),
            _ => None,
        }
    }

    fn field(&self, wanted: &str) -> Option<String> {
        let Self::Object(fields) = self else {
            return None;
        };
        fields
            .iter()
            .find(|(name, _)| name == wanted)
            .and_then(|(_, value)| value.text().map(str::to_owned))
    }
}

/// Everything up to the first thing that is not known.
fn read_amf(mut data: &[u8]) -> Vec<Answer> {
    let mut values = Vec::new();
    while let Some(value) = read_value(&mut data, 0) {
        values.push(value);
    }
    values
}

fn take<'a>(data: &mut &'a [u8], count: usize) -> Option<&'a [u8]> {
    let (part, rest) = data.split_at_checked(count)?;
    *data = rest;
    Some(part)
}

fn read_text(data: &mut &[u8]) -> Option<String> {
    let length = u16::from_be_bytes(take(data, 2)?.try_into().ok()?);
    Some(String::from_utf8_lossy(take(data, usize::from(length))?).into_owned())
}

fn read_value(data: &mut &[u8], depth: u8) -> Option<Answer> {
    const DEEPEST: u8 = 8;
    if depth > DEEPEST {
        return None;
    }
    let kind = take(data, 1)?[0];
    Some(match kind {
        0 => Answer::Number(f64::from_be_bytes(take(data, 8)?.try_into().ok()?)),
        1 => {
            take(data, 1)?;
            Answer::Other
        }
        2 => Answer::Text(read_text(data)?),
        3 | 8 => {
            if kind == 8 {
                take(data, 4)?;
            }
            let mut fields = Vec::new();
            loop {
                let name = read_text(data)?;
                if name.is_empty() && data.first() == Some(&9) {
                    take(data, 1)?;
                    break;
                }
                fields.push((name, read_value(data, depth + 1)?));
            }
            Answer::Object(fields)
        }
        5 | 6 => Answer::Other,
        _ => return None,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_checked_and_the_key_stays_secret() {
        let address = Address::parse("rtmps://a.example.com/live2/", " abcd-efgh ").unwrap();
        assert_eq!((address.port, address.app.as_str()), (443, "live2"));
        assert!(!format!("{address:?}").contains("abcd"));
        let open = Address::parse("rtmp://example.com:1936/app/x", "k").unwrap();
        assert_eq!((open.port, open.app.as_str()), (1936, "app/x"));
        for (server, key) in [
            ("https://example.com/a", "k"),
            ("rtmp://example.com", "k"),
            ("rtmp:///a", "k"),
            ("rtmp://example.com/a", " "),
            ("rtmp://example.com:x/a", "k"),
        ] {
            assert!(Address::parse(server, key).is_err(), "{server}");
        }
    }

    #[test]
    fn values_survive_the_way() {
        let data = Amf::default()
            .text("onStatus")
            .number(0.0)
            .null()
            .object(&[("code", Value::Text("X.Y")), ("n", Value::Number(2.5))]);
        let values = read_amf(&data.0);
        assert_eq!(values[0].text(), Some("onStatus"));
        assert_eq!(values[3].field("code").as_deref(), Some("X.Y"));
        for end in 0..data.0.len() {
            read_amf(&data.0[..end]);
        }
    }
}
