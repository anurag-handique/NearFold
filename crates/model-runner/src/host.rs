//! Locks itself down, starts llama-server inside, and passes questions and answers on.

use crate::http::{self, Body, Error};
use neofile_model_runner::platform::{self, Address, Confined};
use neofile_model_runner::wire::{Reply, Request, Setup, read_line, write_line};
use neofile_model_runner::{Failure, OLDEST_BUILD, Purpose, Question};
use serde_json::{Value, json};
use std::io::{self, BufRead, BufReader, Read};
use std::process::{Child, Stdio, exit};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

/// The longest message from the app. A question is limited by the context long before this.
const LONGEST_REQUEST: u64 = 64 << 20;
/// The longest line or short reply from llama-server.
const LONGEST_REPLY: u64 = 8 << 20;
const PAUSE: Duration = Duration::from_millis(20);

/// Never returns. The app ends this process by closing its input, or by force.
pub fn run() -> ! {
    // Before this process opens anything itself.
    if platform::prepare_host().is_err() {
        fail(Failure::NotConfined);
    }
    let mut input = BufReader::new(io::stdin());
    let Some(Request::Setup(setup)) = read_line(&mut input, LONGEST_REQUEST) else {
        exit(1);
    };
    let (give, requests) = channel();
    let cancelled = Arc::new(AtomicU64::new(0));
    let cancel = cancelled.clone();
    let socket = Address::socket_file(&setup);
    thread::spawn(move || {
        while let Some(request) = read_line(&mut input, LONGEST_REQUEST) {
            match request {
                Request::Cancel { id } => cancel.store(id, Ordering::Relaxed),
                request => {
                    if give.send(request).is_err() {
                        break;
                    }
                }
            }
        }
        // The app has gone or wants this to end. llama-server ends with this process.
        if let Some(socket) = socket {
            let _ = std::fs::remove_file(socket);
        }
        exit(0);
    });
    match Server::start(&setup) {
        Ok(server) => {
            say(&Reply::Ready);
            server.serve(&requests, &cancelled)
        }
        Err(failure) => fail(failure),
    }
}

fn say(reply: &Reply) {
    if write_line(&mut io::stdout().lock(), reply).is_err() {
        exit(0);
    }
}

fn fail(failure: Failure) -> ! {
    say(&Reply::NotReady(failure));
    exit(1);
}

struct Server {
    child: Child,
    address: Address,
    key: String,
}

impl Server {
    fn start(setup: &Setup) -> Result<Self, Failure> {
        let confined = platform::confine(setup)?;
        // Asked first, because the known holes of older versions are in how they open a model.
        check_version(&confined, setup)?;
        let mut random = [0; 32];
        getrandom::fill(&mut random).map_err(|_| Failure::NotAvailable)?;
        let key: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let address = confined.address()?;
        let nothing = || platform::nothing().map_err(|_| Failure::NotAvailable);
        let mut command = confined.command(setup);
        command
            .args(["--model", confined.model()])
            .args(address.arguments())
            .args(["--ctx-size", &setup.context_tokens.to_string()])
            .args(["--threads", &setup.threads.to_string()])
            // One answer at a time, on the processor only.
            .args(["--parallel", "1", "--threads-http", "3"])
            .args(["--gpu-layers", "0", "--fit", "off"])
            // Nothing kept on the side, which would be more copies of questions in memory.
            .args(["--cache-ram", "0", "--ctx-checkpoints", "0"])
            .args(["--no-mmproj", "--offline", "--no-ui", "--log-disable"])
            .stdin(nothing()?)
            .stdout(nothing()?)
            // It could quote a question, so nobody reads it.
            .stderr(nothing()?)
            // Not an argument, because other users can see those.
            .env("LLAMA_API_KEY", &key);
        match setup.purpose {
            Purpose::Answers => command
                // It reports progress, and notices a cancelled question, after each part of this size.
                .args(["--batch-size", "512"])
                // Gemma forgets older text otherwise, and reads the same instructions again for each question.
                .arg("--swa-full")
                .args(["--jinja", "--reasoning-budget", "0"]),
            // A text must fit in one part.
            Purpose::Search => command
                .args(["--embeddings", "--pooling", "mean"])
                .args(["--batch-size", &setup.context_tokens.to_string()])
                .args(["--ubatch-size", &setup.context_tokens.to_string()]),
        };
        let child = command.spawn().map_err(|_| Failure::NotAvailable)?;
        let mut server = Self {
            child,
            address,
            key,
        };
        server.wait_until_ready()?;
        server.check_key()?;
        Ok(server)
    }

    /// The app has its own clock for this.
    fn wait_until_ready(&mut self) -> Result<(), Failure> {
        loop {
            if self.has_ended() {
                return Err(Failure::ModelNotLoaded);
            }
            // Refused before it listens, and answered with "503" while the model is being opened.
            let healthy = self.address.try_connect().is_ok_and(|socket| {
                let reply = http::request_over(socket, "GET", "/health", None, b"", || false);
                matches!(reply, Ok((200, _)))
            });
            if healthy {
                return Ok(());
            }
            thread::sleep(PAUSE);
        }
    }

