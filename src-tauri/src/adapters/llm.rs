use super::QuestionSplitter;
use crate::error::{AppError, AppResult};
use crate::models::{ParsedDocument, SplitDocument};
use reqwest::blocking::Client;
use serde_json::{json, Value};
use std::time::Duration;

pub struct LiveSplitter {
    pub endpoint: String,
    pub model: String,
    pub api_key: String,
}

impl QuestionSplitter for LiveSplitter {
    fn split(&self, document: &ParsedDocument) -> AppResult<SplitDocument> {
        if self.api_key.trim().is_empty() {
            return Err(AppError::msg(
                "Add an LLM API key in Settings › Accounts, or switch to Mock mode.",
            ));
        }
        let client = Client::builder()
            .timeout(Duration::from_secs(120))
            .build()?;
        let url = format!(
            "{}/v1/chat/completions",
            self.endpoint.trim_end_matches('/')
        );
        let schema = split_schema();
        let body = json!({
            "model": self.model,
            "response_format": {
                "type": "json_schema",
                "json_schema": {
                    "name": "ap_question_split",
                    "strict": true,
                    "schema": schema
                }
            },
            "messages": [
                {
                    "role": "system",
                    "content": "Split an AP exam source into atomic questions. Keep shared passages and figures together with stimulus_id. Use LaTeX for math. MCQ choices use keys A-E. Do not invent questions that are not in the source."
                },
                {
                    "role": "user",
                    "content": format!(
                        "Markdown:\n{}\n\nContent JSON:\n{}",
                        document.markdown,
                        document.content_json
                    )
                }
            ]
        });
        let response: Value = client
            .post(url)
            .bearer_auth(&self.api_key)
            .json(&body)
            .send()?
            .error_for_status()?
            .json()?;
        let content = response["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| AppError::msg("The LLM returned no structured question list."))?;
        let parsed: SplitDocument = serde_json::from_str(content).map_err(|e| {
            AppError::msg(format!(
                "The LLM output was not valid question JSON. {e}"
            ))
        })?;
        if parsed.questions.is_empty() {
            return Err(AppError::msg(
                "The LLM found no questions in this document. Review the Markdown extract.",
            ));
        }
        Ok(parsed)
    }
}

fn split_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["stimuli", "questions"],
        "properties": {
            "stimuli": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["stimulus_id", "title", "body_md"],
                    "properties": {
                        "stimulus_id": { "type": "string" },
                        "title": { "type": ["string", "null"] },
                        "body_md": { "type": "string" }
                    }
                }
            },
            "questions": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["stimulus_id", "subject", "kind", "unit", "ced_tags", "stem", "choices", "answer", "scoring_notes", "difficulty", "source_year"],
                    "properties": {
                        "stimulus_id": { "type": ["string", "null"] },
                        "subject": { "type": "string" },
                        "kind": { "type": "string", "enum": ["mcq", "frq"] },
                        "unit": { "type": ["string", "null"] },
                        "ced_tags": { "type": "array", "items": { "type": "string" } },
                        "stem": { "type": "string" },
                        "choices": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "additionalProperties": false,
                                "required": ["key", "text_md"],
                                "properties": {
                                    "key": { "type": "string" },
                                    "text_md": { "type": "string" }
                                }
                            }
                        },
                        "answer": { "type": ["string", "null"] },
                        "scoring_notes": { "type": ["string", "null"] },
                        "difficulty": { "type": ["integer", "null"] },
                        "source_year": { "type": ["integer", "null"] }
                    }
                }
            }
        }
    })
}
