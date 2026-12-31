use std::io::{self, BufRead, BufReader, PipeReader, PipeWriter, Write, pipe};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::Duration;

use config::{GlobeKeyAction, NO_MICROPHONE, has_dictation_model};
use smithay::desktop::layer_map_for_output;
use smithay::output::Output;
use smithay::reexports::calloop::RegistrationToken;
use smithay::reexports::calloop::channel::{Event, Sender, channel};
use smithay::utils::{Logical, Point, Rectangle};
use smithay::wayland::input_method::InputMethodSeat;
use smithay::wayland::text_input::TextInputSeat;

use crate::displays::output_geometry;
use crate::effects::dictation::{HALO, SIZE};
use crate::keys::{COMMAND, CONTROL, GLOBE};
use crate::shell_call::{ASK_FOR_MICROPHONE, Call, OFFER_DICTATION};
use crate::state::State;

const PROGRAM: &str = "malaysia-dictation";
const FINISH: &[u8] = b"stop\n";
const MARKS: [&str; 3] = [".", "。", "।"];
const OPENING: &str = "([{¿¡«“‘\"'/-@#";

pub struct Dictation {
    orders: PipeWriter,
    words: RegistrationToken,
    started: Duration,
    finishing: bool,
    written: bool,
}

fn run(
    orders: PipeReader,
    words: &Sender<String>,
    shell: &std::sync::mpsc::Sender<Call>,
) -> io::Result<()> {
    let mut program = Command::new(PROGRAM);
    program.stdin(orders).stdout(Stdio::piped());
    unsafe { program.pre_exec(crate::xwayland::hear_every_signal) };
    let mut program = program.spawn()?;
    for piece in BufReader::new(program.stdout.take().unwrap()).lines() {
        let _ = words.send(piece?);
    }
    let status = program.wait()?;
    match status.code() {
        Some(0) => Ok(()),
        Some(NO_MICROPHONE) => {
            let _ = shell.send((&ASK_FOR_MICROPHONE, None));
            Ok(())
        }
        _ => Err(io::Error::other(status.to_string())),
    }
}

fn joins_words(character: char) -> bool {
    character.is_alphanumeric() && !('\u{2e80}'..='\u{9fff}').contains(&character)
}

fn separated(before: &str, piece: &str) -> bool {
    let before = before.chars().next_back();
    let starts = piece.starts_with(|first| joins_words(first) || "¿¡".contains(first));
    !starts
        || before.is_none_or(|last| {
            last.is_whitespace()
                || OPENING.contains(last)
                || !last.is_ascii_punctuation() && !joins_words(last)
        })
}

impl State {
    fn takes_dictation(&self) -> bool {
        let mut takes = false;
        self.seat.text_input().with_active_text_input(|field, _| {
            takes = self.typing.field.as_ref() == Some(field) && !self.typing.secret;
        });
        takes && !self.lock.locked() && !self.seat.input_method().has_instance()
    }

    fn starts_dictation(&self, code: u32) -> bool {
        let keyboard = &self.keyboard;
        let globe = keyboard.press_globe_key == GlobeKeyAction::StartDictation;
        let wanted: &[u32] = match keyboard.dictation_shortcut.as_str() {
            "control-twice" => &CONTROL,
            "globe-twice" => &[GLOBE],
            "left-command-twice" => &COMMAND[..1],
            "right-command-twice" => &COMMAND[1..],
            "command-twice" => &COMMAND,
            _ => &[],
        };
        let on = keyboard.dictation || keyboard.dictation_offer;
        on && (wanted.contains(&code) || globe && code == GLOBE)
    }

    pub fn dictate_by_taps(&mut self, code: u32) {
        let others_held = !self.seat.get_keyboard().unwrap().pressed_keys().is_empty();
        if others_held || !self.starts_dictation(code) {
            return;
        }
        if code == GLOBE && self.keyboard.press_globe_key == GlobeKeyAction::ChangeInputSource {
            self.next_input_source(true);
            self.next_input_source(true);
        }
        match &self.dictation {
            Some(dictation) if dictation.finishing => self.discard_dictation(),
            Some(_) => self.finish_dictation(),
            None if !self.takes_dictation() || self.shortcuts_inhibited() => {}
            None if self.keyboard.dictation && has_dictation_model() => {
                if let Err(error) = self.start_dictation() {
                    tracing::warn!(%error, "dictation did not start");
                }
            }
            None => _ = self.shell_calls.send((&OFFER_DICTATION, None)),
        }
    }

