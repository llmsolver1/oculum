//! Tiny Rust static file server for the OCULUM web bundle.
//! Usage: cargo run -p oculum-serve -- [port] [dir] [--lan]
//! Listens on this computer only. `--lan` also serves the local network, for tests on a phone.
//! Serves with correct MIME types (`application/wasm`), HTTP/1.1 Content-Length, one thread per
//! connection. Development/preview only; put a real static host or CDN in front for production.

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::thread;

fn mime(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "wasm" => "application/wasm",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "ttf" => "font/ttf",
        "woff2" => "font/woff2",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        _ => "application/octet-stream",
    }
}

/// The byte range a `Range` header asks for in a file of `len` bytes. `None`: send the whole
/// file (no header, several ranges, or not understood). `Some(Err(()))`: outside the file.
fn range(header: Option<&str>, len: usize) -> Option<Result<(usize, usize), ()>> {
    let spec = header?.trim().strip_prefix("bytes=")?;
    let (first, last) = spec.split_once('-')?;
    let (first, last) = match (first.trim(), last.trim()) {
        ("", n) => (len.saturating_sub(n.parse().ok()?), len.checked_sub(1)?),
        (n, "") => (n.parse().ok()?, len.checked_sub(1)?),
        (a, b) => (a.parse().ok()?, b.parse::<usize>().ok()?.min(len.checked_sub(1)?)),
    };
    Some(if first < len && first <= last { Ok((first, last)) } else { Err(()) })
}

fn header<'a>(request: &'a str, name: &str) -> Option<&'a str> {
    request
        .lines()
        .skip(1)
        .filter_map(|line| line.split_once(':'))
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.trim())
}

fn respond(stream: &mut TcpStream, status: &str, ctype: &str, body: &[u8], head_only: bool) {
    send(stream, status, ctype, "", body, head_only);
}

fn send(stream: &mut TcpStream, status: &str, ctype: &str, extra: &str, body: &[u8], head_only: bool) {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\n{extra}Cache-Control: no-cache\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    if !head_only {
        let _ = stream.write_all(body);
    }
    let _ = stream.flush();
}

fn handle(mut stream: TcpStream, root: &Path) {
    let mut buf = [0_u8; 8192];
    let mut req = Vec::new();
    loop {
        match stream.read(&mut buf) {
            Ok(0) => return,
            Ok(n) => {
                req.extend_from_slice(&buf[..n]);
                if req.windows(4).any(|w| w == b"\r\n\r\n") || req.len() > 16384 {
                    break;
                }
            }
            Err(_) => return,
        }
    }
    let text = String::from_utf8_lossy(&req);
    let mut parts = text.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_target = parts.next().unwrap_or("/");
    let head_only = method == "HEAD";
    if method != "GET" && method != "HEAD" {
        respond(&mut stream, "405 Method Not Allowed", "text/plain", b"method not allowed", false);
        return;
    }
    let target = raw_target.split(['?', '#']).next().unwrap_or("/");
    let mut rel = target.trim_start_matches('/').to_string();
    if rel.is_empty() {
        rel.push_str("index.html");
    }
    // Reject traversal and backslashes outright.
    if rel.contains("..") || rel.contains('\\') {
        respond(&mut stream, "400 Bad Request", "text/plain", b"bad path", head_only);
        return;
    }
    let path: PathBuf = root.join(&rel);
    match fs::read(&path) {
        Ok(body) => {
            let len = body.len();
            match range(header(&text, "range"), len) {
                None => respond(&mut stream, "200 OK", mime(&path), &body, head_only),
                Some(Ok((first, last))) => send(
                    &mut stream,
                    "206 Partial Content",
                    mime(&path),
                    &format!("Content-Range: bytes {first}-{last}/{len}\r\n"),
                    &body[first..=last],
                    head_only,
                ),
                Some(Err(())) => send(
                    &mut stream,
                    "416 Range Not Satisfiable",
                    "text/plain",
                    &format!("Content-Range: bytes */{len}\r\n"),
                    b"",
                    head_only,
                ),
            }
        }
        Err(_) => respond(&mut stream, "404 Not Found", "text/plain; charset=utf-8", b"Not found", head_only),
    }
}

