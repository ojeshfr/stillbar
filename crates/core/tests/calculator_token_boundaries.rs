use smooth_core::calc::eval;

#[test]
fn rejects_whitespace_that_would_join_tokens() {
    for input in ["1 2", "1 2+3", "1. 2+3", "1 e 2+3", "sq rt(4)", "1e- 3+2", "1e -3+2", "p i+2", "1\t2+3", "1\n2+3"] {
        assert_eq!(eval(input), None, "{input:?}");
    }
}

#[test]
fn allows_whitespace_between_complete_tokens() {
    for (input, expected) in [("1 + 2", 3.0), ("sqrt (4)", 2.0), ("15% of 80", 12.0), ("2 (3+4)", 14.0), ("1e-3 + 2", 2.001), ("2*- 3", -6.0), ("pi + 2", std::f64::consts::PI+2.0), ("2^ -3", 0.125), (" 2 \t+\n 3 ",5.0)] {
        assert_eq!(eval(input), Some(expected), "{input:?}");
    }
    assert_eq!(eval(" 123 "), None);
}
