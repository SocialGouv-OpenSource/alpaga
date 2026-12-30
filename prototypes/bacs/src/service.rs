//! Un service compatible OpenAI, juste assez pour qu'iterion finisse une synthèse fictive.

use std::{
    ffi::OsString,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    process::Command,
};

const DIGEST: &str = r#"{\"nothing\":false,\"title\":\"Mise en production jeudi\",\"points\":[{\"title\":\"Mise en production jeudi 14 h\",\"summary\":\"La version part jeudi.\",\"importance\":\"act\",\"sources\":[\"m1\"]}]}"#;

pub fn serve(address: &str) -> i32 {
    let listener = TcpListener::bind(address).expect("écoute");
    println!("service sur {}", listener.local_addr().unwrap());
    answer(&listener);
    0
}

/// Le service et `command`, à qui l'adresse part dans `OPENAI_COMPATIBLE_BASE_URL`.
pub fn beside(command: &[OsString]) -> i32 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("écoute");
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || answer(&listener));
    let done = Command::new(&command[0]).args(&command[1..]).env("OPENAI_COMPATIBLE_BASE_URL", &url).status();
    println!("programme : {done:?}");
    done.ok().and_then(|status| status.code()).unwrap_or(4)
}

fn answer(listener: &TcpListener) {
    for stream in listener.incoming().flatten() {
        std::thread::spawn(move || {
            if let Err(e) = respond(stream) {
                println!("service : {e}");
            }
        });
    }
}

fn respond(stream: TcpStream) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let (mut first, mut length) = (String::new(), 0);
    reader.read_line(&mut first)?;
    loop {
        let mut header = String::new();
        reader.read_line(&mut header)?;
        if header.trim().is_empty() {
            break;
        }
        if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:") {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let body = String::from_utf8_lossy(&body);
    println!("service : {} ({length} octets)", first.trim());
    let named = body.split("\"tool_choice\"").nth(1).and_then(|rest| rest.split("\"name\":").nth(1));
    let tool = named.and_then(|rest| rest.split('"').nth(1)).unwrap_or("structured_output");
    let chunk = |delta: &str, finish: &str| {
        format!(
            "data: {{\"id\":\"c1\",\"object\":\"chat.completion.chunk\",\"created\":0,\"model\":\"essai\",\"choices\":[{{\"index\":0,\"delta\":{delta},\"finish_reason\":{finish}}}]}}\n\n"
        )
    };
    let mut said = chunk("{\"role\":\"assistant\",\"content\":\"\"}", "null");
    said += &chunk(
        &format!(
            "{{\"tool_calls\":[{{\"index\":0,\"id\":\"call_1\",\"type\":\"function\",\"function\":{{\"name\":\"{tool}\",\"arguments\":\"{DIGEST}\"}}}}]}}"
        ),
        "null",
    );
    said += &chunk("{}", "\"tool_calls\"");
    said += "data: [DONE]\n\n";
    let mut stream = stream;
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{said}",
        said.len()
    )
}
