use pdf_core::{CoreError, DocInfo};

pub enum OpenOutcome {
    Opened(DocInfo),
    Failed(CoreError),
    Cancelled,
}

pub enum OpenStep {
    Done(DocInfo),
    AskPassword { wrong: bool },
    Fail(CoreError),
}

pub fn next_step(result: Result<DocInfo, CoreError>, had_password: bool) -> OpenStep {
    match result {
        Ok(d) => OpenStep::Done(d),
        Err(CoreError::PasswordRequired) => OpenStep::AskPassword { wrong: false },
        Err(CoreError::WrongPassword) if had_password => OpenStep::AskPassword { wrong: true },
        Err(e) => OpenStep::Fail(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_core::DocId;

    #[test]
    fn password_required_then_wrong_then_done() {
        assert!(matches!(next_step(Err(CoreError::PasswordRequired), false), OpenStep::AskPassword { wrong: false }));
        assert!(matches!(next_step(Err(CoreError::WrongPassword), true), OpenStep::AskPassword { wrong: true }));
        let d = DocInfo { id: DocId(1), path: "x".into(), title: None, page_count: 1, pages: vec![] };
        assert!(matches!(next_step(Ok(d), true), OpenStep::Done(_)));
    }

    #[test]
    fn corrupt_and_not_found_fail_without_password() {
        assert!(matches!(next_step(Err(CoreError::Corrupt("x".into())), false), OpenStep::Fail(_)));
        assert!(matches!(next_step(Err(CoreError::NotFound("x".into())), false), OpenStep::Fail(_)));
    }
}
