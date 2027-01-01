//! Made-up models.
#![allow(dead_code)] // Each test file uses a part of it.

use std::sync::atomic::AtomicBool;

use nearfold_assistant::{Model, Passage};
use nearfold_model_runner::{Answer, Failure, Question};

pub static GO: AtomicBool = AtomicBool::new(false);

pub fn complete(text: impl Into<String>) -> Result<Answer, Failure> {
    Ok(Answer {
        text: text.into(),
        complete: true,
        question_tokens: 1,
        answer_tokens: 1,
    })
}

/// Gives its replies in turn and keeps the prompts.
#[derive(Default)]
pub struct Script {
    pub replies: Vec<Result<Answer, Failure>>,
    pub prompts: Vec<Question>,
    /// What it says when it has no other reply left.
    pub always: Option<String>,
}

impl Script {
    pub fn new(replies: impl IntoIterator<Item = Result<Answer, Failure>>) -> Self {
        let mut replies: Vec<_> = replies.into_iter().collect();
        replies.reverse();
        Self {
            replies,
            prompts: Vec::new(),
            always: None,
        }
    }

    /// The same each time, because an answer that is held back is asked for once more.
    pub fn says(text: &str) -> Self {
        Self {
            always: Some(text.to_owned()),
            ..Self::default()
        }
    }

    pub fn user(&self, at: usize) -> &str {
        &self.prompts[at].messages[1].text
    }

    pub fn system(&self, at: usize) -> &str {
        &self.prompts[at].messages[0].text
    }
}

impl Model for Script {
    fn answer(&mut self, prompt: &Question, _: &AtomicBool) -> Result<Answer, Failure> {
        self.prompts.push(prompt.clone());
        self.replies
            .pop()
            .or_else(|| self.always.clone().map(complete))
            .expect("the model was asked too often")
    }
}

pub fn passage(id: i64, file: i64, title: &str, text: &str) -> Passage {
    Passage {
        id,
        file,
        title: title.into(),
        text: text.into(),
    }
}

pub fn lease() -> Vec<Passage> {
    vec![
        passage(
            11,
            1,
            "Office lease 2025",
            "The lease shall renew on 1 April 2026 for a further term of twelve months. The rent is 900 pounds a month.",
        ),
        passage(
            12,
            1,
            "Office lease 2025",
            "Either side can stop the renewal by giving 90 days' written notice before the renewal date.",
        ),
        passage(
            21,
            2,
            "Vendor agreement",
            "The vendor delivers paper every Monday. Late payment adds a charge of 2 percent a month.",
        ),
    ]
}
