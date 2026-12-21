//! Local stand-in for MinerU v4, used only by tests.
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

pub struct FakeMinerU {
    pub base: String,
}

pub fn start() -> FakeMinerU {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let polls = Arc::new(AtomicUsize::new(0));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let polls = polls.clone();
            std::thread::spawn(move || handle(stream, polls));
        }
    });
    FakeMinerU {
        base: format!("http://127.0.0.1:{port}"),
    }
}

fn handle(mut stream: std::net::TcpStream, polls: Arc<AtomicUsize>) {
    let mut buf = vec![0u8; 65536];
    let n = stream.read(&mut buf).unwrap_or(0);
    let req = String::from_utf8_lossy(&buf[..n]);
    let line = req.lines().next().unwrap_or("");
    let (status, body, ctype) = if line.starts_with("POST /api/v4/file-urls/batch") {
        (
            "200 OK",
            format!(
                "{{\"code\":0,\"data\":{{\"batch_id\":\"b1\",\"file_urls\":[\"http://{}/upload\"]}}}}",
                stream.local_addr().map(|a| a.to_string()).unwrap_or_default()
            ),
            "application/json",
        )
    } else if line.starts_with("PUT /upload") {
        ("200 OK", String::new(), "text/plain")
    } else if line.starts_with("GET /api/v4/extract-results/batch/") {
        let n = polls.fetch_add(1, Ordering::SeqCst);
        let body = if n == 0 {
            r#"{"data":{"extract_result":[{"file_name":"paper.pdf","state":"running","extract_progress":{"extracted_pages":2,"total_pages":4}}]}}"#.to_string()
        } else {
            format!(
                "{{\"data\":{{\"extract_result\":[{{\"file_name\":\"paper.pdf\",\"state\":\"done\",\"full_zip_url\":\"http://{}/result.zip\"}}]}}}}",
                stream.local_addr().map(|a| a.to_string()).unwrap_or_default()
            )
        };
        ("200 OK", body, "application/json")
    } else if line.starts_with("GET /result.zip") {
        let zip = result_zip();
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            zip.len()
        );
        let _ = stream.write_all(header.as_bytes());
        let _ = stream.write_all(&zip);
        return;
    } else {
        ("404 Not Found", "no".into(), "text/plain")
    };
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
}

fn result_zip() -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("full.md", opts).unwrap();
        zip.write_all(b"Question 1. What is 1+1?").unwrap();
        zip.start_file("content_list.json", opts).unwrap();
        zip.write_all(br#"[{"type":"text","text":"Question 1","page_idx":0}]"#)
            .unwrap();
        zip.finish().unwrap();
    }
    cursor.into_inner()
}
