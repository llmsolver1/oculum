//! Tiny Rust static file server for the OCULUM web bundle.
//! Usage: cargo run -p oculum-serve -- [port] [dir]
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

fn respond(stream: &mut TcpStream, status: &str, ctype: &str, body: &[u8], head_only: bool) {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n",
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
        Ok(body) => respond(&mut stream, "200 OK", mime(&path), &body, head_only),
        Err(_) => respond(&mut stream, "404 Not Found", "text/plain; charset=utf-8", b"Not found", head_only),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let port: u16 = args.first().and_then(|s| s.parse().ok()).unwrap_or(5199);
    let dir = args.get(1).cloned().unwrap_or_else(|| "apps/web/dist".to_string());
    let root = fs::canonicalize(&dir).unwrap_or_else(|e| {
        eprintln!("oculum-serve: cannot open {dir}: {e}");
        std::process::exit(1);
    });
    let addr = format!("0.0.0.0:{port}");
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
