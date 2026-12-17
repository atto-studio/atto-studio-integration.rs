#![forbid(unsafe_code)]

//! Cross-repository scenarios. All edits stay in memory.
#[cfg(test)]
mod tests {
    use atto_agent::Session;
    use atto_harness::{propose, Stop};
    use atto_studio::{Buffer, Rejection, Tab};
    use atto_studio_models::Scripted;
    use atto_studio_protocol::Conflict;
    use atto_studio_sandbox::Approval;

    #[test]
    fn review_preserves_intervening_edits() {
        let mut session = Session::default();
        session.attach();
        let tabs = [Tab::File(7), Tab::Chat(7), Tab::Terminal(7)];
        assert_ne!(tabs[0], tabs[1]);
        let mut buffer = Buffer::open(7, "base".into(), 20);
        let mut budget = 2;
        let mut model = Scripted(Some("first".into()));
        let p = propose(&mut model, 7, 0, session.active(), &mut budget, 20).unwrap();
        assert_eq!(buffer.apply(p.clone(), None), Err(Rejection::Denied));
        assert_eq!(buffer.snapshot(), (7, 0, "base"));
        let grant = Approval::reviewed(7, 0, "first".into());
        buffer.edit("unsaved".into()).unwrap();
        assert_eq!(buffer.apply(p, Some(grant)), Err(Rejection::Conflict(Conflict::Stale)));
        assert_eq!(buffer.snapshot(), (7, 1, "unsaved"));
        session.detach();
        let mut model = Scripted(Some("merged".into()));
        let p = propose(&mut model, 7, 1, session.active(), &mut budget, 20).unwrap();
        buffer.apply(p, Some(Approval::reviewed(7, 1, "merged".into()))).unwrap();
        assert_eq!(buffer.snapshot(), (7, 2, "merged"));
        session.cancel();
        assert_eq!(propose(&mut model, 7, 2, session.active(), &mut budget, 20), Err(Stop::Cancelled));
    }
}
