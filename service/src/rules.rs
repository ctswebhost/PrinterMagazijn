// Filter rule evaluator. Each rule is "if ALL conditions match → take this action".
// Rules are evaluated in order. First matching rule wins. If none match,
// the default action is Ignore (the implicit catch-all vangnet).

use pm_shared::{FilterRule, RuleAction, RuleCondition, StringOp};

pub fn evaluate(rules: &[FilterRule], from: &str, subject: &str, body: &str) -> RuleAction {
    let from = from.to_lowercase();
    let subject = subject.to_lowercase();
    let body = body.to_lowercase();

    for r in rules.iter().filter(|r| r.enabled) {
        let all_match = r.conditions.iter().all(|c| match_condition(c, &from, &subject, &body));
        if all_match {
            return r.action.clone();
        }
    }
    // No rule matched — default behaviour is to print everything (backward-compat with v1).
    // Users who want strict filtering should add a catch-all "Ignore" rule.
    RuleAction::Print
}

fn match_condition(c: &RuleCondition, from: &str, subject: &str, body: &str) -> bool {
    match c {
        RuleCondition::From    { op, value } => match_str(op, &value.to_lowercase(), from),
        RuleCondition::Subject { op, value } => match_str(op, &value.to_lowercase(), subject),
        RuleCondition::Body    { op, value } => match_str(op, &value.to_lowercase(), body),
    }
}

fn match_str(op: &StringOp, needle: &str, haystack: &str) -> bool {
    match op {
        StringOp::Equals      => haystack == needle,
        StringOp::StartsWith  => haystack.starts_with(needle),
        StringOp::EndsWith    => haystack.ends_with(needle),
        StringOp::Contains    => haystack.contains(needle),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(name: &str, conds: Vec<RuleCondition>, action: RuleAction) -> FilterRule {
        FilterRule { id: name.into(), name: name.into(), enabled: true, conditions: conds, action }
    }

    #[test]
    fn matches_intake_werkorder() {
        let rules = vec![
            rule("intake-werkorder", vec![
                RuleCondition::From { op: StringOp::Equals, value: "intake@coffee-ts.com".into() },
                RuleCondition::Subject { op: StringOp::StartsWith, value: "Nieuwe werkorder".into() },
            ], RuleAction::Print),
        ];
        assert!(matches!(evaluate(&rules, "intake@coffee-ts.com", "Nieuwe werkorder — Café X", ""), RuleAction::Print));
    }

    #[test]
    fn unrelated_falls_through_to_print() {
        // Without an explicit Ignore rule, the catch-all is Print (v1 compat).
        assert!(matches!(evaluate(&[], "spam@x.com", "Get rich quick", ""), RuleAction::Print));
    }

    #[test]
    fn ignore_rule_wins_when_first() {
        let rules = vec![
            rule("ignore-spam", vec![
                RuleCondition::Subject { op: StringOp::Contains, value: "viagra".into() },
            ], RuleAction::Ignore),
            rule("default-print", vec![], RuleAction::Print),
        ];
        assert!(matches!(evaluate(&rules, "x@y.com", "Cheap VIAGRA here!", ""), RuleAction::Ignore));
    }
}
