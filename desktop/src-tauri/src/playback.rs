use futures_util::TryStreamExt;
use http_body_util::{BodyExt, Empty, StreamBody, combinators::UnsyncBoxBody};
use http_range::HttpRange;
use hyper::{
    Method, Request, Response, StatusCode,
    body::{Bytes, Frame, Incoming},
    header,
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use std::{
    convert::Infallible,
    io,
    net::{Ipv4Addr, TcpListener},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tauri::async_runtime::{self, JoinHandle};
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncSeekExt},
    task::JoinSet,
};
use tokio_util::io::ReaderStream;

type Body = UnsyncBoxBody<Bytes, io::Error>;

pub(crate) struct Stream {
    pub(crate) url: String,
    task: JoinHandle<()>,
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Route {
    file: PathBuf,
    host: String,
    path: String,
    content_type: &'static str,
}

impl Stream {
    pub(crate) fn start(file: &Path, content_type: &'static str) -> io::Result<Self> {
        // WebKitGTK's native player reads HTTP, HTTPS and blob URLs. Serve this file
        // only while its player is open, on loopback with an unguessable request path.
        let mut secret = [0u8; 16];
        getrandom::fill(&mut secret).map_err(|error| io::Error::other(error.to_string()))?;
        let token = secret
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let route = Arc::new(Route {
            file: file.to_path_buf(),
            host: listener.local_addr()?.to_string(),
            path: format!("/{token}"),
            content_type,
        });
        let url = format!("http://{}{}", route.host, route.path);
        let task = async_runtime::spawn(async move {
            let Ok(listener) = tokio::net::TcpListener::from_std(listener) else {
                return;
            };
            let mut connections = JoinSet::new();
            loop {
                tokio::select! {
                    _ = connections.join_next(), if !connections.is_empty() => {}
                    accepted = listener.accept(), if connections.len() < 8 => {
                        let Ok((socket, _)) = accepted else { break };
                        let route = Arc::clone(&route);
                        connections.spawn(async move {
                            let handler = service_fn(move |request| {
                                let route = Arc::clone(&route);
                                async move { Ok::<_, Infallible>(route.respond(request).await) }
                            });
                            let _ = http1::Builder::new()
                                .keep_alive(false)
                                .timer(TokioTimer::new())
                                .header_read_timeout(Duration::from_secs(5))
                                .serve_connection(TokioIo::new(socket), handler)
                                .await;
                        });
                    }
                }
            }
        });
        Ok(Self { url, task })
    }
}

fn empty_body() -> Body {
    Empty::new().map_err(|never| match never {}).boxed_unsync()
}

fn empty_response(status: StatusCode) -> Response<Body> {
    let mut response = Response::new(empty_body());
    *response.status_mut() = status;
    response
}

impl Route {
    async fn respond(&self, request: Request<Incoming>) -> Response<Body> {
        let host = request
            .headers()
            .get(header::HOST)
            .and_then(|value| value.to_str().ok());
        if host != Some(self.host.as_str())
            || request.uri().path_and_query().map(|value| value.as_str())
                != Some(self.path.as_str())
        {
            return empty_response(StatusCode::NOT_FOUND);
        }
        let head = request.method() == Method::HEAD;
        if !head && request.method() != Method::GET {
            return empty_response(StatusCode::METHOD_NOT_ALLOWED);
        }
        self.read_file(&request, head)
            .await
            .unwrap_or_else(|_| empty_response(StatusCode::NOT_FOUND))
    }

    async fn read_file(
        &self,
        request: &Request<Incoming>,
        head: bool,
    ) -> io::Result<Response<Body>> {
        let mut file = File::open(&self.file).await?;
        let size = file.metadata().await?.len();
        let mut response = Response::builder()
            .header(header::CONTENT_TYPE, self.content_type)
            .header(header::ACCEPT_RANGES, "bytes")
            .header(header::CACHE_CONTROL, "no-store")
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
        let length = if let Some(value) = request.headers().get(header::RANGE) {
            let ranges = value
                .to_str()
                .ok()
                .and_then(|range| HttpRange::parse(range, size).ok());
            let range = match ranges.as_deref() {
                Some([range]) if range.length > 0 => range,
                _ => {
                    return response
                        .status(StatusCode::RANGE_NOT_SATISFIABLE)
                        .header(header::CONTENT_RANGE, format!("bytes */{size}"))
                        .body(empty_body())
                        .map_err(io::Error::other);
                }
            };
            file.seek(io::SeekFrom::Start(range.start)).await?;
            response = response.status(StatusCode::PARTIAL_CONTENT).header(
                header::CONTENT_RANGE,
                format!(
                    "bytes {}-{}/{size}",
                    range.start,
                    range.start + range.length - 1
                ),
            );
            range.length
        } else {
            size
        };
        let body = if head {
            empty_body()
        } else {
            StreamBody::new(ReaderStream::new(file.take(length)).map_ok(Frame::data)).boxed_unsync()
        };
        response
            .header(header::CONTENT_LENGTH, length)
            .body(body)
            .map_err(io::Error::other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine::StagingDirectory, language::Language};
    use std::{
        fs,
        io::{Read, Write},
        net::TcpStream,
    };

    #[test]
    fn stream_requires_the_playback_url_and_supports_byte_ranges() {
        let temporary =
            StagingDirectory::create(&std::env::temp_dir(), Language::default()).unwrap();
        let file = temporary.path().join("example.mp4");
        fs::write(&file, b"0123456789").unwrap();
        let stream = Stream::start(&file, "video/mp4").unwrap();
        let (host, path) = stream
            .url
            .strip_prefix("http://")
            .unwrap()
            .split_once('/')
            .unwrap();
        let fetch = |path: &str, authority: &str, range: &str| {
            let mut socket = TcpStream::connect(host).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            write!(socket, "GET /{path} HTTP/1.1\r\nHost: {authority}\r\nRange: {range}\r\nConnection: close\r\n\r\n").unwrap();
            let mut data = String::new();
            socket.read_to_string(&mut data).unwrap();
            data
        };
        let partial = fetch(path, host, "bytes=3-5");
        assert!(partial.starts_with("HTTP/1.1 206"));
        assert!(partial.contains("content-range: bytes 3-5/10"));
        assert!(partial.ends_with("\r\n\r\n345"));
        assert!(fetch(path, host, "bytes=100-").starts_with("HTTP/1.1 416"));
        assert!(fetch("different-path", host, "bytes=3-5").starts_with("HTTP/1.1 404"));
        assert!(fetch(path, "different-host", "bytes=3-5").starts_with("HTTP/1.1 404"));
    }
}