    /// It must turn away a request without the key, and be as new as the program said.
    fn check_key(&self) -> Result<(), Failure> {
        if !matches!(self.get("/props", None), Ok((401, _))) {
            return Err(Failure::NotConfined);
        }
        let Ok((200, body)) = self.get("/props", Some(&self.key)) else {
            return Err(Failure::NotAvailable);
        };
        let build = serde_json::from_slice::<Value>(&body)
            .ok()
            .and_then(|props| build_in(props["build_info"].as_str()?));
        match build {
            Some(OLDEST_BUILD..) => Ok(()),
            _ => Err(Failure::ProgramTooOld),
        }
    }

    fn has_ended(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    fn get(&self, path: &str, key: Option<&str>) -> Result<(u16, Vec<u8>), Error> {
        let mut body = Vec::new();
        let (status, reader) = http::request(&self.address, "GET", path, key, b"", || false)?;
        reader
            .take(LONGEST_REPLY)
            .read_to_end(&mut body)
            .map_err(|_| Error::Broken)?;
        Ok((status, body))
    }

    fn serve(mut self, requests: &Receiver<Request>, cancelled: &AtomicU64) -> ! {
        for request in requests {
            let id = match &request {
                Request::Ask { id, .. } | Request::Read { id, .. } => *id,
                _ => break,
            };
            // Before it says "started", so that the app starts a new process for this question.
            if self.has_ended() {
                break;
            }
            say(&Reply::Started { id });
            let is_cancelled = || cancelled.load(Ordering::Relaxed) == id;
            let result = match &request {
                Request::Read { texts, .. } => self.read(id, texts, is_cancelled),
                Request::Ask { question, .. } => self.answer(id, question, is_cancelled),
                _ => break,
            };
            let reply = match result {
                Ok(done) => done,
                Err(failure) => {
                    if failure == Failure::Cancelled && !self.wait_until_idle() {
                        break;
                    }
                    Reply::Failed { id, failure }
                }
            };
            say(&reply);
        }
        exit(0);
    }

    fn answer(
        &self,
        id: u64,
        question: &Question,
        is_cancelled: impl Fn() -> bool,
    ) -> Result<Reply, Failure> {
        let mut body = json!({
            "messages": question.messages,
            "max_tokens": question.max_tokens,
            "temperature": 0,
            "stream": true,
            "stream_options": { "include_usage": true },
            "return_progress": true,
            // They would hide a stall.
            "sse_ping_interval": -1,
        });
        if let Some(schema) = &question.schema {
            body["response_format"] =
                json!({ "type": "json_schema", "json_schema": { "schema": schema } });
        }
        let (status, body) = http::request(
            &self.address,
            "POST",
            "/v1/chat/completions",
            Some(&self.key),
            body.to_string().as_bytes(),
            &is_cancelled,
        )
        .map_err(explain)?;
        let mut body = BufReader::new(body);
        if status != 200 {
            let mut text = Vec::new();
            let _ = body.take(LONGEST_REPLY).read_to_end(&mut text);
            let error: Value = serde_json::from_slice(&text).unwrap_or_default();
            return Err(refusal(&error["error"]));
        }
        let mut end = End::default();
        while let Some(event) = next_event(&mut body, &is_cancelled).map_err(explain)? {
            if event == "[DONE]" {
                // Without a reason it did not finish.
                return end.into_reply(id).ok_or(Failure::Crashed);
            }
            let event: Value = serde_json::from_str(&event).map_err(|_| Failure::Crashed)?;
            if !event["error"].is_null() {
                return Err(refusal(&event["error"]));
            }
            let choice = &event["choices"][0];
            match choice["delta"]["content"].as_str() {
                Some(text) if !text.is_empty() => say(&Reply::Text {
                    id,
                    text: text.to_owned(),
                }),
                _ => say(&Reply::Working { id }),
            }
            if let Some(reason) = choice["finish_reason"].as_str() {
                end.complete = Some(reason != "length");
            }
            let count = |name| u32::try_from(event["usage"][name].as_u64().unwrap_or(0)).ok();
            if event["usage"].is_object() {
                end.question_tokens = count("prompt_tokens").unwrap_or(u32::MAX);
                end.answer_tokens = count("completion_tokens").unwrap_or(u32::MAX);
            }
        }
        Err(Failure::Crashed)
    }

    /// One vector for each text, as long as the model makes them.
    fn read(
        &self,
        id: u64,
        texts: &[String],
        is_cancelled: impl Fn() -> bool,
    ) -> Result<Reply, Failure> {
        let (status, body) = http::request(
            &self.address,
            "POST",
            "/v1/embeddings",
            Some(&self.key),
            json!({ "input": texts }).to_string().as_bytes(),
            &is_cancelled,
        )
        .map_err(explain)?;
        let mut text = Vec::new();
        let read = body.take(LONGEST_REPLY).read_to_end(&mut text);
        if is_cancelled() {
            return Err(Failure::Cancelled);
        }
        read.map_err(|_| Failure::Crashed)?;
        let reply: Value = serde_json::from_slice(&text).map_err(|_| Failure::Crashed)?;
        if status != 200 {
            return Err(refusal(&reply["error"]));
        }
        let mut vectors = vec![Vec::new(); texts.len()];
        for one in reply["data"].as_array().ok_or(Failure::Crashed)? {
            let at = one["index"]
                .as_u64()
                .and_then(|at| usize::try_from(at).ok());
            let place = at.and_then(|at| vectors.get_mut(at));
            *place.ok_or(Failure::Crashed)? =
                serde_json::from_value(one["embedding"].clone()).map_err(|_| Failure::Crashed)?;
        }
        Ok(Reply::Vectors { id, vectors })
    }

    /// llama-server notices a closed connection between two steps of its work. The app has its own
    /// clock for this and ends the process if it takes too long.
    fn wait_until_idle(&mut self) -> bool {
        loop {
            if self.has_ended() {
                return false;
            }
            if let Ok((200, body)) = self.get("/slots", Some(&self.key))
                && let Ok(slots) = serde_json::from_slice::<Value>(&body)
                && slots[0]["is_processing"] == false
            {
                return true;
            }
            thread::sleep(PAUSE);
        }
    }
}

#[derive(Default)]
struct End {
    complete: Option<bool>,
    question_tokens: u32,
    answer_tokens: u32,
}

impl End {
    fn into_reply(self, id: u64) -> Option<Reply> {
        Some(Reply::Done {
            id,
            complete: self.complete?,
            question_tokens: self.question_tokens,
            answer_tokens: self.answer_tokens,
        })
    }
}

fn explain(error: Error) -> Failure {
    match error {
        Error::Cancelled => Failure::Cancelled,
        Error::Broken => Failure::Crashed,
    }
}

/// Only the kind of error is passed on. Its text could quote the question.
fn refusal(error: &Value) -> Failure {
    match error["type"].as_str() {
        Some("exceed_context_size_error") => Failure::TooLong,
        // It says so about a text that is much too long, and goes on working.
        Some("server_error")
            if error["message"]
                .as_str()
                .is_some_and(|text| text.contains("too large to process")) =>
        {
            Failure::TooLong
        }
        Some("server_error") => Failure::Crashed,
        _ => Failure::Rejected,
    }
}

/// The next `data:` line. `None` when the connection ends.
fn next_event<C: Fn() -> bool>(
    body: &mut BufReader<Body<C>>,
    is_cancelled: impl Fn() -> bool,
) -> Result<Option<String>, Error> {
    loop {
        let mut line = Vec::new();
        let read = body.take(LONGEST_REPLY).read_until(b'\n', &mut line);
        if is_cancelled() {
            return Err(Error::Cancelled);
        }
        if read.map_err(|_| Error::Broken)? == 0 {
            return Ok(None);
        }
        if line.last() != Some(&b'\n') {
            return Err(Error::Broken);
        }
        let line = String::from_utf8(line).map_err(|_| Error::Broken)?;
        if let Some(data) = line.strip_prefix("data:") {
            return Ok(Some(data.trim().to_owned()));
        }
    }
}

fn check_version(confined: &Confined, setup: &Setup) -> Result<(), Failure> {
    let nothing = || platform::nothing().map_err(|_| Failure::NotAvailable);
    let mut child = confined
        .command(setup)
        .arg("--version")
        .stdin(nothing()?)
        .stdout(nothing()?)
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| Failure::NotAvailable)?;
    let mut text = Vec::new();
    if let Some(stderr) = child.stderr.take() {
        let _ = stderr.take(64 << 10).read_to_end(&mut text);
    }
    // It ends by itself. If not, the app's clock runs out.
    let _ = child.wait();
    let text = String::from_utf8_lossy(&text);
    match build_in(&text) {
        Some(OLDEST_BUILD..) => Ok(()),
        Some(_) => Err(Failure::ProgramTooOld),
        // Not llama-server, or it could not start.
        None => Err(Failure::NotAvailable),
    }
}

/// The build in `version: 1.2.0 (build 13368, commit abc)`, in the older `version: 9000 (abc)`, and
/// in `b13368-abc`.
fn build_in(text: &str) -> Option<u32> {
    let after = |mark| text.split_once(mark).map(|(_, rest)| rest);
    let rest = after("(build ")
        .or_else(|| after("version: "))
        .or_else(|| text.strip_prefix('b'))?;
    let digits = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..digits].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_build_number() {
        let new = "load\nversion: 1.2.0 (build 13368, commit abc)\nbuilt with x";
        assert_eq!(build_in(new), Some(13368));
        assert_eq!(build_in("version: 9000 (abc)"), Some(9000));
        assert_eq!(build_in("b13400-abc"), Some(13400));
        for text in ["", "b", "hello", "version: x", "(build -1)"] {
            assert_eq!(build_in(text), None);
        }
    }
}
