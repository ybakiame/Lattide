//! Isolated JavaScript evaluator. The only host API is a bounded input/output
//! stream. No loaders, native functions or operating-system objects are installed.
use rquickjs::{Context, Function, Runtime};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, BufRead, Write},
    time::{Duration, Instant},
};

pub const MAX_LINE: usize = 128 * 1024;
pub const MAX_RESULT: usize = 4096;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Output {
    pub text: Option<String>,
    pub detail: Option<String>,
    pub percent: Option<u8>,
    pub foreground: Option<String>,
    pub background: Option<String>,
    pub visible: Option<bool>,
    pub action: Option<String>,
}

impl Output {
    pub fn valid(&self) -> bool {
        [&self.text, &self.detail, &self.action]
            .into_iter()
            .flatten()
            .all(|s| s.len() <= 512 && !s.chars().any(char::is_control))
            && [&self.foreground, &self.background]
                .into_iter()
                .flatten()
                .all(|s| {
                    s.len() == 7
                        && s.starts_with('#')
                        && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
                })
            && self.percent.is_none_or(|n| n <= 100)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    Syntax,
    Script,
    Timeout,
    Invalid,
    Stopped,
}

#[derive(Default)]
struct Engine {
    state: String,
}

impl Engine {
    // Recreate the JS realm on each event. Only a successful JSON state is
    // carried forward, never pending promises, prototype mutations or closures.
    fn evaluate(&mut self, body: &str, input: &str) -> Result<Output, Failure> {
        if body.len() > 16 * 1024 || input.len() > MAX_LINE {
            return Err(Failure::Invalid);
        }
        let runtime = Runtime::new().map_err(|_| Failure::Stopped)?;
        runtime.set_memory_limit(4 * 1024 * 1024);
        runtime.set_max_stack_size(256 * 1024);
        let deadline = Instant::now() + Duration::from_millis(35);
        runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() >= deadline)));
        let context = Context::full(&runtime).map_err(|_| Failure::Stopped)?;
        let result = context.with(|ctx| {
            let script = format!(
                "(function(data, state){{'use strict';const event=data.event;\n{body}\n}})"
            );
            let function: Function = ctx.eval(script).map_err(|_| Failure::Syntax)?;
            let data = ctx.json_parse(input).map_err(|_| Failure::Invalid)?;
            let state = ctx
                .json_parse(if self.state.is_empty() {
                    "{}"
                } else {
                    &self.state
                })
                .map_err(|_| Failure::Invalid)?;
            let output: rquickjs::Value = function
                .call((data, state.clone()))
                .map_err(|_| Failure::Script)?;
            if output.is_promise() {
                return Err(Failure::Invalid);
            }
            let encode = |value| {
                let json = ctx
                    .json_stringify(value)
                    .map_err(|_| Failure::Script)?
                    .ok_or(Failure::Invalid)?
                    .to_string()
                    .map_err(|_| Failure::Invalid)?;
                if json.len() > MAX_RESULT {
                    return Err(Failure::Invalid);
                }
                Ok(json)
            };
            let raw = encode(output)?;
            let out: Output = serde_json::from_str(&raw).map_err(|_| Failure::Invalid)?;
            if !out.valid() {
                return Err(Failure::Invalid);
            }
            let saved = encode(state)?;
            if !saved.starts_with('{') {
                return Err(Failure::Invalid);
            }
            Ok((out, saved))
        });
        if Instant::now() >= deadline {
            return Err(Failure::Timeout);
        }
        let (out, saved) = result?;
        self.state = saved;
        Ok(out)
    }
}

fn line(reader: &mut impl BufRead) -> io::Result<Option<String>> {
    use std::io::Read;
    let mut text = String::new();
    if reader.take(MAX_LINE as u64 + 1).read_line(&mut text)? == 0 {
        return Ok(None);
    }
    if text.len() > MAX_LINE || !text.ends_with('\n') {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(Some(text))
}

fn serve(mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    let Some(code) = line(&mut input)? else {
        return Ok(());
    };
    let body: String = serde_json::from_str(&code)?;
    let mut engine = Engine::default();
    while let Some(input) = line(&mut input)? {
        let result = engine.evaluate(&body, &input);
        serde_json::to_writer(&mut output, &result)?;
        output.write_all(b"\n")?;
        output.flush()?;
        if result.is_err() {
            break;
        }
    }
    Ok(())
}

pub fn run_host() -> Result<(), String> {
    serve(io::stdin().lock(), io::stdout().lock()).map_err(|_| "组件脚本通信失败".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolated_and_stateful() {
        let mut engine = Engine::default();
        let code = "if (event==='click') state.n=(state.n||0)+1; return {text:data.text+state.n,percent:50,background:'#112233'};";
        for n in 1..=2 {
            let out = engine
                .evaluate(code, r#"{"text":"值","event":"click"}"#)
                .unwrap();
            assert_eq!(out.text, Some(format!("值{n}")));
        }
        let out = engine
            .evaluate(
                "return {text:[typeof process,typeof require,typeof fetch,typeof std].join(',')}",
                "{}",
            )
            .unwrap();
        assert_eq!(out.text.unwrap(), "undefined,undefined,undefined,undefined");
    }

    #[test]
    fn rejects_excess_and_bad_values() {
        for code in [
            "return {percent:101}",
            "return {action:'a\\nb'}",
            "return {foreground:'red'}",
            "return {text:'x'.repeat(99999)}",
            "return {exec:'run'}",
            "return Promise.resolve({})",
            "state.d='x'.repeat(5000);return {}",
        ] {
            assert_eq!(
                Engine::default().evaluate(code, "{}"),
                Err(Failure::Invalid)
            );
        }
        assert_eq!(
            Engine::default().evaluate("while(true){}", "{}"),
            Err(Failure::Timeout)
        );
        assert_eq!(Engine::default().evaluate("({", "{}"), Err(Failure::Syntax));
    }
}

mod worker;
pub use worker::Worker;
