use std::error::Error;
use std::io::{BufRead, BufReader, Lines, Write};
use std::process::{ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use base64::Engine;
use serde_json::{Value, json};

const USAGE: &str =
    "usage: mcp_client \"<server command>\" [<tool> '<arguments as JSON>' | sleep <seconds>]…";
const PROTOCOL: &str = "2025-11-25";
const SHOWN_CHARACTERS: usize = 900;
const PNG_SIZE_AT: usize = 16;

struct Client {
    requests: ChildStdin,
    answers: Lines<BufReader<ChildStdout>>,
    asked: u64,
}

impl Client {
    fn tell(&mut self, message: &Value) -> Result<(), Box<dyn Error>> {
        Ok(writeln!(self.requests, "{message}")?)
    }

    fn ask(&mut self, method: &str, params: Value) -> Result<Value, Box<dyn Error>> {
        self.asked += 1;
        let started = Instant::now();
        self.tell(
            &json!({"jsonrpc": "2.0", "id": self.asked, "method": method, "params": params}),
        )?;
        loop {
            let line = self
                .answers
                .next()
                .ok_or("the server closed its output")??;
            let answer: Value = serde_json::from_str(&line)?;
            if answer["id"] == self.asked {
                println!("{method}: {:.2} s", started.elapsed().as_secs_f32());
                return Ok(answer);
            }
            println!("the server said: {answer}");
        }
    }
}

fn shown(content: &Value) -> String {
    match content["type"].as_str() {
        Some("image") => {
            let png = base64::engine::general_purpose::STANDARD
                .decode(content["data"].as_str().unwrap_or_default())
                .unwrap_or_default();
            let side = |at: usize| {
                png.get(at..at + 4).map_or(0, |bytes| {
                    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
                })
            };
            format!(
                "a picture of {}x{} pixels, {} bytes",
                side(PNG_SIZE_AT),
                side(PNG_SIZE_AT + 4),
                png.len()
            )
        }
        _ => {
            let text: Vec<char> = content["text"]
                .as_str()
                .unwrap_or_default()
                .chars()
                .collect();
            let cut = text.len().saturating_sub(SHOWN_CHARACTERS);
            let ellipsis = if cut > 0 { "… " } else { "" };
            format!("{ellipsis}{}", text[cut..].iter().collect::<String>())
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = std::env::args().skip(1);
    let server = arguments.next().ok_or(USAGE)?;
    let steps: Vec<String> = arguments.collect();
    let mut words = server.split_whitespace();
    let mut child = Command::new(words.next().ok_or(USAGE)?)
        .args(words)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut client = Client {
        requests: child.stdin.take().ok_or("the server has no input")?,
        answers: BufReader::new(child.stdout.take().ok_or("the server has no output")?).lines(),
        asked: 0,
    };
    let greeted = client.ask(
        "initialize",
        json!({
            "protocolVersion": PROTOCOL,
            "capabilities": {},
            "clientInfo": {"name": "mcp_client", "title": "Lab Client", "version": "1"},
        }),
    )?;
    if let Some(error) = greeted.get("error") {
        println!("refused: {}", error["message"].as_str().unwrap_or_default());
        return Ok(());
    }
    println!(
        "server {} speaks {}, {} characters of instructions",
        greeted["result"]["serverInfo"]["name"],
        greeted["result"]["protocolVersion"],
        greeted["result"]["instructions"]
            .as_str()
            .map_or(0, str::len)
    );
    client.tell(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
    let listed = client.ask("tools/list", json!({}))?;
    let names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    println!("{} tools: {}", names.len(), names.join(" "));
    for step in steps.chunks(2) {
        let [name, given] = step else {
            return Err(USAGE.into());
        };
        if name == "sleep" {
            std::thread::sleep(Duration::from_secs_f32(given.parse()?));
            continue;
        }
        let arguments: Value = serde_json::from_str(given)?;
        let answer = client.ask("tools/call", json!({"name": name, "arguments": arguments}))?;
        let result = &answer["result"];
        let kind = match result["isError"].as_bool() {
            Some(true) => "error",
            _ => "answer",
        };
        for content in result["content"].as_array().into_iter().flatten() {
            println!("{name} {kind}: {}", shown(content));
        }
    }
    drop(client);
    child.wait()?;
    Ok(())
}
