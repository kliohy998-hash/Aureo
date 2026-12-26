//! A conversation over one open line: called by its name, spoken to at any time, and corrected
//! in the middle of a task.

use std::time::Duration;

use serde_json::json;

use super::{bench, lock, Bench, Say};
use crate::pilot::hands::Event;
use crate::pilot::live::State;

/// A phone that keeps the line open.
fn line(replies: Vec<Say>) -> Bench {
    let b = bench(replies);
    lock(&b.phone.state)["line"] = json!(true);
    b
}

impl Bench {
    fn call(&self) {
        self.pilot.on_event(Event::Wake);
        self.pilot.on_event(Event::Called);
    }

    /// Spoken words, as they come from the phone: first some of them, then all.
    fn talk(&self, words: &str) {
        let part: Vec<&str> = words.split(' ').take(2).collect();
        self.pilot.on_event(Event::Partial(part.join(" ")));
        self.pilot.on_event(Event::Heard(words.into()));
    }

    fn lines(&self) -> Vec<bool> {
        let all = self.phone.of("line");
        all.iter().map(|v| v["on"] == true).collect()
    }
}

#[test]
fn once_called_it_talks_on_without_a_setting() {
    let b = line(vec![
        Say::Text("done \"It is an octopus.\""),
        Say::Text("done \"It has eight.\""),
    ]);
    b.call();
    b.talk("what is 12 times 8");
    assert_eq!(b.finished().reply, "That is 96.");
    b.quiet();
    assert_eq!((b.phone.of("listen").len(), b.lines()), (1, vec![true]));
    // The second, third and fourth word need no name and no button.
    b.talk("which animal has three hearts");
    assert_eq!(b.finished().reply, "It is an octopus.");
    b.quiet();
    b.talk("and how many arms does it have");
    assert_eq!(b.finished().reply, "It has eight.");
    assert!(b.asked()[1].contains("It is an octopus."));
    b.talk("what is 2 plus 2");
    assert_eq!(b.finished().reply, "That is 4.");
    assert_eq!(b.lines(), [true], "one line for all of it");
    for _ in 0..5 {
        b.quiet();
        b.pilot.on_event(Event::Silence);
    }
    assert_eq!(b.lines(), [true, false]);
    assert_eq!(b.pilot.snapshot().state, State::Idle);
    // The next one, by the button, is no conversation unless that was chosen.
    let before = b.phone.of("listen").len();
    b.pilot.on_event(Event::Wake);
    b.talk("what is 3 times 3");
    b.finished();
    b.quiet();
    assert_eq!(b.phone.of("listen").len(), before);
}

#[test]
fn nothing_is_done_while_the_person_speaks_and_then_it_is_done_right() {
    let b = line(vec![
        Say::Slow("torch on\nsay \"Light!\"\ndone \"The torch is on.\""),
        Say::Text("volume 20\ndone \"It is quiet now.\""),
    ]);
    b.call();
    b.pilot
        .on_event(Event::Heard("please light the room for me".into()));
    b.thinking();
    b.pilot.on_event(Event::Partial("no I".into()));
    std::thread::sleep(Duration::from_millis(500));
    assert!(b.phone.acts().is_empty(), "{:?}", b.phone.acts());
    b.pilot
        .on_event(Event::Heard("no I meant make the sound quiet".into()));
    assert_eq!(b.finished().reply, "It is quiet now.");
    assert_eq!(b.phone.acts().len(), 1, "{:?}", b.phone.acts());
    assert!(b.asked()[1].contains("no I meant make the sound quiet"));
}

#[test]
fn cutting_in_ends_the_voice_and_a_noise_does_not() {
    let b = line(vec![
        Say::Text("done \"Once there was a cow. She lived on a hill. She liked it.\""),
        Say::Text("done \"Once there was a cat.\""),
    ]);
    b.call();
    b.talk("tell me something long");
    b.finished();
    let told = b.spoken().len();
    b.pilot.on_event(Event::Cut);
    b.pilot.on_event(Event::Silence);
    assert_eq!(b.spoken().len(), told + 1, "the rest is said");
    b.pilot.on_event(Event::Cut);
    b.talk("no tell me one about a cat");
    assert_eq!(b.finished().reply, "Once there was a cat.");
}

#[test]
fn stop_and_goodbye_close_the_line() {
    let b = line(vec![Say::Hang("say \"On it\"\n")]);
    b.call();
    b.pilot.on_event(Event::Heard("find me a nice hat".into()));
    b.thinking();
    b.talk("stop, stop!");
    assert_eq!(b.lines(), [true, false]);
    b.call();
    b.talk("what is 2 plus 2");
    b.finished();
    b.quiet();
    b.talk("that's all, thanks");
    assert_eq!(b.lines(), [true, false, true, false]);
}

#[test]
fn a_phone_without_the_line_listens_in_rounds() {
    let b = bench(vec![Say::Slow("done \"Found.\"")]);
    b.call();
    b.pilot.on_event(Event::Heard("find Ravi".into()));
    b.thinking();
    b.pilot.tick();
    assert_eq!(b.phone.of("listen")[0]["beside"], true);
    b.finished();
    b.quiet();
    assert_eq!(b.phone.of("listen").len(), 2);
}