    fn start_dictation(&mut self) -> io::Result<()> {
        let (order, orders) = pipe()?;
        let (sender, words) = channel::<String>();
        let words = self
            .loop_handle
            .insert_source(words, |event, _, state| match event {
                Event::Msg(piece) => state.write_dictated(&piece),
                Event::Closed => state.end_dictation(),
            })
            .map_err(|error| io::Error::other(error.error))?;
        let shell = self.shell_calls.clone();
        std::thread::spawn(move || {
            if let Err(error) = run(order, &sender, &shell) {
                tracing::warn!(%error, "dictation ended early");
            }
        });
        self.dictation = Some(Dictation {
            orders,
            words,
            started: self.start_time.elapsed(),
            finishing: false,
            written: false,
        });
        self.enter_text_again();
        self.needs_redraw = true;
        Ok(())
    }

    fn enter_text_again(&mut self) {
        self.typing.entering = true;
        let text_input = self.seat.text_input();
        text_input.leave();
        text_input.enter();
    }

    pub fn is_listening(&self) -> bool {
        self.dictation
            .as_ref()
            .is_some_and(|dictation| !dictation.finishing)
    }

    pub fn finish_dictation(&mut self) {
        if let Some(dictation) = &mut self.dictation {
            dictation.finishing = true;
            let _ = dictation.orders.write_all(FINISH);
            self.needs_redraw = true;
        }
    }

    pub fn discard_dictation(&mut self) {
        if let Some(dictation) = self.dictation.take() {
            self.loop_handle.remove(dictation.words);
            self.needs_redraw = true;
        }
    }

    fn write_dictated(&mut self, piece: &str) {
        if !self.takes_dictation() {
            return self.discard_dictation();
        }
        let typing = &self.typing;
        if MARKS.contains(&piece) && !typing.after_cursor.trim().is_empty() {
            return;
        }
        let first = self.dictation.as_mut().is_some_and(|dictation| {
            let first = !dictation.written;
            dictation.written = true;
            first
        });
        let space = match first && !separated(&typing.before_cursor, piece) {
            true => " ",
            false => "",
        };
        self.write_composed(format!("{space}{piece}"));
    }

    fn end_dictation(&mut self) {
        let written = self
            .dictation
            .as_ref()
            .is_some_and(|dictation| dictation.written);
        if written && self.typing.after_cursor.starts_with(joins_words) && self.takes_dictation() {
            self.write_composed(" ".to_owned());
        }
        self.discard_dictation();
    }

    fn dictated_text(&self) -> Option<Rectangle<i32, Logical>> {
        let surface = self.seat.text_input().focus()?;
        let (drawn_at, frame) = match self.window_for_surface(&surface) {
            Some(window) => {
                let frame = self
                    .desktops
                    .iter()
                    .find_map(|desktop| desktop.element_geometry(window))?;
                (frame.loc - window.geometry().loc, frame)
            }
            None => {
                let output = self.layer_output(&surface)?;
                let mut frame =
                    layer_map_for_output(&output).layer_geometry(&self.shell_layer(&surface)?)?;
                frame.loc += output_geometry(&output).loc;
                (frame.loc, frame)
            }
        };
        let caret = self.typing.caret.map(|caret| Rectangle {
            loc: drawn_at + caret.loc,
            ..caret
        });
        Some(caret.unwrap_or(frame))
    }

    pub fn dictation_sign(
        &self,
        output: &Output,
        now: Duration,
    ) -> Option<(Point<f64, Logical>, Duration)> {
        let dictation = self.dictation.as_ref().filter(|_| self.is_listening())?;
        let text = self.dictated_text()?.to_f64();
        let shown = self.mirror_source(output).unwrap_or(output);
        let screen = output_geometry(shown).to_f64();
        let from = text.loc + Point::from((text.size.w / 2.0, 0.0));
        let away = design::DICTATION_SIGN_GAP + SIZE / 2.0;
        let edge = Point::from((HALO / 2.0, HALO / 2.0));
        let (first, last) = (
            screen.loc + edge,
            screen.loc + screen.size.to_point() - edge,
        );
        let below = from.y + text.size.h + away;
        let y = match below <= last.y {
            true => below,
            false => from.y - away,
        };
        let at = Point::from((from.x.clamp(first.x, last.x), y.clamp(first.y, last.y)));
        (self.output_at(from) == Some(shown)).then(|| (at, now.saturating_sub(dictation.started)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_words_get_a_space_only_after_a_word_or_a_mark_that_ends_one() {
        for before in ["", "Hola ", "línea\n", "(", "«", "¿", "日本"] {
            assert!(separated(before, "niño"), "{before:?}");
        }
        for before in ["Hola", "Hola.", "Hola,", "3", "¡Sí!"] {
            assert!(!separated(before, "niño"), "{before:?}");
            assert!(!separated(before, "¿Qué"), "{before:?}");
            assert!(separated(before, ", y"), "{before:?}");
            assert!(separated(before, "日本"), "{before:?}");
        }
    }
}
