use smooth_core::agents::{news, Agent, Phase};
fn agent(run: &str, phase: Phase) -> Agent {
    Agent { id: "synthetic-thread".into(), title: "Synthetic".into(), project: "Example".into(), run: run.into(), phase }
}
#[test]
fn new_run_needs_attention_even_when_phase_is_unchanged() {
    for phase in [Phase::Question, Phase::Approval] {
        let before = [agent("run-1", phase)];
        let after = [agent("run-2", phase)];
        assert_eq!(news(&before, &after), [&after[0]]);
        assert!(news(&after, &after).is_empty());
    }
}
#[test]
fn unchanged_run_does_not_repeat_and_first_attention_still_counts() {
    for phase in [Phase::Question, Phase::Approval] {
        let after = [agent("run-1", phase)];
        assert!(news(&after, &after).is_empty());
        assert_eq!(news(&[], &after), [&after[0]]);
    }
}

#[test]
fn missing_run_metadata_is_not_itself_a_new_notification() {
    for phase in [Phase::Question, Phase::Approval] {
        let known = [agent("run-1",phase)]; let missing = [agent("",phase)];
        assert!(news(&known,&missing).is_empty()); assert!(news(&missing,&known).is_empty());
        assert!(news(&missing,&missing).is_empty());
    }
    let question = [agent("", Phase::Question)]; let approval = [agent("",Phase::Approval)];
    assert_eq!(news(&question,&approval), [&approval[0]]);
}