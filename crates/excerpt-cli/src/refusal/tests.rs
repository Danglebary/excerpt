use super::*;

mod given_a_refusal_after_the_walk_started {
    use super::*;

    const REASON: &str =
        "excerpt: the paths hold more than 20000 source files; name a narrower path\n";

    #[test]
    fn when_no_read_failed_then_it_is_refused_with_the_reason_alone() {
        let refusal = Refusal {
            failures: "",
            reason: REASON,
        };

        let ending = ending(&refusal);

        assert_eq!(ending, (Exit::Refused, REASON.to_owned()));
    }

    #[test]
    fn when_reads_failed_then_it_is_a_fault_with_the_failures_ahead_of_the_reason() {
        let failures = "excerpt: could not read .: a: Permission denied\n";
        let refusal = Refusal {
            failures,
            reason: REASON,
        };

        let ending = ending(&refusal);

        let message = format!("{failures}{REASON}");
        assert_eq!(ending, (Exit::Fault, message));
    }
}