fn main() {
    let (flags, args): (Vec<String>, Vec<String>) =
        std::env::args().skip(1).partition(|arg| arg.starts_with("--"));
    let lan = match flags.as_slice() {
        [] => false,
        [flag] if flag == "--lan" => true,
        _ => {
            eprintln!("usage: oculum-serve [port] [dir] [--lan]");
            std::process::exit(2);
        }
    };
    let port: u16 = args.first().and_then(|s| s.parse().ok()).unwrap_or(5199);
    let dir = args.get(1).cloned().unwrap_or_else(|| "apps/web/dist".to_string());
    let root = fs::canonicalize(&dir).unwrap_or_else(|e| {
        eprintln!("oculum-serve: cannot open {dir}: {e}");
        std::process::exit(1);
    });
    let addr = format!("{}:{port}", if lan { "0.0.0.0" } else { "127.0.0.1" });
    let listener = TcpListener::bind(&addr).unwrap_or_else(|e| {
        eprintln!("oculum-serve: cannot bind {addr}: {e}");
        std::process::exit(1);
    });
    println!("OCULUM preview: http://localhost:{port}/ (serving {})", root.display());
    for conn in listener.incoming() {
        match conn {
            Ok(stream) => {
                let root = root.clone();
                thread::spawn(move || handle(stream, &root));
            }
            Err(e) => eprintln!("oculum-serve: accept failed: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(request: &str) -> (String, Vec<u8>) {
        // Written once: the tests run side by side.
        static DIR: std::sync::LazyLock<PathBuf> = std::sync::LazyLock::new(|| {
            let dir = std::env::temp_dir().join(format!("oculum-serve-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("a.mesh"), b"0123456789").unwrap();
            dir
        });
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        client.write_all(request.as_bytes()).unwrap();
        handle(listener.accept().unwrap().0, &DIR);
        let mut reply = Vec::new();
        client.read_to_end(&mut reply).unwrap();
        let split = reply.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        (String::from_utf8(reply[..split].to_vec()).unwrap(), reply[split + 4..].to_vec())
    }

    #[test]
    fn ranges_return_the_bytes_asked_for() {
        for (range, status, body) in [
            ("bytes=2-4", "206", &b"234"[..]),
            ("bytes=8-99", "206", b"89"),
            ("bytes=7-", "206", b"789"),
            ("bytes=-3", "206", b"789"),
            ("bytes=10-12", "416", b""),
            ("bytes=0-1,4-5", "200", b"0123456789"),
            ("lines=1-2", "200", b"0123456789"),
        ] {
            let (head, got) = ask(&format!("GET /a.mesh HTTP/1.1\r\nHost: x\r\nrange: {range}\r\n\r\n"));
            assert!(head.starts_with(&format!("HTTP/1.1 {status}")), "{range}: {head}");
            assert_eq!(got, body, "{range}");
        }
        let (head, _) = ask("GET /a.mesh HTTP/1.1\r\nRange: bytes=2-4\r\n\r\n");
        assert!(head.contains("Content-Range: bytes 2-4/10") && head.contains("Content-Length: 3"));
    }

    #[test]
    fn paths_stay_inside_the_folder() {
        assert!(ask("GET /../etc/passwd HTTP/1.1\r\n\r\n").0.starts_with("HTTP/1.1 400"));
        assert!(ask("GET /missing HTTP/1.1\r\n\r\n").0.starts_with("HTTP/1.1 404"));
        assert!(ask("POST /a.mesh HTTP/1.1\r\n\r\n").0.starts_with("HTTP/1.1 405"));
    }
}
