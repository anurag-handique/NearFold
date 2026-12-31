//! The real llama-server with a tiny model of random numbers, made by `tests/tiny-model.py`. Its
//! answers mean nothing, so this tests the program and not the model.

use crate::{GO, host, question, trust};
use nearfold_model_runner::{Failure, Limits, Programs, Runner};
use std::env;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub fn test() {
    let path = |name| env::var_os(name).map(PathBuf::from);
    let (Some(server), Some(model)) = (path("NEARFOLD_LLAMA_SERVER"), path("NEARFOLD_TINY_MODEL"))
    else {
        println!("     skipped: NEARFOLD_LLAMA_SERVER and NEARFOLD_TINY_MODEL are not set");
        return;
    };
    let programs = Programs {
        host: host(),
        server,
    };
    let limits = Limits {
        memory_bytes: 1 << 30,
        context_tokens: 2048,
        ..Limits::default()
    };
    let trusted = trust(&model);
    let mut runner = Runner::new(programs, model, limits).with_test_models(trusted);
    let started = Instant::now();
    runner.start(&GO).unwrap();
    println!("     started in {:.1?}", started.elapsed());
    let mut short = question("hello");
    short.max_tokens = 20;
    let mut text = String::new();
    let answer = runner.ask(&short, &GO, |piece| text += piece).unwrap();
    println!("     {answer:?}");
    assert_eq!(answer.text, text);
    assert!(answer.question_tokens > 0 && answer.answer_tokens > 0);

    let mut long = question(&"hello ".repeat(3000));
    assert_eq!(runner.ask(&long, &GO, |_| {}), Err(Failure::TooLong));

    let mut form = question("hello");
    form.schema = Some(serde_json::json!({
        "type": "object",
        "properties": { "found": { "type": "boolean" } },
        "required": ["found"],
        "additionalProperties": false
    }));
    let answer = runner.ask(&form, &GO, |_| {}).unwrap();
    if answer.complete {
        let answer: serde_json::Value = serde_json::from_str(&answer.text).unwrap();
        assert!(answer["found"].is_boolean());
    }

    // Cancelled in the middle, then the same process goes on.
    long = question("hello");
    long.max_tokens = 1900;
    let cancel = AtomicBool::new(false);
    let mut asked = None;
    let result = runner.ask(&long, &cancel, |_| {
        asked.get_or_insert_with(Instant::now);
        cancel.store(true, Ordering::Relaxed);
    });
    assert_eq!(result, Err(Failure::Cancelled));
    let time = asked.unwrap().elapsed();
    println!("     cancelled in {time:.1?}");
    assert!(time < Duration::from_secs(2));
    assert!(runner.is_running());
    runner.ask(&short, &GO, |_| {}).unwrap();
}
